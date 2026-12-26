//! What the fill handle stores when numbers, dates and times are dragged (Excel's `Range.AutoFill`).
//!
//! The rules were read from the values that Excel 16.0.20729 stored, asked for on 26 December 2026; they are the
//! fixture of the test below, to the last bit.

use crate::locale::DateSystem;
use crate::ported::date_kernels::{MAX_SERIAL_1900, days_in_month, serial_unbounded_1900, ymd_1900};
use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul, excel_x87_sub};
use crate::ported::regression_forecast_family::{FillTrend, fifteen_digits};
use crate::value::NumericMode;

/// How the start cells' number format shows their values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillShown {
    /// Neither a date nor a time.
    Number,
    /// A date without a time.
    Date,
    /// A month without a day, such as `mmm-yy`.
    Month,
    /// A date with a time.
    DateTime,
    /// A time without a date.
    Time,
}

/// What is asked of the fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillAsk {
    /// A plain drag (`xlFillDefault`).
    Drag,
    /// A series (`xlFillSeries`), also one number dragged with Ctrl.
    Series,
    /// `xlFillDays`.
    Days,
    /// `xlFillWeekdays`.
    Weekdays,
    /// `xlFillMonths`.
    Months,
    /// `xlFillYears`.
    Years,
}

/// What a filled cell gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FillValue {
    /// This number.
    Number(f64),
    /// The start value at the cell's place, as the start values repeat over the line.
    Start,
}

/// A line of start values, and what continues it after the last or before the first.
#[derive(Clone, Copy, Debug)]
pub struct FillLine {
    rule: Rule,
    /// The days from the 1900 system's day 0 to the workbook's.
    shift: i64,
}

#[derive(Clone, Copy, Debug)]
enum Rule {
    /// The start values again, in their order.
    Copy,
    Even { first: f64, step: f64 },
    Trend(FillTrend),
    /// As `Even`; a time before midnight counts back from the end of its day.
    Times { first: f64, step: f64 },
    /// One time: an hour for each cell.
    Hours { first: f64 },
    /// Dates, and the time that goes with each.
    Days { day: i64, step: i64, times: DayTimes },
    /// The weekdays after and before one day, backwards where `step` is -1.
    Weekdays { day: i64, step: i64 },
    /// The same day of each `step`th month, or its last day where that comes first, and the time that goes with it.
    Months { month: i64, day: i64, step: i64, times: DayTimes },
    /// Two dates of a week, asked for by weekday: both a week on each time, a Friday for a day of the weekend.
    Weeks { day: i64, after: i64 },
    /// A series of months, or two dates that both move by month, asked for by weekday: a Friday for a day of the weekend.
    MonthDays { month: i64, day: i64, last: i64, step: i64, after: Option<i64> },
    /// Two dates that are no series, asked for by month or year: both move `step` months each time. The second is
    /// `after` days after the first one's day of the month, counted on past the end of a short month.
    Pairs { month: i64, day: i64, last: i64, step: i64, after: i64 },
}

/// How far from the line through the first two start values the others may be, and still be evenly spaced: half a
/// second, for numbers too. Excel takes 0.000005 and refuses 0.000007 (three to five values, steps of 0.01 to 10,000).
const EVEN: f64 = 0.5 / 86_400.0;

/// The times of filled dates: of the first start value, and what each cell adds.
#[derive(Clone, Copy, Debug)]
struct DayTimes {
    first: f64,
    step: f64,
}

/// Excel fills the times of dates in whole steps of 5 milliseconds, always rounded down: 9:00 and 9:15 are followed by
/// 9:29:59.995, because the second is stored a little below 9:15. This is how many a second has.
const UNITS: f64 = 200.0;
/// A second as Excel has it here. It divides and multiplies by this number, and the last bits come from that.
const SECOND: f64 = 1.0 / 86_400.0;

impl DayTimes {
    /// The times of start values that go with a series of days. One that has no steady step of its own stays the first.
    fn read(starts: &[f64], shown: FillShown) -> Self {
        if shown != FillShown::DateTime {
            return Self { first: 0.0, step: 0.0 };
        }
        let times: Vec<f64> = starts.iter().map(|start| start.fract()).collect();
        let units = |time: f64| (time / SECOND * UNITS).floor();
        let time = |units: f64| units * SECOND / UNITS;
        let step = if times.len() > 1 && is_even(&times) { time(units(times[1]) - units(times[0])) } else { 0.0 };
        Self { first: time(units(times[0])), step }
    }

