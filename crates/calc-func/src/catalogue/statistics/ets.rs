//! ETS's measured numeric-vector surface (dc-j9k, Excel20527, R39).
//!
//! Timeline preparation, option errors, step statistics and the exact, nonseasonal
//! zero-residual models and bounded nonseasonal fits are implemented. Short fits
//! require exact moment regressions and phase extension. Rounded constant initialisation,
//! nonzero seasonal fits, incomplete cycles and calendar inference still
//! belong to dc-j9k. In particular,
//! bit-identical input values do NOT justify returning that value: adjacent-load
//! measurements expose rounding and changed optimisation even on constant data.
//! The corpus counts the remaining nonseasonal last-bit differences as mismatches.

use calc_value::SameBits as _;
use crate::ported::real_policy::beyond_every_number;
use super::super::kit::{Grid, fail, given, grid, num_as_stored, out_with_subnormal};
use crate::call::{EvalServices, FunctionFault};
use crate::kernel::{Exit, Site, Step};
// cos and sin are Excel's own x87 ones (excel_cos, excel_sin): the platform's differ in the last bit and decide near-ties (f1_stats
// ets_seasonality_keeps_the_sample_index_in_whole_cycle_power gave 3 on Windows, 5 in Excel and on Linux).
use crate::ported::excel_numeric::{excel_cos, excel_sin, excel_x87_mul};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Output {
    Forecast,
    Confidence,
    Seasonality,
    Statistic,
}

fn unfinished(site: &Site<'_>) -> Exit {
    Exit::Fault(FunctionFault::NotHeld {
        id: site.id(),
        owner: "dc-j9k",
    })
}

/// A value or a time as the pairs read it.
#[derive(Clone, Copy)]
enum Point {
    Number(f64),
    /// Excel's number past the largest double ([`CalcValue::is_excel_overflow`]), its NaN bits.
    Beyond(f64),
    /// A blank cell.
    Blank,
    /// Text, a logical or a reference an array of references holds.
    NoNumber,
}

/// The values or times of an argument ([`Point`]); an error is the answer.
fn vector(data: &Grid, count_nonempty: bool) -> Step<Vec<Point>> {
    data.cells
        .iter()
        .map(|v| match v.core_ref() {
            CoreRef::Number(n) if v.is_excel_overflow() => Ok(Point::Beyond(n)),
            CoreRef::Number(v) => Ok(Point::Number(v)),
            CoreRef::Error(e) => fail(e),
            // COUNTA uses the number of admitted observations for each time.
            CoreRef::Logical(_) | CoreRef::Text(_) if count_nonempty => Ok(Point::Number(1.0)),
            CoreRef::Empty | CoreRef::Missing => Ok(Point::Blank),
            _ => Ok(Point::NoNumber),
        })
        .collect()
}

/// The pairs of value and time where both are numbers, once the counts are compared: a series of
/// fewer than two is #DIV/0! ([`prepare`]). A pair whose value or time is no number is dropped
/// (Excel 16.0.20625, sweep280 stats review follow-up 2, refarr3):
/// `=FORECAST.ETS(5,{3;5;8;13},{1;2;3;"d"})` is `=FORECAST.ETS(5,{3;5;8},{1;2;3})`, 12.831151;
/// `=FORECAST.ETS(5,{"a";"b";"c";"d"},{1;2;3;4})`, `=FORECAST.ETS(5,{3;5;8;13},{"a";"b";"c";"d"})`
/// and `=FORECAST.ETS(5,OFFSET(A1,{0;1;2;3},0),{1;2;3;4})` are #DIV/0!, as are CONFINT,
/// SEASONALITY and STAT over those references. A blank time drops its pair too, leaving a gap
/// that data completion fills; a blank value is a missing point at its time, 0 with completion 0
/// and dropped with completion 1, so that a gap it leaves inside the timeline is filled from its
/// neighbours and one at either end shortens the series (sweep280 stats r9 ets1: with the values
/// D1:D16 blank at rows 1, 5 and 12, `=FORECAST.ETS(17,D1:D16,E1:E16,1,0)` is 18.49619230579932
/// and over D2:D16 18.827803687633143, while with completion 1 both are 20.44591922279397).
/// A value past the largest double is the number past every one, here the infinity of its sign
/// ([`beyond_every_number`]); the fit's stores then read it as they read any overflow
/// ([`stored`], [`Model::run`]). A time past the largest double keeps its bits, a NaN, which no
/// comparison orders ([`unordered_times`]).
fn numeric_pairs(y: Vec<Point>, t: Vec<Point>, completion: f64) -> (Vec<f64>, Vec<f64>) {
    y.into_iter().zip(t).filter_map(|(y, t)| {
        let t = match t {
            Point::Number(t) | Point::Beyond(t) => t,
            _ => return None,
        };
        match y {
            Point::Number(y) => Some((y, t)),
            Point::Beyond(y) => Some((beyond_every_number(y), t)),
            Point::Blank if completion == 0.0 => Some((0.0, t)),
            _ => None,
        }
    }).unzip()
}

struct Series {
    values: Vec<f64>,
    first: f64,
    last: f64,
    step: f64,
    /// Months per step when Excel reads the timeline as a calendar one (see `calendar_months`).
    calendar: Option<i64>,
}

/// Nominal day count used for the initial calendar index and for
/// recognizing the step. The annual count includes complete leap cycles.
fn calendar_days(months: i64) -> f64 {
    match months {
        1 => 30.5,
        3 => 91.0,
        6 => 183.0,
        _ => {
            let years = months / 12;
            (365 * years + years / 4) as f64
        }
    }
}

/// Steps Excel takes for whole calendar periods of k months when the timeline lies within the
/// date range (lane cbn1, run 7, from Excel's forecasts): 30 to 31 days a month, 90 to 92 a quarter,
/// 181.5 to 184.5 half a year, 363 to 367 a year, 727 to 733 two years and 1092 to 1098 three
/// (bisected to 1e-6, inclusive, the same from seven start dates; 59 to 63, 118 to 124, 150 to 155
/// and 270 to 277 days and weeks stay day steps). Times before 1900 keep day steps (times -387.85,
/// -205.29, step 182.56, forecast as days). Measured: two-point forecasts on 1,014 such steps and 42
/// forecasts and 42 confidence intervals on timelines of month starts, month ends, 15ths, quarters
/// and years (one month missing in one) all to the bit, where day steps answered 9 and 16.
fn calendar_months(step: f64, first: f64, last: f64, intervals: &[f64], slotting: Slotting) -> Option<i64> {
    if !(first >= 0.0 && last <= 2_958_465.0) {
        return None;
    }
    // A selected step can denote a histogram bin rather than a point. Its upper edge can reach the lower
    // calendar bound even when the step itself is shorter (29 and 30 give STAT 8 = 29 but forecast in months;
    // gaps of 350, 700 and 350 forecast in years, of 349, 698 and 349 in days: Excel 16.0.20729, engine case
    // ms-fitedit-yearstep). A bin is at most 1/25 of the shortest interval.
    let minimum = intervals.iter().copied().fold(f64::INFINITY, f64::smaller);
    let maximum = intervals.iter().copied().fold(0.0, f64::larger);
    // A step that is the start of a bin has that bin's width.
    let width = if let Slotting::BinStart(width) = slotting {
        width
    } else if minimum == maximum {
        0.0
    } else {
        (maximum - minimum) / ((25.0 * (maximum - minimum) / minimum).floor() + 1.0)
    };
    // A year contributes 365 days and each complete group of four adds a
    // leap day. The accepted band starts at two days on either side and
    // grows by a day at each doubling of the period. Excel 16.0.20625,
    // fb1 yr10d/yr10e: inclusive through 100 years, day steps from 101.
    let years = (step / 365.0).round() as i64;
    if (1..=100).contains(&years) {
        let days = calendar_days(years * 12);
        let band = f64::from(2 + years.ilog2());
        if step <= days + band && step + width >= days - band {
            return Some(years * 12);
        }
    }
    if step * 1.04 < 30.0 || step > 184.5 * 1.04 {
        return None;
    }
    let (months, _) = [(1, 0.5), (3, 1.0), (6, 1.5)]
        .into_iter()
        .find(|&(months, band)| {
            let days = calendar_days(months);
            step <= days + band && step + width >= days - band
        })?;
    subannual_grid(months, step, (minimum, maximum), width, intervals).then_some(months)
}

/// Test the gap lengths separately from the step reported by STAT 8.
/// Excel 16.0.20625, fb1 cal12a through cal12r. At three equal gaps
/// only durations that can occur twice in one year still qualify.
/// A 90-day quarter occurs at most once, a 91-day quarter twice in
/// leap years. The half-day tie belongs to the shorter quarter. Four
/// equal gaps always keep the day grid.
fn subannual_grid(months: i64, step: f64, (minimum, maximum): (f64, f64), width: f64, intervals: &[f64]) -> bool {
    if intervals.len() < 3 {
        return true;
    }
    if width == 0.0 {
        return intervals.len() == 3 && (months == 1 || (months == 3 && step > 90.5));
    }
    // Beside a missing month the bins are wider than a day and tell no lengths apart: ten month ends on working days,
    // the fourth missing, forecast in months though 28 and two of 29 share a bin (Excel 16.0.20729, engine cases
    // ms-fitedit-workday and -worklong).
    if months == 6 || maximum > 1.5 * step {
        return true;
    }

    // Count each filled bin that intersects the half-day band about
    // a whole number of days. One bin can support two lengths.
    let index = |edge: f64| ((edge - minimum) / width).floor();
    let count = |days: f64| {
        let first = index(days - 0.5);
        let last = index(days + 0.5);
        intervals.iter().filter(|&&gap| (first..=last).contains(&index(gap))).count()
    };
    if months == 1 {
        // Check for the missing companion length. December through
        // March is the longest run without a 30-day month.
        let (short, long) = (count(30.0), count(31.0));
        if short >= 3 && long == 0 || long >= 5 && short == 0 {
            return false;
        }
        // Two intervals touch February (January to February and
        // February to March). Before another pair there are ten
        // ordinary intervals, March to January. Count a bin that
        // can also represent 30 days only on the ordinary side.
        // In fb1 feb20, 28.75 shares that bin with a maximum of
        // 31 days, but falls below it with a maximum of 30.
        let february = index(27.5)..index(29.5);
        let ordinary = index(29.5)..=index(31.5);
        let touches = intervals.iter().filter(|&&gap| february.contains(&index(gap))).count();
        return touches <= 2 || intervals.iter().filter(|&&gap| ordinary.contains(&index(gap))).count() >= 12 - 2;
    }
    // A full year must include both 91 and 92 days. Repeated
    // 90-day quarters need evidence of both longer lengths.
    let (short, mid, long) = (count(90.0), count(91.0), count(92.0));
    !(short >= 3 && (mid == 0 || long == 0) || mid >= 4 && long == 0 || long >= 4 && mid == 0)
}

/// Calendar marks at whole offsets from a timestamp rounded to the nearest second.
fn calendar_dates(last: f64, months: i64, clip: bool) -> impl Fn(i64) -> f64 {
    use crate::ported::date_kernels::{serial_unbounded_1900, ymd_1900};
    let mut base = last.floor();
    let mut fraction = last - base;
    let seconds = (fraction * 86400.0).round();
    if seconds >= 86400.0 {
        base += 1.0;
        fraction = 0.0;
    } else {
        fraction = seconds / 86400.0;
    }
    let (year, month, day) = ymd_1900(base as i64);
    move |j: i64| {
        let total = year * 12 + (month - 1) + j * months;
        let (y, m) = (total.div_euclid(12), total.rem_euclid(12) + 1);
        // The first calendar interval begins at serial zero, including
        // for a fractional timestamp. A target before the date system
        // must still have a lower bound for the search below.
        if y < 1900 && clip {
            0.0
        } else {
            serial_unbounded_1900(y, m, day) as f64 + fraction
        }
    }
}

/// The horizon of `target` from `last` in calendar periods of `months`: whole periods counted by
/// DATE from `last` (a day past a month's end runs into the next month, Excel's 29 February 1900
/// included; times on 28 February plus six months fall on 1 March), the rest the fraction of the
/// period the target falls in, `last` read to the nearest second (two-point timeline 41.07,
/// 131.9307711562808: Excel's in-history forecasts sit 0.372 s of the 90-day period off the exact
/// time, 1,023 rows of fuzz seed 20261217).
fn calendar_horizon(last: f64, target: f64, months: i64) -> Option<f64> {
    if !(last.is_finite() && target.is_finite()) || last.abs() > 3.0e6 || target.abs() > 3.0e6 {
        return None;
    }
    let at = calendar_dates(last, months, target >= 0.0);
    let mut n = ((target - last) / calendar_days(months)).floor() as i64;
    while at(n) > target {
        n -= 1;
    }
    // Dates before 1900 map to the same serial. At zero keep the first
    // estimate that reaches this boundary (fb1 yr10i), avoiding a zero span.
    if target == 0.0 && at(n) == 0.0 {
        return Some(n as f64);
    }
    while at(n + 1) <= target {
        n += 1;
    }
    let (a, b) = (at(n), at(n + 1));
    Some(n as f64 + (target - a) / (b - a))
}

/// The times on the grid the walk found: one time for each occupied slot, and the reading from
/// which the horizon of a forecast is measured.
struct GridTimes {
    times: Vec<f64>,
    last: usize,
}

/// How the times are laid on the step.
#[derive(Clone, Copy, PartialEq)]
enum Slotting {
    /// Every interval is close to the step: count from the first time.
    Walk,
    /// Count outwards from a run of readings about one step apart.
    Anchored,
    /// As `Anchored`, on a step that is the start of a histogram bin of this width.
    BinStart(f64),
}

struct WindowStep {
    step: f64,
    support: usize,
    /// The step is a bin's start, not one of the intervals.
    at_start: bool,
    width: f64,
}

