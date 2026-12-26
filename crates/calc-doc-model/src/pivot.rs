//! Pivot definitions and source-cache snapshots. Computed output belongs to CalcEngine.
use calc_value::{CellKey, GridArea, NumericMode, SheetId};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotIssue {
    pub part: String,
    pub detail: String,
    pub owner: &'static str,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PivotCaches {
    pub caches: BTreeMap<u32, Arc<PivotCache>>,
    pub issues: Vec<PivotIssue>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PivotState {
    pub caches: PivotCaches,
    pub sheets: BTreeMap<SheetId, SheetPivots>,
}
impl PivotState {
    pub fn tables(&self) -> impl Iterator<Item = &PivotTable> {
        self.sheets.values().flat_map(|s| s.tables.iter())
    }
    pub fn sheet(&self, sheet: SheetId) -> Option<&SheetPivots> {
        self.sheets.get(&sheet)
    }
    pub fn contains(&self, at: calc_value::CellKey) -> bool {
        self.tables().any(|t| t.area.contains(at))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotCache {
    pub id: u32,
    pub part: String,
    pub records_part: Option<String>,
    pub record_count: Option<u64>,
    pub source_type: String,
    /// Connection identity from an external cache source, if valid and present.
    pub source_connection_id: Option<u32>,
    pub source_sheet: Option<String>,
    pub source_range: Option<String>,
    pub source_name: Option<String>,
    /// The part of another workbook that holds the source, or its relationship where the part has no name. The names
    /// above are then that workbook's.
    pub source_part: Option<String>,
    pub fields: Vec<PivotCacheField>,
    pub calculated_items: Vec<PivotCalculatedItem>,
    pub attributes: BTreeMap<String, String>,
    pub unsupported: Vec<String>,
    /// The number by which the slicers of the workbook name it (`pivotCacheId` of its extension).
    pub slicer_id: Option<u32>,
    /// Source records used by the walk, never saved output cells.
    pub snapshot: Option<Arc<PivotSnapshot>>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PivotSnapshotOrigin {
    SourceRead,
    FileRecords {
        part: String,
    },
    /// The immutable data-model snapshot used to calculate an OLAP pivot.
    DataModel {
        model: Arc<crate::DataModel>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotSnapshot {
    pub records: Vec<Vec<PivotItem>>,
    pub origin: PivotSnapshotOrigin,
    pub source_revision: u64,
    pub numeric: NumericMode,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotCacheField {
    pub name: String,
    pub shared_items: Option<u32>,
    pub group: Option<PivotCacheGroup>,
    pub items: Vec<PivotItem>,
    /// Shared-item indexes retained without any current source record.
    pub unused_items: Vec<u32>,
    pub formula_items: Vec<u32>,
    pub attributes: BTreeMap<String, String>,
}
/// A calculated item and its saved source field and shared-item index.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotCalculatedItem {
    pub formula: String,
    pub field: u32,
    pub item: u32,
}
/// Grouping metadata retained from a cache field. Virtual date fields use their group items
/// as labels; source fields can carry a parent reference without a range.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotCacheGroup {
    pub attributes: BTreeMap<String, String>,
    pub range: Option<BTreeMap<String, String>>,
    /// For a discrete group, the group-item index for each source shared item.
    pub discrete: Option<Vec<u32>>,
    /// Labels for numeric groups on a source field, distinct from its original shared items.
    pub numeric_items: Option<Vec<PivotItem>>,
    /// For ranges, the group item of each shared item of the base field, as `discrete` has it for items grouped by hand.
    /// The file does not hold them.
    pub places: Vec<u32>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SheetPivots {
    pub tables: Vec<PivotTable>,
    pub issues: Vec<PivotIssue>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotTable {
    pub name: String,
    pub part: String,
    pub cache_id: u32,
    pub area: GridArea,
    /// The output wanted more room than the sheet had (cells or another pivot in the way): as Excel does, the pivot
    /// shows one cell, its top-left, holding an error, and keeps its fields. A refresh with room expands it again.
    /// `area` is that one cell while this is set.
    pub collapsed: bool,
    pub row_fields: Vec<i32>,
    pub column_fields: Vec<i32>,
    pub page_fields: Vec<PivotPageField>,
    pub filters: Vec<PivotFilter>,
    pub data_fields: Vec<PivotDataField>,
    pub attributes: BTreeMap<String, String>,
    pub location: BTreeMap<String, String>,
    pub fields: Vec<PivotField>,
    pub row_items: Vec<PivotAxisItem>,
    pub col_items: Vec<PivotAxisItem>,
    /// The saved table style and its display options, when specified.
    pub style: Option<PivotStyle>,
    /// Saved differential formats and their pivot-area selections, in file order.
    pub formats: Vec<PivotFormat>,
    pub unsupported: Vec<String>,
    /// The slicers that filter it, each as a field and the slicer's cache. The hidden items of such a field filter also while
    /// it stands on no axis (Excel 16.0.20729, dc-p1ef1.17).
    pub slicers: std::collections::BTreeSet<(u32, String)>,
}
impl PivotTable {
    /// The fields of slicers that stand on no axis and in no report filter.
    pub fn sliced_off(&self) -> impl Iterator<Item = u32> + '_ {
        let mut last = None;
        self.slicers.iter().map(|(field, _)| *field).filter(move |field| last.replace(*field) != Some(*field)).filter(|&field| {
            !self.row_fields.contains(&(field as i32)) && !self.column_fields.contains(&(field as i32))
                && !self.page_fields.iter().any(|page| page.field == field)
        })
    }

    /// Where each of `count` report filters stands, as row and column of a block of filters, and the block's size:
    /// Page Wrap is the length of a column, or of a row when they go over and then down (0 for no end; Excel
    /// 16.0.20625, dc-2y7n7).
    pub fn page_places(&self, count: u32) -> (Vec<(u32, u32)>, (u32, u32)) {
        let set = |name: &str| self.attributes.get(name).map(String::as_str);
        let over = matches!(set("pageOverThenDown"), Some("1" | "true"));
        let wrap = set("pageWrap").and_then(|wrap| wrap.parse::<u32>().ok()).filter(|&wrap| wrap > 0).unwrap_or(count.max(1));
        let places: Vec<_> = (0..count).map(|index| if over { (index / wrap, index % wrap) } else { (index % wrap, index / wrap) }).collect();
        let size = places.iter().fold((0, 0), |size, place| (size.0.max(place.0 + 1), size.1.max(place.1 + 1)));
        (places, size)
    }

    /// The table and, above it, its report filters and the blank row under them, as Excel's TableRange2 has it.
    pub fn extent(&self) -> GridArea {
        if self.page_fields.is_empty() || self.collapsed {
            return self.area;
        }
        let number = |name: &str| self.location.get(name).and_then(|count| count.parse::<u32>().ok());
        let rows = number("rowPageCount").unwrap_or(self.page_fields.len() as u32);
        // Each column of report filters has a name, an item and a gap to the next.
        let columns = number("colPageCount").unwrap_or(1).max(1) * 3 - 1;
        let (first, last) = (self.area.first(), self.area.last());
        let top = first.row().saturating_sub(rows + 1).max(1);
        let right = last.column().max(first.column() + columns - 1).min(calc_value::MAX_COLUMNS);
        CellKey::new(first.sheet(), top, first.column()).ok()
            .zip(CellKey::new(last.sheet(), last.row(), right).ok())
            .and_then(|(start, end)| GridArea::new(start, end).ok())
            .unwrap_or(self.area)
    }

    /// No field stands in the rows, the columns or the values: the table is the empty frame that Excel draws for a new
    /// PivotTable, whose cells hold nothing.
    pub fn is_frame(&self) -> bool {
        self.row_fields.is_empty() && self.column_fields.is_empty() && self.data_fields.is_empty()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PivotStyle {
    pub attributes: BTreeMap<String, String>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PivotFormat {
    pub attributes: BTreeMap<String, String>,
    pub area: Option<PivotFormatArea>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PivotFormatArea {
    pub attributes: BTreeMap<String, String>,
    pub references: Vec<PivotFormatReference>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PivotFormatReference {
    pub attributes: BTreeMap<String, String>,
    pub items: Vec<u32>,
}
/// A filter of a row or column field by its labels, or by the totals of a value field.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotFilter {
    /// The filtered field.
    pub field: u32,
    /// The value field a value or Top 10 filter reads, by its place in `data_fields`.
    pub measure: Option<u32>,
    /// The filter's number in the file, which differs from the others of the table.
    pub id: u32,
    pub kind: PivotFilterKind,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PivotFilterKind {
    /// Keep the items whose label passes.
    Label(PivotCondition),
    /// Keep the items whose date passes. The operands are serial numbers of the 1900 date system, and a time of day
    /// counts.
    Date(PivotCondition),
    /// Keep the items whose date lies in a period, by its name in a file (ECMA-376 ST_DynamicFilterType). `days` are
    /// the first day of a period that moves with today, and the day after its last, as they were when the table was
    /// last laid out. A quarter or month of every year has none.
    Period { period: String, days: Option<(i64, i64)> },
    /// Keep the items whose total passes. The operands are numbers.
    Value(PivotCondition),
    /// Keep the items with the largest totals, or the smallest.
    Top { by: PivotTop, smallest: bool, amount: String },
    Unsupported,
}
impl PivotFilterKind {
    /// Whether the filter looks at the items themselves, not at their totals.
    pub fn by_item(&self) -> bool {
        matches!(self, Self::Label(_) | Self::Date(_) | Self::Period { .. })
    }
}
/// The first day of the period `period` around the day `today` and the day after its last, as serial numbers of the 1900
/// date system. Weeks begin on Sunday. `None` for a period that does not move with today.
///
/// Excel 16.0.20625 writes these as `val` and `maxVal` (23 December 2026, dc-2y7n7).
pub fn period_days(period: &str, today: i64) -> Option<(i64, i64)> {
    let (year, month, _) = date_of(today);
    let month_start = |shift: i64| {
        let months = year * 12 + month - 1 + shift;
        serial_of(months.div_euclid(12), months.rem_euclid(12) + 1, 1)
    };
    match period {
        "yesterday" => return Some((today - 1, today)),
        "today" => return Some((today, today + 1)),
        "tomorrow" => return Some((today + 1, today + 2)),
        "yearToDate" => return Some((serial_of(year, 1, 1), today + 1)),
        _ => {}
    }
    let (shift, unit) = [("last", -1), ("this", 0), ("next", 1)].into_iter()
        .find_map(|(word, shift)| Some((shift, period.strip_prefix(word)?)))?;
    Some(match unit {
        "Week" => {
            let sunday = today - (today - 1).rem_euclid(7) + 7 * shift;
            (sunday, sunday + 7)
        }
        "Month" => (month_start(shift), month_start(shift + 1)),
        "Quarter" => {
            let first = 3 * shift - (month - 1) % 3;
            (month_start(first), month_start(first + 3))
        }
        "Year" => (serial_of(year + shift, 1, 1), serial_of(year + shift + 1, 1, 1)),
        _ => return None,
    })
}
/// The first and last month of a period that is the same in every year: `Q1` to `Q4` and `M1` to `M12`.
pub fn period_months(period: &str) -> Option<(i64, i64)> {
    let number = |rest: &str, high: i64| {
        rest.parse::<i64>().ok().filter(|number| (1..=high).contains(number) && number.to_string() == rest)
    };
    if let Some(quarter) = period.strip_prefix('Q').and_then(|rest| number(rest, 4)) {
        return Some((quarter * 3 - 2, quarter * 3));
    }
    period.strip_prefix('M').and_then(|rest| number(rest, 12)).map(|month| (month, month))
}
/// How much a Top 10 filter keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PivotTop {
    /// That many items.
    Items,
    /// Items until they reach that percentage of all.
    Percent,
    /// Items until they reach that total.
    Sum,
}
/// A comparison with one operand, or with two for `Between` and `NotBetween`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotCondition {
    pub test: PivotTest,
    pub operand: String,
    /// The upper end, for a test with two operands.
    pub upper: Option<String>,
    /// For dates: a time of day does not count (`useWholeDay`, MS-XLSX 2.6.95).
    pub whole_days: bool,
}
/// The tests of label filters. Value filters have no `Begins`, `Ends` or `Contains`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PivotTest {
    Equal,
    NotEqual,
    Begins,
    NotBegins,
    Ends,
    NotEnds,
    Contains,
    NotContains,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
    Between,
    NotBetween,
}
impl PivotTest {
    /// Every test and its name in a file, which follows `caption` or `value` (ECMA-376 ST_PivotFilterType).
    pub const NAMES: [(PivotTest, &'static str); 14] = [
        (PivotTest::Equal, "Equal"),
        (PivotTest::NotEqual, "NotEqual"),
        (PivotTest::Begins, "BeginsWith"),
        (PivotTest::NotBegins, "NotBeginsWith"),
        (PivotTest::Ends, "EndsWith"),
        (PivotTest::NotEnds, "NotEndsWith"),
        (PivotTest::Contains, "Contains"),
        (PivotTest::NotContains, "NotContains"),
        (PivotTest::Greater, "GreaterThan"),
        (PivotTest::GreaterOrEqual, "GreaterThanOrEqual"),
        (PivotTest::Less, "LessThan"),
        (PivotTest::LessOrEqual, "LessThanOrEqual"),
        (PivotTest::Between, "Between"),
        (PivotTest::NotBetween, "NotBetween"),
    ];
    /// The tests of dates and their names in a file, which follow `date`.
    pub const DATE_NAMES: [(PivotTest, &'static str); 8] = [
        (PivotTest::Equal, "Equal"),
        (PivotTest::NotEqual, "NotEqual"),
        (PivotTest::Less, "OlderThan"),
        (PivotTest::LessOrEqual, "OlderThanOrEqual"),
        (PivotTest::Greater, "NewerThan"),
        (PivotTest::GreaterOrEqual, "NewerThanOrEqual"),
        (PivotTest::Between, "Between"),
        (PivotTest::NotBetween, "NotBetween"),
    ];
    /// The test's name in a file, for dates.
    pub fn date_name(self) -> &'static str {
        Self::DATE_NAMES.iter().find(|(test, _)| *test == self).map_or("", |(_, name)| name)
    }
    /// The test's name in a file.
    pub fn name(self) -> &'static str {
        Self::NAMES.iter().find(|(test, _)| *test == self).map_or("", |(_, name)| name)
    }
    /// Whether the test compares with a lower and an upper end.
    pub fn is_range(self) -> bool {
        matches!(self, Self::Between | Self::NotBetween)
    }
    /// Whether the test looks for text within a label.
    pub fn is_pattern(self) -> bool {
        matches!(
            self,
            Self::Begins | Self::NotBegins | Self::Ends | Self::NotEnds | Self::Contains | Self::NotContains
        )
    }
}
/// A report-filter field and its selected position in that field's item list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotPageField {
    pub field: u32,
    pub selected_item: Option<u32>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PivotField {
    pub attributes: BTreeMap<String, String>,
    pub items: Vec<PivotFieldItem>,
    /// Data-field index selected by the supported value-sort scope.
    pub sort_measure: Option<u32>,
    /// The items of the other axis whose totals alone a value sort reads, as (field, item in the cache): the values of
    /// one column. Empty for the totals over the whole axis.
    pub sort_at: Vec<(u32, u32)>,
    /// The date items of the cache as their labels show them, by their index there. The host writes them before a layout:
    /// the caption of a subtotal repeats such a label as text. The file does not hold them.
    pub date_texts: DateTexts,
}
/// Texts that follow from the cache and the number formats. Two fields that differ in them alone are equal.
#[derive(Clone, Debug, Default)]
pub struct DateTexts(pub BTreeMap<u32, String>);
impl PartialEq for DateTexts {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for DateTexts {}
impl std::hash::Hash for DateTexts {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}
impl std::ops::Deref for DateTexts {
    type Target = BTreeMap<u32, String>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotFieldItem {
    pub index: Option<u32>,
    pub kind: String,
    pub hidden: bool,
    /// A retained item that no longer occurs in the source records.
    pub missing: bool,
    pub calculated: bool,
    /// The items of the inner fields under it are not shown (`sd="0"`).
    pub collapsed: bool,
    /// The item's own caption (`n`), shown instead of its source value: an item renamed by typing over its label.
    pub caption: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PivotAxisItem {
    pub kind: String,
    pub repeat: u32,
    pub data_index: u32,
    pub indexes: Vec<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PivotDataField {
    pub name: Option<String>,
    pub field: u32,
    pub subtotal: String,
    pub attributes: BTreeMap<String, String>,
    /// A recognized extended display calculation preserved in the original table part.
    pub extended_show: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PivotItem {
    Missing,
    Number(String),
    Text(String),
    Boolean(bool),
    Date(String),
    Error(String),
    Index(u32),
    Other {
        namespace: Option<String>,
        element: String,
        attributes: BTreeMap<String, String>,
    },
}

/// The year, month and day of a serial number of the 1900 date system, from 1900-03-01.
pub fn date_of(serial: i64) -> (i64, i64, i64) {
    let z = serial - 25_569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// The serial number of a day in the 1900 date system, from 1900-03-01.
fn serial_of(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468 + 25_569
}

impl PivotItem {
    /// The date item of a serial number in the 1900 date system, as [`PivotItem::date_serial`] reads it back, to the
    /// millisecond. A time alone is one of the day 0, which Excel writes as 1899-12-30 (16.0.20625, 23 December 2026,
    /// dc-2y7n7). `None` for another number that is no date from 1900-03-01 to the end of 9999.
    pub fn of_date_serial(serial: f64) -> Option<Self> {
        const DAY: f64 = 86_400_000.;
        if !(0. ..1.).contains(&serial) && !(61. ..2_958_466.).contains(&serial) {
            return None;
        }
        let milliseconds = (serial * DAY).round() as i64;
        let (days, rest) = (milliseconds.div_euclid(DAY as i64), milliseconds.rem_euclid(DAY as i64));
        let (year, month, day) = date_of(days);
        if year > 9999 {
            return None;
        }
        let (seconds, thousandths) = (rest / 1000, rest % 1000);
        let mut text = format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60
        );
        if thousandths > 0 {
            text += &format!(".{thousandths:03}");
        }
        Some(PivotItem::Date(text))
    }

    /// The Excel serial number of a cache date item (ISO 8601 date and optional time, 1900 date
    /// system, from 1900-03-01), so dates order and compare with the numbers a source holds.
    pub fn date_serial(&self) -> Option<f64> {
        let PivotItem::Date(text) = self else {
            return None;
        };
        let (date, time) = text.split_once('T').unwrap_or((text.as_str(), "00:00:00"));
        let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
        let (y, m, day) = (d.next()??, d.next()??, d.next()??);
        if !(1..=12).contains(&m) || !(1..=31).contains(&day) || (y < 1900 && (y, m, day) != (1899, 12, 30)) {
            return None;
        }
        let mut t = time.trim_end_matches('Z').splitn(3, ':');
        let hours = t.next()?.parse::<f64>().ok()?;
        let minutes = t.next().map_or(Some(0.), |p| p.parse::<f64>().ok())?;
        let seconds = t.next().map_or(Some(0.), |p| p.parse::<f64>().ok())?;
        let days = serial_of(y, m, day);
        if days < 61 && days != 0 {
            return None;
        }
        Some(days as f64 + (hours * 3600. + minutes * 60. + seconds) / 86_400.)
    }
}
