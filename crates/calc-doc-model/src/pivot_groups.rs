//! The ranges that a grouped PivotTable field puts its numbers or dates in. Ranges, bounds and labels are those of Excel
//! 16.0.20729 (Group and Ungroup in 119 workbooks, 25 December 2026, dc-2y7n7).
use crate::pivot::{PivotCacheGroup, PivotItem, date_of};
use std::collections::BTreeMap;

/// What the ranges of a grouped field are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GroupUnit {
    /// Ranges of numbers.
    Range,
    Seconds,
    Minutes,
    Hours,
    Days,
    Months,
    Quarters,
    Years,
}

impl GroupUnit {
    /// The units of dates, from the finest, as `Range.Group` takes them and the Grouping window lists them.
    pub const PERIODS: [GroupUnit; 7] = [Self::Seconds, Self::Minutes, Self::Hours, Self::Days, Self::Months, Self::Quarters, Self::Years];

    /// The unit's name in a file (ECMA-376 ST_GroupBy).
    pub fn name(self) -> &'static str {
        match self {
            Self::Range => "range",
            Self::Seconds => "seconds",
            Self::Minutes => "minutes",
            Self::Hours => "hours",
            Self::Days => "days",
            Self::Months => "months",
            Self::Quarters => "quarters",
            Self::Years => "years",
        }
    }

    fn of(name: &str) -> Option<Self> {
        [Self::Range].into_iter().chain(Self::PERIODS).find(|unit| unit.name() == name)
    }
}

/// The ranges of one grouped field. Dates are serial numbers of the 1900 date system, as a file has them also in a
/// workbook of the 1904 system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupRange {
    pub unit: GroupUnit,
    pub start: f64,
    pub end: f64,
    /// The length of a range of numbers, or how many days are one range.
    pub step: f64,
    /// A refresh takes the start, or the end, from the records.
    pub auto_start: bool,
    pub auto_end: bool,
}

/// How the labels of ranges write numbers and dates.
pub struct GroupText<'a> {
    pub number: &'a dyn Fn(f64) -> String,
    /// A date in the short form of the region.
    pub date: &'a dyn Fn(f64) -> String,
    /// A day and its month, for a date of a leap year.
    pub day: &'a dyn Fn(f64) -> String,
    pub month: &'a dyn Fn(f64) -> String,
}

/// 1 January 2000, the first day of a leap year.
const LEAP: f64 = 36_526.;

/// More ranges than this are too many for one field.
const MOST: f64 = 100_000.;

impl GroupRange {
    /// The ranges that a file's `rangePr` tells, unless something in it is not valid.
    pub fn of(range: &BTreeMap<String, String>) -> Option<Self> {
        let known = ["groupBy", "startNum", "endNum", "startDate", "endDate", "groupInterval", "autoStart", "autoEnd"];
        if !range.keys().all(|name| known.contains(&name.as_str())) {
            return None;
        }
        let set = |name: &str| match range.get(name).map(String::as_str) {
            None | Some("1" | "true") => Some(true),
            Some("0" | "false") => Some(false),
            _ => None,
        };
        let number = |name: &str| range.get(name)?.parse::<f64>().ok().filter(|number| number.is_finite());
        let date = |name: &str| PivotItem::Date(range.get(name)?.clone()).date_serial();
        let unit = GroupUnit::of(range.get("groupBy").map_or("range", String::as_str))?;
        let (start, end) = match unit {
            GroupUnit::Range => (number("startNum")?, number("endNum")?),
            _ => (date("startDate")?, date("endDate")?),
        };
        let step = if range.contains_key("groupInterval") { number("groupInterval")? } else { 1. };
        let found = Self { unit, start, end, step, auto_start: set("autoStart")?, auto_end: set("autoEnd")? };
        found.is_valid().then_some(found)
    }

    pub fn is_valid(&self) -> bool {
        let whole = self.unit == GroupUnit::Range || self.unit == GroupUnit::Days && self.step.fract() == 0. || self.step == 1.;
        // The end of the last day that a date can name.
        let dates = self.unit == GroupUnit::Range || self.start >= 0. && self.end <= 2_958_466.;
        self.step > 0. && self.start <= self.end && whole && dates && self.ranges() <= MOST
    }