/// The most bins of a histogram of intervals, less one.
const LAST_BIN: f64 = 2999.0;

/// The shortest interval that sets the width of the bins.
const MINIMUM_BIN_SCALE: f64 = 1e-5;

/// Whether an interval is within a tenth of the step, both ends included: 9 and 11 are beside 10, one bit further
/// out they are not (Excel 16.0.20729, engine cases ms-fitedit-lower and -upper).
fn run_interval(distance: f64, step: f64) -> bool {
    distance >= 0.9 * step && distance <= 1.1 * step
}

/// The first of the intervals in timeline order when the others are all within 3e-7 of it: a bin of
/// one repeated interval reports the interval itself.
fn bin_interval(mut members: impl Iterator<Item = f64>) -> Option<f64> {
    let first = members.next()?;
    members.all(|gap| (gap - first).abs() <= 3e-7).then_some(first)
}

/// The timeline's step, and how its times are laid on it (dc-d53zp). Excel takes the step from a
/// histogram of the intervals between the times, with bins from the shortest interval up, each a
/// twenty-fifth of that interval wide. FORECAST.ETS.STAT(…, 8) shows the step.
fn timeline_step(intervals: &[f64]) -> Step<(f64, Slotting)> {
    let minimum = intervals.iter().copied().fold(f64::INFINITY, f64::smaller);
    let maximum = intervals.iter().copied().fold(0.0, f64::larger);
    if !maximum.is_finite() {
        return fail(WorksheetErrorCode::Num);
    }
    if minimum == maximum {
        return Ok((minimum, Slotting::Anchored));
    }
    let count = intervals.len();
    let finest = minimum.larger(MINIMUM_BIN_SCALE) / 5.0 / 5.0;
    let bins = ((maximum - minimum) / finest).floor() + 1.0;
    if !bins.is_finite() {
        return fail(WorksheetErrorCode::Num);
    }
    // Intervals this close need no vote over a window: the fullest bin has the step, the lower one
    // on a tie (28 twice and 30 and 31 three times each give 30).
    if bins <= 3.0 {
        let width = (maximum - minimum) / bins;
        let index = |gap: f64| ((gap - minimum) / width).smaller(bins) as usize;
        let mut counts = [0usize; 4];
        for &gap in intervals {
            counts[index(gap)] += 1;
        }
        let fullest = (1..4).fold(0, |best, k| if counts[k] > counts[best] { k } else { best });
        let members = intervals.iter().copied().filter(|&gap| index(gap) == fullest);
        return Ok((bin_interval(members).unwrap_or(minimum + fullest as f64 * width), Slotting::Walk));
    }
    let step = match count {
        // Two intervals further apart have no majority.
        2 => None,
        3 => three_interval_step(intervals, minimum, maximum, bins).map(|step| (step, Slotting::Anchored)),
        _ => window_step(intervals, minimum, maximum, finest, bins).map(|window| {
            let slotting = if window.support == count {
                Slotting::Walk
            } else if window.at_start {
                Slotting::BinStart(window.width)
            } else {
                Slotting::Anchored
            };
            (window.step, slotting)
        }),
    };
    step.map_or_else(|| fail(WorksheetErrorCode::Num), Ok)
}

/// The step of four or more intervals, from one histogram, or from finer and finer ones around the
/// step when the intervals differ too much for one: a histogram has at most 3,000 bins.
fn window_step(intervals: &[f64], minimum: f64, maximum: f64, finest: f64, bins: f64) -> Option<WindowStep> {
    let span = maximum - minimum;
    if span / finest <= LAST_BIN {
        return histogram_step(intervals, minimum, bins, span / bins, Some(span));
    }
    let mut previous = span / LAST_BIN;
    let mut result = histogram_step(intervals, minimum, LAST_BIN, previous, None)?;
    while result.at_start {
        // The next histogram reaches four fifths of the step to either side, in the narrowest bins,
        // a power of two times the finest, that make fewer than 2,900.
        let center = result.step;
        let half_span = center / 5.0 * 4.0;
        let mut width = finest;
        while half_span / width * 2.0 >= 2900.0 {
            width *= 2.0;
        }
        let count = (half_span / width * 2.0).floor();
        result = histogram_step(intervals, center - count * (width / 2.0), LAST_BIN, width, None)?;
        if width >= previous || width == finest {
            break;
        }
        previous = width;
    }
    Some(result)
}

/// Whether a window with `support` intervals beats a bin with `count` of them: by two intervals at
/// least, and by 15% of the window's.
fn displaces_bin(support: usize, count: usize) -> bool {
    let extra = support.saturating_sub(count);
    extra >= 2 && 20 * extra >= 3 * support
}

/// The step a histogram of the intervals gives. The window of a bin starting at `x` holds the
/// intervals whose bins start within a tenth of `x`. A window needs more than half of the intervals,
/// and three of them or all. `span` is the distance from the shortest interval to the longest when
/// the histogram covers them all.
fn histogram_step(intervals: &[f64], minimum: f64, bins: f64, width: f64, span: Option<f64>) -> Option<WindowStep> {
    let start = |k: f64| minimum + k * width;
    // (bin index, interval count)
    let mut filled: Vec<(f64, usize)> = Vec::new();
    for &interval in intervals {
        let k = ((interval - minimum) / width).floor();
        if (0.0..=bins).contains(&k) {
            match filled.iter_mut().find(|bin| bin.0 == k) {
                Some(bin) => bin.1 += 1,
                None => filled.push((k, 1)),
            }
        }
    }
    filled.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Bin j is in the window of bin k when |j - k| <= (minimum / width + k) / 10. Compare in whole
    // bins and without the division: 80, 100 and 120 lie on the edge, 1, 1.1 and 0.9 just beyond.
    let (range, base) = span.map_or((1.0, minimum / width), |span| (span, minimum * bins));
    let within = |k: f64, j: f64| (10.0 * (j - k).abs() - k) * range <= base;
    let held = |k: f64| filled.iter().filter(|bin| within(k, bin.0)).map(|bin| bin.1).sum::<usize>();
    // Every window that holds the most starts at the first bin whose window reaches some filled
    // bin, so only those bins need counting.
    let entries: Vec<f64> = filled
        .iter()
        .map(|bin| {
            let mut k = ((start(bin.0) / 1.1 - minimum) / width).ceil().larger(0.0).smaller(bin.0);
            while k > 0.0 && within(k - 1.0, bin.0) {
                k -= 1.0;
            }
            while k < bin.0 && !within(k, bin.0) {
                k += 1.0;
            }
            k
        })
        .collect();
    let most = entries.iter().map(|&k| held(k)).max().unwrap_or(0);
    let count = intervals.len();
    if !(2 * most > count && (most >= 3 || most == count)) {
        return None;
    }
    let found = |k: f64, support: usize| {
        let interval =
            bin_interval(intervals.iter().copied().filter(|&gap| ((gap - minimum) / width).floor() == k));
        WindowStep { width, step: interval.unwrap_or_else(|| start(k)), support, at_start: interval.is_none() }
    };
    let mut fullest = filled.clone();
    fullest.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.total_cmp(&b.0)));
    // A bin with more than half of the intervals has the step, unless a window displaces it.
    if span.is_some()
        && let Some(&(k, held)) = fullest.first()
        && 2 * held > count
        && !displaces_bin(most, held)
    {
        return Some(WindowStep { at_start: false, ..found(k, held) });
    }
    // Then the fullest bin whose own window holds the most, else the first empty bin whose window
    // does. Either has to displace every fuller bin in its window.
    let (k, own) = fullest
        .iter()
        .copied()
        .find(|bin| held(bin.0) == most)
        .or_else(|| entries.iter().copied().filter(|&k| held(k) == most).reduce(f64::smaller).map(|k| (k, 0)))?;
    let beaten = |bin: &(f64, usize)| !within(k, bin.0) || bin.1 <= own || displaces_bin(most, bin.1);
    filled.iter().all(beaten).then(|| found(k, most))
}

/// The step of three intervals. Measured with STAT(…, 8) on 48,400 timelines with the intervals
/// (a, 100, c) and on every order of (90, 100, x).
fn three_interval_step(intervals: &[f64], minimum: f64, maximum: f64, bins: f64) -> Option<f64> {
    // Two equal intervals.
    let same = |a: f64, b: f64| (a - b).abs() <= 3e-7 && (a - b).abs() < a.smaller(b) * 0.01;
    if let Some(&gap) = intervals.iter().find(|&&a| intervals.iter().filter(|&&b| same(a, b)).count() >= 2) {
        return Some(gap);
    }
    let width = (maximum - minimum) / bins;
    let index = |gap: f64| ((gap - minimum) / width).floor();
    let start = |k: f64| minimum + k * width;
    let in_bin = |k: f64| intervals.iter().copied().filter(move |&gap| index(gap) == k);
    // Bins of two intervals first, then in order. The longest interval is past the last bin.
    let mut filled: Vec<f64> = intervals.iter().map(|&gap| index(gap)).filter(|&k| k < bins).collect();
    filled.sort_by(f64::total_cmp);
    filled.dedup();
    // Two intervals in one bin.
    if let Some(&k) = filled.iter().find(|&&k| in_bin(k).count() >= 2) {
        return Some(bin_interval(in_bin(k)).unwrap_or_else(|| start(k)));
    }
    // Every interval within a tenth of a bin's start: the interval in the first such bin, else the
    // start of the first such empty bin. The shortest interval leaves only a few bins to look at.
    let within = |x: f64| intervals.iter().all(|&gap| gap >= 0.9 * x && gap <= 1.1 * x);
    if let Some(&k) = filled.iter().find(|&&k| within(start(k))) {
        return in_bin(k).next();
    }
    let last = index(minimum / 0.9).smaller(bins - 1.0) as usize;
    if let Some(k) = (0..=last + 1).map(|k| k as f64).find(|&k| k < bins && within(start(k))) {
        return Some(start(k));
    }
    // Two intervals within a tenth above a bin's start. The longest counts at the start of its bin.
    let upper = index(maximum);
    for &k in &filled {
        let includes_longest = 10.0 * (upper - k) - k <= minimum / width;
        let held = intervals.iter().filter(|&&gap| {
            index(gap) == k
                || index(gap) > k && if gap == maximum { includes_longest } else { gap <= 1.1 * start(k) }
        });
        if held.count() >= 2 {
            return in_bin(k).next();
        }
    }
    // The first interval when it is the shortest and another lies below the fourth bin: times 1, 2,
    // 4, 5.1153833 have step 1, and none once the last interval reaches 1 + 3/26.
    let close = intervals.iter().filter(|&&gap| gap < start(3.0)).count();
    (intervals[0] == minimum && close >= 2).then_some(minimum)
}

/// The first and last indices of the run from which the times are counted: three or more times a
/// step apart, or the first two. The run with the most intervals times the distance of its end from
/// the first time wins.
fn anchor_run(times: &[f64], step: f64) -> Option<(usize, usize)> {
    let mut run = None;
    let mut best = 0.0;
    let mut start = 0;
    for end in 0..times.len() {
        if end + 1 < times.len() && run_interval(times[end + 1] - times[end], step) {
            continue;
        }
        let score = (end - start) as f64 * (times[end] - times[0]);
        if (end - start >= 2 || start == 0 && end == 1) && score > best {
            best = score;
            run = Some((start, end));
        }
        start = end + 1;
    }
    run
}

/// Count the slots of `times` back from the last one, whose mark is a whole number of steps from the
/// first time. A time within a tenth of a step of its mark becomes the mark for the times before it.
/// Returns the time nearest the mark of the final slot.
fn place_tail(times: &[f64], step: f64, slots: &mut [f64], grid: &mut [f64]) -> Option<usize> {
    let project = |from: f64, to: f64| {
        let raw = (to - from) / step;
        // A half step back goes to the later slot.
        let count = if raw.fract() == -0.5 && raw > -2.0 { raw.trunc() } else { raw.round() };
        (count, from + count * step)
    };
    let align = |time: f64, mark: f64| (time - mark).abs() <= 0.1 * step;
    let last = times.len() - 1;
    let (count, mut projected) = project(times[0], times[last]);
    slots[last] = slots[0] + count;
    grid[last] = if count != 0.0 && align(times[last], projected) { times[last] } else { projected };
    let mut nearest = last;
    let mut horizon = last;
    for i in (1..last).rev() {
        let (shift, mark) = project(grid[i + 1], times[i]);
        slots[i] = slots[i + 1] + shift;
        if shift != 0.0 {
            projected = mark;
            nearest = i;
        } else if (times[i] - projected).abs() < (times[nearest] - projected).abs() {
            nearest = i;
            if slots[i] == slots[last] {
                horizon = i;
            }
        }
        grid[i] = if nearest == i && align(times[i], projected) { times[i] } else { mark };
    }
    if slots[0] == slots[last] && (times[0] - projected).abs() < (times[horizon] - projected).abs() {
        horizon = 0;
    }
    slots.windows(2).all(|p| p[0] <= p[1]).then_some(horizon)
}

/// Count back across missing slots after the run. The count stands when it returns to the end of
/// the run within a tenth of a step.
fn realign_across_gap(times: &[f64], step: f64, slots: &mut [f64], grid: &mut [f64]) -> Option<usize> {
    let first = slots.partition_point(|&slot| slot == slots[0]);
    if slots.get(first)? - slots[0] <= 1.0 {
        return None;
    }
    let mut projected = slots.to_vec();
    let mut marks = grid.to_vec();
    let horizon = place_tail(times, step, &mut projected, &mut marks)?;
    let back = marks[first] - (projected[first] - projected[0]) * step;
    if (back - times[0]).abs() > 0.1 * step {
        return None;
    }
    slots.copy_from_slice(&projected);
    grid.copy_from_slice(&marks);
    Some(horizon)
}