    fn on(&self, day: i64, steps: i32) -> f64 {
        day as f64 + (self.first + f64::from(steps) * self.step)
    }
}

impl FillLine {
    /// Reads one or more start values, calculated as `mode` does. `None` where Excel's answer is not known, or a trend
    /// has no fit.
    pub fn read(starts: &[f64], shown: FillShown, ask: FillAsk, system: DateSystem, mode: &NumericMode) -> Option<Self> {
        let shift = if system == DateSystem::System1904 { 1462 } else { 0 };
        let first = *starts.first()?;
        let dated = matches!(shown, FillShown::Date | FillShown::Month | FillShown::DateTime);
        let rule = if dated {
            dates(starts, shown, ask, shift)?
        } else if !matches!(ask, FillAsk::Drag | FillAsk::Series | FillAsk::Days) {
            return None;
        } else if let Some(&second) = starts.get(1) {
            let step = excel_x87_sub(second, first);
            if shown != FillShown::Time {
                if is_even(starts) { Rule::Even { first, step } } else { Rule::Trend(FillTrend::fit(starts, false, mode)?) }
            } else if is_even(starts) || is_even(&starts.iter().map(|start| start.fract()).collect::<Vec<_>>()) {
                // Whole days between two times do not count.
                Rule::Times { first, step: step % 1.0 }
            } else {
                Rule::Copy
            }
        } else if shown == FillShown::Time {
            Rule::Hours { first }
        } else if ask == FillAsk::Drag {
            Rule::Copy
        } else {
            Rule::Even { first, step: 1.0 }
        };
        Some(Self { rule, shift })
    }

    /// The value `steps` cells after the first start value, or before it where `steps` is negative. `None` where it is
    /// past what a cell holds.
    pub fn value(&self, steps: i32) -> Option<FillValue> {
        let count = i64::from(steps);
        // A date before the first or after the last that Excel has: the start values repeat from there.
        // Its time does not count: before midnight on the first day is still a value, below 0.
        let date = |day: i64, times: Option<DayTimes>| {
            if (0..=MAX_SERIAL_1900 - self.shift).contains(&day) {
                FillValue::Number(times.map_or(day as f64, |times| times.on(day, steps)))
            } else {
                FillValue::Start
            }
        };
        // The second of two dates in one month stays in the month; in a later one, it counts on from the first date.
        let second_day = |days: i64, length: i64| if days <= 31 { days.min(length) } else { days };
        let first_of_month = |at: i64| {
            let (year, month) = (at.div_euclid(12), at.rem_euclid(12) + 1);
            (1900..=9999).contains(&year).then(|| (serial_unbounded_1900(year, month, 1) - self.shift, days_in_month(year, month)))
        };
        let number = match self.rule {
            Rule::Copy => return Some(FillValue::Start),
            Rule::Even { first, step } => even(first, step, f64::from(steps)),
            Rule::Trend(trend) => trend.value(steps),
            Rule::Times { first, step } => fifteen_digits(excel_x87_mul(step, f64::from(steps))).and_then(|part| {
                let time = excel_x87_add(first, part);
                fifteen_digits(if time < 0.0 { time - time.floor() } else { time })
            }),
            Rule::Hours { first } => hours(first, steps),
            Rule::Days { day, step, times } => return Some(date(day + step * count, Some(times))),
            Rule::Weekdays { day, step } => return Some(date(weekday_after(day + self.shift, step * count) - self.shift, None)),
            Rule::Weeks { day, after } => {
                let day = day + 7 * count.div_euclid(2) + if count.rem_euclid(2) == 0 { 0 } else { after };
                return Some(date(before_weekend(day + self.shift) - self.shift, None));
            }
            Rule::MonthDays { month, day, last, step, after } => {
                let (count, second) = if after.is_some() { (count.div_euclid(2), count.rem_euclid(2) == 1) } else { (count, false) };
                return Some(first_of_month(month + step * count).map_or(FillValue::Start, |(start, length)| {
                    let days = after.filter(|_| second).map_or(last.min(length), |after| second_day(day + after, length));
                    date(before_weekend(start + days - 1 + self.shift) - self.shift, None)
                }));
            }
            Rule::Months { month, day, step, times } => {
                return Some(first_of_month(month + step * count).map_or(FillValue::Start, |(start, length)| {
                    date(start + day.min(length) - 1, Some(times))
                }));
            }
            Rule::Pairs { month, day, last, step, after } => {
                let at = month + step * count.div_euclid(2);
                return Some(first_of_month(at).map_or(FillValue::Start, |(start, length)| {
                    let days = if count.rem_euclid(2) == 0 { last.min(length) } else { second_day(day + after, length) };
                    date(start + days - 1, None)
                }));
            }
        };
        number.map(FillValue::Number)
    }
}