    /// The attributes of the file's `rangePr`.
    pub fn attributes(&self) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        for (name, auto) in [("autoStart", self.auto_start), ("autoEnd", self.auto_end)] {
            if !auto {
                found.insert(name.to_owned(), "0".to_owned());
            }
        }
        if self.step != 1. {
            found.insert("groupInterval".to_owned(), self.step.to_string());
        }
        if self.unit == GroupUnit::Range {
            found.insert("startNum".to_owned(), self.start.to_string());
            found.insert("endNum".to_owned(), self.end.to_string());
        } else {
            found.insert("groupBy".to_owned(), self.unit.name().to_owned());
            for (name, at) in [("startDate", self.start), ("endDate", self.end)] {
                if let Some(PivotItem::Date(text)) = PivotItem::of_date_serial(at) {
                    found.insert(name.to_owned(), text);
                }
            }
        }
        found
    }

    /// How many ranges of numbers there are, and whether the last one ends at the end.
    fn numbers(&self) -> (f64, bool) {
        let steps = (self.end - self.start) / self.step;
        // 0.3 is not three times 0.1 to the last bit.
        let exact = steps >= 0.5 && (steps - steps.round()).abs() <= 1e-9 * steps;
        (if exact { steps.round() } else { steps.ceil().max(1.) }, exact)
    }

    /// The ranges without those before the start and after the end.
    fn ranges(&self) -> f64 {
        match self.unit {
            GroupUnit::Range => self.numbers().0,
            GroupUnit::Seconds | GroupUnit::Minutes => 60.,
            GroupUnit::Hours => 24.,
            GroupUnit::Days if self.step == 1. => 366.,
            GroupUnit::Days => ((self.end - self.start.floor()) / self.step).ceil().max(1.),
            GroupUnit::Months => 12.,
            GroupUnit::Quarters => 4.,
            GroupUnit::Years => (date_of(self.end.floor() as i64).0 - date_of(self.start.floor() as i64).0 + 1) as f64,
        }
    }

    /// How many items the field has: the ranges, one before the start and one after the end.
    pub fn count(&self) -> usize {
        self.ranges() as usize + 2
    }

    /// The labels of all items, from the one before the start to the one after the end. `whole` says that every value is a
    /// whole number.
    pub fn labels(&self, whole: bool, text: &GroupText<'_>) -> Vec<String> {
        let count = self.ranges() as i64;
        let number = |number: f64| (text.number)(number);
        let date = |at: f64| (text.date)(at);
        let (before, after) = if self.unit == GroupUnit::Range {
            let (steps, exact) = self.numbers();
            (number(self.start), number(if exact { self.end } else { self.start + steps * self.step }))
        } else {
            (date(self.start.floor()), date(self.end.floor()))
        };
        let inner = |at: i64| {
            let low = self.start + at as f64 * self.step;
            match self.unit {
                GroupUnit::Range => {
                    let last = at + 1 == count && self.numbers().1;
                    let whole = whole && [self.start, self.end, self.step].iter().all(|number| number.fract() == 0.);
                    let high = if last { self.end } else if whole { low + self.step - 1. } else { low + self.step };
                    format!("{}-{}", number(low), number(high))
                }
                GroupUnit::Seconds | GroupUnit::Minutes => format!(":{at:02}"),
                GroupUnit::Hours => format!("{at:02}"),
                GroupUnit::Days if self.step == 1. => (text.day)(LEAP + at as f64),
                GroupUnit::Days => {
                    let low = self.start.floor() + at as f64 * self.step;
                    format!("{} - {}", date(low), date((low + self.step - 1.).min(self.end.floor())))
                }
                GroupUnit::Months => (text.month)(LEAP + 10. + at as f64 * 30.5),
                GroupUnit::Quarters => format!("Qtr{}", at + 1),
                GroupUnit::Years => (date_of(self.start.floor() as i64).0 + at).to_string(),
            }
        };
        [format!("<{before}")].into_iter().chain((0..count).map(inner)).chain([format!(">{after}")]).collect()
    }

    /// The item of a value among `count` items. A record without a value counts to the first.
    fn place(&self, value: f64, count: usize) -> usize {
        let last = count.saturating_sub(1);
        let whole_days = self.unit == GroupUnit::Days && self.step != 1.;
        if value < if whole_days { self.start.floor() } else { self.start } {
            return 0;
        }
        if self.unit == GroupUnit::Range {
            let (ranges, exact) = self.numbers();
            if exact && value == self.end {
                return (ranges as usize).min(last);
            }
            return (((value - self.start) / self.step).floor() as usize).saturating_add(1).min(last);
        }
        if (if whole_days { value.floor() } else { value }) > self.end {
            return last;
        }
        let (year, month, day) = date_of(value.floor() as i64);
        let second = (value * 86_400.).round() as i64;
        let at = match self.unit {
            GroupUnit::Seconds => second.rem_euclid(60),
            GroupUnit::Minutes => second.div_euclid(60).rem_euclid(60),
            GroupUnit::Hours => second.div_euclid(3600).rem_euclid(24),
            GroupUnit::Days if whole_days => ((value.floor() - self.start.floor()) / self.step).floor() as i64,
            GroupUnit::Days => (1..month).map(|month| if month == 2 { 29 } else { 30 + (month + month / 8) % 2 }).sum::<i64>() + day - 1,
            GroupUnit::Months => month - 1,
            GroupUnit::Quarters => (month - 1) / 3,
            GroupUnit::Years | GroupUnit::Range => year - date_of(self.start.floor() as i64).0,
        };
        usize::try_from(at + 1).unwrap_or(0).min(last)
    }

    /// The item, among `count`, that each of the field's own items belongs to. `shift` is what makes a number of the
    /// workbook's date system one of the 1900 system. `None` when one of them is neither a number nor a date.
    pub fn places(&self, items: &[PivotItem], count: usize, shift: f64) -> Option<Vec<u32>> {
        items.iter().map(|item| {
            let value = match item {
                PivotItem::Missing => return Some(0),
                PivotItem::Number(number) => number.parse::<f64>().ok()? + if self.unit == GroupUnit::Range { 0. } else { shift },
                PivotItem::Date(_) => item.date_serial()?,
                _ => return None,
            };
            u32::try_from(self.place(value, count)).ok()
        }).collect()
    }
}