/// Count the slots before `end` back by calendar date. A half period goes to the later slot.
fn place_calendar_prefix(
    times: &[f64],
    step: f64,
    months: i64,
    end: usize,
    slots: &mut [f64],
    grid: &mut [f64],
) -> Option<()> {
    grid[end] = times[end];
    for i in (0..end).rev() {
        let mark = grid[i + 1];
        let mut shift = (calendar_horizon(mark, times[i], months)? + 0.5).floor();
        if shift == -1.0 && mark - times[i] <= 0.5 * step {
            shift = 0.0;
        }
        let at = calendar_dates(mark, months, true)(shift as i64);
        slots[i] = slots[i + 1] + shift;
        grid[i] = if shift != 0.0 && (at - times[i]).abs() <= 0.1 * step { times[i] } else { at };
    }
    slots[..=end].windows(2).all(|p| p[0] <= p[1]).then_some(())
}

/// Count slots in both directions from the run. A time within a tenth of a step of a new slot
/// becomes the anchor for the times after it in that direction. Other times take their nearest slot
/// and leave the anchor: on 0, 100, 200, 300, 370, 422 the last two share slot four, and 422, the
/// nearer, sets the horizon. `None` leaves the count from the first time as it is.
fn anchored_positions(
    times: &[f64],
    step: f64,
    (origin, end): (usize, usize),
    positions: &mut [usize],
    months: Option<i64>,
    slotting: Slotting,
) -> Option<GridTimes> {
    let mut slots = vec![0.0; times.len()];
    let mut grid = times.to_vec();
    let mut last = origin;
    let back = if months.is_none() { end } else { origin };
    for (reverse, start) in [(true, back), (false, origin)] {
        let mut anchor = start;
        let mut nearest = start;
        let mut best = 0.0;
        let count = if reverse { start } else { times.len() - start - 1 };
        for j in 1..=count {
            let (i, previous) = if reverse { (start - j, start - j + 1) } else { (start + j, start + j - 1) };
            let raw = (times[i] - times[anchor]) / step;
            // A half step back from the slot next to it goes to the later slot.
            let adjacent = reverse && raw.fract() == -0.5 && slots[previous] - slots[anchor] - raw < 2.0;
            let shift = if adjacent { raw.trunc() } else { raw.round() };
            slots[i] = slots[anchor] + shift;
            let error = (times[i] - (times[anchor] + shift * step)).abs();
            if shift != 0.0 && error <= 0.1 * step {
                anchor = i;
                nearest = i;
                best = 0.0;
            } else {
                // The later of two equally near times is the nearest.
                if slots[i] != slots[nearest] || (best != 0.0 && error <= best) {
                    nearest = i;
                    best = error;
                }
                grid[i] = grid[previous] + (slots[i] - slots[previous]) * step;
            }
        }
        last = nearest;
    }
    // Months, quarters and half years: count to the last time and back from the run by date.
    if let Some(months) = months.filter(|&k| k < 12) {
        let final_time = times.len() - 1;
        if end < final_time && !matches!(slotting, Slotting::BinStart(_)) {
            // Half a period goes to the earlier slot: 30 days, 30 days and 76 days to 14 July are five slots (Excel
            // 16.0.20729, 1 January 2027).
            let slot = slots[end] + (calendar_horizon(times[end], times[final_time], months)? - 0.5).ceil();
            if slot >= slots[final_time - 1] {
                slots[final_time] = slot;
            }
        }
        if origin == 0 && end + 1 < times.len() {
            place_calendar_prefix(&times[1..], step, months, end - 1, &mut slots[1..], &mut grid[1..])?;
            slots[0] = slots[1] - 1.0;
        } else if slots[origin] > slots[0] {
            place_calendar_prefix(times, step, months, end, &mut slots, &mut grid)?;
        }
    }
    // Count back from the last time when the time after the run is off the grid, or when slots are
    // missing after the run.
    let mut from_the_last = false;
    if months.is_none() {
        let tail = &slots[end..];
        let off_grid = tail.get(1).is_some_and(|&next| {
            let gap = next - tail[0];
            gap <= 1.0 && (times[end + 1] - times[end] - gap * step).abs() > 0.1 * step
        });
        let horizon = if off_grid {
            Some(place_tail(&times[end..], step, &mut slots[end..], &mut grid[end..])?)
        } else if tail.windows(2).any(|p| p[1] - p[0] > 1.0) {
            realign_across_gap(&times[end..], step, &mut slots[end..], &mut grid[end..])
        } else {
            None
        };
        if let Some(horizon) = horizon {
            from_the_last = true;
            last = end + horizon;
        }
    }
    // Keep one time for each occupied slot. Missing slots after the run are filled between the times
    // on either side when their distance fits the step, else in whole steps from the earlier one.
    let mut before = 0;
    let mut occupied = 1;
    for i in 1..slots.len() {
        positions[i] = (slots[i] - slots[0]) as usize;
        let gap = slots[i] - slots[before];
        if gap == 0.0 {
            continue;
        }
        if i > origin && gap > 1.0 && !from_the_last {
            let error = (times[i] - times[before]) - gap * step;
            if grid[i] == times[i] && error.abs() <= 0.1 * step {
                grid[occupied - 1] = times[before];
                grid[occupied] = times[i];
            } else {
                grid[occupied] = grid[occupied - 1] + gap * step;
            }
        } else {
            grid[occupied] = grid[i];
        }
        occupied += 1;
        before = i;
    }
    grid.truncate(occupied);
    Some(GridTimes { times: grid, last })
}

/// Whether the steps between two times are too many for a 32-bit count.
fn is_far(pair: &[f64], step: f64) -> bool {
    (pair[1] - pair[0]) / step >= 2f64.whole_power(31)
}

/// The slot of each time, counted from the first one. A time that shares a slot leaves the count at
/// the time before it.
fn walked_positions(times: &[f64], step: f64) -> Step<Vec<usize>> {
    let mut positions = vec![0usize];
    let mut anchor = times[0];
    for i in 1..times.len() {
        let steps = (times[i] - anchor) / step;
        if is_far(&times[i - 1..=i], step) {
            positions.push(positions[i - 1] + 1);
            anchor = times[i];
            continue;
        }
        // A million missing slots are more than the missing readings allowed in any column.
        if steps > 1_000_000.0 {
            return fail(WorksheetErrorCode::Num);
        }
        // A half step goes down inside the timeline when it is the first from the anchor, else up:
        // 0, 100, 150, 250, 350, 450 puts 150 with 100, and 0, 100, 150, 253 in a slot of its own.
        let gap = if steps == 0.5 || steps == 1.5 {
            if i + 2 >= times.len() { steps.ceil() } else { steps.floor() }
        } else {
            steps.round()
        } as usize;
        let position = positions[i - 1] + gap;
        if gap > 0 || position == 0 {
            anchor = times[i];
        }
        positions.push(position);
    }
    Ok(positions)
}

/// The value of the readings that share a slot. A sum past the range is 0 ([`stored`]). Excel adds
/// the sorted readings from the last to the first: 2^53, 1 and 1 give 2^53 + 2, and 1, 1 and 2^53
/// give 2^53. [`super::c_sort`] has the order it sorts readings of the same time in.
fn aggregate(group: &mut [f64], aggregation: f64) -> f64 {
    let total = |group: &[f64]| stored(group.iter().rev().sum::<f64>());
    match aggregation as u8 {
        2 | 3 => group.len() as f64,
        _ if group.len() == 1 => group[0],
        1 => total(group) / group.len() as f64,
        4 => group.iter().copied().fold(f64::NEG_INFINITY, f64::larger),
        5 => {
            group.sort_by(f64::total_cmp);
            let m = group.len() / 2;
            if group.len().is_multiple_of(2) { stored(group[m - 1] + group[m]) / 2.0 } else { group[m] }
        }
        6 => group.iter().copied().fold(f64::INFINITY, f64::smaller),
        7 => total(group),
        _ => unreachable!(),
    }
}

/// The readings as a series with one value for each step: sort them, find the step, give each time
/// its slot, aggregate the readings of a slot and complete the missing ones.
fn prepare(y: Vec<f64>, t: Vec<f64>, completion: f64, aggregation: f64) -> Step<Series> {
    if y.len() != t.len() {
        return fail(WorksheetErrorCode::NA);
    }
    if y.len() < 2 {
        return fail(WorksheetErrorCode::Div0);
    }
    // A time past the double range (Excel's NaN bits) is in no order and counts as the time after it.
    // The last one is only too far away, and two leave the others without a step.
    let mut t = t;
    if let Some(at) = t.iter().position(|time| time.is_nan()) {
        if t[at + 1..].iter().any(|time| time.is_nan()) {
            return fail(WorksheetErrorCode::Num);
        }
        let Some(&next) = t.get(at + 1) else {
            return fail(WorksheetErrorCode::Div0);
        };
        t[at] = next;
    }
    let mut pairs: Vec<_> = t.into_iter().zip(y).collect();
    super::c_sort::sort(&mut pairs, |a, b| a.0 > b.0);
    let mut times: Vec<_> = pairs.iter().map(|p| p.0).collect();
    times.dedup_by(|a, b| *a == *b);
    if times.len() < 2 {
        return fail(WorksheetErrorCode::Num);
    }
    let intervals: Vec<_> = times.windows(2).map(|p| p[1] - p[0]).collect();
    let (step, slotting) = timeline_step(&intervals)?;
    // Excel counts a gap of 2^31 steps or more as one step, when most gaps are ordinary ones. A time
    // so far away that a step back from it is lost in rounding is #DIV/0!.
    let far = times.windows(2).filter(|pair| is_far(pair, step)).count();
    let slotting = if far > 0 {
        if 2 * far >= intervals.len() {
            return fail(WorksheetErrorCode::Num);
        }
        if times.windows(2).any(|pair| is_far(pair, step) && pair[1] - step == pair[1]) {
            return fail(WorksheetErrorCode::Div0);
        }
        Slotting::Walk
    } else {
        slotting
    };
    let calendar = calendar_months(step, times[0], times[times.len() - 1], &intervals, slotting);
    let mut positions = walked_positions(&times, step)?;
    // A step that not every interval is close to needs a run of times that fit it.
    let grid = if slotting == Slotting::Walk {
        None
    } else {
        let Some(run) = anchor_run(&times, step) else {
            return fail(WorksheetErrorCode::Num);
        };
        anchored_positions(&times, step, run, &mut positions, calendar, slotting)
    };
    // Three slots in ten can be missing.
    let last_position = positions[positions.len() - 1];
    let count = last_position + 1;
    let observed = 1 + positions.windows(2).filter(|p| p[0] != p[1]).count();
    if observed < 2 || count - observed > count * 3 / 10 {
        return fail(WorksheetErrorCode::Num);
    }
    let last = match &grid {
        Some(grid) => times[grid.last],
        None => times[positions.partition_point(|&position| position < last_position)],
    };

    let mut slots: Vec<(usize, Vec<f64>)> = Vec::with_capacity(observed);
    let mut at = 0;
    for (time, value) in pairs {
        while times[at] != time {
            at += 1;
        }
        match slots.last_mut() {
            Some((position, group)) if *position == positions[at] => group.push(value),
            _ => slots.push((positions[at], vec![value])),
        }
    }
    let slots: Vec<(usize, f64)> =
        slots.into_iter().map(|(position, mut group)| (position, aggregate(&mut group, aggregation))).collect();
    let mut completed = Vec::with_capacity(count);
    completed.push(slots[0].1);
    for (i, pair) in slots.windows(2).enumerate() {
        let ((from, before), (to, after)) = (pair[0], pair[1]);
        let gap = to - from;
        let start = completed.len();
        completed.resize(start + gap - 1, 0.0);
        if completion != 0.0 && gap > 1 {
            // Fill along the line between the readings on either side: by date, or in whole periods on
            // a calendar step, also when whole years are missing (Excel 16.0.20729, engine case
            // ms-fitedit-yearly). Excel counts back one step at a time and stores each time, the change and
            // the filled value.
            use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_sub};
            let ends = grid
                .as_ref()
                .filter(|_| calendar.is_none())
                .map(|grid| (grid.times[i], grid.times[i + 1], step));
            let (previous, next, stride) = ends.unwrap_or((0.0, gap as f64, 1.0));
            let change = stored(excel_x87_sub(after, before));
            let mut time = next;
            for cell in completed[start..].iter_mut().rev() {
                time = excel_x87_sub(time, stride);
                let product = excel_x87_mul(change, excel_x87_sub(time, previous));
                let delta = excel_x87_div(product, excel_x87_sub(next, previous));
                *cell = stored(excel_x87_add(before, delta));
            }
        }
        completed.push(after);
    }
    // The first slot, measured back from the last time over gaps that count as one step.
    let first = if far > 0 { last - (count - 1) as f64 * step } else { times[0] };
    Ok(Series { calendar, values: completed, first, last, step })
}

// R39's fixed parameter family, completed with `(0.998, 0.249)` and ordered by
// ascending `beta` then descending `alpha` under strict `<` (Excel 16.0.20625,
// Touchstone cx3 / dc-5xl4u: 160/160 fc14, 24/24 fc13, 80/80 fresh 2-point and
// 30/30 fresh 3-4-point histories).
// The nonseasonal fit also selects (0.833333, 0.0833333), measured directly
// by STAT 1 and 2 on the histories in fb1 ets10i (Excel 16.0.20625).
// The later trend correction can report beta .001 for other alpha values;
// those corrected pairs must not become additional optimisation candidates.
const PARAMETERS: &[(f64, f64)] = &[
    (0.9, 0.001),
    (0.75, 0.001),
    (0.5, 0.001),
    (0.25, 0.001),
    (0.126, 0.001),
    (0.1, 0.001),
    (0.002, 0.001),
    (0.833333, 0.0833333),
    (0.166667, 0.0833333),
    (0.998, 0.099),
    (0.1, 0.099),
    (0.126, 0.125),
    (0.666667, 0.166667),
    (0.333333, 0.166667),
    (0.998, 0.249),
    (0.25, 0.249),
    (0.5, 0.25),
    (0.998, 0.499),
    (0.5, 0.499),
    (0.666667, 0.5),
    (0.998, 0.749),
    (0.75, 0.749),
    (0.833333, 0.75),
    (0.998, 0.899),
    (0.9, 0.899),
];