/// The added part has 15 digits, and so has the value.
fn even(first: f64, step: f64, count: f64) -> Option<f64> {
    fifteen_digits(excel_x87_add(first, fifteen_digits(excel_x87_mul(step, count))?))
}

/// Whether the start values are on the line through the first two.
fn is_even(starts: &[f64]) -> bool {
    let step = starts[1] - starts[0];
    (2..starts.len()).all(|i| (starts[i] - (starts[0] + step * i as f64)).abs() <= EVEN)
}

fn dates(starts: &[f64], shown: FillShown, ask: FillAsk, shift: i64) -> Option<Rule> {
    if starts.iter().any(|start| !(0.0..(MAX_SERIAL_1900 + 1 - shift) as f64).contains(start)) {
        return Some(Rule::Copy);
    }
    let plain = matches!(ask, FillAsk::Drag | FillAsk::Series);
    let days: Vec<i64> = starts.iter().map(|start| *start as i64).collect();
    let times = DayTimes::read(starts, if plain { shown } else { FillShown::Date });
    let calendar: Vec<(i64, i64, bool)> = days.iter().map(|day| {
        let (year, month, day) = ymd_1900(day + shift);
        (year * 12 + month - 1, day, day == days_in_month(year, month))
    }).collect();
    let (month, day, end) = calendar[0];
    let single = |step, day| Rule::Months { month, day, step, times };
    let Some(second) = calendar.get(1) else {
        return Some(match ask {
            FillAsk::Weekdays => Rule::Weekdays { day: days[0], step: 1 },
            FillAsk::Years => single(12, day),
            FillAsk::Months => single(1, if end { 31 } else { day }),
            // A format of months goes on by month from the first of one, and by day from any other date.
            FillAsk::Drag | FillAsk::Series if shown == FillShown::Month && day == 1 => single(1, 1),
            _ => Rule::Days { day: days[0], step: 1, times },
        });
    };
    let steady = |values: &[i64]| values.windows(2).all(|pair| pair[1] - pair[0] == values[1] - values[0]);
    // All on the same day of the month, or all on the last.
    let months: Vec<i64> = calendar.iter().map(|part| part.0).collect();
    let ends = calendar.iter().all(|part| part.2);
    let step = second.0 - month;
    let months_apart = step != 0 && (end && second.2 || second.1 == day);
    let monthly = (step != 0 && steady(&months) && (ends || calendar.iter().all(|part| part.1 == day)))
        .then(|| {
            // Of three or more months, only the first one's time counts.
            let times = if days.len() > 2 { DayTimes { step: 0.0, ..times } } else { times };
            Rule::Months { month, day: if ends { 31 } else { day }, step, times }
        });
    let daily = steady(&days).then(|| Rule::Days { day: days[0], step: days[1] - days[0], times });
    let pairs = |step, last| if days.len() == 2 { Rule::Pairs { month, day, last, step, after: days[1] - days[0] } } else { Rule::Copy };
    Some(match ask {
        FillAsk::Drag | FillAsk::Series => {
            // The first two decide between months and days: 31 January, 28 February, 28 March is neither.
            if months_apart && monthly.is_none() {
                return Some(Rule::Copy);
            }
            monthly.or(daily).unwrap_or(Rule::Copy)
        }
        FillAsk::Days => daily.or(monthly).unwrap_or(Rule::Copy),
        FillAsk::Months => monthly.unwrap_or_else(|| pairs(1, if end { 31 } else { day })),
        FillAsk::Years if step % 12 == 0 && monthly.is_some() => monthly?,
        FillAsk::Years => pairs(12, day),
        FillAsk::Weekdays => match (days[1] - days[0], monthly) {
            (step @ (1 | -1), _) if daily.is_some() => Rule::Weekdays { day: days[0], step },
            (_, Some(_)) => Rule::MonthDays { month, day, last: if ends { 31 } else { day }, step, after: None },
            (after, None) if days.len() == 2 && (2..=7).contains(&after.abs()) => Rule::Weeks { day: days[0], after },
            (after, None) if days.len() == 2 && after.abs() > 7 => {
                Rule::MonthDays { month, day, last: if end { 31 } else { day }, step: 1, after: Some(after) }
            }
            _ if daily.is_none() => Rule::Copy,
            // Not asked of Excel: more than two days that are not one apart, and the same day twice.
            _ => return None,
        },
    })
}