impl crate::pivot::PivotCacheField {
    /// Whether the items of this field are groups. The field that the periods of dates divide only names the field over it
    /// and keeps its own items.
    pub fn is_grouped(&self) -> bool {
        self.group.as_ref().is_some_and(|group| group.base().is_some())
    }

    /// Whether the source has lost the item with this number. The ranges of a field that is grouped itself have numbers of
    /// their own, and always stay.
    pub fn is_unused(&self, item: u32) -> bool {
        self.unused_items.contains(&item) && self.group.as_ref().is_none_or(|group| group.numeric_items.is_none())
    }
}

impl PivotCacheGroup {
    /// The number of the field whose items are grouped.
    pub fn base(&self) -> Option<usize> {
        self.attributes.get("base")?.parse().ok()
    }

    /// The number of the field that groups this one once more.
    pub fn parent(&self) -> Option<usize> {
        self.attributes.get("par")?.parse().ok()
    }

    pub fn range(&self) -> Option<GroupRange> {
        GroupRange::of(self.range.as_ref()?)
    }

    /// The group of each item of the base field: chosen by hand, or by its range.
    pub fn members(&self) -> Option<&[u32]> {
        self.discrete.as_deref().or((!self.places.is_empty()).then_some(self.places.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(range: GroupRange, whole: bool) -> Vec<String> {
        range.labels(whole, &GroupText { number: &|n| n.to_string(), date: &|n| format!("d{n}"), day: &|n| format!("day {n}"), month: &|n| format!("month {}", date_of(n as i64).1) })
    }

    fn numbers(start: f64, end: f64, step: f64) -> GroupRange {
        GroupRange { unit: GroupUnit::Range, start, end, step, auto_start: true, auto_end: true }
    }

    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    fn dc_2y7n7__ranges_of_numbers_are_excels() {
        // number-04, number-05 and number-14 of Excel's answers.
        assert_eq!(labels(numbers(10., 50., 10.), true), ["<10", "10-19", "20-29", "30-39", "40-50", ">50"]);
        assert_eq!(labels(numbers(10., 49., 20.), true), ["<10", "10-29", "30-49", ">50"]);
        let halves = numbers(0.5, 7.9, 1.);
        let found = labels(halves, false);
        assert_eq!((found.len(), found[1].as_str(), found[9].as_str()), (10, "0.5-1.5", ">8.5"));
        assert_eq!([0.4, 0.5, 1.5, 7.9, 8.5].map(|value| halves.place(value, 10)), [0, 1, 2, 8, 9]);
        assert_eq!([50., 50.5, 49.].map(|value| numbers(10., 50., 10.).place(value, 6)), [4, 5, 4]);
        assert_eq!(GroupRange::of(&halves.attributes()), Some(halves));
    }

    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    fn dc_2y7n7__ranges_of_dates_are_excels() {
        let range = |unit, start, end, step| GroupRange { unit, start, end, step, auto_start: false, auto_end: false };
        // bounds-7: the end itself is outside where the ranges end the day before.
        let days = range(GroupUnit::Days, 45_300., 45_500., 10.);
        let found = labels(days, true);
        assert_eq!((found.len(), found[1].as_str(), found[20].as_str()), (22, "d45300 - d45309", "d45490 - d45499"));
        assert_eq!([45_299., 45_300., 45_499., 45_500.].map(|value| days.place(value, 22)), [0, 1, 20, 21]);
        let months = range(GroupUnit::Months, 45_292., 45_657., 1.);
        assert_eq!(labels(months, true)[1..13].iter().map(|label| label.trim_start_matches("month ").to_owned()).collect::<Vec<_>>(), (1..13).map(|month| month.to_string()).collect::<Vec<_>>());
        assert_eq!([45_258., 45_350., 45_657., 45_658.].map(|value| months.place(value, 14)), [0, 2, 12, 13]);
        let day = range(GroupUnit::Days, 45_000., 46_000., 1.);
        // 1 March and 31 December 2024, 1 March 2023.
        assert_eq!([45_352., 45_657., 45_000. - 14.].map(|value| day.place(value, 368)), [61, 366, 0]);
        // 12:30:10 and a second before midnight.
        assert_eq!([45_251.520_949_074_07, 45_280.999_988_425_926].map(|value| range(GroupUnit::Seconds, 45_250., 45_700., 1.).place(value, 62)), [11, 60]);
        assert_eq!(labels(range(GroupUnit::Years, 45_250.25, 45_660.375, 1.), true), ["<d45250", "2023", "2024", "2025", ">d45660"]);
        assert_eq!(GroupRange::of(&days.attributes()), Some(days));
    }
}