/// A stored overflow in the fit contributes zero. In particular the two products
/// in the slope numerator overflow independently. For [0, v] extended to seven
/// points they are 784v and 588v. Excel 16.0.20625 returns slopes v, -3v and
/// zero as first one and then both overflow (fb1, adjacent inputs at each limit).
fn stored(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

fn regression_slope(y: &[f64]) -> f64 {
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    for (i, &v) in y.iter().enumerate() {
        let x = (i + 1) as f64;
        sx += x;
        sy = stored(sy + v);
        sxx += x * x;
        sxy = stored(sxy + stored(x * v));
    }
    let n = y.len() as f64;
    // The quotient is stored, below the normal range as 0 ([`Model::run_initialized`]).
    crate::ported::real_policy::excel_underflow_to_zero(stored(stored(n * sxy) - stored(sx * sy)) / (n * sxx - sx * sx))
}

/// R40's short-history impulse response identifies the first two phases plus
/// the original regression trend as the extension to seven observations.
/// The search runs on that extension; final state updates use the real history.
fn extended_history(y: &[f64]) -> Vec<f64> {
    let trend = regression_slope(y);
    let mut extended = y.to_vec();
    for j in y.len()..7 {
        extended.push(stored(y[j % 2] + stored((j - j % 2) as f64 * trend)));
    }
    extended
}

/// The starting trend: the regression over the history, extended to seven points when shorter,
/// with each point read as stored ([`stored`]), so a value past every number counts as 0 there,
/// while the extension's own regression and its points keep it (each sum of it stored as 0).
/// Excel 16.0.20625, sweep280 stats r11 s01 and s01b, with C7 = ROUND(8E+307*2,-308) among
/// 10, 12, 15, 14, 18, 21 at times 1 to 6: `=FORECAST.ETS(5,VSTACK(C7,A2:A4),B1:B4)` is
/// 7.111042808750002, `=FORECAST.ETS(5,VSTACK(A1:A2,C7,A4),B1:B4)` 48.507270285714284,
/// `=FORECAST.ETS(7,VSTACK(A1:A5,C7),B1:B6)` 54.812923678161965 and
/// `=FORECAST.ETS(7,VSTACK(C7,A2:A6),B1:B6,0)` 21.019870162344947.
fn initial_slope(y: &[f64]) -> f64 {
    let history = if y.len() >= 7 { y.to_vec() } else { extended_history(y) };
    let read: Vec<f64> = history.into_iter().map(stored).collect();
    regression_slope(&read)
}

/// The parameter search validates on the last min(floor(0.4 N), max(10, 2p,
/// ceil(N/5))) of the N points searched, none up to ten points (eng23; period
/// one for the nonseasonal fit, whose probe_nons selections diverged from 52
/// points with STAT's ten-point tail).
fn search_window(searched: usize, period: usize) -> usize {
    if searched <= 10 {
        searched
    } else {
        ((searched as f64 * 0.4) as usize).min(10.max(2 * period).max(searched.div_ceil(5)))
    }
}


struct Model {
    level: f64,
    trend: f64,
    seasons: Vec<f64>,
    period: usize,
    errors: Vec<f64>,
    predictions: Vec<f64>,
    trends: Vec<f64>,
}

struct Initial {
    level: f64,
    trend: f64,
    seasons: Vec<f64>,
    period: usize,
    gamma: f64,
}

impl Model {
    /// The application and parameter search use this same recurrence. During
    /// validation only the transition runs; observations no longer update it.
    /// The starting level is the first value as stored, past every number 0 ([`initial_slope`]).
    fn run(y: &[f64], alpha: f64, beta: f64, validation: Option<usize>) -> Self {
        Self::run_initialized(
            y,
            alpha,
            beta,
            validation,
            Initial {
                level: stored(y[0]),
                trend: initial_slope(y),
                seasons: vec![0.0; 2],
                period: 2,
                gamma: f64::EPSILON,
            },
        )
    }

    /// Each product of a smoothing parameter and an error is stored as Excel stores a product,
    /// one below the normal range as 0, as are the regression slope and MAE quotients and the
    /// search's bound ([`nonseasonal_fit`]); the squared errors are summed as they are. So a history
    /// whose first candidate's squared errors sum to less than ten times the smallest normal number
    /// keeps that candidate (alpha 0.9, beta 0.001), and a subnormal one, whose squared errors sum
    /// to 0 and whose slope and products are 0, forecasts its last value (Excel 16.0.20625,
    /// sweep280 stats r11 sub1: 0.25, 0.5, 0.75, 0.5, 0.75, 0.875 times 2^-1022 scaled by
    /// 2^52 .. 2^513 has STAT 1 0.9 and SMAPE 0.22577396823522988, by 2^516 .. 2^1000 STAT 1 0.25;
    /// s01 and s01b: unscaled, FORECAST.ETS at 0.5, 3, 6.5, 7 and 8 is 0.875 * 2^-1022, MAE, MASE
    /// and RMSE 0, SMAPE 14/27).
    fn run_initialized(
        y: &[f64],
        alpha: f64,
        beta: f64,
        validation: Option<usize>,
        initial: Initial,
    ) -> Self {
        use crate::ported::excel_numeric::{excel_x87_add as add, excel_x87_sub as sub};
        use crate::ported::real_policy::excel_stored_mul as mul;
        let add = |a, b| stored(add(a, b));
        let sub = |a, b| stored(sub(a, b));
        let mut model = Self {
            level: sub(initial.level, initial.trend),
            trend: initial.trend,
            seasons: initial.seasons,
            period: initial.period,
            errors: Vec::with_capacity(y.len()),
            predictions: Vec::with_capacity(y.len()),
            trends: Vec::with_capacity(y.len().saturating_sub(1)),
        };
        for (j, &v) in y.iter().enumerate() {
            let q = j % model.period;
            let prediction = add(add(model.level, model.trend), model.seasons[q]);
            let error = sub(v, prediction);
            model.errors.push(error);
            model.predictions.push(prediction);
            if validation.is_some_and(|start| j >= start) {
                model.level = add(model.level, model.trend);
            } else {
                model.level = add(model.level, add(model.trend, mul(alpha, error)));
                model.trend = add(model.trend, mul(beta, error));
                model.seasons[q] = add(model.seasons[q], mul(initial.gamma, error));
            }
            if j >= 1 {
                model.trends.push(model.trend);
            }
        }
        model
    }

    fn seasonal_score(&self) -> f64 {
        use crate::ported::excel_numeric::{excel_x87_add as add, excel_x87_mul as mul};
        self.errors.iter().fold(0.0, |sum, &v| add(sum, mul(v, v)))
    }

    fn squared_errors(&self, start: usize) -> f64 {
        self.squared_errors_until(start, f64::INFINITY)
    }

    fn squared_errors_until(&self, start: usize, limit: f64) -> f64 {
        use crate::ported::excel_numeric::{excel_x87_add as add, excel_x87_mul as mul};
        let mut sum = 0.0;
        for &error in &self.errors[start..] {
            sum = stored(add(sum, stored(mul(error, error))));
            // A later overflow can reset the running sum, but cannot
            // rescue a candidate already discarded by the search.
            if sum > limit {
                return f64::INFINITY;
            }
        }
        sum
    }

    /// Excel's trend-stability test over the final half of the fitted trends;
    /// an unstable trend restarts from the history's end (nonseasonal and
    /// seasonal fits alike).
    fn trend_unstable(&self, y: &[f64]) -> bool {
        // This window is independent of STAT's tail. It retains the transitions
        // within the final half of the observations, including its first state.
        let window = if y.len() <= 10 {
            y.len()
        } else {
            y.len().div_ceil(2)
        };
        let count = window - 1;
        let trends = &self.trends[self.trends.len() - count..];
        use crate::ported::excel_numeric::{
            excel_x87_add as add, excel_x87_div as div, excel_x87_mul as mul, excel_x87_sub as sub,
        };
        // R46 trend-shift questions separate the selected tail from the
        // divisors. Odd histories retain ceil(n/2)-1 transitions but use
        // floor(n/2)-1 in both raw moments. Centered variance is a different
        // computation here, including its cancellation on near-flat trends.
        let divisor_window = if y.len() <= 10 { y.len() } else { y.len() / 2 };
        let divisor = (divisor_window - 1) as f64;
        let total = trends.iter().fold(0.0, |sum, &v| add(sum, v));
        let squares = trends.iter().fold(0.0, |sum, &v| stored(add(sum, stored(mul(v, v)))));
        let mean = div(total, divisor);
        // Square the total before dividing. For x = 2^513 on [x, -x, x/2]
        // the total's square overflows while the mean's does not (fb1 ets10f).
        // If only the sum of squares overflows the difference can be negative.
        let variance = sub(div(squares, divisor), div(stored(mul(total, total)), divisor * divisor));
        mean.abs() < div(mul(variance.abs().sqrt(), divisor_window as f64), divisor)
    }

    fn finish(&mut self, y: &[f64], beta: &mut f64) -> bool {
        let reset = self.trend_unstable(y);
        if reset {
            self.level = *y.last().unwrap() - self.seasons[(y.len() - 1) % 2];
            self.trend = initial_slope(y);
            *beta = 0.001;
        }
        let center = (self.seasons[0] + self.seasons[1]) / 2.0;
        // The half-ulp center in [MAX, -MAX, MAX/2] distinguishes this
        // PC64 store from a binary64 addition at the following timestamp.
        self.level = crate::ported::excel_numeric::excel_x87_add(self.level, center);
        for season in &mut self.seasons[..self.period] {
            *season -= center;
        }
        reset
    }

    /// MASE, SMAPE, MAE and RMSE over the last errors: the parameter search's validation window
    /// on the history (period one for the nonseasonal fit). It reaches eleven at 28 points of
    /// period 10 (Excel 16.0.20625, bank row cb24-s1-092: RMSE 0.8463 over the last 11 errors, where
    /// a ten-point cap gave 0.8844); every other bank row has at most 25 points, where it is
    /// min(N, floor(0.4 N)) as before.
    fn statistics(&self, y: &[f64], period: usize) -> [f64; 4] {
        let count = search_window(y.len(), period);
        let start = y.len() - count;
        let mae = crate::ported::real_policy::excel_underflow_to_zero(
            self.errors[start..].iter().fold(0.0, |sum, &v| stored(sum + v.abs())) / count as f64,
        );
        // STAT 7 uses the same stored squares as the confidence interval,
        // over the validation tail. Touchstone Excel 16.0.20625 (dc-mw0yz)
        // separates the product, running sum and square-root stores.
        let variance = self.squared_errors(start) / count as f64;
        let rmse = crate::ported::excel_numeric::excel_sqrt_staged(variance);
        // A sum of absolute values below the normal range is no denominator (sub1 and s01b: the
        // subnormal history's SMAPE, 14/27, leaves out the two places where it is 0.75 * 2^-1022).
        let smape = (start..y.len()).fold(0.0, |sum, j| {
            let denominator =
                crate::ported::real_policy::excel_underflow_to_zero(stored(y[j].abs() + self.predictions[j].abs())) / 2.0;
            sum + if denominator == 0.0 {
                0.0
            } else {
                self.errors[j].abs() / denominator
            }
        }) / count as f64;
        let prefix = if start == 0 { y.len() } else { start };
        let scale = y[..prefix]
            .windows(2)
            .fold(0.0, |sum, v| stored(sum + stored(v[1] - v[0]).abs()))
            / (prefix - 1) as f64;
        [
            if scale == 0.0 {
                0.0
            } else {
                crate::ported::excel_numeric::excel_x87_div(mae, scale)
            },
            smape,
            mae,
            rmse,
        ]
    }
}

/// The nonseasonal fit.
fn nonseasonal_fit(
    site: &Site<'_>,
    y: &[f64],
    output: Output,
    statistic: f64,
    horizon: f64,
    confidence: f64,
) -> Step<CalcValue> {
    // Gamma does not require the unidentified initial states. Fresh short and
    // rounded-constant selections retain the same two epsilon seasonal states.
    if output == Output::Statistic && statistic == 3.0 {
        return site.number(f64::EPSILON);
    }
    if output == Output::Seasonality {
        return site.number(0.0);
    }
    // Outside the exact short-history region, the private initial regression's
    // rounding remains unidentified. Every refusal remains a counted failure.
    // The binary64 regression and seven-point extension reproduce Excel on the
    // recorded short histories (199 of 204 cells; the other five are 1-3 ulp).
    let extended;
    let search_history = if y.len() < 7 {
        extended = extended_history(y);
        &extended[..]
    } else {
        y
    };
    let start = search_history.len() - search_window(search_history.len(), 1);
    let validation = (start != 0).then_some(start);
    let mut best = f64::INFINITY;
    let mut chosen = PARAMETERS[0];
    for &(alpha, beta) in PARAMETERS {
        // The stopping bound is the best score stored at one tenth
        // scale and converted back to squared-error units. A tied
        // prefix survives unless the round trip lowered the bound.
        // Excel 16.0.20625, fb1 ets10l: the same rounding selects
        // alpha across all 441 scale perturbations of nine histories,
        // including lengths 7 through 10. Dividing by length does not.
        // Below the normal range the stored bound is 0, and no later candidate whose squared
        // errors are not all 0 passes it (sweep280 stats r11 sub1: the history scaled by 2^513,
        // whose first sum of squares is about 2^-1020.4, keeps alpha 0.9; by 2^516 it finds 0.25).
        let limit = crate::ported::real_policy::excel_underflow_to_zero(
            crate::ported::real_policy::excel_underflow_to_zero(best * 0.1) / 0.1,
        );
        let score = Model::run(search_history, alpha, beta, validation).squared_errors_until(0, limit);
        if score < best {
            best = score;
            chosen = (alpha, beta);
        }
    }
    let (alpha, mut beta) = chosen;
    let mut model = Model::run(y, alpha, beta, None);
    let squared_errors = model.squared_errors(0);
    let statistics = model.statistics(y, 1);
    model.finish(y, &mut beta);
    // A flat fit with no innovations forecasts from the last observation: no trend and no
    // stored squared error (a subnormal history's are 0, see Model::run_initialized).
    // These can differ when a subtraction overflowed (e.g. [MAX, -MAX]).
    if model.trend == 0.0 && squared_errors == 0.0 {
        model.level = *y.last().unwrap();
    }
    match output {
        Output::Forecast => {
            // A target inside the history extrapolates the final state
            // backwards (Touchstone, eng21): the same formula with h < 0.
            let phase = season_phase(y.len(), horizon, 2);
            // Frozen midpoint discriminators (dc-ymjf.2.148, Excel 16.0.20527.20196)
            // separate stored x87 PC64 multiply (20/20 vs 0/20 binary64 `*` and 0/20
            // unspilled 80-bit) and stored x87 PC64 level addition (16/16 vs 0/16 binary64 `+`)
            // before adding the seasonal term.
            use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul};
            let increment = stored(excel_x87_mul(horizon, model.trend));
            let level = stored(excel_x87_add(model.level, increment));
            let value = stored(excel_x87_add(level, model.seasons[phase]));
            // This level is an interpolation endpoint. It can be
            // subnormal even for normal observations (10, -1e-307).
            // Preserve it until the final forecast passes through
            // cancellation_zero and the worksheet number rule.
            out_with_subnormal(site, Ok(value))
        }
        Output::Statistic => finite(site, match statistic as u8 {
            1 => alpha,
            2 => beta,
            3 => f64::EPSILON,
            4..=7 => statistics[statistic as usize - 4],
            _ => unreachable!(),
        }),
        Output::Confidence => confidence_interval(
            site,
            squared_errors / y.len() as f64,
            alpha,
            beta,
            f64::EPSILON,
            2,
            horizon,
            confidence,
        ),
        Output::Seasonality => unreachable!(),
    }
}