/// The day itself, or the Friday before it on a weekend.
fn before_weekend(day: i64) -> i64 {
    day - ((day - 2).rem_euclid(7) - 4).max(0)
}

/// The `count`th weekday after a 1900 day, or before it where `count` is negative.
fn weekday_after(day: i64, count: i64) -> i64 {
    // 2 January 1900, day 2, is a Monday in Excel's count: days since that Monday.
    let (week, at) = ((day - 2).div_euclid(7), (day - 2).rem_euclid(7));
    let place = if at < 5 { at + count } else if count > 0 { 4 + count } else { 5 + count };
    2 + 7 * (week + place.div_euclid(5)) + place.rem_euclid(5)
}

/// `first` and `steps` hours. The hours are one binary64 quotient; the sum is not rounded before
/// the time gets its 15 digits, except where it is before midnight and counts back from the end of a day.
fn hours(first: f64, steps: i32) -> Option<f64> {
    /// The binary places that the sum keeps: far more than 15 digits of an hour need.
    const PLACES: i32 = 70;
    if !(0.0..1024.0).contains(&first) || steps.unsigned_abs() > 24 * 1024 {
        return fifteen_digits(first + f64::from(steps) / 24.0);
    }
    let fixed = |value: f64| (value * 2f64.powi(PLACES)) as i128;
    let sum = fixed(first) + fixed(f64::from(steps) / 24.0);
    if sum < 0 {
        let before = excel_x87_add(first, f64::from(steps) / 24.0);
        let time = before - before.floor();
        return fifteen_digits(time);
    }
    if sum == 0 {
        return Some(0.0);
    }
    // The decimal digits of the sum, one at a time, and the 16th decides the rounding.
    let (mut whole, mut rest) = ((sum >> PLACES) as u64, sum & ((1 << PLACES) - 1));
    let mut places = 0;
    while whole < 100_000_000_000_000 {
        rest *= 10;
        whole = whole * 10 + (rest >> PLACES) as u64;
        rest &= (1 << PLACES) - 1;
        places += 1;
    }
    let half = 1i128 << (PLACES - 1);
    if rest > half || rest == half && whole % 2 == 1 {
        whole += 1;
    }
    format!("{whole}e-{places}").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::ProcessorModel;

    /// Every value that Excel stored for the questions of the fixture: numbers, days and times, down, up and sideways.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_dragged_line_has_excels_values() {
        let mode = NumericMode::Model(ProcessorModel::Amd);
        let (mut cells, mut wrong) = (0, Vec::new());
        for line in include_str!("../tests/fixtures/fill_lines.tsv").lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split('\t').collect();
            let shown = match fields[1] { "number" => FillShown::Number, "date" => FillShown::Date, "month" => FillShown::Month, "date-time" => FillShown::DateTime, _ => FillShown::Time };
            let ask = match fields[2] {
                "0" => FillAsk::Drag,
                "2" => FillAsk::Series,
                "5" => FillAsk::Days,
                "6" => FillAsk::Weekdays,
                "7" => FillAsk::Months,
                _ => FillAsk::Years,
            };
            let divisor: f64 = fields[3].parse().unwrap();
            let starts: Vec<f64> = fields[4].split(',').map(|n| n.parse::<f64>().unwrap() / divisor).collect();
            let first: i32 = fields[5].parse().unwrap();
            let read = FillLine::read(&starts, shown, ask, DateSystem::System1900, &mode).unwrap_or_else(|| panic!("{}", fields[0]));
            for (at, bits) in fields[6..].iter().enumerate() {
                let steps = first - 1 + at as i32;
                let want = f64::from_bits(u64::from_str_radix(bits, 16).unwrap());
                let got = match read.value(steps).unwrap_or_else(|| panic!("{}", fields[0])) {
                    FillValue::Number(number) => number,
                    FillValue::Start => starts[steps.rem_euclid(starts.len() as i32) as usize],
                };
                cells += 1;
                if got.to_bits() != want.to_bits() {
                    wrong.push(format!("{} {steps}: {got:?} for {want:?}", fields[0]));
                }
            }
        }
        assert!(wrong.is_empty(), "{} of {cells}: {:#?}", wrong.len(), &wrong[..wrong.len().min(2000)]);
    }
}