/// The seasonal phase of an integer horizon from the last observation; negative
/// horizons (targets inside the history) count backwards.
/// The season of the forecast `horizon` steps past the last of `n` points. The horizon counts
/// as a signed 32-bit integer here and stops at 2^31 - 1: a fractional horizon just below 2^31
/// interpolates to a forecast at 2^31 whose trend is 2^31 steps on and whose season is that of
/// 2^31 - 1 (sweep280 stats r10, Excel 16.0.20625: hz1 period 3, hz2 periods 2, 3 and 5).
fn season_phase(n: usize, horizon: f64, period: usize) -> usize {
    let steps = horizon.smaller(i32::MAX as f64) as i64;
    ((n as i64 - 1) + steps).rem_euclid(period as i64) as usize
}

/// Excel's closed-form class-1 additive-error variance factor at integer
/// horizon `h` (32-bit wrapped `2h-1`, so that from h = 2^30 + 1 on it is negative).
fn horizon_variance(h: f64, alpha: f64, beta: f64, gamma: f64, period: usize) -> f64 {
    let k = ((h - 1.0) / period as f64).floor();
    let p = period as f64;
    let twice_h_minus_one = (h as i32).wrapping_mul(2).wrapping_sub(1) as f64;
    let variance = 1.0
        + (h - 1.0)
            * ((h * alpha * beta + h * twice_h_minus_one * beta * beta / 6.0) + alpha * alpha);
    let seasonal_variance = gamma * k * ((2.0 * alpha + gamma) + p * beta * (k + 1.0));
    crate::ported::excel_numeric::excel_x87_add(variance, seasonal_variance)
}

/// Publish a FORECAST.ETS.CONFINT value at integer or fractional horizon `h`.
/// Fractional horizons linearly interpolate the forecast error variance
/// `mse * horizon_variance(...)` between floor(h) (zero at 0) and floor(h) + 1
/// before taking sqrt and the PC64-stored product with `z`. A negative variance is 0 once
/// interpolated, not at either end (Excel 16.0.20625, sweep280 stats r11 s01b, the six-point
/// history 10, 12, 15, 14, 18, 21: at 2^30 + 1 steps the interval is 0, at 2^30 + 0.25 steps
/// 28525145129.96561, about the square root of half the variance at 2^30, at 2^30 + 0.5
/// 2752820.7084275507 and at 2^30 + 0.75 0).
#[allow(clippy::too_many_arguments)]
fn confidence_interval(
    site: &Site<'_>,
    mse: f64,
    alpha: f64,
    beta: f64,
    gamma: f64,
    period: usize,
    horizon: f64,
    confidence: f64,
) -> Step<CalcValue> {
    let forecast_variance = (if horizon.fract() == 0.0 {
        mse * horizon_variance(horizon, alpha, beta, gamma, period)
    } else {
        let lower = horizon.floor();
        let fraction = horizon - lower;
        let high = mse * horizon_variance(lower + 1.0, alpha, beta, gamma, period);
        if lower == 0.0 {
            high * fraction
        } else {
            let low = mse * horizon_variance(lower, alpha, beta, gamma, period);
            low + (high - low) * fraction
        }
    }).larger(0.0);
    // The quantile's probability is the stored x87 complement the zero-interval check uses, not
    // (1 + c) / 2 (lane cbn1: a recorded two-point row at confidence 0.2248 was 6 ulp off;
    // CONFINT bank +1/-0, recorded differences 74 -> 72).
    let probability = crate::ported::excel_numeric::excel_x87_sub(
        1.0,
        crate::ported::excel_numeric::excel_x87_sub(1.0, confidence) / 2.0,
    );
    // Valid confidence immediately below one rounds this probability
    // to one. Sixteen fresh selections identify the internal fallback.
    let z = if probability == 1.0 {
        1.0
    } else {
        crate::ported::normal_log_family::norm_s_inv_kernel(probability).map_err(Exit::Error)?
    };
    // Both the root and the product are stored from PC64 (dc-j9k.61 and R40).
    use crate::ported::excel_numeric::{excel_sqrt_staged, excel_x87_mul};
    finite(site, excel_x87_mul(z, excel_sqrt_staged(stored(forecast_variance))))
}

/// A calculated result: a non-finite one is Excel's overflow error, one below the normal range is
/// kept (Excel 16.0.20625, sweep280 stats r11 s01 and s01b: over the subnormal history
/// 0.25, 0.5, 0.75, 0.5, 0.75, 0.875 times 2^-1022 at times 1..6, FORECAST.ETS at 0.5, 3, 6.5, 7
/// and 8 is 0.875 * 2^-1022, 0x000e000000000000).
fn finite(site: &Site<'_>, value: f64) -> Step<CalcValue> {
    if value.is_finite() {
        out_with_subnormal(site, Ok(value))
    } else {
        fail(WorksheetErrorCode::Num)
    }
}

// ---------------------------------------------------------------------------
// General AAA path (dc-2u2g). Histories outside the measured exact regions
// above are calculated here rather than refused. Its shape is Excel 2016's
// additive ETS as measured through Touchstone (eng21, 2026-11-17):
// - parameters come from a finite candidate set, not a continuous optimiser:
//   every (alpha, beta, gamma) Excel reported for 400 random seasonal
//   histories is one of SEASONAL_PARAMETERS (nonseasonal: PARAMETERS);
// - the automatic period follows the strongest DFT bin of the least-squares
//   detrended history (linear trends of any size leave it unchanged);
// - the selection objective is the shared validation-window squared error;
// - the seasonal initial states are Excel's (excel_seasonal_initial, eng23).
// Not yet identified, so these results are not always Excel's bits: the
// detector's acceptance rule, the parameter search where it differs from the
// candidate scan (Excel's triple in about 85% of short seasonal probes), the
// arithmetic order of the initial states and the final state adjustment.
// ---------------------------------------------------------------------------

/// The (alpha, beta, gamma) candidates Excel 20527's seasonal search ends on:
/// every triple Excel reported for 16,020 probe histories (eng21 probe_triples,
/// eng21-23 initial-state probes) except the six that only its trend reset
/// produces (a candidate with beta 0.001 in place of its own beta; see
/// seasonal_general). The search visits them by gamma, then beta, from the smallest, and alpha
/// from the largest, as the nonseasonal list runs by beta and then alpha from the largest; a
/// candidate replaces the one kept only with a smaller score. Its first, (0.751, 0.001, 0.001),
/// is what a history every candidate fits without an error keeps (Excel 16.0.20625, sweep280
/// stats r9 ets8), and the five-point list SHORT_TWO_PARAMETERS runs in the same order. Exact
/// periodic histories tie whole groups of candidates on the rounding residue of their fit; the
/// first of the group is Excel's (r10 ord1, 36 histories of 15 to 73 points and seasons 3 to 12,
/// found it among all 48 orders by the three gains; ord2, 36 fresh histories where it chooses
/// unlike the earlier ascending list or one read from the largest alpha: 108 of 108).
const SEASONAL_PARAMETERS: &[(f64, f64, f64)] = &[
    (0.751, 0.001, 0.001),
    (0.501, 0.001, 0.001),
    (0.251, 0.001, 0.001),
    (0.126, 0.001, 0.001),
    (0.998, 0.099, 0.001),
    (0.126, 0.125, 0.001),
    (0.998, 0.249, 0.001),
    (0.5, 0.25, 0.001),
    (0.251, 0.25, 0.001),
    (0.998, 0.499, 0.001),
    (0.501, 0.5, 0.001),
    (0.998, 0.749, 0.001),
    (0.751, 0.75, 0.001),
    (0.998, 0.899, 0.001),
    (0.833333, 0.0833333, 0.0833333),
    (0.166667, 0.0833333, 0.0833333),
    (0.833333, 0.75, 0.0833333),
    (0.9, 0.001, 0.099),
    (0.9, 0.899, 0.099),
    (0.002, 0.001, 0.125),
    (0.666667, 0.166667, 0.166667),
    (0.333333, 0.166667, 0.166667),
    (0.666667, 0.5, 0.166667),
    (0.75, 0.001, 0.249),
    (0.75, 0.749, 0.249),
    (0.251, 0.001, 0.25),
    (0.002, 0.001, 0.25),
    (0.5, 0.25, 0.25),
    (0.251, 0.25, 0.25),
    (0.5, 0.001, 0.499),
    (0.5, 0.499, 0.499),
    (0.002, 0.001, 0.5),
    (0.333333, 0.166667, 0.5),
    (0.25, 0.001, 0.749),
    (0.25, 0.249, 0.749),
    (0.002, 0.001, 0.75),
    (0.166667, 0.0833333, 0.75),
    (0.1, 0.001, 0.899),
];

/// Least-squares residuals of the history against its position x = 1..n, from raw moment sums
/// as [`regression_slope`] forms them: slope b = (n Sxy - Sx Sy) / (n Sxx - Sx^2), intercept
/// a = Sy/n - b (Sx/n), residual y - (a + b x). (Lane cbn1, dc-9ikqp: on exact ties the period
/// turns on the sign of a slope that is zero in exact arithmetic; at 333 pairs of Excel's own
/// switches in one gradient family this form puts the zero between the pair 292 times, the centred
/// form 32. SEASONALITY bank 33,441 -> 33,527, +107/-21, every loss a gradient-walk row on an
/// exact boundary.)
fn detrended(y: &[f64]) -> Vec<f64> {
    let n = y.len() as f64;
    let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
    for (i, &v) in y.iter().enumerate() {
        let x = (i + 1) as f64;
        sx += x;
        sy += v;
        sxx += x * x;
        sxy += x * v;
    }
    let denominator = n * sxx - sx * sx;
    let slope = if denominator == 0.0 { 0.0 } else { (n * sxy - sx * sy) / denominator };
    let intercept = sy / n - slope * (sx / n);
    y.iter()
        .enumerate()
        .map(|(i, &v)| v - (intercept + slope * (i + 1) as f64))
        .collect()
}

/// Fundamental harmonic amplitude on the trailing whole cycles of the raw series `y`.
/// Excel 20625's near ties distinguish the unwrapped angles, the separately
/// rounded phase products and the normalization after the magnitude is formed.
fn fundamental_amplitude(y: &[f64], period: usize) -> f64 {
    let m = (y.len() / period) * period;
    let seg = &y[y.len() - m..];
    let (mut re, mut im) = (0.0, 0.0);
    for (t, &v) in seg.iter().enumerate() {
        let angle = 2.0 * std::f64::consts::PI * t as f64 / period as f64;
        re += excel_x87_mul(v, excel_cos(angle));
        im += excel_x87_mul(v, excel_sin(angle));
    }
    spectral_power(re, im).sqrt() / m as f64
}

fn argmax_slice(u: &[f64], lo: usize, hi: usize) -> usize {
    let mut best_i = lo;
    let mut best_v = u[lo];
    for (offset, &v) in u[lo + 1..=hi].iter().enumerate() {
        if v > best_v {
            best_v = v;
            best_i = lo + 1 + offset;
        }
    }
    best_i
}

fn push_unique(cands: &mut Vec<usize>, p: usize) {
    if !cands.contains(&p) {
        cands.push(p);
    }
}

// The spectral calculation stores each product separately. Both an overflow
// and a subnormal product contribute zero (dc-uekq2, Excel 20625).
fn spectral_store(value: f64) -> f64 {
    if value.is_normal() { value } else { 0.0 }
}

fn spectral_power(re: f64, im: f64) -> f64 {
    stored(spectral_store(re * re) + spectral_store(im * im))
}

/// The power of each whole number of cycles from 1 to n/2 in the residuals, their ends weighted by
/// a cosine over a tenth of the history. Index 0 is unused.
fn periodogram(residuals: &[f64]) -> Vec<f64> {
    let n = residuals.len();
    let ends = n / 10;
    let mut tapered: Vec<f64> = residuals
        .iter()
        .enumerate()
        .map(|(t, &v)| {
            let from_end = t.min(n - 1 - t);
            if from_end < ends {
                v * 0.5 * (1.0 - excel_cos(std::f64::consts::PI * (from_end as f64 + 0.5) / ends as f64))
            } else {
                v
            }
        })
        .collect();
    let mean = tapered.iter().sum::<f64>() / n as f64;
    for v in &mut tapered {
        *v -= mean;
    }
    let mut power = vec![0.0; n / 2 + 1];
    for (cycles, slot) in power.iter_mut().enumerate().skip(1) {
        let (mut re, mut im) = (0.0, 0.0);
        for (t, &v) in tapered.iter().enumerate() {
            let angle = 2.0 * std::f64::consts::PI * ((cycles * t) % n) as f64 / n as f64;
            re += v * excel_cos(angle);
            im += v * excel_sin(angle);
        }
        *slot = re * re + im * im;
    }
    power
}

/// The least-squares line through values at the given places: its slope and mean squared error.
fn line_fit(places: &[usize], values: &[f64]) -> (f64, f64) {
    let count = places.len() as f64;
    let middle = places.iter().sum::<usize>() as f64 / count;
    let mean = places.iter().map(|&i| values[i]).sum::<f64>() / count;
    let (mut sxx, mut sxy) = (0.0, 0.0);
    for &i in places {
        let x = i as f64 - middle;
        sxx += x * x;
        sxy += x * (values[i] - mean);
    }
    let slope = sxy / sxx;
    let squares: f64 = places.iter().map(|&i| (values[i] - mean - slope * (i as f64 - middle)).whole_power(2)).sum();
    (slope, squares / count)
}

/// Lags of the autocorrelation around a period: the `core` that the neighbouring frequencies span,
/// and the two lags after it that also count for the shape.
#[derive(Clone, Copy)]
struct Window {
    first: usize,
    core_end: usize,
    last: usize,
}

impl Window {
    /// The window of a period in a history of n points: one frequency either way, n/k +- 1.
    fn around(period: usize, n: usize) -> Self {
        let nearest = |a: usize, b: usize| (2 * a + b) / (2 * b);
        let core_end = nearest(n * period, n - period) - 1;
        Self { first: (nearest(n * period, n + period) - 1).max(1), core_end, last: (core_end + 2).min(n - 1) }
    }

    /// Two lines of three lags or more, sharing one.
    fn holds_two_lines(self) -> bool {
        self.last >= self.first + 4
    }

    /// Whether the correlation rises to a crest and falls from it here: of the two lines through
    /// the window with the least error, the first is steeper than the lags just outside the core
    /// run and the second less steep.
    fn is_hill(self, correlation: &[f64]) -> bool {
        if !self.holds_two_lines() {
            return false;
        }
        let lags: Vec<usize> = (self.first..=self.last).collect();
        let mut best = (f64::INFINITY, 0.0, 0.0);
        for turn in 2..lags.len() - 2 {
            let (rise, before) = line_fit(&lags[..=turn], correlation);
            let (fall, after) = line_fit(&lags[turn..], correlation);
            if before + after < best.0 {
                best = (before + after, rise, fall);
            }
        }
        let start = self.first.saturating_sub(3).max(2);
        let outside: Vec<usize> = (start..self.first)
            .chain((self.core_end + 1..correlation.len()).take(3))
            .collect();
        let level = if start < self.first && outside.len() > 1 { line_fit(&outside, correlation).0 } else { 0.0 };
        best.1 > level && level > best.2
    }
}

/// The automatic period of FORECAST.ETS.SEASONALITY and of a seasonality of 1, 0 for none.
///
/// The published AUTOPERIOD method (Vlachos, Yu and Castelli, 2005) on the history less its trend: the
/// spectrum suggests periods, and the autocorrelation confirms those it has a hill at. Excel
/// publishes no method. The windows, the cutoffs and the choice among periods are read from its
/// answers (dc-9ikqp, dc-j9k), and dc-mdn6p.12 has what they leave unexplained: histories built on a
/// tie between two periods, which a last bit decides.
fn detect_period(y: &[f64]) -> usize {
    const LEAST_CORRELATION: f64 = 0.45;
    /// The longest period whose hill is too short to confirm it by itself.
    const SHORT: usize = 5;
    let n = y.len();
    let last_lag = 2 * n / 5;
    if last_lag < 2 {
        return 0;
    }
    let mut residuals = detrended(y);
    let mean = residuals.iter().sum::<f64>() / n as f64;
    // Only ratios matter below, so the largest residual is the unit: no square leaves the range.
    let largest = residuals.iter().fold(0.0_f64, |largest, v| largest.larger((v - mean).abs()));
    if !largest.is_normal() {
        return 0;
    }
    for v in &mut residuals {
        *v = (*v - mean) / largest;
    }

    let power = periodogram(&residuals);
    let bins = n / 2;
    let top = argmax_slice(&power, 1, bins);
    // The nearest whole number of points in its cycle, a half down.
    let top_period = (2 * n - top).div_ceil(2 * top);
    let second = (1..=bins).filter(|&k| k != top).map(|k| power[k]).fold(0.0, f64::larger);
    // A short period stands out from the spectrum when it has about twice the power of any other,
    // a long one when it is 2.5 standard deviations above the mean.
    let dominant = second > 0.0
        && (2..=last_lag.min(SHORT)).contains(&top_period)
        && power[top] * n as f64 >= second * (2 * n - 3) as f64;
    if n <= 10 {
        return if dominant { top_period } else { 0 };
    }
    let mean_power = power[1..].iter().sum::<f64>() / bins as f64;
    let squares = power[1..].iter().map(|p| p * p).sum::<f64>();
    let deviation = (squares / (bins - 1) as f64 - mean_power * mean_power).larger(0.0).sqrt();
    let outlier = (SHORT + 1..=last_lag).contains(&top_period) && power[top] - mean_power > 2.5 * deviation;
    let spectral_period = if dominant || outlier { top_period } else { 0 };

    // The mean product of points a lag apart, over the mean square.
    let energy: f64 = residuals.iter().map(|v| v * v).sum();
    let correlation: Vec<f64> = (0..n)
        .map(|lag| {
            let products: f64 = residuals.iter().zip(&residuals[lag..]).map(|(a, b)| a * b).sum();
            products / energy * n as f64 / (n - lag) as f64
        })
        .collect();
    let crest_in = |first: usize, last: usize| argmax_slice(&correlation, first, last);
    let falls_beyond = |lag: usize| lag + 2 < n && correlation[lag + 1] > correlation[lag + 2];
    let is_crest = |lag: usize| lag + 1 < n && correlation[lag] > correlation[lag - 1] && correlation[lag] > correlation[lag + 1];
    // The power of the frequency nearest to one cycle a lag.
    let own_power = |lag: usize| {
        let below = n / lag;
        let distance = |k: usize| (1.0 / lag as f64 - k as f64 / n as f64).abs();
        power[if below < bins && distance(below + 1) < distance(below) { below + 1 } else { below }]
    };

    // The frequencies of at least the mean power, with their periods.
    let suggested: Vec<(usize, usize)> = (2..=bins)
        .filter(|&k| power[k] >= mean_power)
        .map(|k| (k, (2 * n + k) / (2 * k)))
        .filter(|(_, period)| (3..=last_lag).contains(period))
        .collect();
    // A long period needs one of the three strongest of them, or one with four times the power of
    // its neighbours.
    let mut ranked: Vec<f64> = suggested.iter().filter(|(_, period)| *period > 3).map(|&(k, _)| power[k]).collect();
    ranked.sort_by(|a, b| b.total_cmp(a));
    let third = ranked.get(2).copied().unwrap_or(0.0);
    let is_strong = |k: usize| power[k] >= third || power[k] > 4.0 * power[k - 1].larger(power.get(k + 1).copied().unwrap_or(0.0));

    let mut seasons: Vec<usize> = Vec::new();
    let mut spans_three = None;
    for (k, period) in suggested {
        let window = Window::around(period, n);
        let Window { first, core_end, last } = window;
        if period > 3 && first <= 3 {
            spans_three = Some(last);
        }
        let core_crest = crest_in(first, core_end.max(period).min(n - 1));
        let crest = crest_in(first, last);
        let hill = if !window.holds_two_lines() {
            // Too few lags: the five around the crest are tested instead, for a short one.
            let crest = if period == 3 { 3 } else { core_crest };
            let around = Window { first: crest.saturating_sub(2), core_end: crest + 2, last: crest + 2 };
            (crest <= SHORT && crest + 2 < n && around.is_hill(&correlation)).then_some(crest)
        } else if window.is_hill(&correlation) {
            // The lags added for the shape hold the season of a period of 4 only where no lag up to 4
            // correlates enough (203 fresh histories, functions-ets-four-point-window).
            let past_core = period == 4 && correlation[core_crest] <= LEAST_CORRELATION;
            Some(if period <= 4 && !past_core { core_crest } else { crest })
        } else {
            // A short period's hill may lie before the lags added for the shape.
            let shorter = Window { core_end: core_end - 1, last: last - 1, ..window };
            let core = Window { core_end: core_end - 2, last: core_end, ..window };
            (period <= SHORT
                && matches!(crest, 4 | 5)
                && crest < last
                && is_crest(crest)
                && (!shorter.holds_two_lines() || shorter.is_hill(&correlation) || core.is_hill(&correlation)))
            .then_some(crest)
        };
        if let Some(lag) = hill {
            if !(3..=last_lag).contains(&lag) || correlation[lag] <= LEAST_CORRELATION || correlation[lag] <= correlation[lag - 1] {
                continue;
            }
            if lag > SHORT {
                if !is_strong(k) || lag == last || lag == first {
                    continue;
                }
            } else {
                // A short hill counts where the correlation goes on falling after it, or where two
                // periods on there is another.
                let falls = match lag {
                    4 => falls_beyond(4),
                    5 => is_crest(5) && line_fit(&[6, 7, 8, 9], &correlation).0 < 0.0,
                    _ => false,
                };
                let repeats = || {
                    let reach = if lag == 3 { spans_three.unwrap_or(last).max(last) } else { last };
                    let (from, to) = ((2 * first).max(lag + 2), (2 * reach).min(n - 1));
                    if first < 2 || 2 * last >= n || (lag > 3 && lag < period) || from > to {
                        return false;
                    }
                    let second = crest_in(from, to);
                    second / 2 == lag && falls_beyond(second)
                };
                if !(falls || repeats()) || (lag == 3 && spans_three.is_none()) {
                    continue;
                }
            }
            push_unique(&mut seasons, lag);
        } else if is_strong(k) && 2 * last < n {
            // No hill at the period: one at twice its lags has its crest at two periods. In a history
            // with a sharp pattern the correlation crests at one lag alone, too narrow for a hill.
            let twice = Window { first: 2 * first, core_end: 2 * last - 2, last: 2 * last };
            if !twice.is_hill(&correlation) {
                continue;
            }
            let crest = crest_in(twice.first, twice.last);
            let half = crest / 2;
            // That crest stands above the two lags before it and the one after, and for a short period
            // the correlation goes on falling.
            if (4..=last_lag).contains(&half)
                && half != last
                && correlation[half] > LEAST_CORRELATION
                && is_crest(crest)
                && correlation[crest] > correlation[crest - 2]
                && (half > SHORT || falls_beyond(crest))
            {
                push_unique(&mut seasons, half);
            }
        }
    }

    // Of the long periods, from the shortest up, the better correlated of two is kept unless the
    // other has more than twice its power.
    let mut long: Vec<usize> = seasons.iter().copied().filter(|&season| season > SHORT).collect();
    long.sort_unstable();
    let long_season = long.into_iter().reduce(|kept, next| {
        let (power, next_power) = (own_power(kept), own_power(next));
        let stays = if correlation[next] > correlation[kept] { power > 2.0 * next_power } else { next_power <= 2.0 * power };
        if stays { kept } else { next }
    });
    if let Some(season) = long_season {
        // A period of 4 or 5 competes with it as two long ones do, one of 3 by its power alone. The
        // spectrum's own period also wins with more than twice its power, if it is not the only hill
        // or if it is two cycles of the spectrum's period, whose half falls between two lags.
        let halves = [season / 2, season.div_ceil(2)];
        let is_double = season % 2 == 1
            && halves.contains(&top_period)
            && halves.iter().all(|&half| correlation[half] >= LEAST_CORRELATION);
        let gives_way = |power: f64| (seasons.len() > 1 || is_double) && power > 2.0 * own_power(season);
        if dominant && gives_way(power[top]) {
            return top_period;
        }
        let loses_to = |short: usize| {
            let (power, short_power) = (own_power(season), own_power(short));
            short_power > 2.0 * power
                || (short > 3 && correlation[short] > correlation[season] && power <= 2.0 * short_power)
        };
        if !seasons.iter().any(|&short| short <= SHORT && loses_to(short)) {
            return season;
        }
    }
    // The short periods and the spectrum's own compete by the size of their swing.
    seasons.retain(|&season| season <= SHORT);
    if spectral_period != 0 {
        push_unique(&mut seasons, spectral_period);
    }
    seasons
        .into_iter()
        .map(|season| (season, fundamental_amplitude(y, season)))
        .reduce(|best, next| if next.1 > best.1 { next } else { best })
        .map_or(0, |(season, _)| season)
}

/// The five candidates Excel 20527 selects among for period two on five
/// observations: all 655 recorded five-point selections (bank5, eng21) and
/// 120 live Touchstone five-point probes (ig1, dc-iuwct.54). Six- and
/// seven-point period-two histories search the full `SEASONAL_PARAMETERS` grid.
const SHORT_TWO_PARAMETERS: &[(f64, f64, f64)] = &[
    (0.751, 0.001, 0.001),
    (0.501, 0.001, 0.001),
    (0.251, 0.001, 0.001),
    (0.126, 0.001, 0.001),
    (0.002, 0.001, 0.125),
];

/// Excel's seasonal initial states for any history of at least two cycles
/// (eng23 rational tables; cb4/nx3 bit-exact arithmetic):
/// - a history shorter than N0 = ceil(3.5 p) is first extended to N0 points:
///   e_j = y_(j mod p) + (j - j mod p) tau, with tau the mean over the phases of
///   each phase's 1-indexed raw-moment least-squares slope, divided again by p
///   to convert from cycles to observations (dc-j9k.817);
/// - over the working length m = min(len, 5p), a subtract-first 2p-point
///   sliding moving average T_t (t = 0..m-2p) detrends e_(t + pivot) where
///   pivot = p/2 - 1; each phase's raw index is the mean of e_pos - T_t;
/// - the raw indices are centred by their mean c, shifting initial level
///   (y_0 - raw_0) + c and seasons_q = raw_q - c;
/// - the initial trend is the least-squares slope of the deseasonalised
///   (extended) history e_j - seasons_(j mod p).
/// Every sum, difference and product here is stored as the fit stores one, past the range as 0
/// ([`stored`]; Excel 16.0.20625, sweep280 stats r11 s01 and s01b: over 9E+307 and -9E+307 in
/// turn at times 1 to 6, `=FORECAST.ETS(6.5,...,B1:B6,2)` is -2.703446072460288e307 and
/// `=FORECAST.ETS(7,...,B1:B6,2)` 1.8104971146117115e307, where the overflowing moving sums
/// and level kept as infinities gave -5.386182847145855e307 and -5.363120846681855e307).
/// Returns the initial states and the (extended) history.
fn excel_seasonal_initial(y: &[f64], period: usize) -> (Initial, Vec<f64>) {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_sub};
    let add = |a, b| stored(excel_x87_add(a, b));
    let sub = |a, b| stored(excel_x87_sub(a, b));
    let p = period;
    let start = (7 * p).div_ceil(2);
    let mut e = y.to_vec();
    if y.len() < start {
        let n = y.len();
        let mut tau = 0.0;
        // A phase with one observation (a seasonality above half the history) adds slope 0
        // (lane cbn1: seasonality 7 on twelve points, re-asked fuzz rows).
        for q in 0..p {
            let phase: Vec<f64> = (q..n).step_by(p).map(|i| y[i]).collect();
            if phase.len() > 1 {
                tau = stored(tau + regression_slope(&phase));
            }
        }
        tau /= p as f64;
        tau /= p as f64;
        for j in n..start {
            e.push(stored(y[j % p] + stored((j - j % p) as f64 * tau)));
        }
    }
    let m = e.len().min(5 * p);
    let w = 2 * p;
    let len = m - w;
    let pivot = p / 2 - 1;
    let mut sum = 0.0;
    for &v in &e[..w] {
        sum = stored(sum + v);
    }
    let mut trend = Vec::with_capacity(len);
    trend.push(sum / w as f64);
    for t in 1..len {
        sum = stored(stored(sum - e[t - 1]) + e[t + w - 1]);
        trend.push(sum / w as f64);
    }
    let mut phase_sum = vec![0.0; p];
    let mut phase_cnt = vec![0usize; p];
    // Store the sum with the observation before subtracting its moving
    // average. Rounding e - tr first, or keeping the difference in a
    // register, changes the phase whenever the larger sum drops low bits.
    // Excel 16.0.20625, dc-mw0yz, fb1 phase10a: periods six and seven on
    // twelve observations separate these orders in STAT and CONFINT.
    for (t, &tr) in trend.iter().enumerate() {
        let pos = t + pivot;
        let q = pos % p;
        phase_sum[q] = sub(add(phase_sum[q], e[pos]), tr);
        phase_cnt[q] += 1;
    }
    let mut raw = Vec::with_capacity(p);
    for q in 0..p {
        let mean = phase_sum[q] / phase_cnt[q] as f64;
        raw.push(mean);
    }
    // Before observation zero, the most recent phase is p - 1.
    let center = seasonal_center(&raw, 0);
    let seasons: Vec<f64> = raw.iter().map(|&v| stored(v - center)).collect();
    let adjusted: Vec<f64> = e.iter().enumerate().map(|(j, &v)| stored(v - seasons[j % p])).collect();
    let level = stored(stored(y[0] - raw[0]) + center);
    let initial = Initial { level, trend: regression_slope(&adjusted), seasons, period, gamma: 0.0 };
    (initial, e)
}

/// Average the previous cycle from the most recent observation backwards.
/// Phase slots stay in their original order as the model advances. At the
/// end of a partial cycle the newest slot is (observations - 1) mod p.
/// The order affects rounding for periods above two (dc-mw0yz).
fn seasonal_center(seasons: &[f64], observations: usize) -> f64 {
    let next = observations % seasons.len();
    let (recent, earlier) = seasons.split_at(next);
    recent.iter().rev().chain(earlier.iter().rev()).sum::<f64>() / seasons.len() as f64
}

fn seasonal_general(
    site: &Site<'_>,
    y: &[f64],
    period: usize,
    output: Output,
    statistic: f64,
    horizon: f64,
    confidence: f64,
) -> Step<CalcValue> {
    if output == Output::Seasonality {
        return site.number(period as f64);
    }
    let short = period == 2 && y.len() == 5;
    // Below N0 the parameter search runs on the extension (eng23 probe_short:
    // Excel's triple in 447 of 520 short histories, 220 when searching the history).
    let (initial, search_history) = excel_seasonal_initial(y, period);
    let candidates = if short { SHORT_TWO_PARAMETERS } else { SEASONAL_PARAMETERS };
    // With the reset below and these candidates, search_window reproduces
    // Excel's triple for every one of 16,020 short and 687 longer probe
    // histories (eng23 wingrid3; eng21's list with STAT's ten-point tail and no
    // reset: 13,237 and, of eng21's 400, 218).
    let searched = search_history.len();
    let start = searched - search_window(searched, period);
    let validation = (start != 0).then_some(start);
    let run_on = |history: &[f64], (alpha, beta, gamma): (f64, f64, f64), validation: Option<usize>| {
        let initial = Initial { gamma, seasons: initial.seasons.clone(), ..initial };
        Model::run_initialized(history, alpha, beta, validation, initial)
    };
    let run = |candidate, validation| run_on(y, candidate, validation);
    let mut best = f64::INFINITY;
    let mut chosen = candidates[0];
    for &candidate in candidates {
        let score = run_on(&search_history, candidate, validation).seasonal_score();
        if score < best {
            best = score;
            chosen = candidate;
        }
    }
    let (alpha, mut beta, gamma) = chosen;
    let mut model = run(chosen, None);
    // An unstable final trend restarts from the last observation with the
    // starting trend, and Excel then reports beta 0.001 (22 of 23 eng21
    // probe_fc forecasts that Excel's reported triple did not reproduce).
    if model.trend_unstable(y) {
        model.level = *y.last().unwrap() - model.seasons[(y.len() - 1) % period];
        model.trend = initial.trend;
        beta = 0.001;
    }
    let center = seasonal_center(&model.seasons, y.len());
    model.level += center;
    for season in &mut model.seasons {
        *season -= center;
    }
    match output {
        Output::Statistic => {
            let statistics = model.statistics(y, period);
            finite(site, match statistic as u8 {
                1 => alpha,
                2 => beta,
                3 => gamma,
                4..=7 => statistics[statistic as usize - 4],
                _ => unreachable!(),
            })
        }
        Output::Forecast => {
            let phase = season_phase(y.len(), horizon, period);
            // Frozen p=2 midpoint discriminators (dc-ymjf.2.148, 10/10 vs 0/10 binary64 `*`)
            // confirm the same stored x87 PC64 multiply + level addition as nonseasonal_fit.
            use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul};
            finite(
                site,
                excel_x87_add(
                    excel_x87_add(model.level, excel_x87_mul(horizon, model.trend)),
                    model.seasons[phase],
                ),
            )
        }
        Output::Confidence => confidence_interval(
            site,
            model.squared_errors(0) / y.len() as f64,
            alpha,
            beta,
            gamma,
            period,
            horizon,
            confidence,
        ),
        Output::Seasonality => unreachable!(),
    }
}

/// Whether an explicit seasonality `season` (at least 2) is fitted seasonally on `n` prepared
/// points: when a cycle and one more point take at most 70% of them, 7n >= 10(season + 1), and
/// otherwise the nonseasonal model fits. Excel 16.0.20625 (sweep280 stats r9 ets2, ets3, ets4:
/// the smallest seasonal n is 5, 6, 8, 9, 10, 12, 13, 15, 16, 18, 19, 23, 30, 38, 45 for seasons
/// 2 to 12, 15, 20, 25, 30, on two different series; ets5, fresh: both sides of the edge for
/// seasons 13, 14, 16, 17, 18, 22, 40 and 50, and 62 on 90 points, 118 on 170 and 125 on 180,
/// where 0.7 * n in binary64 lies below the whole number, are seasonal). The nonseasonal fit
/// reports gamma 2^-52 (FORECAST.ETS.STAT 3).
fn explicit_period_is_seasonal(n: usize, season: f64) -> bool {
    7.0 * n as f64 >= 10.0 * (season + 1.0)
}

/// Route a history the measured paths refused: the automatic or explicit
/// period, then the seasonal or nonseasonal general fit.
fn general(
    site: &Site<'_>,
    y: &[f64],
    season: f64,
    output: Output,
    statistic: f64,
    horizon: f64,
    confidence: f64,
) -> Step<CalcValue> {
    let period = if season == 0.0 || y.len() <= 4 {
        0
    } else if season == 1.0 {
        detect_period(y)
    } else {
        if explicit_period_is_seasonal(y.len(), season) { season as usize } else { 0 }
    };
    if period >= 2 {
        seasonal_general(site, y, period, output, statistic, horizon, confidence)
    } else {
        nonseasonal_fit(site, y, output, statistic, horizon, confidence)
    }
}

pub(super) fn evaluate(
    site: &Site<'_>,
    args: &[CalcValue],
    sv: &mut EvalServices<'_>,
    output: Output,
) -> Step<CalcValue> {
    let offset = usize::from(matches!(output, Output::Forecast | Output::Confidence));
    // The arguments are read in order before any cell of a range: the target as a number, then
    // an error given directly as the values or the timeline, then each option as a number (one
    // left out is its default, a blank cell 0), then the counts of values and times compared
    // (#N/A), then the options' domains (#NUM!), and only then the cells. A value given directly
    // or read from one cell counts as one value, a LAMBDA too (Excel 16.0.20625, sweep280 stats
    // r11 s01 and s01b, #DIV/0! in C1, #N/A in C2, "text" in C3, B1:B6 = 1..6:
    // `=FORECAST.ETS("x",#DIV/0!,B1:B6)` is #VALUE!, `=FORECAST.ETS(5,#DIV/0!,{1;2},#N/A)` and
    // `=FORECAST.ETS(5,#DIV/0!,{1;2;3;4;5})` #DIV/0!, `=FORECAST.ETS(5,{1;2;3},{1;2},"x")` #VALUE!,
    // `=FORECAST.ETS(5,{1;2;3},{1;2},-1)` and `=FORECAST.ETS(5,C1,B1:B6)` #N/A,
    // `=FORECAST.ETS(5,A1:A6,C1)`, `=FORECAST.ETS(5,"abc",{1;2;3})`, `=FORECAST.ETS.STAT(C1,{1;2;3;4;5},9)`
    // and `=FORECAST.ETS(5,A1:A6,LAMBDA(x,x))` #N/A, `=FORECAST.ETS(5,LAMBDA(x,x),{1})` #DIV/0!,
    // `=FORECAST.ETS.STAT(C2,{1;2;3;4;5},"bad")` #VALUE!; `=FORECAST.ETS(7,A1:A6,B1:B6,,,)` and
    // `=FORECAST.ETS.CONFINT(7,A1:A6,B1:B6,,)` take the defaults, `=FORECAST.ETS.CONFINT(7,A1:A6,B1:B6,Z9)`
    // is 0 and `=FORECAST.ETS(7,A1:A6,B1:B6,1,1,Z9)` #NUM!).
    // A number past the double range is read like any other; as an option it is out of the domain, as
    // the target it lies an infinite distance away, where the forecast is the last slot's (below;
    // Excel 16.0.20625, dc-6tn5f, A1 = ROUND(8E+307*2,-308), A4 = 1/0:
    // `=FORECAST.ETS(A1,{1;2;3;4;5;6},A4,1,1,1)` and `=FORECAST.ETS(7,A4,{1;2;3;4;5;6},A1,1,1)` are
    // #N/A, one value against six, `=FORECAST.ETS(A1,{1;2;3;4;5;6},{1;2;3;4;5;6},A4,1,1)` #DIV/0!;
    // over {3;1;4;1;5;9} and {1;2;3;4;5;6}, A1 and its negative forecast what target 6 does).
    let target = if offset == 1 { Some(beyond_every_number(num_as_stored(site, args, 0)?)) } else { None };
    // Values or times left out are #VALUE!, whatever the other one is and before the options are read, an omitted value
    // a formula gives too (Excel 16.0.20729, functions-missing-arguments, 88 answers; no earlier build was asked).
    // An empty cell or an empty text in their place is one value.
    for index in [offset, offset + 1] {
        if args[index].is_missing() {
            return fail(WorksheetErrorCode::Value);
        }
        if args[index].callable_value().is_none()
            && let CoreRef::Error(code) = args[index].core_ref()
        {
            return fail(code);
        }
    }
    let option = |index: usize, default: f64| if given(args, index) { num_as_stored(site, args, index) } else { Ok(default) };
    let statistic = if output == Output::Statistic { num_as_stored(site, args, 2)? } else { 8.0 };
    let confidence = if output == Output::Confidence { option(3, 0.95)? } else { 0.0 };
    let option_start = match output {
        Output::Forecast | Output::Statistic => 3,
        Output::Confidence => 4,
        Output::Seasonality => 2,
    };
    let season = if output == Output::Seasonality { 1.0 } else { option(option_start, 1.0)? };
    let completion_at = option_start + usize::from(output != Output::Seasonality);
    let completion = option(completion_at, 1.0)?;
    let aggregation = option(completion_at + 1, 1.0)?;
    let observed = |index: usize, sv: &mut EvalServices<'_>| -> Step<Grid> {
        if args[index].callable_value().is_some() {
            // A LAMBDA is one value that is no number.
            return Ok(Grid { rows: 1, cols: 1, cells: vec![CalcValue::logical(false)], held: false });
        }
        grid(site, args, index, sv)
    };
    let history = observed(offset, sv)?;
    let timeline = observed(offset + 1, sv)?;
    if history.cells.len() != timeline.cells.len() {
        // Excel 16.0.20625 (Touchstone, dc-4w7he): unequal lengths are #N/A for every output, a
        // longer history included.
        return fail(WorksheetErrorCode::NA);
    }
    if statistic.fract() != 0.0 || !(1.0..=8.0).contains(&statistic)
        || !(0.0..1.0).contains(&confidence)
        // Bisection locates the last admitted integer period at 8784; the
        // error applies to step statistics and confidence zero as well.
        || season < 0.0 || season > 8_784.0 || season.fract() != 0.0
        || (completion != 0.0 && completion != 1.0)
        || aggregation.fract() != 0.0 || !(1.0..=7.0).contains(&aggregation)
    {
        return fail(WorksheetErrorCode::Num);
    }
    // One observation is too few whatever its cells hold: they are not read (Excel 16.0.20625, dc-6tn5f,
    // A3 = NA(), A4 = 1/0: `=FORECAST.ETS(7,A3,A3,1,1,1)`, `=FORECAST.ETS(7,A4,A3,1,1,1)` and
    // `=FORECAST.ETS(7,{#N/A},{1},1,1,1)` are #DIV/0!, with `{#N/A;1}` and `{1;2}` #N/A).
    if history.cells.len() == 1 {
        return fail(WorksheetErrorCode::Div0);
    }
    // The cells are checked in pairs, position by position in the reading order, the value before the
    // time (Excel 16.0.20625, dc-6tn5f: over `{1;#N/A}` and `{#DIV/0!;2}` the forecast is #DIV/0!, over
    // `{#N/A;1}` and the same times #N/A, as in a matrix).
    let error = history.cells.iter().zip(&timeline.cells)
        .find_map(|(value, time)| value.as_error().or_else(|| time.as_error()));
    if let Some(error) = error {
        return fail(error);
    }
    // COUNTA counts the text and logicals of the values (Excel 16.0.20625, sweep280 stats r9 ets6:
    // `=FORECAST.ETS(9,{1;"a";3;4;5;6;7;8},{1;1;2;3;4;5;6;7},0,1,3)` is 0.7729386482033315, as with
    // TRUE in place of "a").
    let (y, t) = numeric_pairs(vector(&history, aggregation == 3.0)?, vector(&timeline, false)?, completion);
    let series = prepare(y, t, completion, aggregation)?;
    let target = target.unwrap_or(series.last);
    let distance_in_steps = (target - series.last) / series.step;
    // A target an infinity of steps away, either way, forecasts at the last slot; the largest finite
    // number of steps is past the limit of the horizon below (Excel 16.0.20625).
    let infinite_forecast = output == Output::Forecast && distance_in_steps.is_infinite();
    // The first fitted slot.
    let first_horizon = -((series.values.len() - 1) as f64);
    if target < series.first && !infinite_forecast {
        // An unordered timeline forecasts within one step before its first time as a sorted one
        // does (lane cbn1: 205 recorded rows of times -24.39, 402.99, 185.14, 418.33), and further
        // before it is #NUM! as a sorted one is (all 46 such re-asked fuzz and bank rows, shuffled
        // and reversed). CONFINT rejects a target before the first timestamp even on reversed
        // and rotated timelines (dc-d53zp, Excel 16.0.20625, including half a step before).
        // Touchstone (eng21): within one step before the first timestamp the
        // forecast interpolates towards the backward extrapolation at
        // first - step; at or before that point it is NUM.
        if output != Output::Forecast {
            return fail(WorksheetErrorCode::Num);
        }
        // Excel measures prehistory from the last timestamp ((target - last)/step - first_horizon):
        // it snaps within 0.001 step of the first timestamp (along > -0.001) and refuses
        // more than 0.999 step before it (along < -0.999) (Touchstone, eng21 & ig1 dc-iuwct.54).
        // Calendar periods interpolate up to the exact boundary, as they do
        // inside the history. Only day steps snap (fb1 yr10g/yr10h).
        let calendar = series.calendar.and_then(|k| calendar_horizon(series.last, target, k));
        let along = calendar.unwrap_or(distance_in_steps) - first_horizon;
        if along <= -1.0 || (calendar.is_none() && along < -0.999) {
            return fail(WorksheetErrorCode::Num);
        }
        let fitted = |h: f64| -> Step<f64> {
            match evaluate_fitted_raw(site, &series, output, statistic, confidence, season, h)?.core_ref() {
                CoreRef::Number(v) => Ok(v),
                _ => Err(unfinished(site)),
            }
        };
        let first = fitted(first_horizon)?;
        if calendar.is_none() && along > -0.001 {
            return finite(site, cancellation_zero(&series, first));
        }
        let second = fitted(first_horizon + 1.0)?;
        let increment = crate::ported::excel_numeric::excel_x87_mul(second - first, along);
        return finite(site, cancellation_zero(&series, first + increment));
    }
    if output == Output::Confidence && target <= series.last {
        // Excel returns zero inside the last historical
        // interval and #NUM! within a thousandth of a step of either end: zero exactly when
        // -0.999 <= (target - last) / step < -0.001 in binary64 (Excel 16.0.20625, fc7, dc-fvnal:
        // bisected to the adjacent target on timelines of step 1, 3, 7 and 0.1; exactly -0.001 snaps
        // to the last time and is #NUM!, lane cbn1 run 7: 69 rows of fuzz seed 20261217). However many
        // observations (fc6, dc-j9k.684: 2- and 3-point histories answer zero as 4-point ones do;
        // sweep280 stats r9 ets1: 19, 20, 21, 22, 25, 30 and 50 points at a quarter and half a step),
        // whatever the seasonality (fzd1, dc-j9k.785: 120 rows, 4 to 12 points, seasonality 0 to 6)
        // and whatever the order the timeline is given in (dc-j9k.786: 80 rows over descending and
        // shuffled timelines answer as the sorted one does). Uneven timelines and timelines whose
        // last points share a slot do the same, measured from the last slot's first time (lane
        // cbn1: 34 recorded rows such as times 0, 100, 200, 220 at target 199 are zero in Excel).
        let along = match series.calendar.and_then(|k| calendar_horizon(series.last, target, k)) {
            Some(h) => h,
            None => (target - series.last) / series.step,
        };
        // A calendar horizon does not snap: times a year apart give zero a quarter of a day from
        // either end (sweep-FORECAST.ETS.CONFINT-20261224T1641-1).
        let inside = if series.calendar.is_some() {
            -1.0 < along && along < 0.0
        } else {
            (-0.999..-0.001).contains(&along)
        };
        if inside {
            return site.number(0.0);
        }
        return fail(WorksheetErrorCode::Num);
    }
    let horizon = if offset == 1 {
        // The rounded quotient, which snaps within 0.001 of a timestamp below: bank2 rows with targets
        // one ULP from a timestamp.
        let distance = target - series.last;
        let calendar = series.calendar.and_then(|k| calendar_horizon(series.last, target, k));
        let h = calendar.unwrap_or(distance / series.step);
        // The first dated period may start after serial zero even with
        // zero as the first supplied time.
        if calendar.is_some() && h <= first_horizon - 1.0 {
            return fail(WorksheetErrorCode::Num);
        }
        let h = if infinite_forecast { 0.0 } else { h };
        if h == f64::INFINITY {
            return fail(WorksheetErrorCode::Num);
        }
        // A future index is a signed 32-bit number, including the confidence-zero case (three
        // translated/scaled timelines). A fractional horizon interpolates between its two whole
        // horizons: the forecast reaches the one at 2^31 itself, the interval's variance does
        // not (sweep280 stats r10 hz1, Excel 16.0.20625: horizons 2147483647.25, .5 and .75 give a
        // forecast and #NUM! for the interval; 2147483648 #NUM! for both).
        let next = if output == Output::Confidence { h.ceil() } else { h.floor() };
        if next > i32::MAX as f64 {
            return fail(WorksheetErrorCode::Num);
        }
        h
    } else {
        0.0
    };
    if output == Output::Statistic && statistic == 8.0 {
        return finite(site, series.step);
    }
    if matches!(output, Output::Forecast | Output::Confidence) && horizon.fract() != 0.0 {
        let lower_horizon = horizon.floor();
        let fraction = horizon - lower_horizon;
        // Excel snaps targets within 0.001 of a timeline point; otherwise
        // FORECAST.ETS interpolates the two fitted forecasts with stored x87
        // operations and CONFINT interpolates the forecast error variance. The distance to the next
        // point is measured exactly, not as 1 - fraction (lane cbn1: horizon -0.00099999999999998
        // snaps to the last timestamp, a re-asked fuzz row).
        // A calendar horizon does not snap (two points 40000.25, 40365.0: the target 0.25 day before
        // the next year's mark answers h = 1 - 0.25/365, not 1).
        let snap = series.calendar.is_none();
        if snap && fraction <= 0.001 {
            // The interval has no value at the last time itself.
            if output == Output::Confidence && lower_horizon == 0.0 {
                return fail(WorksheetErrorCode::Num);
            }
            return evaluate_fitted(site, &series, output, statistic, confidence, season, lower_horizon);
        }
        if snap && (lower_horizon + 1.0) - horizon <= 0.001 {
            return evaluate_fitted(site, &series, output, statistic, confidence, season, lower_horizon + 1.0);
        }
        if output == Output::Confidence {
            return evaluate_fitted(site, &series, output, statistic, confidence, season, horizon);
        }
        if horizon < 0.0 {
            // Inside the history Excel anchors at the later timestamp and
            // uses the slope of the interval after it, as it does before the
            // first timestamp (Touchstone, eng21).
            let anchor = lower_horizon + 1.0;
            let fitted = |h: f64| -> Step<f64> {
                match evaluate_fitted_raw(site, &series, output, statistic, confidence, season, h)?.core_ref() {
                    CoreRef::Number(v) => Ok(v),
                    _ => Err(unfinished(site)),
                }
            };
            let first = fitted(anchor)?;
            let second = fitted(anchor + 1.0)?;
            // The step back is stored x87 operations, as the step forward below is (lane cbn1, run 7:
            // fuzz seed 20261219 +359, seed 20261217 +1, none lost, where binary64 was 1-8 ulps off on
            // the six-point and three-point in-history families).
            use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul, excel_x87_sub};
            let increment = excel_x87_mul(excel_x87_sub(second, first), horizon - anchor);
            return finite(site, cancellation_zero(&series, excel_x87_add(first, increment)));
        }
        let lower = evaluate_fitted_raw(site, &series, output, statistic, confidence, season, lower_horizon)?;
        let upper = evaluate_fitted_raw(site, &series, output, statistic, confidence, season, lower_horizon + 1.0)?;
        let (lower, upper) = match (lower.core_ref(), upper.core_ref()) {
            (CoreRef::Number(lower), CoreRef::Number(upper)) => (lower, upper),
            _ => return Err(unfinished(site)),
        };
        use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul, excel_x87_sub};
        let difference = excel_x87_sub(upper, lower);
        let increment = excel_x87_mul(difference, fraction);
        return finite(site, cancellation_zero(&series, excel_x87_add(lower, increment)));
    }
    evaluate_fitted(site, &series, output, statistic, confidence, season, horizon)
}

fn evaluate_fitted(
    site: &Site<'_>,
    series: &Series,
    output: Output,
    statistic: f64,
    confidence: f64,
    season: f64,
    horizon: f64,
) -> Step<CalcValue> {
    let value = evaluate_fitted_raw(site, series, output, statistic, confidence, season, horizon)?;
    if output == Output::Forecast {
        if let CoreRef::Number(v) = value.core_ref() {
            return finite(site, cancellation_zero(series, v));
        }
    }
    Ok(value)
}

/// Excel 16.0.20625 (dc-j9k.711): a forecast under 3e-7 in magnitude and under a thousandth of
/// the history's largest value is the cancellation residue of the fit, and is returned as 0
/// (bisected on [y1, y2] pairs, ratio between 1000 and 1001; 3e-7 itself is kept). It applies to
/// the forecast returned, not to the fitted values an interpolation starts from (lane cbn1: 184
/// re-asked fuzz rows on two-point histories before the first time and inside the history).
fn cancellation_zero(series: &Series, v: f64) -> f64 {
    let scale = series.values.iter().fold(0.0_f64, |m, y| m.larger(y.abs()));
    if v != 0.0 && v.abs() < 3e-7 && v.abs() < scale * 1e-3 { 0.0 } else { v }
}

/// The fitted value or statistic at `horizon`, before the cancellation zero.
fn evaluate_fitted_raw(
    site: &Site<'_>,
    series: &Series,
    output: Output,
    statistic: f64,
    confidence: f64,
    season: f64,
    horizon: f64,
) -> Step<CalcValue> {
    general(site, &series.values, season, output, statistic, horizon, confidence)
}
