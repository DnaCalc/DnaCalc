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

use super::super::kit::{Grid, fail, grid, num, opt, out_with_subnormal};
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

fn is_matrix(value: &CalcValue) -> bool {
    match value.core_ref() {
        CoreRef::Array(array) => {
            let shape = array.shape();
            shape.rows > 1 && shape.cols > 1
        }
        CoreRef::Reference(reference) => {
            matches!(reference.areas(), [area] if area.row_count() > 1 && area.column_count() > 1)
        }
        _ => false,
    }
}

/// A value or a time as the pairs read it.
#[derive(Clone, Copy)]
enum Point {
    Number(f64),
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
fn numeric_pairs(y: Vec<Point>, t: Vec<Point>, completion: f64) -> (Vec<f64>, Vec<f64>) {
    y.into_iter().zip(t).filter_map(|pair| match pair {
        (Point::Number(y), Point::Number(t)) => Some((y, t)),
        (Point::Blank, Point::Number(t)) if completion == 0.0 => Some((0.0, t)),
        _ => None,
    }).unzip()
}

struct Series {
    values: Vec<f64>,
    first: f64,
    last: f64,
    step: f64,
    check_slot_start: bool,
    preparation_exact: bool,
    directly_observed: bool,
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
    // A year contributes 365 days and each complete group of four adds a
    // leap day. The accepted band starts at two days on either side and
    // grows by a day at each doubling of the period. Excel 16.0.20625,
    // fb1 yr10d/yr10e: inclusive through 100 years, day steps from 101.
    let years = (step / 365.0).round() as i64;
    if (1..=100).contains(&years) {
        let days = calendar_days(years * 12);
        let band = f64::from(2 + years.ilog2());
        let bin = match slotting {
            Slotting::BinStart(width) => width,
            _ => 0.0,
        };
        if step <= days + band && step + bin >= days - band {
            return Some(years * 12);
        }
    }
    // A selected step can denote a histogram bin rather than a point.
    // Its upper edge can reach the lower calendar bound even when the
    // step itself is shorter (29 and 30 give STAT 8 = 29 but forecast
    // in months). A bin is at most 1/25 of the shortest interval.
    if step * 1.04 < 30.0 || step > 184.5 * 1.04 {
        return None;
    }
    let minimum = intervals.iter().copied().fold(f64::INFINITY, f64::min);
    let maximum = intervals.iter().copied().fold(0.0, f64::max);
    // Use the width of the selected bin after refinement, as for
    // years above. At 181.41669660334867 days the original width
    // misses 181.5, but the selected bin spans it (fb1 ref13g1120).
    let width = if let Slotting::BinStart(width) = slotting {
        width
    } else if minimum == maximum {
        0.0
    } else {
        let bins = crate::ported::excel_numeric::excel_x87_bin_floor(maximum, minimum) + 1.0;
        (maximum - minimum) / bins
    };
    // A filled bin can report an interval above the calendar band.
    // With 100, 100, 84, 94, 238 the bin starts near 90.7. Excel
    // reports 94 on a shifted timeline but uses quarters at serial
    // zero, where the short first quarter adds a slot (fb1 offset21).
    let lower = if width > 0.0 && !matches!(slotting, Slotting::BinStart(_)) {
        minimum + ((step - minimum) / width).floor() * width
    } else {
        step
    };
    let (months, _) = [(1, 0.5), (3, 1.0), (6, 1.5)]
        .into_iter()
        .find(|&(months, band)| {
            let days = calendar_days(months);
            lower <= days + band && lower + width >= days - band
        })?;
    subannual_grid(months, step, minimum, width, intervals).then_some(months)
}

/// Test the gap lengths separately from the step reported by STAT 8.
/// Excel 16.0.20625, fb1 cal12a through cal12r. At three equal gaps
/// only durations that can occur twice in one year still qualify.
/// A 90-day quarter occurs at most once, a 91-day quarter twice in
/// leap years. The half-day tie belongs to the shorter quarter. Four
/// equal gaps always keep the day grid.
fn subannual_grid(months: i64, step: f64, minimum: f64, width: f64, intervals: &[f64]) -> bool {
    if intervals.len() < 3 {
        return true;
    }
    if width == 0.0 {
        return intervals.len() == 3 && (months == 1 || (months == 3 && step > 90.5));
    }
    if months == 6 {
        return true;
    }

    // Count each filled bin that intersects the half-day band about
    // a whole number of days. One bin can support two lengths. An
    // unrepresentable upper index leaves the calendar candidate in
    // place (cal12j, one timeline ULP either side of 2^31).
    let index = |edge: f64| ((edge - minimum) / width).floor();
    if index(if months == 1 { 31.5 } else { 92.5 }) > i32::MAX as f64 {
        return true;
    }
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

/// The first slot on a calendar grid can be shorter than a full period.
/// Find the last aligned observation going forward from the selected run,
/// then walk back to the start. At each reset measure the tenth-step band
/// around the calendar date, using the reported step for its width.
/// Excel 16.0.20625, fb1 edge14m through p: after a 2.85-period gap a
/// reading 1.08 periods later can reset the walk from the opposite end.
fn calendar_gap(times: &[f64], slots: &[usize], next: usize, mut anchor: usize, step: f64, months: i64) -> bool {
    for i in (next..anchor).rev() {
        let gap = slots[i] as i64 - slots[anchor] as i64;
        let at = calendar_dates(times[anchor], months, true);
        if gap != 0 && (times[i] - at(gap)).abs() <= 0.1 * step {
            anchor = i;
        }
    }
    // Count back from this anchor. If the earlier candidate clips to
    // serial zero, choose it only below the midpoint. For instance, one
    // three-year period before day 1235 is day 140. Day 70 is a tie and
    // belongs to the later slot, while day 69 adds a missing observation.
    let at = calendar_dates(times[anchor], months, true);
    let periods = slots[anchor] as i64;
    at(-periods - 1) == 0.0 && 2.0 * times[next - 1] < at(-periods)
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

fn exact_ratio(a: f64, b: f64) -> Option<f64> {
    let q = a / b;
    (q.is_finite() && q.mul_add(b, -a) == 0.0).then_some(q)
}

/// Every subset sum fits the binary64 integer lattice. This is sufficient
/// regardless of the private duplicate reduction's order or working precision.
fn exact_total(values: &[f64]) -> Option<f64> {
    let minimum = quantum_exponent(values);
    if !(-900..=900).contains(&minimum) {
        return None;
    }
    let quantum = 2.0_f64.powi(minimum);
    let mut absolute = 0u128;
    for &v in values {
        let scaled = (v / quantum).abs();
        if !scaled.is_finite() || scaled.fract() != 0.0 || scaled > (1u64 << 52) as f64 {
            return None;
        }
        absolute += scaled as u128;
    }
    (absolute <= 1u128 << 52).then(|| values.iter().sum())
}

// Relative agreement establishes the run for placement. The absolute
// band decides whether its gaps also represent a single measured step.
fn regular_interval(a: f64, b: f64) -> bool {
    (a - b).abs() <= a.min(b) * 1e-9
}

fn close_intervals(a: f64, b: f64) -> bool {
    (a - b).abs() <= 3e-7 && regular_interval(a, b)
}

/// Intervals the step selection counts as one: within 3e-7 and below 1% of the shorter
/// (dc-d53zp, Excel 16.0.20625, lane cbn1: four intervals (s, s(1 + r), s(1 - r), s) are one at
/// s = 1 up to r = 3e-7, at s = 100 up to r = 1e-9 and at s = 1e-9 up to r = 1e-3; the recorded
/// rows bisected the relative bound at 1%).
fn same_interval(a: f64, b: f64) -> bool {
    let difference = (a - b).abs();
    difference <= 3e-7 && difference < a.min(b) * 0.01
}

struct WindowStep {
    step: f64,
    support: usize,
    at_start: bool,
    width: f64,
}

const LAST_BIN: f64 = 2999.0;
const MINIMUM_BIN_SCALE: f64 = 1e-5;

/// The narrowest power-of-two multiple of the original width that
/// keeps the local histogram below 2,900 bins (fb1 ref13f).
fn refinement_width(half_span: f64, finest: f64) -> f64 {
    let mut width = finest;
    while half_span / width * 2.0 >= 2900.0 {
        width *= 2.0;
    }
    width
}

/// The step for four or more intervals
/// (dc-d53zp; Excel 16.0.20625 through Touchstone, lane cbn1 with Gemini 4 Carbon round c-step2,
/// which named the counting over bin starts). The histogram's bins `0..=bins` (the longest interval
/// can sit in bin `bins`) count their intervals; the window of a bin start `x` holds the intervals
/// whose bin START lies in `[0.9 x, 1.1 x]`, not the intervals themselves. When the most any window
/// holds is a strict majority and at least three (or all), the fullest filled bin holding that most
/// (then the first) supplies the step. An empty bin needs two intervals beyond the fullest
/// bin in its window. Measured on Excel's STAT(8) on 247 random timelines from the fuzz failures
/// 92 -> 190, the 50,082 other measured steps and the full witness bank unchanged. Three intervals
/// follow the passes below (the (a, 100, c) grid needs them). `None` is #NUM!.
fn window_step(intervals: &[f64], minimum: f64, bins: f64, maximum: f64) -> Option<WindowStep> {
    let span = maximum - minimum;
    let finest = minimum.max(MINIMUM_BIN_SCALE) / 5.0 / 5.0;
    // At exactly 2999 fine widths Excel still uses the ordinary
    // floor(quotient) + 1 bins. Immediately above that it puts
    // the maximum at index 2999 (fb1 ref13k, STAT 8).
    if span / finest <= LAST_BIN {
        return histogram_step(intervals, minimum, bins, span / bins, Some(span));
    }

    // Excel 16.0.20625, fb1 grid10, grid11, ref13a through ref13k.
    // A bin start is an estimate. Recenter a local histogram on it,
    // spanning four fifths of the estimate on either side. Quantize
    // the full span before halving it: an odd count shifts the origin
    // by half a bin. Use the finest power-of-two multiple that fits.
    // STAT 8 changes spacing at 2900 local bins (ref13f brackets the
    // transition by 0.001 bin across four centers and three scales).
    // At the midpoint in fb1 edge14m and ref13g the quotient
    // rounds first to 64 significant bits, then to binary64.
    let mut previous = crate::ported::excel_numeric::excel_x87_div(span, LAST_BIN);
    let mut result = histogram_step(intervals, minimum, LAST_BIN, previous, None)?;
    while result.at_start {
        let center = result.step;
        let half_span = center / 5.0 * 4.0;
        let width = refinement_width(half_span, finest);
        let count = (half_span / width * 2.0).floor();
        let origin = center - count * (width / 2.0);
        result = histogram_step(intervals, origin, LAST_BIN, width, None)?;
        // The last pass still selects a bin when its width does
        // not decrease. Stop once it cannot get any finer.
        if width >= previous || width == finest {
            break;
        }
        previous = width;
    }
    (result.support != 0).then_some(result)
}

// A competing center has to improve on each covered bin by at least
// two readings and at least 15% of the window's support. Excel
// 16.0.20625, fb1 sheetvote20: for 100 and 115 the center 107.5
// wins at 17:3, 34:6, ... 119:21, but one more 100 keeps 100.
// Gaps outside the window do not vote (vote20).
fn displaces_bin(support: usize, count: usize) -> bool {
    let extra = support.saturating_sub(count);
    extra >= 2 && 20 * extra as u64 >= 3 * support as u64
}

fn histogram_step(intervals: &[f64], minimum: f64, bins: f64, width: f64, span: Option<f64>) -> Option<WindowStep> {
    let capped = span.is_none();
    // Store the product before the sum. In fb1 edge14m the sum
    // at bin 1004 rounds to a midpoint before the binary64 store.
    let start = |k: f64| crate::ported::excel_numeric::excel_x87_add(minimum, k * width);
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
    // Measure the tenth-step band in whole bin spacings. For the
    // ordinary histogram, multiply through by the bin count before
    // rounding the width. Three bins at k=4 for gaps 80 through
    // 120 lie exactly on the edge (26 * 40 == 13 * 80). At gaps
    // 1, 1.1, 0.8999999999999999, 1 three bins exceed a tenth
    // (Excel 16.0.20625, fb1 det12x and tenth21).
    let ordinary = span.map(|range| {
        // With at most 3000 bins, dividing both sides by 2^15
        // leaves room for the factor of ten at the largest distance.
        let scale = if (minimum * bins).is_finite() { 1.0 } else { 1.0 / 32768.0 };
        (range * scale, minimum * scale * bins)
    });
    // A refinement has a stored width. Compare in units of that
    // width before adding the bin index. At k = 1136 the window
    // reaches 142 bins only if the origin is at least 284 widths.
    // Adding 1136 first can round a smaller ratio up (fb1 ref13j).
    let (range, base) = ordinary.unwrap_or_else(|| (1.0, minimum / width));
    let within = |k: f64, j: f64| (10.0 * (j - k).abs() - k) * range <= base;
    let held = |k: f64| {
        filled
            .iter()
            .filter(|bin| within(k, bin.0))
            .map(|bin| bin.1)
            .sum::<usize>()
    };
    // Every window that holds the most starts at the first bin whose window reaches some filled
    // bin's start, so only those bins need counting.
    let mut entries = Vec::with_capacity(filled.len());
    for bin in &filled {
        let target = start(bin.0);
        let mut k = ((target / 1.1 - minimum) / width).ceil().clamp(0.0, bin.0);
        while k > 0.0 && within(k - 1.0, bin.0) {
            k -= 1.0;
        }
        while k < bin.0 && !within(k, bin.0) {
            k += 1.0;
        }
        entries.push(k);
    }
    let most = entries.iter().map(|&k| held(k)).max().unwrap_or(0);
    let count = intervals.len();
    if !(2 * most > count && (most >= 3 || most == count)) {
        return None;
    }
    let mut fullest: Vec<_> = filled.iter().collect();
    fullest.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.total_cmp(&b.0)));
    let representative = |k: f64| {
        bin_interval(intervals.iter().copied().filter(|&gap| ((gap - minimum) / width).floor() == k))
    };
    // Count a majority in the same bins as its competitors. For
    // example, three gaps of 120 and one just below can split 3:1.
    // A window holding five then beats three by two, even though
    // all four gaps are close (Excel 16.0.20625, fb1 split22).
    if !capped
        && let Some(bin) = fullest.first()
        && 2 * bin.1 > count
        && !displaces_bin(most, bin.1)
    {
        return Some(WindowStep {
            width,
            step: representative(bin.0).unwrap_or_else(|| start(bin.0)),
            support: bin.1,
            at_start: false,
        });
    }
    if let Some(bin) = fullest.iter().find(|bin| held(bin.0) == most) {
        // A competing center needs two additional readings even
        // when the leading bin combines different interval lengths
        // (fb1 mixedbin21). Only bins in this window compete.
        if filled.iter().any(|other| {
            other.1 > bin.1 && within(bin.0, other.0) && !displaces_bin(most, other.1)
        }) {
            return None;
        }
        // A window competes at its bin start. A gap at 113
        // in a bin starting at 110.909... can therefore count
        // 100 even though 100 falls below 90% of 113. Placement
        // then checks for an anchor at the reported step (fb1 broad21).
        // As in the majority pass, preserve the first spelling of a
        // single interval, otherwise take the bin start.
        let gap = representative(bin.0);
        return Some(WindowStep {
            width,
            step: gap.unwrap_or_else(|| start(bin.0)),
            support: most,
            at_start: gap.is_none(),
        });
    }
    // Excel 16.0.20625, fb1 edge14f: the gaps 1045.725
    // and 1056 share one bin, 1182.6 and 1204.7 another. With 2190 outside
    // the window, STAT 8 selects the empty bin at 1086.5919642857143.
    // Removing 1056 leaves only one extra reading and gives #NUM!.
    entries
        .iter()
        .copied()
        .filter(|&k| held(k) == most && !filled.iter().any(|bin| bin.0 == k))
        .fold(None, |first: Option<f64>, k| Some(first.map_or(k, |f| f.min(k))))
        .filter(|&k| filled.iter().filter(|bin| within(k, bin.0)).all(|bin| displaces_bin(most, bin.1)))
        .map(|k| WindowStep {
            width,
            step: start(k),
            at_start: true,
            support: most,
        })
        .or_else(|| {
            // Two distinct gaps can share the fullest bin. Use
            // that bin as the next center so a finer grid can
            // separate them. It has no support as a final answer
            // until a window qualifies (fb1 ref13h).
            let bin = fullest.first()?;
            (capped && bin.1 > 1).then(|| WindowStep {
                width,
                step: start(bin.0),
                support: 0,
                at_start: true,
            })
        })
}

/// How `prepare` lays a timeline's times on its step.
#[derive(Clone, Copy, PartialEq)]
enum Slotting {
    /// The histogram count overflowed. Every distinct time takes one slot.
    Consecutive,
    /// The short histogram or a window covering every gap needs no anchor.
    Walk,
    /// Count outwards from a run of observations spaced about one step apart.
    Anchored,
    /// Anchored with every gap except the distant endpoint in the first bin.
    EndpointBin,
    /// Anchored on a histogram bin start. Keep its final width so
    /// calendar recognition can test the whole bin (fb1 edge14m).
    BinStart(f64),
}

impl WindowStep {
    fn selection(&self, count: usize) -> (f64, Slotting) {
        // In fb1 broad21 a window covering every interval still
        // answers when no two adjacent gaps align to its reported step.
        let slotting = if self.support == count {
            Slotting::Walk
        } else if self.at_start {
            Slotting::BinStart(self.width)
        } else {
            Slotting::Anchored
        };
        (self.step, slotting)
    }
}

/// A whole slot count that cannot be represented by a signed 32-bit index.
fn oversized_gap(steps: f64) -> bool {
    steps >= 2_147_483_648.0
}

/// With a distant endpoint, a different gap at the other end must
/// separate from the step in the first bin. Excel 16.0.20625,
/// fb1 huge14l through r: one coarse histogram and nine refinements,
/// each spanning two previous widths. With step 1 and a gap of 2^40,
/// the first failing maximum is 2999 * 29 * 2^85. The first local
/// width doubles at that value, then each pass divides it by 1024.
fn separate_end_gaps(intervals: &[f64]) -> bool {
    let first = intervals[0];
    let last = intervals[intervals.len() - 1];
    let minimum = intervals.iter().copied().fold(f64::INFINITY, f64::min);
    resolves_spacing(minimum, first.max(last), first.min(last) - minimum)
}

fn resolves_spacing(minimum: f64, maximum: f64, spacing: f64) -> bool {
    let finest = minimum.max(MINIMUM_BIN_SCALE) / 5.0 / 5.0;
    let mut width = (maximum - minimum) / LAST_BIN;
    for _ in 0..9 {
        if spacing >= width {
            return true;
        }
        width = refinement_width(width, finest);
    }
    spacing >= width
}

/// Compare with the first interval in timeline order. The smallest
/// and largest in a bin can be further apart than the tolerance even
/// when both are close to the first (Excel 16.0.20625, fb1 cluster18).
fn bin_interval(mut members: impl Iterator<Item = f64>) -> Option<f64> {
    let first = members.next()?;
    members.all(|gap| (gap - first).abs() <= 3e-7).then_some(first)
}

/// Subtract the time after the aligned run from the full span.
/// Even with a distant leading date the two binary64 differences
/// can coincide (fb1 gap9hold, CONFINT 129 and SEASONALITY 231).
fn run_duration_cancelled(times: &[f64], end: usize) -> bool {
    let last = times[times.len() - 1];
    let span = last - times[0];
    span.is_finite() && last - times[end] == span
}

/// A distant final observation can leave zero duration for the
/// initial run (Excel 16.0.20625, fb1 span, gap9e and gap9limit).
/// Of 600 scaled and shifted runs in span, the 301 with equal
/// binary64 differences give #DIV/0!, in either order. For an
/// irregular prefix, step selection must first succeed.
fn cancelled_prefix(times: &[f64], intervals: &[f64], sorted: &[(usize, f64)], minimum_width: f64) -> Option<WorksheetErrorCode> {
    let count = intervals.len();
    let span = times[count] - times[0];
    if count < 3 || !span.is_finite() {
        return None;
    }
    let minimum = sorted[0].1;
    let maximum = sorted[count - 1].1;
    let spread = sorted[count - 2].1 - minimum;
    if span != intervals[count - 1] {
        // With one oversized gap and the prefix in one bin, measure
        // from the end of the aligned run. In fb1 slot, with step
        // 2^-100, subtracting one step from 2^54 steps rounds back
        // to the span. The intervening gap of 2^31 - 1 steps still
        // fits a signed slot count.
        if spread >= minimum_width
            || !oversized_gap((intervals[count - 1] / minimum).round())
            || oversized_gap((sorted[count - 2].1 / minimum).round())
        {
            return None;
        }
        let (start, end) = anchor_run(times, minimum)?;
        if start != 0 || times[count] - times[end] != span {
            return None;
        }
    }
    if spread <= 3e-7 {
        return Some(WorksheetErrorCode::Div0);
    }
    // A spread of 3.1e-7 still fits the 4e-7 width floor, but
    // needs a bin start instead of a measured interval. At 2^74
    // the refinements reach that width. At 2^100 they do not.
    // With another gap outside the bin, it suffices to separate
    // that gap from the majority (fb1 gap9c, huge14p).
    let first_count = sorted.partition_point(|&(_, gap)| gap - minimum < minimum_width);
    // As in histogram_step, test the tenth-step window in bin
    // spacings. Its rightmost center k that reaches bin zero has
    // 9k <= base. In fb1 spandiff the gaps 1 and 1.125 fit, but
    // only the order starting with 1 has a placement anchor.
    let base = minimum / minimum_width;
    let center = (base / 9.0).floor();
    let last = (spread / minimum_width).floor();
    let window_covers_prefix = 10.0 * (last - center) - center <= base;
    if first_count > count / 2 || (run_interval(intervals[0], minimum) && window_covers_prefix) {
        let spacing = if first_count >= count - 1 { minimum_width } else { sorted[first_count].1 - minimum };
        if !resolves_spacing(minimum, maximum, spacing) {
            return Some(WorksheetErrorCode::Num);
        }
        return Some(WorksheetErrorCode::Div0);
    }
    None
}

/// The timeline's step, and how its times are laid on it.
fn timeline_step(site: &Site<'_>, times: &[f64], intervals: &[f64]) -> Step<(f64, Slotting)> {
    let mut sorted: Vec<_> = intervals.iter().copied().enumerate().collect();
    sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let minimum = sorted[0].1;
    if !minimum.is_finite() || minimum <= 0.0 {
        return Err(unfinished(site));
    }

    // Close binary64 spellings of a decimal interval share one count.
    // Retain the representative from the earliest occurrence on the timeline.
    let mut best = (0, 0);
    let mut tied = false;
    let mut start = 0;
    let mut distinct = 0;
    while start < sorted.len() {
        distinct += 1;
        let representative = sorted[start].1;
        let mut first = sorted[start].0;
        let mut end = start + 1;
        while end < sorted.len() && same_interval(representative, sorted[end].1) {
            first = first.min(sorted[end].0);
            end += 1;
        }
        let count = end - start;
        if count > best.0 {
            best = (count, first);
            tied = false;
        } else if count == best.0 {
            tied = true;
        }
        start = end;
    }
    // A strict majority of one interval (close spellings counted together) is a candidate.
    // The full bin decides whether the step is a measured gap or the bin start (lane cbn1: times 1, 1.99, 3, ..., 12 are
    // step 0.99 and 1, 2, 2.99951171875, 4, ..., 12 step 0.99951171875 in Excel's forecasts, while
    // intervals 1, 1, 1, x and 96.5, 100, 100 keep their majority; 6,000 re-asked fuzz rows +2/-0,
    // the witness banks, the recorded rows and every measured step set unchanged but the one
    // measured fuzz step it fixes).
    let count = intervals.len();
    let maximum = sorted[count - 1].1;
    let single_bin = (25.0 * (maximum - minimum) / minimum).floor() < 1.0;
    let majority = !tied && 2 * best.0 > count && !(distinct >= 3 && single_bin);

    // A majority at the maximum still determines the step (e.g.
    // -X,0,s,X when X-s rounds to X). An interior majority does not
    // bypass histogram overflow (fb1 major58, 384 STAT 8 calls).
    // For the overflow check the width is divided by five twice, with a binary64 store
    // after each division. The same stored width sets the later window count.
    // Excel 16.0.20625, dc-d53zp: all 225 triples bracketing the first infinite quotient
    // distinguish the boundary (25 times the range over the minimum misses 70 rows). Another 234 probes
    // straddle 1e-5 and the adjacent widths. All eight statistics on 0,s,3s,99s,X then
    // match 0,s,2s,3s,4s, even though the middle gaps would normally fail completion.
    let minimum_width = minimum.max(MINIMUM_BIN_SCALE) / 5.0 / 5.0;
    // Keep relative spacing through a maximum gap of 1e-5. Six
    // fb1 confirm55 timelines give #NUM! at that gap and its predecessor.
    // Its successor places all three smaller gaps in the first bin.
    // Across that boundary, 9e-6 and 1.017e-5 span 2.925 widths
    // at the floor, giving three bins (fb1 micro500, STAT 8).
    let short_width = if maximum <= MINIMUM_BIN_SCALE { minimum / 5.0 / 5.0 } else { minimum_width };
    let widths = if short_width > 0.0 { (maximum - minimum) / short_width } else { f64::INFINITY };
    // Use the ordinary histogram's actual bin count before the cap.
    // In gap9hold SEASONALITY 22 the third gap fits bin zero of
    // 30. Using 2999 here would split the three votes.
    let first_width = if widths <= LAST_BIN {
        (maximum - minimum) / (widths.floor() + 1.0)
    } else {
        minimum_width.min((maximum - minimum) / LAST_BIN)
    };
    let in_first = |gap: f64| gap - minimum < first_width;
    let first_majority = in_first(sorted[count / 2].1);
    if (!majority || !same_interval(intervals[best.1], maximum))
        && maximum.is_finite()
        && ((maximum - minimum) / minimum_width).is_infinite()
    {
        // Even when the bin count overflows, a majority in the first
        // bin can supply a measured step. Check all gaps below the
        // maximum together. With equal distant end gaps the first
        // interior gap wins, but moving one end by one ULP leaves a
        // second distinct gap and forces the bin start (fb1 span58).
        let step = if first_majority {
            bin_interval(intervals.iter().copied().filter(|&gap| gap < maximum)).unwrap_or(minimum)
        } else {
            minimum
        };
        return Ok((step, Slotting::Consecutive));
    }

    // Histogram overflow above uses consecutive observations and
    // needs no division by the remaining duration.
    if let Some(error) = cancelled_prefix(times, intervals, &sorted, minimum_width) {
        return fail(error);
    }
    // Two gaps can exceed the signed slot count but still be small
    // on the timeline's absolute scale. Count a strict majority in
    // bin zero only if it survives both the initial and finest widths.
    // In fb1 gap9b (Excel 16.0.20625), with s=1e-100, -2^55 s, 0,
    // s, 2^90 s gives 2^55 s. In gap9c, 0, s, 2^60 s, 2^62 s
    // splits at the coarse width and gives #NUM!.
    let multiple_oversized = count >= 3 && oversized_gap((sorted[count - 2].1 / minimum).round());
    if multiple_oversized && maximum.is_finite() && first_majority {
        let endpoint = in_first(sorted[count - 2].1) && (intervals[0] == maximum || intervals[count - 1] == maximum);
        // A leading majority can also precede several distant dates.
        // For s=1e-6 in gap9d, gaps s,s,1.2s vote together before
        // 2^35 and 2^73. Replacing 1.2s with 1.5s loses that vote.
        if endpoint || intervals[..=count / 2].iter().copied().all(in_first) {
            let step = match bin_interval(intervals.iter().copied().filter(|&gap| in_first(gap))) {
                Some(first) => first,
                None if resolves_spacing(minimum, maximum, minimum_width) => minimum,
                None => return fail(WorksheetErrorCode::Num),
            };
            if endpoint {
                return Ok((step, Slotting::EndpointBin));
            }
            // Measure through the last aligned reading. Subtracting
            // one step can leave the span unchanged even when subtracting
            // the whole run does not (fb1 gap9hold, SEASONALITY 122).
            // Readings sharing the second slot do not extend the run.
            let end = intervals
                .iter()
                .take_while(|&&d| run_interval(d, step))
                .count();
            if step == intervals[0] && run_duration_cancelled(times, end) {
                return fail(WorksheetErrorCode::Div0);
            }
            return Ok((step, Slotting::Anchored));
        }
    }
    // Before a distant endpoint, a regular prefix fits in the first
    // histogram bin even when the dates are so large that one ULP
    // exceeds the absolute band. In fb1 span0 row 4, the four gaps
    // differ by four ULPs. Excel reports the bin start (the minimum),
    // despite three identical longer gaps. Use the same bin test as
    // for shorter timelines before accepting a repeated interval.
    let prefix = &intervals[..count - 1];
    if prefix.len() >= 2
        && oversized_gap(intervals[count - 1] / minimum)
        && maximum.is_finite()
        && prefix.iter().all(|&d| regular_interval(d, minimum))
        && bin_interval(prefix.iter().copied()).is_none()
    {
        // A bin start needs a resolved width. For the 1e36 run
        // in fb1 gap9limit, nine refinements reach the finest
        // width at a final date of 2^90 steps but not at 2^120.
        if !resolves_spacing(minimum, maximum, minimum_width) {
            return fail(WorksheetErrorCode::Num);
        }
        return Ok((minimum, Slotting::Anchored));
    }
    // With just two gaps the short histogram is decisive. Store its
    // width after each division, as for the window count.
    // For gaps 3e-6 and 3.36e-6 (and their doubles) the quotient is
    // exactly three, giving four bins and #NUM! (fb1 micro, STAT 8).
    // For 267.99073290565144 and 300.1496208543296 the quotient stays
    // below three, so the shorter gap wins (cbn1, fuzz seed 20261219).
    let bins = if count == 2 && short_width > 0.0 {
        widths.floor() + 1.0
    } else {
        // Keep the extended count for longer timelines and when the
        // relative width would underflow.
        crate::ported::excel_numeric::excel_x87_bin_floor(maximum, minimum) + 1.0
    };
    // Up to three bins, the whole range fits the short histogram.
    // Count the upper edge as a possible fourth start. Choose the
    // fullest bin (lower on ties) before grouping close spellings.
    // For example, 28 twice and 30 and 31 three times each give 30.
    // Even two spellings of 111.99 can vote in separate bins beside
    // 100 (Excel 16.0.20625, fb1 shortbin21 and splitbin21).
    if bins <= 3.0 && minimum < maximum {
        let width = (maximum - minimum) / bins;
        let index = |gap: f64| ((gap - minimum) / width).min(bins) as usize;
        let mut counts = [0usize; 4];
        let mut fullest = 0;
        for &gap in intervals {
            let k = index(gap);
            counts[k] += 1;
            if counts[k] > counts[fullest] || (counts[k] == counts[fullest] && k < fullest) {
                fullest = k;
            }
        }
        let members = intervals.iter().copied().filter(|&gap| index(gap) == fullest);
        let step = bin_interval(members).unwrap_or(minimum + fullest as f64 * width);
        // Each adjacent pair advances one slot. Alternating 100 and
        // 111.25 needs no anchor, even when the accumulated difference
        // exceeds half a step (fb1 alternate21 and drift21).
        return Ok((step, Slotting::Walk));
    }
    // The capped histogram has 3000 starts including the maximum.
    // Use the stored width and binary64 quotient. For minimum 0.025 and
    // maximum 3.01 that gives 2986 starts before the upper edge, versus
    // 2985 with the extended quotient (fb1 det12w, det12y).
    let windows = ((maximum - minimum) / minimum_width).floor() + 1.0;
    // Four or more gaps use the histogram vote throughout. Equal
    // frequencies of whole multiples do not by themselves reject a
    // timeline: 1, 5, 5, 6, 6 has a winning window between 5 and 6.
    // Conversely, retrying rejected windows with rounded 0.9 and 1.1
    // bounds admits both extremes of 25, 27.499999999999996,
    // 22.499999999999996, 25 (fb1 tied22 and edge22).
    if count >= 4 && bins <= (1u64 << 50) as f64 {
        if windows == 1.0 && majority {
            return Ok((intervals[best.1], Slotting::Anchored));
        }
        let window = window_step(intervals, minimum, windows, maximum);
        // Beyond the cap each refinement covers only part of the
        // original range. Compare its support to the repeated gap
        // across the entire timeline (fb1 refine22).
        if majority
            && (maximum - minimum) / minimum_width > LAST_BIN
            && !window.as_ref().is_some_and(|w| displaces_bin(w.support, best.0))
        {
            return Ok((intervals[best.1], Slotting::Anchored));
        }
        return match window {
            Some(window) => Ok(window.selection(count)),
            None => fail(WorksheetErrorCode::Num),
        };
    }
    // With three gaps, two close spellings at the top can straddle
    // the last bin boundary even inside the absolute width floor.
    // Leave them to the forward window below. In fb1 slot at s=2^-100,
    // -X,0,s,X gives X-s for X=2^31 s through 2^53 s. From 2^54 s
    // the two gaps round to the same value and share the upper bin.
    let split_upper_pair = count == 3
        && windows == 1.0
        && oversized_gap((maximum / minimum).round())
        && (sorted[1].1 - minimum) / first_width < LAST_BIN
        && (maximum - minimum) / first_width >= LAST_BIN
        && same_interval(sorted[1].1, maximum);
    if majority && !split_upper_pair {
        // A repeated interval can share its bin with a different
        // gap. Use all the readings in the bin to decide whether to
        // report its start (fb1 mode18), even with a strict majority.
        if windows > 1.0 && (maximum - minimum) / minimum_width <= LAST_BIN {
            let width = (maximum - minimum) / windows;
            let index = |gap: f64| ((gap - minimum) / width).floor();
            let k = index(intervals[best.1]);
            let members = intervals.iter().copied().filter(|&d| index(d) == k);
            if 2 * members.clone().count() > count {
                return Ok((bin_interval(members).unwrap_or(minimum + k * width), Slotting::Anchored));
            }
        }
        return Ok((intervals[best.1], Slotting::Anchored));
    }
    // For spans beyond the window calculation, retain the rejection
    // of tied repeated multiples. Three intervals cannot tie twice.
    if tied
        && best.0 >= 2
        && intervals.iter().all(|&d| {
            let ratio = d / minimum;
            ratio.is_finite() && ratio.fract() == 0.0
        })
    {
        return fail(WorksheetErrorCode::Num);
    }
    // Otherwise a histogram of the intervals decides (dc-d53zp, Excel 16.0.20625 through
    // Touchstone, lane cbn1 with two Gemini 4 Carbon rounds): `bins` equal bins from the
    // shortest interval, `bins = floor(25 (max - min) / min) + 1`, interval `d` in bin
    // `floor((d - min) / width)` when that is below `bins` (so the longest is outside unless the
    // division rounds it in). Bin `k` starts at `min + k width`. Measured on FORECAST.ETS.STAT(8):
    // 48,335 of 48,400 timelines with intervals (a, 100, c), 401/401 and 401/401 on two fine
    // scans, 240/240 on every order of {90, 100, x}, and 2,760 of 2,780 recorded rows that the
    // earlier rule had all wrong.
    // Two intervals beyond that are #NUM! (dc-j9k.827/.835: 222 timelines). If only the
    // unclamped count overflowed, the histogram has no representable positive width.
    if count == 2 || bins == f64::INFINITY {
        return fail(WorksheetErrorCode::Num);
    }
    let width = (maximum - minimum) / bins;
    if !bins.is_finite() || !(width > 0.0) {
        return Err(unfinished(site));
    }
    let start = |k: f64| minimum + k * width;
    let mut filled: Vec<(f64, Vec<f64>)> = Vec::new();
    for &interval in intervals {
        let k = ((interval - minimum) / width).floor();
        if k < bins {
            match filled.iter_mut().find(|bin| bin.0 == k) {
                Some(bin) => bin.1.push(interval),
                None => filled.push((k, vec![interval])),
            }
        }
    }
    filled.sort_by(|a, b| a.0.total_cmp(&b.0));
    // A filled bin answers with its earliest interval in timeline order (close spellings of one
    // interval differ in their last bits).
    let earliest = |members: &[f64]| members[0];
    // 1. A bin holding a strict majority: its start, or its earliest interval when its intervals
    //    lie within the closeness band's absolute 3e-7 of the first (lane cbn1: (26, 100, 101) is
    //    the bin start 7298/73 but times 2^-40 or 2^-30 it is the earlier of 100 and 101, 6
    //    recorded rows on shifted, negative and scaled timelines).
    if let Some(bin) = filled.iter().find(|bin| 2 * bin.1.len() > count) {
        let step = bin_interval(bin.1.iter().copied()).unwrap_or_else(|| start(bin.0));
        return Ok((step, Slotting::Anchored));
    }
    // 2. Every interval within 10% of a bin's start: the earliest interval of the first such
    //    filled bin, else the start of the first such empty bin. Only the first few bins can
    //    qualify (the shortest interval must reach 90% of the start).
    // Filled bins are tried fullest first, then in order (lane cbn1: four intervals (1, 1 + r,
    // 1 - r, 1) at r = 0.02 .. 0.03 give 1, the start of the bin holding both 1s, though the
    // first bin's start 1 - r also has every interval within 10%).
    let within = |x: f64| intervals.iter().all(|&d| d >= 0.9 * x && d <= 1.1 * x);
    let mut fullest: Vec<_> = filled.iter().collect();
    fullest.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.total_cmp(&b.0)));
    if let Some(bin) = fullest.into_iter().find(|bin| within(start(bin.0))) {
        return Ok((earliest(&bin.1), Slotting::Anchored));
    }
    let last = ((minimum / 0.9 - minimum) / width).floor().min(bins - 1.0) + 1.0;
    let mut k = 0.0;
    while k <= last && k < bins {
        if !filled.iter().any(|bin| bin.0 == k) && within(start(k)) {
            return Ok((start(k), Slotting::Anchored));
        }
        k += 1.0;
    }
    // 3. Choose the fullest forward window with a strict majority.
    // The maximum votes at its bin start in the initial histogram.
    // At exactly 2999 widths there are still 3000 bins. Just above
    // that, use 2999 spacings and store the extended quotient before
    // flooring the index. In fb1 confirm60 the maximum can land in
    // bin 2998, within 10% of bin 2726, or in 2999, outside the band.
    // Keep finer membership for the other intervals. Counting those
    // at coarse bin starts would merge short gaps in fb1 gap9hold.
    let capped = widths > LAST_BIN;
    let spacing = if capped {
        crate::ported::excel_numeric::excel_x87_div(maximum - minimum, LAST_BIN)
    } else {
        (maximum - minimum) / (widths.floor() + 1.0)
    };
    let index =
        |gap: f64| crate::ported::excel_numeric::excel_x87_div(gap - minimum, spacing).floor();
    let upper = index(maximum);
    let mut forward = (0, None);
    for bin in &filled {
        let j = index(earliest(&bin.1));
        let x = if capped {
            minimum + j * spacing
        } else {
            start(bin.0)
        };
        // As in histogram_step, compare the distance in bin spacings
        // with one tenth of the start, preserving the fractional origin.
        let includes_max = 10.0 * (upper - j) - j <= minimum / spacing;
        let held = intervals
            .iter()
            .filter(|&&d| {
                let k = ((d - minimum) / width).floor();
                let in_window = if d == maximum {
                    includes_max
                } else {
                    d < 1.1 * x
                };
                k == bin.0 || (k > bin.0 && in_window)
            })
            .count();
        if held > forward.0 {
            forward = (held, Some(bin));
        }
    }
    if let (held, Some(bin)) = forward
        && 2 * held > count
    {
        return Ok((earliest(&bin.1), Slotting::Anchored));
    }
    // 4. The first interval, when it is the shortest and a strict majority of the intervals lie
    //    below the fourth bin's start: the one place the order of the timeline enters (lane cbn1:
    //    times 1, 2, 4, 5.1153833 are step 1 in Excel and #NUM! once the last interval reaches the
    //    fourth bin's start 1 + 3/26; 52 re-asked fuzz rows and 15 measured fuzz timelines). No 10%
    //    test applies to the intervals held (lane cbn1, run 7: times o, o + a, o + a + 100,
    //    o + a + 100 + c with a near 89.8 answer a wherever 100 lies below the fourth bin's start, on
    //    4,420 scaled and shifted copies 3,961 cells against 987 with the earlier test 0.9 d <= first).
    //    Open: with the first time in [0, 92 - a), times 0, 89.8, 189.8, 189.8 + c are #NUM! for c in
    //    130.6..166 and above 174 though the same times scaled by 0.5, 0.8, 1.2 or 2, or shifted below 0
    //    or by 2.2 or more, answer a; the values play no part. That absolute effect of the times was
    //    the evidence for the earlier test (17 cells of the (a, 100, c) grid at a = 89.5, which now
    //    differ). This step also needs an anchor (lane cbn1: times
    //    10, 108.78, 218.78, 455.28 are #NUM!, the last 4.508 steps after the first though 2.4 after
    //    the time before it; 500 cells of a scan over the last time, no other row changed).
    let first = intervals[0];
    if same_interval(first, minimum) {
        let fourth = minimum + 3.0 * width;
        if 2 * intervals.iter().filter(|&&d| d < fourth).count() > count {
            return Ok((first, Slotting::Anchored));
        }
    }
    // 5. Calendar-shaped gaps: every interval within 10% of a whole multiple of the shortest.
    // Two unrepresentable slot counts cannot establish a grid by rounding to multiples.
    // The shortest interval must already have support from a majority in the first bin,
    // including the absolute width floor. Earlier passes can still select another step.
    // Excel 16.0.20625 (dc-d53zp): -X,0,s,2s,Z is #NUM! for distant endpoints, while
    // inserting 3s makes s a majority and allows the walk. For steps below 1e-5
    // the absolute width floor still requires support in the initial bin (fb1 slot).
    if multiple_oversized && !first_majority {
        return fail(WorksheetErrorCode::Num);
    }
    if intervals.iter().all(|&d| {
        let periods = (d / minimum).round();
        periods.is_finite()
            && periods >= 1.0
            && d <= (periods * minimum) * 1.1
            && d >= (periods * minimum) * 0.9
    }) {
        return Ok((minimum, Slotting::Anchored));
    }
    fail(WorksheetErrorCode::Num)
}

/// Place the tail and return the time used to fill any gap before it.
fn place_distant_ends(
    times: &[f64],
    step: f64,
    positions: &mut [usize],
    regular: bool,
    run_end: usize,
) -> Step<Option<f64>> {
    let end = times.len() - 1;
    // Walk the tail in both directions. Each leg rounds its own
    // step count. Adding 0.5 in binary64 matters even for whole counts
    // above 2^52. From 5 to 2^53 + 2 at unit step the forward mark is
    // 2^53 + 4 and the return mark is 4 (fb1 half16, Excel 16.0.20625).
    let steps = |gap: f64| (gap / step + 0.5).floor();
    let mut mark = times[run_end];
    for &next in &times[run_end + 1..] {
        let count = steps(next - mark);
        if count.is_infinite() {
            // Adjacent endpoint probes in inf16 and pulse16: when the
            // quotient overflows, the last two readings share a slot.
            positions[end] = positions[end - 1];
            return Ok(None);
        }
        mark += count * step;
    }
    // A return can reach the start of the interior before traversing
    // all the gaps. In fb1 gap9hold 9 the first subtraction reaches
    // zero, so even the penultimate reading shares the slot at zero.
    let mut at = end;
    while at > run_end {
        at -= 1;
        mark -= steps(mark - times[at]) * step;
        if !mark.is_finite() {
            return Ok(None);
        }
        if mark <= times[1] {
            break;
        }
    }
    let previous = times[at];
    let collapsed = times[1] >= 0.0 && mark == 0.0;
    if !collapsed && (mark == previous || !regular) {
        return Ok(None);
    }
    // Count backwards to the first interior time. On a half step
    // the later slot wins, so -0.5 belongs to zero and -0.51 does not.
    let steps = ((mark - times[1]) / step - 0.5).ceil().max(0.0);
    // Include the leading gap and the remaining tail. Even with no
    // collisions, at least 70% of the grid must be occupied.
    if (steps + positions[1] as f64 + (times.len() - at) as f64) * 7.0 > times.len() as f64 * 10.0 {
        return fail(WorksheetErrorCode::Num);
    }
    // STAT 7 pulse probes put missing slots before this mark.
    // If it moves earlier, the displaced tail shares its slot.
    let returned = steps as usize + positions[1];
    for slot in &mut positions[1..at] {
        *slot = (*slot).min(returned);
    }
    // With at least one empty slot, a mark exactly halfway between
    // slots also puts the last two readings before the gap together.
    // STAT 7 with zero completion gives each half the response of the
    // earlier slot (fb1 tied15). Count this collision as missing below.
    if at >= 3 && returned > positions[at] && ((mark - previous) / step).fract() == 0.5 {
        positions[at - 1] = positions[at - 2];
    }
    for (i, slot) in positions[at..].iter_mut().enumerate() {
        *slot = returned + i;
    }
    Ok(Some(mark))
}

/// Keep the first reading in each occupied slot. A distant final
/// observation can move the penultimate mark. Count back from this
/// mark, aligning to the earlier reading within a tenth of a step.
fn distant_grid(times: &[f64], positions: &[usize], step: f64, mark: Option<f64>) -> GridTimes {
    let mut occupied = vec![times[0]];
    let mut last = 0;
    for i in 1..times.len() {
        let gap = positions[i] - positions[last];
        if gap == 0 {
            continue;
        }
        let mut next = times[i];
        if gap > 1 {
            let distance = gap as f64 * step;
            if i + 2 == times.len()
                && let Some(returned) = mark
            {
                // In fb1 otherend15 the walk returns to 12. Three
                // steps of 0.7000000000000002 give a mark near 9.9,
                // outside the alignment band around 9.8.
                next = returned;
                let previous = returned - distance;
                if (previous - times[last]).abs() > 0.1 * step {
                    *occupied.last_mut().unwrap() = previous;
                }
            } else if ((next - times[last]) - distance).abs() > 0.1 * step {
                next = times[last] + distance;
            }
        }
        occupied.push(next);
        last = i;
    }
    GridTimes { times: occupied, last, aligned: last }
}

/// Equal times normally aggregate. When the walk separates them, their
/// order is visible in STAT 7. Excel 16.0.20625, fb1 perm18, multi19 and
/// round19: leave ordered input alone. On permutations, the first maximum
/// moves to the back on short ranges. Longer ranges partition around the
/// median of the two ends and the middle, with equals on the left.
fn order_readings(mut pairs: &mut [(f64, f64)]) {
    while pairs.len() > 8 {
        let middle = pairs.len() / 2;
        let last = pairs.len() - 1;
        for (i, j) in [(0, middle), (0, last), (middle, last)] {
            if pairs[i].0 > pairs[j].0 {
                pairs.swap(i, j);
            }
        }
        let pivot = pairs[middle].0;
        let (mut left, mut right) = (1, last - 1);
        loop {
            while left <= last && pairs[left].0 <= pivot {
                left += 1;
            }
            while pairs[right].0 > pivot {
                right -= 1;
            }
            if left >= right {
                break;
            }
            pairs.swap(left, right);
            left += 1;
            right -= 1;
        }
        let (lower, upper) = pairs.split_at_mut(left);
        let mut end = right + 1;
        while end > 0 && lower[end - 1].0 == pivot {
            end -= 1;
        }
        let lower = &mut lower[..end];
        // Recurse on the smaller side to bound the stack.
        if lower.len() < upper.len() {
            order_readings(lower);
            pairs = upper;
        } else {
            order_readings(upper);
            pairs = lower;
        }
    }
    for end in (1..pairs.len()).rev() {
        let mut largest = 0;
        for i in 1..=end {
            if pairs[i].0 > pairs[largest].0 {
                largest = i;
            }
        }
        pairs.swap(largest, end);
    }
}

/// A negative infinite difference does not trigger a reorder like a
/// finite decrease. Look for an otherwise ordered run up to the maximum
/// followed by a run from the minimum (fb1 transpose19 and drop19).
fn descending_span(times: &[f64]) -> Option<usize> {
    let split = times.windows(2).position(|p| p[1] < p[0])? + 1;
    let (before, after) = times.split_at(split);
    let high = before[split - 1];
    (after[0] - high == f64::NEG_INFINITY
        && after[0] <= before[0]
        && after[after.len() - 1] <= high
        && after.windows(2).all(|p| p[0] <= p[1]))
    .then_some(split)
}

fn prepare(
    site: &Site<'_>,
    y: Vec<f64>,
    t: Vec<f64>,
    completion: f64,
    aggregation: f64,
) -> Step<Series> {
    if y.len() != t.len() {
        return fail(WorksheetErrorCode::NA);
    }
    if y.len() < 2 {
        return fail(WorksheetErrorCode::Div0);
    }
    let ordered = t.windows(2).all(|p| p[0] <= p[1]);
    let turn = if ordered { None } else { descending_span(&t) };
    let tail = turn.filter(|&i| t[i] == t[t.len() - 1]).map_or(0, |i| t.len() - i);
    let mut pairs: Vec<_> = t.iter().copied().zip(y).collect();
    // With only copies of the minimum before the high point, the
    // regular run after the drop supplies the anchor. Walking back
    // across a negative infinite gap puts the high point in the slot
    // of the minimum immediately following it (fb1 transpose19).
    // Keep that pair together even if projecting the preceding copies
    // of the minimum separates them into different slots.
    let folded_high = turn
        .filter(|&i| {
            let low = t[i];
            let after = &t[i..];
            let run = &after[after.partition_point(|&v| v == low)..];
            if run.len() < 3 || !t[..i - 1].iter().all(|&v| v == low) {
                return false;
            }
            let step = run[1] - run[0];
            step > 0.0
                && oversized_gap(((run[0] - low) / step).round())
                && run.windows(2).all(|p| close_intervals(p[1] - p[0], step))
        })
        .map(|i| (i - 1, pairs.remove(i - 1).1));
    if tail > 0 {
        // Put the minimum first for interval selection, preserving the
        // order of its copies for the placement walk below.
        pairs.rotate_right(tail);
    } else if !ordered && folded_high.is_none() {
        order_readings(&mut pairs);
    }
    let mut times: Vec<_> = pairs.iter().map(|p| p.0).collect();
    times.dedup_by(|a, b| *a == *b);
    if times.len() < 2 {
        return fail(WorksheetErrorCode::Num);
    }
    let intervals: Vec<_> = times.windows(2).map(|p| p[1] - p[0]).collect();
    // Given in time order with the largest double as its shortest interval, a timeline is #DIV/0!;
    // given out of order it answers (lane cbn1, run 7, Excel 16.0.20625: SEASONALITY of times -2,
    // DBL_MAX is #DIV/0! and of -2, -DBL_MAX 0; 651 re-asked rows of fuzz seeds 20261217 and 20261219,
    // all two-point timelines, move to Excel's answer, none away).
    if ordered && intervals.iter().copied().fold(f64::INFINITY, f64::min) == f64::MAX {
        return fail(WorksheetErrorCode::Div0);
    }
    let span = times[times.len() - 1] - times[0];
    let (step, slotting) = timeline_step(site, &times, &intervals)?;
    if let Some(split) = turn
        && t[0] > times[0]
        && t[0] < t[split - 1]
        && slotting == Slotting::Consecutive
    {
        // With no new anchor after the drop, measure the run up to
        // the maximum. If its last gap consumes the span there is no
        // duration left to fit (fb1 rotate19 and fall19).
        let (before, after) = t.split_at(split);
        if anchor_run(after, step).is_none() {
            if anchor_run(before, step).is_none() {
                return fail(WorksheetErrorCode::Num);
            }
            if before[split - 1] - before[0] == before[split - 1] - before[split - 2] {
                return fail(WorksheetErrorCode::Div0);
            }
        }
    }
    drop(t);
    // Exact duplicates still need a grid anchor for aggregation when the histogram
    // overflows. With no anchor the grid is invalid. With one, a final gap equal
    // to the span leaves zero length before that gap (as in timeline_step).
    // Excel 16.0.20625, dc-d53zp: adding a duplicate to 0,s,X gives #DIV/0!,
    // to -X,0,s gives #NUM!, and to -X,0,s,2s keeps s. 660 STAT(8) probes.
    if slotting == Slotting::Consecutive && pairs.len() != times.len() {
        let (&gap, prefix) = intervals.split_last().unwrap();
        let cancelled = span.is_finite() && span == gap;
        let close_run = cancelled && prefix.iter().all(|&d| (d - step).abs() <= 3e-7);
        if !close_run && anchor_run(&times, step).is_none() {
            return fail(WorksheetErrorCode::Num);
        }
        if cancelled {
            return fail(WorksheetErrorCode::Div0);
        }
    }
    let mut positions = Vec::with_capacity(times.len());
    positions.push(0usize);
    let mut uniform = true;
    // A walk from the first slot also checks the gap lengths before any
    // allocation for missing observations. Oversized gaps use the special
    // counts below and cannot be projected onto a finite grid.
    let huge_gaps = intervals.iter().filter(|&&d| oversized_gap((d / step).round())).count();
    let lone_huge_gap = huge_gaps == 1;
    // A regular interior run supplies its own anchor. Each oversized
    // end gap takes one slot as soon as the rounded count no longer
    // fits in i32, including counts still exact in binary64 (fb1 gaps16,
    // grow16 and sideok16). Duplicates require the walk even when the
    // histogram overflows, so a shorter gap still needs completion.
    let final_gap = intervals[intervals.len() - 1];
    let first_huge = oversized_gap((intervals[0] / step).round());
    let last_huge = oversized_gap((final_gap / step).round());
    let walk = slotting != Slotting::Consecutive || pairs.len() != times.len();
    let regular_run = walk
        && (first_huge || last_huge)
        && intervals.len() >= 3
        && intervals[1..intervals.len() - 1].iter().all(|&d| regular_interval(d, step));
    let mut every_huge_one = regular_run;
    let mut tail_anchor = None;
    // For irregular histories the earlier anchor rule remains.
    // Two or more such gaps, the largest at least 2^53 steps and none between 10^6 and 2^31 steps, are
    // #DIV/0! where the timeline is anchored at its first time; anchored at a later time (the first
    // time of its last run of three, see `anchored_positions`) each such gap counts as one step and
    // the timeline answers (seed 20261219: 295 SEASONALITY rows such as -1e-15, -1e-100, DBL_MIN,
    // 1e-100, 0.001, 0.1 are 0, none lost); with no anchor it stays #NUM!: lane cbn1,
    // run 7, Excel 16.0.20625 on re-asked fuzz rows, e.g. SEASONALITY of times -1e-100, 1e-100, 1e-15,
    // 1e-10, 1e-7, 10 (step 2e-100) is #DIV/0! and with -1 for 1e-10 (no anchor) #NUM!; seed 20261219
    // +3,433 SEASONALITY rows, seed 20261217 +897 SEASONALITY and +1 CONFINT. Lost: 56 rows Excel answers
    // #NUM! (24 SEASONALITY of mixed shapes, 29 FORECAST.ETS and CONFINT whose target may decide first,
    // 2 STAT with near-equal times 1.9999999999999998 and 2, 1 of the 6,000-row set); open, dc-d53zp.
    if huge_gaps >= 2 && walk && !regular_run {
        let gaps: Vec<f64> = times.windows(2).map(|p| ((p[1] - p[0]) / step).round()).collect();
        let largest = gaps.iter().copied().fold(0.0, f64::max);
        let moderate = gaps.iter().any(|&gap| gap > 1_000_000.0 && !oversized_gap(gap));
        let prefix = intervals.len() - huge_gaps;
        if (prefix > huge_gaps || slotting == Slotting::EndpointBin)
            && intervals[..prefix]
                .iter()
                .all(|&d| regular_interval(d, step))
        {
            // Consecutive oversized gaps after a regular majority
            // each advance one slot. A shared endpoint bin already
            // has that majority, even if a member exceeds i32 steps.
            // In fb1 gap9c (Excel 16.0.20625), appending 2^32 and
            // 2^36 to 0,1,2 gives #NUM! but appending them to
            // 0,1,2,3 gives step 1.
            if run_duration_cancelled(&times, prefix) {
                return fail(WorksheetErrorCode::Div0);
            }
            every_huge_one = true;
        } else if largest < 9_007_199_254_740_992.0 {
            // The first step can also be followed by readings that
            // all round to its slot (fb1 gap9hold, SEASONALITY 167).
            every_huge_one = prefix > huge_gaps
                && regular_interval(intervals[0], step)
                && (times[prefix] - times[1]) / step < 0.5;
        } else if !moderate {
            match anchor_run(&times, step) {
                None if slotting != Slotting::Walk => return fail(WorksheetErrorCode::Num),
                Some((anchor, end)) if anchor > 0 => {
                    if run_duration_cancelled(&times, end) {
                        return fail(WorksheetErrorCode::Div0);
                    }
                    // An oversized first gap, the aligned run, then
                    // only oversized gaps. Count back through all of
                    // them before aggregating coincident readings.
                    if first_huge
                        && anchor == 1
                        && huge_gaps > 2
                        && gaps[end..].iter().all(|&d| oversized_gap(d))
                    {
                        tail_anchor = Some(end);
                    }
                    every_huge_one = true;
                }
                _ => return fail(WorksheetErrorCode::Div0),
            }
        }
    }
    let distant_ends = every_huge_one && last_huge && (regular_run || (huge_gaps == 2 && first_huge));
    if (regular_run || distant_ends) && slotting != Slotting::Consecutive {
        let other = if first_huge { final_gap } else { intervals[0] };
        // A shared bin has already won the majority vote, but its
        // representative still needs a placement anchor. Otherwise
        // the interior must win alone and the shorter gap must resolve.
        if slotting == Slotting::EndpointBin {
            if anchor_run(&times, step).is_none() {
                return fail(WorksheetErrorCode::Num);
            }
        } else if !regular_interval(other, step)
            && ((regular_run && intervals.len() - 2 <= intervals.len() / 2) || !separate_end_gaps(&intervals))
        {
            return fail(WorksheetErrorCode::Num);
        }
        if span.is_finite() && span == final_gap {
            return fail(WorksheetErrorCode::Div0);
        }
    }
    let mut anchor = times[0];
    for (i, &diff) in intervals.iter().enumerate() {
        if slotting == Slotting::Consecutive && !regular_run {
            positions.push(i + 1);
            continue;
        }
        let mut raw_gap = (times[i + 1] - anchor) / step;
        let mut rounded = raw_gap.round();
        if oversized_gap(rounded) && (every_huge_one || (lone_huge_gap && (rounded < 9_007_199_254_740_992.0 || rounded == f64::INFINITY))) {
            raw_gap = 1.0;
            rounded = 1.0;
        }
        if !rounded.is_finite() {
            return Err(unfinished(site));
        }
        if rounded > 1_000_000.0 {
            // A gap of a million slots leaves more than 30% of the grid missing for any history
            // under 700,000 points, which the missing-point rule below answers #NUM! (Excel 16.0.20625:
            // recorded FORECAST.ETS and SEASONALITY rows with intervals of 0.003 beside 13,000).
            if times.len() < 700_000 {
                return fail(WorksheetErrorCode::Num);
            }
            return Err(unfinished(site));
        }
        uniform &= close_intervals(diff, step);
        // An interior time exactly half a step past a whole number of steps from its anchor rounds
        // down (0.5 merges into the anchor's slot, 1.5 is one step on), but up when it is the
        // second-to-last time or at least two steps from the anchor; the last time rounds up
        // (Excel 16.0.20625 through Touchstone, lane cbn1: 0, 100, 150, 253 puts 150 in its own slot
        // and 0, 100, 150, 250, 350, 450 merges it; 0, 250, 350, ... takes three steps for 250).
        // Measured: 120 half-gap rows 103 -> 114, 114 half-step rows 107 -> 112, 6,000 re-asked
        // fuzz rows +79/-0, against the earlier half-to-even slot. Open: recorded SEASONALITY row
        // 1, 2, 3.5, 5, 6..11 needs 5 two slots past 3.5 (exactly four steps from the first time).
        let gap = if raw_gap.fract() == 0.5 && i + 1 < intervals.len() {
            if i + 2 == intervals.len() || raw_gap >= 2.0 { raw_gap.ceil() } else { raw_gap.floor() }
        } else {
            rounded
        } as usize;
        let position = positions[i].checked_add(gap).ok_or_else(|| unfinished(site))?;
        if gap > 0 || position == 0 {
            anchor = times[i + 1];
        }
        positions.push(position);
    }
    let copies = if regular_run && first_huge { pairs.partition_point(|p| p.0 == times[0]) } else { 0 };
    let project_first = |from: f64| from - ((from - times[0]) / step + 0.5).floor() * step;
    let infinite_return = if tail > 0 && copies > 0 {
        let first = project_first(times[1]);
        if copies == tail || first == times[0] {
            // The final time is the projected start, or the final gap
            // consumes the entire span. Either leaves zero duration.
            return fail(WorksheetErrorCode::Div0);
        }
        !first.is_finite()
    } else {
        false
    };
    // A single trailing minimum follows a negative infinite gap.
    // With a finite projection, keep it with the preceding maximum
    // even one ULP short of the minimum (fb1 fall19).
    let trailing = if copies > 0 { tail } else { 0 };
    // With a finite projection and a zero final gap, the return starts
    // at the minimum itself. All preceding times are at or above that
    // mark. Only the last reading occupies the second slot, still dated
    // at the maximum (Excel 20625, fb1 targets50 and hold58).
    let repeated_end = trailing > 1 && !infinite_return;
    let infinite_end = trailing == 1 && !infinite_return && (final_gap / step).is_infinite();
    let mark = if repeated_end {
        positions.fill(0);
        *positions.last_mut().unwrap() = 1;
        None
    } else if infinite_end {
        // Only the forward projection overflows. The last two readings
        // share the maximum's slot and the first interior reading shares
        // the minimum's (fb1 confirm58 and return58, impulse forecasts).
        for position in &mut positions[1..] {
            *position -= 1;
        }
        None
    } else if infinite_return {
        // The infinite return across the last gap leaves both endpoints
        // with the last interior reading. Further copies advance again.
        let end = positions.len() - 1;
        positions[end] = positions[end - 1];
        None
    } else if distant_ends {
        place_distant_ends(&times, step, &mut positions, regular_run, times.len() - 2)?
    } else if let Some(end) = tail_anchor {
        place_distant_ends(&times, step, &mut positions, true, end)?
    } else {
        None
    };
    let mut extra_leading = 0;
    let mut leading_missing = 0;
    let mut leading_mark = None;
    if !repeated_end && !infinite_end && copies > trailing + 1 {
        // Count back from the returned mark across both end gaps.
        // When the right end absorbs the whole interior, project
        // from that mark itself (fb1 bound19 and both20).
        let anchor = mark.map_or(times[1], |m| {
            let interior = positions[positions.len() - 2] - positions[1];
            m - interior as f64 * step
        });
        let first = project_first(anchor);
        if !first.is_finite() {
            // An infinite projection leaves no anchor for subsequent
            // copies (fb1 round19, multi19 and perm18).
            extra_leading = copies - trailing - 1;
        } else if times[0] < first - 0.5 * step {
            // Test the half-step boundaries at the projected mark and
            // its neighbour before dividing. At -2^53 a half step can
            // round back to the mark itself (fb1 round20 and edge20).
            // Beyond the adjacent slot, use the whole distance unless
            // the step count overflows the index, as for the end gaps.
            let gap = ((first - times[0]) / step + 0.5).floor();
            if times[0] < first - step - 0.5 * step && !oversized_gap(gap) {
                leading_missing = (gap as usize).saturating_sub(1);
            }
            leading_mark = Some(first);
            extra_leading = 1;
        }
    }
    let calendar = calendar_months(step, times[0], times[times.len() - 1], &intervals, slotting);
    // A step beyond the short histogram needs an anchor (lane cbn1, run 7, Excel
    // 16.0.20625: the intervals 601.71, 190.43, 231.12, 197.96, 71.84 (step 209.32, a bin start) answer
    // in 84 of their 120 orders and are #NUM! in the 36 where neither the first interval nor two
    // adjacent ones lie within a tenth of a step; so for the five-interval set 487.44, 256.60, 146.30,
    // 217.80, 222.50 (36 of 120) and for 539.28, 446.22, 6.78, 476.40 (4 of 24); fuzz seed 20261219
    // 3,602 rows, 404 of them on window steps that are intervals, none lost on the four seed-20261217
    // re-asks). Three-point timelines with a short histogram answer without
    // one (times -528.06, 269.44, 987.51, intervals 797.51 and 718.07).
    let grid = if regular_run {
        Some(distant_grid(&times, &positions, step, mark))
    } else if matches!(slotting, Slotting::Anchored | Slotting::EndpointBin | Slotting::BinStart(_)) {
        let Some(run) = anchor_run(&times, step) else {
            return fail(WorksheetErrorCode::Num);
        };
        if huge_gaps == 0 {
            anchored_positions(&times, step, run, &mut positions, calendar, slotting)
        } else {
            None
        }
    } else {
        None
    };
    // A series that already fits one reading per period needs no
    // placement walk. Otherwise check the first two occupied slots
    // before applying the 30% limit on missing observations.
    let mut extra_first = false;
    if let Some(months) = calendar
        && let Some(grid) = &grid
        && !intervals.iter().all(|&d| run_interval(d, step))
    {
        let next = positions.partition_point(|&p| p == 0);
        // The first occupied date after the start can already be
        // several periods away. In fb1 ref13g1120, two 15-year
        // periods before day 12452 still leave a partial period
        // between the projected date and day zero.
        if next < positions.len() && calendar_gap(&times, &positions, next, grid.aligned, step, months) {
            for position in &mut positions[next..] {
                *position = position.checked_add(1).ok_or_else(|| unfinished(site))?;
            }
            extra_first = true;
        }
    }
    let last_position = *positions.last().unwrap();
    // A finite separation contributes one more observation and the
    // intervening empty slots to the 30% check (fb1 count20). Keep
    // the distinct timeline for an infinite projection (fb1 multi19).
    let separated = usize::from(leading_mark.is_some());
    let count = last_position.checked_add(1 + leading_missing + separated).ok_or_else(|| unfinished(site))?;
    let observed = 1 + separated + positions.windows(2).filter(|p| p[0] != p[1]).count();
    if observed < 2 {
        return fail(WorksheetErrorCode::Num);
    }
    let allowed_missing = count / 10 * 3 + count % 10 * 3 / 10;
    if count - observed > allowed_missing {
        return fail(WorksheetErrorCode::Num);
    }

    let last = match &grid {
        // Across an overflowing drop with an infinite return, the longer
        // end gap determines the forecast origin. A tie keeps the final
        // minimum. The largest double cannot win as a leading interval
        // (fb1 drop58 and limit58, including its immediate predecessor).
        _ if infinite_return && (final_gap >= intervals[0] || intervals[0] == f64::MAX) => times[0],
        Some(grid) => times[grid.last],
        None => times[positions.partition_point(|&position| position < last_position)],
    };
    // Apply the projected slots to the individual readings before aggregation.
    let mut time_positions = times.iter().copied().zip(positions);
    let mut current = time_positions.next().unwrap();
    let mut pairs: Vec<_> = pairs
        .into_iter()
        .map(|(time, value)| {
            if time != current.0 {
                current = time_positions.next().unwrap();
            }
            (current.1, value)
        })
        .collect();
    if trailing > 0 {
        pairs.rotate_left(trailing);
        if repeated_end {
            let (last, earlier) = pairs.split_last_mut().unwrap();
            for pair in earlier {
                pair.0 = 0;
            }
            last.0 = last_position;
        } else {
            let start = pairs.len() - trailing;
            for (i, pair) in pairs[start..].iter_mut().enumerate() {
                pair.0 = last_position + i;
            }
        }
    }
    if extra_leading > 0 {
        // The last copy is nearest to the interior in the backwards walk.
        let first_split = copies - trailing - extra_leading;
        for (i, pair) in pairs[first_split..].iter_mut().enumerate() {
            pair.0 += leading_missing + (i + 1).min(extra_leading);
        }
    }
    if let Some((i, value)) = folded_high {
        pairs.insert(i, (pairs[i].0, value));
    }
    let mut positions = Vec::with_capacity(observed);
    let mut values = Vec::new();
    let mut preparation_exact = true;
    let mut i = 0;
    while i < pairs.len() {
        let start = i;
        let time = pairs[i].0;
        while i < pairs.len() && pairs[i].0 == time {
            i += 1;
        }
        let mut group: Vec<_> = pairs[start..i].iter().map(|p| p.1).collect();
        if group.len() > 1 {
            let exact = match aggregation as u8 {
                1 => exact_total(&group)
                    .and_then(|s| exact_ratio(s, group.len() as f64))
                    .is_some(),
                7 => exact_total(&group).is_some(),
                _ => true,
            };
            preparation_exact &= exact;
        }
        // The walk accumulates each group from the last reading back
        // to the first. Cancellation distinguishes the order for both
        // sums and means (fb1 sum19 and mean19).
        let value = match aggregation as u8 {
            1 => group.iter().rev().sum::<f64>() / group.len() as f64,
            2 | 3 => group.len() as f64,
            4 => group.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            5 => {
                group.sort_by(f64::total_cmp);
                let m = group.len() / 2;
                if group.len() % 2 == 0 {
                    preparation_exact &= exact_total(&group[m - 1..=m])
                        .and_then(|s| exact_ratio(s, 2.0))
                        .is_some();
                    (group[m - 1] + group[m]) / 2.0
                } else {
                    group[m]
                }
            }
            6 => group.iter().copied().fold(f64::INFINITY, f64::min),
            7 => group.iter().rev().sum(),
            _ => unreachable!(),
        };
        positions.push(time);
        values.push(value);
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(unfinished(site));
    }
    let mut completed = Vec::with_capacity(count);
    completed.push(values[0]);
    for (i, pair) in positions.windows(2).enumerate() {
        let gap = pair[1] - pair[0];
        let start = completed.len();
        completed.resize(start + gap - 1, 0.0);
        if completion != 0.0 && gap > 1 {
            let endpoints = if i < extra_leading {
                // Fill from the projected date. At this magnitude
                // subtracting one step can leave it unchanged (fb1 fillcheck20).
                leading_mark.map(|mark| (times[0], mark, step))
            } else {
                // The extra calendar slot and a calendar selected by a
                // histogram bin interpolate by period, even when the dates
                // are uneven (fb1 edge14l and quartertail18).
                grid.as_ref()
                    .filter(|_| i != 0 || !extra_first)
                    .filter(|_| calendar.is_none() || !matches!(slotting, Slotting::BinStart(_)))
                    .map(|g| {
                        // Monthly, quarterly and half-year dates locate the
                        // slots. Interpolate in whole periods, multiplying
                        // the change before dividing by the period count.
                        // Scaling both distances by 178.98911036467177 days
                        // changes three of four fills in fb1 avg11c960.
                        if calendar.is_some_and(|months| months < 12) {
                            (0.0, gap as f64, 1.0)
                        } else {
                            (g.times[i - extra_leading], g.times[i + 1 - extra_leading], step)
                        }
                    })
            };
            let mut time = endpoints.map_or(0.0, |(_, next, _)| next);
            // Count back one step at a time. Storing each subtraction matters
            // when two or more slots need filling (Excel 16.0.20625).
            for j in (1..gap).rev() {
                let cell = &mut completed[start + j - 1];
                if let Some((previous, next, stride)) = endpoints
                    && previous < next
                {
                    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_sub};
                    time = excel_x87_sub(time, stride);
                    let change = excel_x87_sub(values[i + 1], values[i]);
                    let product = excel_x87_mul(change, excel_x87_sub(time, previous));
                    let delta = excel_x87_div(product, excel_x87_sub(next, previous));
                    if delta.is_finite() {
                        preparation_exact = false;
                        *cell = excel_x87_add(values[i], delta);
                        continue;
                    }
                }
                let exact = exact_sum(values[i + 1], -values[i]).and_then(|difference| {
                    let fraction = exact_ratio(j as f64, gap as f64)?;
                    let product = difference * fraction;
                    if difference.mul_add(fraction, -product) != 0.0 {
                        return None;
                    }
                    exact_sum(values[i], product)
                });
                preparation_exact &= exact.is_some();
                *cell = values[i] + (values[i + 1] - values[i]) * (j as f64 / gap as f64);
            }
        }
        completed.push(values[i + 1]);
    }
    if completed.iter().any(|v| !v.is_finite()) {
        return Err(unfinished(site));
    }
    Ok(Series {
        calendar,
        values: completed,
        first: times[0],
        last,
        step,
        check_slot_start: slotting == Slotting::Consecutive || regular_run,
        preparation_exact,
        directly_observed: uniform && pairs.len() == times.len(),
    })
}

struct GridTimes {
    /// Time of each occupied slot, used to complete gaps.
    times: Vec<f64>,
    /// Observation used to measure the forecast horizon.
    last: usize,
    /// Observation from which to count back on the calendar.
    aligned: usize,
}

/// When a tail skips or shares slots, measure its final slot
/// from the end of the run. Then count back across the gaps.
/// Excel 16.0.20625, fb1 inter18: from day 700 at step 104.28571428571428
/// the last mark for day 1203 is 700 + 5 steps. Day 1005 aligns on
/// the way back. Adding later readings distinguishes projecting the
/// final mark once from advancing the grid one step at a time.
/// Return the index of the nearest reading in the final slot.
fn place_tail(times: &[f64], step: f64, months: Option<i64>, slots: &mut [f64], grid: &mut [f64]) -> Option<usize> {
    let project = |from: f64, to: f64| {
        let (count, mark) = if let Some(k) = months {
            // As in the prefix walk, the later calendar date wins a tie.
            // From day 623, day 485 is halfway between 439 and 531
            // (fb1 checkgap21). It belongs to 531, one quarter back.
            let raw = calendar_horizon(from, to, k)?;
            let count = if raw.fract() == -0.5 { raw.trunc() } else { raw.round() };
            (count, calendar_dates(from, k, true)(count as i64))
        } else {
            let raw = (to - from) / step;
            // As in the walk from the run, an adjacent half-step
            // tie goes to the later slot. At step 112, an offset of
            // -168 therefore goes back one slot (fb1 tail22).
            let count = if raw.fract() == -0.5 && raw > -2.0 {
                raw.trunc()
            } else {
                raw.round()
            };
            (count, from + count * step)
        };
        Some((count, mark))
    };
    let last = times.len() - 1;
    let (count, mut projected) = project(times[0], times[last])?;
    slots[last] = slots[0] + count;
    let align = |time: f64, mark: f64| (time - mark).abs() <= 0.1 * step;
    grid[last] = if count != 0.0 && align(times[last], projected) { times[last] } else { projected };
    // Compare readings in a shared slot to the projected mark, before
    // alignment. Walking backwards keeps the later one on a tie. At
    // mark 600, 590 loses to 610 but 591 wins (fb1 walk11b).
    let mut nearest = last;
    let mut horizon = last;
    for i in (1..last).rev() {
        let (shift, mark) = project(grid[i + 1], times[i])?;
        slots[i] = slots[i + 1] + shift;
        if shift != 0.0 {
            projected = mark;
            nearest = i;
        } else if months.is_none() && (times[i] - projected).abs() < (times[nearest] - projected).abs() {
            nearest = i;
            if slots[i] == slots[last] {
                horizon = i;
            }
        }
        grid[i] = if nearest == i && align(times[i], projected) { times[i] } else { mark };
    }
    if months.is_some() {
        split_calendar_slots(times, step, slots, grid, last);
    } else if slots[0] == slots[1] && grid[1] - times[0] > 0.5 * step {
        // After realignment on the return walk the first mark can
        // be more than half a step beyond the run (fb1 det12q).
        // The run then ends one slot before that mark.
        for slot in &mut slots[1..] {
            *slot += 1.0;
        }
    } else if slots[0] == slots[1] {
        // The run's endpoint can share a slot whose mark has moved
        // out of reach. Three 12s and 170 project to 206, then back
        // to 6. The reading at 12 aligns, leaving 194 between marks.
        if !align(times[0], grid[1]) {
            grid[0] = grid[1];
        }
        if slots[0] == slots[last] && (times[0] - projected).abs() < (times[horizon] - projected).abs() {
            horizon = 0;
        }
    }
    slots.windows(2).all(|p| p[0] <= p[1]).then_some(horizon)
}

/// Count back from the final mark across a skip. Keep the interpolation
/// marks and the horizon together if the walk returns to the anchor.
/// Even an aligned first reading can lose to a nearer one in the same
/// slot. In fb1 ref13g1120 row 99 the last reading is 4.096526 steps
/// from the anchor. One step back picks 3.096526 over 3.091517.
fn realign_across_gap(times: &[f64], step: f64, slots: &mut [f64], grid: &mut [f64]) -> Option<usize> {
    // The last slot of the run may contain several readings (fb1 ref13g).
    let first = slots.partition_point(|&slot| slot == slots[0]);
    let gap = slots.get(first)? - slots[0];
    if gap <= 1.0 {
        return None;
    }

    let mut projected = slots.to_vec();
    let mut marks = grid.to_vec();
    let horizon = place_tail(times, step, None, &mut projected, &mut marks)?;
    let back = marks[first] - (projected[first] - projected[0]) * step;
    if (back - times[0]).abs() > 0.1 * step {
        return None;
    }
    slots.copy_from_slice(&projected);
    grid.copy_from_slice(&marks);
    Some(horizon)
}

// A quarter can be wider than the histogram step. Two readings
// nearest the same calendar mark still need separate slots if the
// earlier one is over half a reported step away (fb1 checkq18).
fn split_calendar_slots(times: &[f64], step: f64, slots: &mut [f64], grid: &[f64], end: usize) {
    let mut extra = 0.0;
    for i in 1..end {
        let split = slots[i] == slots[i + 1] && (grid[i] - times[i]).abs() > 0.5 * step;
        slots[i] += extra;
        if split {
            extra += 1.0;
        }
    }
    for slot in &mut slots[end..] {
        *slot += extra;
    }
}

/// Find the slot preceding each calendar mark, counting back from
/// the end of the run. A half-period tie goes to the later slot.
/// Test the half-step distance separately because calendar periods
/// vary in length. In fb1 checkgap21, days 93 and 177 share a slot
/// when followed by 304, 404 and 504 at a step of 93 days.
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
        let raw = calendar_horizon(mark, times[i], months)?;
        let mut shift = (raw + 0.5).floor();
        if shift == -1.0 && mark - times[i] <= 0.5 * step {
            shift = 0.0;
        }
        let at = calendar_dates(mark, months, true)(shift as i64);
        slots[i] = slots[i + 1] + shift;
        grid[i] = if shift != 0.0 && (at - times[i]).abs() <= 0.1 * step { times[i] } else { at };
    }
    split_calendar_slots(times, step, slots, grid, end);
    slots[..=end].windows(2).all(|p| p[0] <= p[1]).then_some(())
}

/// Excel 16.0.20625, dc-d53zp. Count in both directions from the run.
/// A reading within a tenth of a step of a new slot becomes the anchor
/// for later readings in that direction. More distant readings occupy
/// their nearest slot without changing the anchor. For example, on 0,100,200,300,370,422 the two
/// final readings share slot four. The nearest, 422, sets the horizon.
/// With 390 in place of 370, the horizon is measured from 390 instead.
fn anchored_positions(
    times: &[f64],
    step: f64,
    (origin, end): (usize, usize),
    positions: &mut [usize],
    months: Option<i64>,
    slotting: Slotting,
) -> Option<GridTimes> {
    // When the selected run starts in the first period, its preceding
    // mark clips to zero. Align forward by calendar date.
    let calendar = months.filter(|&k| calendar_dates(times[origin], k, true)(-1) == 0.0);
    let mut slots = vec![0.0; times.len()];
    let mut grid = times.to_vec();
    let mut last = origin;
    let mut aligned = origin;
    // At a shared first slot, count back from the reading closest
    // to one step before the next observation. Keep the later one
    // on a tie, as at the end of a run. At step 100 before day 909,
    // 816 beats 818 and realigns at 707 (fb1 loss12h and loss12i).
    let earlier = origin > 0 && origin < end && {
        let next = times[origin + 1];
        (next - times[origin - 1] - step).abs() < (next - times[origin] - step).abs()
    };
    // A regular interval can still miss the alignment band when
    // the projected time rounds. Walk back through the run itself.
    // Shared starts already have a selected reading, and calendar
    // periods have their own backward walk below.
    let back = if earlier {
        origin - 1
    } else if months.is_none() {
        // A contiguous tail can realign at its end even if one
        // interval missed the run. In fb1 rep11a1120 row 42, 159 is
        // within a tenth of a step of -44 + 2 steps. Counting back
        // aligns at 67 and misses -44, moving the earlier gap.
        let last = times.len() - 1;
        let projected = times[end] + (last - end) as f64 * step;
        if (times[last] - projected).abs() <= 0.1 * step
            && times[end..].windows(2).all(|p| ((p[1] - p[0]) / step).round() == 1.0)
        {
            last
        } else {
            end
        }
    } else {
        origin
    };
    for (reverse, start) in [(true, back), (false, origin)] {
        let mut anchor = start;
        let mut nearest = start;
        let mut best = 0.0;
        let count = if reverse { start } else { times.len() - start - 1 };
        for j in 1..=count {
            let i = if reverse { start - j } else { start + j };
            let distance = times[i] - times[anchor];
            let raw = distance / step;
            if !raw.is_finite() {
                // A long span can overflow even with finite individual gaps.
                // Keep the walk in this case.
                return None;
            }
            // An adjacent half-step tie goes to the later slot. Measure
            // adjacency from the previous occupied slot, even if it did
            // not reset the anchor. A gap across missing slots rounds
            // away from the anchor (fb1 det12h through det12p).
            let adjacent = reverse && raw.fract() == -0.5 && slots[i + 1] - slots[anchor] - raw < 2.0;
            let shift = if adjacent { raw.trunc() } else { raw.round() };
            slots[i] = slots[anchor] + shift;
            let offset = shift * step;
            let error = match calendar {
                Some(months) if shift > 0.0 => {
                    let at = calendar_dates(times[anchor], months, true);
                    (times[i] - at(shift as i64)).abs()
                }
                // At a step of 1150/11 the mark from 610 rounds
                // inside the band around 495. From 710 it rounds
                // outside the band around 595 (fb1 loss12d).
                _ if reverse => (times[i] - (times[anchor] + offset)).abs(),
                _ => (distance - offset).abs(),
            };
            if shift != 0.0 && error <= 0.1 * step {
                anchor = i;
                nearest = i;
                best = 0.0;
            } else {
                // Outside the alignment band, the later reading wins an
                // equal-distance tie (370 and 430 around slot 400).
                if slots[i] != slots[nearest] || (best != 0.0 && error <= best) {
                    nearest = i;
                    best = error;
                }
                let prev = if reverse { i + 1 } else { i - 1 };
                grid[i] = grid[prev] + (slots[i] - slots[prev]) * step;
            }
        }
        if !reverse {
            last = nearest;
            // The run was selected by elapsed intervals. Count back
            // from at least its end, even if its final gap misses the
            // calendar date. At days 1, 93, 193.5 the gap of 100.5 is
            // within 9.2 of 92 but misses 2 July by 9.5 (fb1 edge14r).
            aligned = if calendar.is_some() { anchor.max(end) } else { anchor };
        }
    }
    // For periods shorter than a year, measure the final slot
    // from the end of the run. In fb1 vote21 a final gap of 230
    // days can round to three quarters even with a 94-day step.
    let subannual = months.filter(|&k| k < 12);
    if let Some(k) = subannual {
        if end + 1 < times.len() && !matches!(slotting, Slotting::BinStart(_)) {
            let i = times.len() - 1;
            let proposed = slots[end] + calendar_horizon(times[end], times[i], k)?.round();
            if proposed >= slots[i - 1] {
                slots[i] = proposed;
            }
        }
        // A run starting at the first reading can drift by more than
        // half a calendar period before the first irregular gap. Count
        // back through the interior of the run. In fb1 compact22, day
        // 801 projects to 711, ten days away from 701. The missed
        // alignment leaves an empty quarter between days 201 and 301.
        // Leave the first interval to calendar_gap, which also handles
        // a clipped first period and later realignments (fb1 vote21).
        if origin == 0 && end + 1 < times.len() {
            place_calendar_prefix(&times[1..], step, k, end - 1, &mut slots[1..], &mut grid[1..])?;
            slots[0] = slots[1] - 1.0;
        } else if slots[origin] > slots[0] {
            // Leave a shared first slot to calendar_gap. At a later
            // shared slot count back from the reading nearer the
            // mark one period before the next observation. One
            // quarter before 1109.125 is 1017.125, so 1019 wins over
            // 1008 even though the gap from 1008 exceeds 1.1 steps.
            let mut start = end;
            if end + 2 < times.len() && slots[end + 1] == slots[end] && slots[end + 2] == slots[end] + 1.0 {
                let at = calendar_dates(times[end + 2], k, true)(-1);
                let error = (times[end] - at).abs();
                if error <= 0.1 * step && (times[end + 1] - at).abs() <= error {
                    start += 1;
                }
            }
            place_calendar_prefix(times, step, k, start, &mut slots, &mut grid)?;
        }
    }
    // A short gap outside the alignment band can still advance one
    // slot. When later readings share a slot, count back from the
    // projected end. After three 112s, ten 100s and 140, the fifth
    // and sixth 100s share a slot (fb1 inside22 and tail22).
    // When two readings share the run's last slot, the later
    // reading can anchor the prefix. Project the final mark from
    // the first reading in that slot (fb1 ref13g). In wide11a the
    // last reading is 5.52 steps away. Resetting at the next reading
    // leaves only two missing slots instead of three out of nine.
    let shared_end = months.is_none() && origin == end && end > 0 && slots[end - 1] == slots[end];
    let tail = &slots[end..];
    let skips = tail.windows(2).any(|p| p[1] - p[0] > 1.0);
    let next = tail.get(1).map(|&slot| slot - tail[0]);
    // A reading outside the alignment band can share the last
    // slot or advance one slot. Either way, project the final mark
    // before counting back, even when the forward walk found no
    // collisions. After 100s, gaps of 50 and 160 put the last mark
    // at 210. Counting back puts 50 in slot zero (fb1 compact22).
    let off_grid = months.is_none() && next.is_some_and(|gap| {
        gap <= 1.0 && (times[end + 1] - times[end] - gap * step).abs() > 0.1 * step
    });
    let mut projected_tail = if off_grid {
        true
    } else if next == Some(1.0) {
        (shared_end && skips)
            || (matches!(slotting, Slotting::BinStart(_)) && (subannual.is_some() || skips))
    } else {
        // After a skip, count back from the final mark if the walk
        // never realigns or the later slots have no regular interval.
        // In fb1 calendar21 the final 100s are over 1.1 steps each.
        // Their combined displacement can still put the last reading
        // within a tenth of a step of the grid.
        let unaligned = next.is_some_and(|gap| gap > 1.0)
            && (aligned == end
                || (tail[tail.len() - 1] > tail[1]
                    && !times[end + 1..].windows(2).any(|p| run_interval(p[1] - p[0], step))));
        // A shared endpoint leaves two possible origins for the
        // projection. Count back from the final mark projected from
        // the first reading, even if neither reading aligns with its
        // successor. In fb1 ref13g480 row 93 the next gap is 1.10015
        // steps and the final mark is five steps from the first.
        months.is_none() && (unaligned || (next == Some(0.0) && skips))
    };
    if projected_tail {
        let start = end - usize::from(shared_end);
        let horizon = place_tail(&times[start..], step, months, &mut slots[start..], &mut grid[start..])?;
        if off_grid {
            last = start + horizon;
        }
    } else if months.is_none() && skips
        && let Some(horizon) = realign_across_gap(&times[end..], step, &mut slots[end..], &mut grid[end..])
    {
        projected_tail = true;
        last = end + horizon;
    }
    // Keep one time per occupied slot. A forward gap can use both
    // observed endpoints when the later observation aligns to the
    // grid and the gap also aligns locally. Otherwise fill whole
    // steps from the preceding grid point (fb1 loss12a through d).
    let mut before = 0;
    let mut occupied = 1;
    for i in 1..slots.len() {
        positions[i] = (slots[i] - slots[0]) as usize;
        let gap = slots[i] - slots[before];
        if gap == 0.0 {
            continue;
        }
        let error = (times[i] - times[before]) - gap * step;
        if i > origin && gap > 1.0 && !projected_tail {
            if grid[i] == times[i] && error.abs() <= 0.1 * step {
                grid[occupied - 1] = times[before];
                grid[occupied] = times[i];
            } else {
                grid[occupied] = grid[occupied - 1] + gap * step;
            }
        } else {
            grid[occupied] = grid[i];
        }
        // A shared slot before a gap can supply more than one
        // interpolation endpoint. Count back from the next mark and
        // use the nearest aligned reading, keeping the later on a tie.
        if gap > 1.0 && i > before + 1 && months.is_none() {
            let at = grid[occupied] - gap * step;
            let mut error = 0.1 * step;
            for &time in &times[before..i] {
                let distance = (time - at).abs();
                if distance <= error {
                    grid[occupied - 1] = time;
                    error = distance;
                }
            }
        }
        occupied += 1;
        before = i;
    }
    grid.truncate(occupied);
    Some(GridTimes { times: grid, last, aligned })
}

fn run_interval(distance: f64, step: f64) -> bool {
    distance > 0.9 * step && distance < 1.1 * step
}

/// The first and last indices of the run used for placement.
fn anchor_run(times: &[f64], step: f64) -> Option<(usize, usize)> {
    let n = times.len();
    let mut runs = Vec::new();
    let mut start = 0;
    for i in 1..=n {
        // Strictly inside 0.9 to 1.1 steps (lane cbn1, run 7: times 0, 7, 107, 217 answer 100 with
        // 110 below 1.1 * 100 = 110.00000000000001; 19 rows of fuzz seed 20261219 whose 231.122 equals
        // 1.1 times the step 210.111 are #NUM!).
        if i == n || !run_interval(times[i] - times[i - 1], step) {
            runs.push((start, i - start));
            start = i;
        }
    }
    // Score each aligned run by the number of gaps and the
    // distance of its end from the start of the series. On two
    // runs of lengths 8 and 5, a half step between them anchors
    // on the left but a step and a half anchors on the right.
    // Excel 16.0.20625, fb1 det12l and det12n.
    let mut origin = None;
    let mut best = 0.0;
    for (start, length) in runs {
        if length < 3 && !(start == 0 && length == 2) {
            continue;
        }
        let end = start + length - 1;
        let score = (length - 1) as f64 * (times[end] - times[0]);
        if score > best {
            best = score;
            origin = Some((start, end));
            // Two observations can occupy the last slot of the run.
            // If skipping one still spans one step, count back from
            // the reading nearest to one step before the next slot.
            // On a tie use the later reading (fb1 loss12f through j).
            if end + 2 < n {
                let distance = times[end + 2] - times[end];
                let next = times[end + 2] - times[end + 1];
                if run_interval(distance, step) && (next - step).abs() <= (distance - step).abs() {
                    origin = Some((end + 1, end + 1));
                }
            }
        }
    }
    origin
}

/// Sufficient exact-arithmetic region for the initial ordinary least-squares
/// trend and its zero innovations. The bound follows the moment sums' n^3
/// growth and binary64's 53 bits; it is not a cutoff fitted to answer counts.
fn quantum_exponent(y: &[f64]) -> i32 {
    y.iter()
        .filter(|&&v| v != 0.0)
        .map(|v| {
            let raw = v.to_bits() & 0x7fff_ffff_ffff_ffff;
            let exp = ((raw >> 52) & 0x7ff) as i32;
            let mantissa = (raw & ((1u64 << 52) - 1)) | (1u64 << 52);
            exp - 1023 - 52 + mantissa.trailing_zeros() as i32
        })
        .min()
        .unwrap_or(0)
}

fn exact_scaled_history(y: &[f64]) -> Option<(f64, Vec<f64>)> {
    let n = y.len();
    let minimum = quantum_exponent(y);
    if !(-900..=900).contains(&minimum) {
        return None;
    }
    let quantum = 2.0_f64.powi(minimum);
    let bound = (1u64 << 50) as f64 / (n as f64).powi(3);
    let scaled: Vec<_> = y.iter().map(|v| v / quantum).collect();
    if scaled
        .iter()
        .any(|v| !v.is_finite() || v.fract() != 0.0 || v.abs() > bound)
    {
        return None;
    }
    Some((quantum, scaled))
}

fn exact_trend(y: &[f64]) -> Option<f64> {
    let (quantum, scaled) = exact_scaled_history(y)?;
    let difference = scaled[1] - scaled[0];
    if scaled
        .iter()
        .enumerate()
        .any(|(i, &v)| v != scaled[0] + i as f64 * difference)
    {
        return None;
    }
    let trend = difference * quantum;
    // The observed nonseasonal default is alpha .9, beta .001, gamma 2^-52.
    // Require the actual state updates to retain zero innovations as well.
    let mut level = y[0];
    for &v in &y[1..] {
        let prediction = level + trend;
        if prediction != v {
            return None;
        }
        level = 0.9 * v + (1.0 - 0.9) * prediction;
        if level != v {
            return None;
        }
    }
    Some(trend)
}

/// TwoSum retains the addition's rounding residue. Final extrapolation is
/// admitted only when its product and sum are exact; private rounded expression
/// order outside this region has not been identified.
fn sum_and_error(a: f64, b: f64) -> Option<(f64, f64)> {
    let sum = a + b;
    let part = sum - a;
    let residue = (a - (sum - part)) + (b - part);
    sum.is_finite().then_some((sum, residue))
}

fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let (sum, residue) = sum_and_error(a, b)?;
    (residue == 0.0).then_some(sum)
}

/// Verify the five-point regression against an exact centered numerator.
/// The division is correctly rounded; agreement proves the initial slope
/// did not depend on the ordinary moment sums' rounding.
fn exact_centered_five_slope(y: &[f64]) -> bool {
    if y.len() != 5 {
        return false;
    }
    let Some(outer) = exact_sum(y[4], -y[0]) else { return false };
    let Some(inner) = exact_sum(y[3], -y[1]) else { return false };
    let twice = 2.0 * outer;
    if !twice.is_finite() || 2.0_f64.mul_add(outer, -twice) != 0.0 {
        return false;
    }
    let Some(numerator) = exact_sum(twice, inner) else { return false };
    regression_slope(y) == numerator / 10.0
}

/// Excel 20527's five-point detector returns zero for strictly curved data.
/// Exact differences keep rounding from inventing or removing a turn.
fn strictly_curved_five(y: &[f64]) -> bool {
    if y.len() != 5 || y.iter().any(|&v| {
        v != 0.0 && !(2.0_f64.powi(-300)..=2.0_f64.powi(300)).contains(&v.abs())
    }) {
        return false;
    }
    let mut differences = [0.0; 4];
    for (i, pair) in y.windows(2).enumerate() {
        let Some(difference) = exact_sum(pair[1], -pair[0]) else {
            return false;
        };
        differences[i] = difference;
    }
    differences.windows(2).all(|pair| pair[0] < pair[1])
        || differences.windows(2).all(|pair| pair[0] > pair[1])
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
    stored(stored(n * sxy) - stored(sx * sy)) / (n * sxx - sx * sx)
}

/// Verify that the moment-based slope is the correctly rounded centered
/// regression, without requiring every intermediate sum to be exact.
fn verified_regression_slope(y: &[f64]) -> bool {
    let denominator = match y.len() {
        5 => 10.0,
        7 => 28.0,
        _ => return false,
    };
    let slope = regression_slope(y);
    if slope == 0.0 || !slope.is_finite() {
        return false;
    }
    let mut high = 0.0;
    let mut low = 0.0;
    for (i, &value) in y.iter().enumerate() {
        let weight = i as f64 - (y.len() / 2) as f64;
        let product = value * weight;
        let product_error = value.mul_add(weight, -product);
        let Some((sum, carry)) = sum_and_error(high, product) else { return false };
        high = sum;
        let Some(accumulated) = exact_sum(low, carry).and_then(|x| exact_sum(x, product_error)) else {
            return false;
        };
        low = accumulated;
    }
    let product = slope * denominator;
    if !product.is_finite() {
        return false;
    }
    let product_error = slope.mul_add(denominator, -product);
    let Some(delta) = exact_sum(high, -product).and_then(|x| {
        exact_sum(low, -product_error).and_then(|y| exact_sum(x, y))
    }) else {
        return false;
    };
    // Compare the exact numerator residual with the two adjacent rounding
    // boundaries. Ties remain refused rather than assuming a tie rule here.
    let lower = (slope - slope.next_down()) * (denominator / 2.0);
    let upper = (slope.next_up() - slope) * (denominator / 2.0);
    -lower < delta && delta < upper
}

fn verified_five_point_extension(y: &[f64]) -> bool {
    if y.len() != 5 || !verified_regression_slope(y) {
        return false;
    }
    let slope = regression_slope(y);
    let mut extended = y.to_vec();
    for j in 5..7 {
        extended.push(y[j % 2] + (j - j % 2) as f64 * slope);
    }
    verified_regression_slope(&extended)
}

/// Keep squared curvature above the binary64 rounding floor for the history's
/// scale. Nearly linear histories need the unidentified confidence arithmetic.
fn resolved_five_point_curvature(y: &[f64]) -> bool {
    if y.len() != 5 {
        return false;
    }
    let scale = y.iter().fold(0.0_f64, |largest, value| largest.max(value.abs()));
    // sqrt(binary64 epsilon) is exactly 2^-26.
    let bound = scale * 2.0_f64.powi(-26);
    let mut steps = [0.0; 4];
    for (i, pair) in y.windows(2).enumerate() {
        let Some(step) = exact_sum(pair[1], -pair[0]) else { return false };
        steps[i] = step;
    }
    steps.windows(2).all(|pair| {
        exact_sum(pair[1], -pair[0]).is_some_and(|curvature| curvature.abs() > bound)
    })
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

fn initial_slope(y: &[f64]) -> f64 {
    if y.len() >= 7 {
        regression_slope(y)
    } else {
        regression_slope(&extended_history(y))
    }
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
    fn run(y: &[f64], alpha: f64, beta: f64, validation: Option<usize>) -> Self {
        Self::run_initialized(
            y,
            alpha,
            beta,
            validation,
            Initial {
                level: y[0],
                trend: initial_slope(y),
                seasons: vec![0.0; 2],
                period: 2,
                gamma: f64::EPSILON,
            },
        )
    }

    fn run_initialized(
        y: &[f64],
        alpha: f64,
        beta: f64,
        validation: Option<usize>,
        initial: Initial,
    ) -> Self {
        use crate::ported::excel_numeric::{
            excel_x87_add as add, excel_x87_mul as mul, excel_x87_sub as sub,
        };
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
        let mae = self.errors[start..]
            .iter()
            .fold(0.0, |sum, &v| stored(sum + v.abs()))
            / count as f64;
        // STAT 7 uses the same stored squares as the confidence interval,
        // over the validation tail. Touchstone Excel 16.0.20625 (dc-mw0yz)
        // separates the product, running sum and square-root stores.
        let variance = self.squared_errors(start) / count as f64;
        let rmse = crate::ported::excel_numeric::excel_sqrt_staged(variance);
        let smape = (start..y.len()).fold(0.0, |sum, j| {
            let denominator = stored(y[j].abs() + self.predictions[j].abs()) / 2.0;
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

/// Seasonal affine histories in the measured exact-arithmetic region. Period
/// two starts at five observations and permits an unfinished final cycle.
/// Every innovation is calculated by the application's shared loop.
/// The zero objective retains the measured starting parameters; a nonzero
/// innovation needs the still unidentified seasonal initialisation/search.
fn exact_seasonal(
    site: &Site<'_>,
    y: &[f64],
    period: usize,
    output: Output,
    statistic: f64,
    horizon: f64,
    automatic: bool,
) -> Step<CalcValue> {
    if !(5..=32).contains(&y.len())
        || !(2..=8).contains(&period)
        || (period != 2
            && (y.len() % period != 0 || y.len() < 2 * period
        // Three cycles give every phase a measured initial mean. R39 also
        // proved the shorter power-of-two histories starting at eight values.
        || (y.len() < 3 * period && (!period.is_power_of_two() || y.len() < 8))))
        || y.iter()
            .any(|&v| v != 0.0 && !(2.0_f64.powi(-400)..=2.0_f64.powi(400)).contains(&v.abs()))
    {
        return Err(unfinished(site));
    }
    // R48's short/partial-cycle proofs identify detection, fitted parameters
    // and zero variance. Fresh lattice-edge forecasts expose an unidentified
    // publication step when a large affine component cancels near zero.
    // Keep the entire newly extended forecast consumer refused; the previously
    // measured complete-cycle forecast region retains its existing checks.
    if output == Output::Forecast
        && period == 2
        && (y.len() < 6 || y.len() % 2 != 0 || (automatic && y.len() < 8))
    {
        return Err(unfinished(site));
    }
    let differences: Vec<_> = (0..period)
        .map(|j| exact_sum(y[j + period], -y[j]))
        .collect::<Option<_>>()
        .ok_or_else(|| unfinished(site))?;
    let trend = exact_total(&differences)
        .and_then(|v| exact_ratio(v, (period * period) as f64))
        .ok_or_else(|| unfinished(site))?;
    let mut adjusted = Vec::with_capacity(period);
    for (j, &v) in y.iter().take(period).enumerate() {
        let product = j as f64 * trend;
        if (j as f64).mul_add(trend, -product) != 0.0 {
            return Err(unfinished(site));
        }
        adjusted.push(exact_sum(v, -product).ok_or_else(|| unfinished(site))?);
    }
    let level = exact_total(&adjusted)
        .and_then(|v| exact_ratio(v, period as f64))
        .ok_or_else(|| unfinished(site))?;
    let mut seasons = vec![0.0; period];
    for (target, &v) in seasons.iter_mut().zip(&adjusted) {
        *target = exact_sum(v, -level).ok_or_else(|| unfinished(site))?;
    }
    if exact_total(&seasons[..period]) != Some(0.0) {
        return Err(unfinished(site));
    }
    let mut lattice = y.to_vec();
    lattice.extend_from_slice(&adjusted);
    lattice.extend_from_slice(&seasons[..period]);
    lattice.extend([level, trend]);
    let minimum = quantum_exponent(&lattice);
    if !(-900..=900).contains(&minimum) {
        return Err(unfinished(site));
    }
    let quantum = 2.0_f64.powi(minimum);
    let bound = (1u64 << 50) as f64 / (y.len() as f64).powi(3);
    if lattice.iter().any(|v| (v / quantum).abs() > bound) {
        return Err(unfinished(site));
    }
    if exact_sum(level, seasons[0]) != Some(y[0]) {
        return Err(unfinished(site));
    }
    let model = Model::run_initialized(
        y,
        0.751,
        0.001,
        None,
        Initial {
            level,
            trend,
            seasons,
            period,
            gamma: 0.001,
        },
    );
    if model.errors.iter().any(|&v| v != 0.0) {
        return Err(unfinished(site));
    }
    // Fresh automatic profiles distinguish a nonzero alternating component
    // from the affine case. Other detector shapes remain unidentified.
    if automatic && (period != 2 || model.seasons[0] == model.seasons[1]) {
        return Err(unfinished(site));
    }
    match output {
        Output::Forecast => {
            if horizon < 0.0 {
                return Err(unfinished(site));
            }
            let product = horizon * model.trend;
            if !product.is_finite() || horizon.mul_add(model.trend, -product) != 0.0 {
                return Err(unfinished(site));
            }
            let phase = ((y.len() - 1) as u64 + horizon as u64) % period as u64;
            let projected = exact_sum(model.level, product).ok_or_else(|| unfinished(site))?;
            site.number(
                exact_sum(projected, model.seasons[phase as usize])
                    .ok_or_else(|| unfinished(site))?,
            )
        }
        // The measured zero innovations imply zero forecast variance at every
        // admitted horizon. No general seasonal variance expression is assumed.
        Output::Confidence => site.number((model.squared_errors(0) / y.len() as f64).sqrt()),
        Output::Statistic => {
            let statistics = model.statistics(y, period);
            site.number(match statistic as u8 {
                1 => 0.751,
                2 | 3 => 0.001,
                4..=7 => statistics[statistic as usize - 4],
                _ => unreachable!(),
            })
        }
        Output::Seasonality => site.number(period as f64),
    }
}

fn nonseasonal(
    site: &Site<'_>,
    y: &[f64],
    output: Output,
    statistic: f64,
    horizon: f64,
    confidence: f64,
) -> Step<CalcValue> {
    nonseasonal_fit(site, y, output, statistic, horizon, confidence, false)
}

/// The nonseasonal fit. `general` admits the histories outside the measured
/// exact region (long, constant or extreme-scale histories): the same
/// recurrence and search, without the claim that its rounding is Excel's.
fn nonseasonal_fit(
    site: &Site<'_>,
    y: &[f64],
    output: Output,
    statistic: f64,
    horizon: f64,
    confidence: f64,
    general: bool,
) -> Step<CalcValue> {
    if !general
        && y.iter()
            .any(|&v| v != 0.0 && !(2.0_f64.powi(-400)..=2.0_f64.powi(400)).contains(&v.abs()))
    {
        return Err(unfinished(site));
    }
    // Gamma does not require the unidentified initial states. Fresh short and
    // rounded-constant selections retain the same two epsilon seasonal states.
    if output == Output::Statistic && statistic == 3.0 && (general || (3..=32).contains(&y.len())) {
        return site.number(f64::EPSILON);
    }
    if !general && !(3..=32).contains(&y.len()) {
        return Err(unfinished(site));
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
    // The exact-affine route has already failed here. Rounded constant
    // initialisation changes the search parameters in retained adjacent probes.
    if !general && y.iter().all(|&v| v == y[0]) {
        return Err(unfinished(site));
    }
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
        let limit = (best * 0.1) / 0.1;
        let score = Model::run(search_history, alpha, beta, validation).squared_errors_until(0, limit);
        if score < best {
            best = score;
            chosen = (alpha, beta);
        }
    }
    if !best.is_finite() && !general {
        return Err(unfinished(site));
    }
    let (alpha, mut beta) = chosen;
    let mut model = Model::run(y, alpha, beta, None);
    let squared_errors = model.squared_errors(0);
    let statistics = model.statistics(y, 1);
    model.finish(y, &mut beta);
    // A flat fit with no innovations forecasts from the last observation.
    // These can differ when a subtraction overflowed (e.g. [MAX, -MAX]).
    if model.trend == 0.0 && model.errors.iter().all(|&e| e == 0.0) {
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
        Output::Statistic => site.number(match statistic as u8 {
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
            general,
        ),
        Output::Seasonality => unreachable!(),
    }
}

/// The seasonal phase of an integer horizon from the last observation; negative
/// horizons (targets inside the history) count backwards.
fn season_phase(n: usize, horizon: f64, period: usize) -> usize {
    ((n as i64 - 1) + horizon as i64).rem_euclid(period as i64) as usize
}

/// Excel's closed-form class-1 additive-error variance factor at integer
/// horizon `h` (32-bit wrapped `2h-1`; negative wrap clamps to zero).
fn horizon_variance(h: f64, alpha: f64, beta: f64, gamma: f64, period: usize) -> f64 {
    let k = ((h - 1.0) / period as f64).floor();
    let p = period as f64;
    let twice_h_minus_one = (h as i32).wrapping_mul(2).wrapping_sub(1) as f64;
    let variance = 1.0
        + (h - 1.0)
            * ((h * alpha * beta + h * twice_h_minus_one * beta * beta / 6.0) + alpha * alpha);
    let seasonal_variance = gamma * k * ((2.0 * alpha + gamma) + p * beta * (k + 1.0));
    crate::ported::excel_numeric::excel_x87_add(variance, seasonal_variance).max(0.0)
}

/// Publish a FORECAST.ETS.CONFINT value at integer or fractional horizon `h`.
/// Fractional horizons linearly interpolate the forecast error variance
/// `mse * horizon_variance(...)` between floor(h) (zero at 0) and floor(h) + 1
/// before taking sqrt and the PC64-stored product with `z`.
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
    require_finite: bool,
) -> Step<CalcValue> {
    let forecast_variance = if horizon.fract() == 0.0 {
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
    };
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
    let value = excel_x87_mul(z, excel_sqrt_staged(stored(forecast_variance)));
    if require_finite {
        finite(site, value)
    } else {
        site.number(value)
    }
}

/// A calculated result; a non-finite one is Excel's overflow error.
fn finite(site: &Site<'_>, value: f64) -> Step<CalcValue> {
    if value.is_finite() {
        site.number(value)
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

#[derive(Clone, Copy)]
struct LagSlope {
    sxy: f64,
    sxx: f64,
}

impl LagSlope {
    const FLAT: Self = Self { sxy: 0.0, sxx: 1.0 };

    fn value(self) -> f64 {
        self.sxy / self.sxx
    }

    // A hill needs a strict slope change. Keep ties in either the
    // stored slopes or their cross products. At 21 points the slopes
    // differ by one ULP but both products round to 38.11645230512051
    // (fb1 det12a, Excel 20625). At 18 points the products can differ
    // by one ULP while the stored slopes agree (dc-9ikqp).
    fn above(self, other: Self) -> bool {
        self.value() > other.value() && self.sxy * other.sxx > other.sxy * self.sxx
    }
}

#[derive(Clone, Copy)]
struct LagFit {
    mean: f64,
    slope: LagSlope,
}

/// Ordinary least-squares line through evenly spaced lags.
fn lag_fit(vals: &[f64], from_right: bool) -> LagFit {
    let m = vals.len();
    if m < 2 {
        return LagFit {
            mean: vals.first().copied().unwrap_or_default(),
            slope: LagSlope::FLAT,
        };
    }
    let mf = m as f64;
    let xm = 0.5 * (mf - 1.0);
    let sum = if from_right { vals.iter().rev().sum::<f64>() } else { vals.iter().sum::<f64>() };
    let ym = sum / mf;
    let sxx = mf * (mf * mf - 1.0) / 12.0;
    let products = vals.iter().enumerate().map(|(i, &v)| (i as f64 - xm) * (v - ym));
    let sxy = if from_right { products.rev().sum() } else { products.sum() };
    LagFit {
        mean: ym,
        slope: LagSlope { sxy, sxx },
    }
}

enum LagResidual {
    Centered,
    Predicted,
}

fn lag_mse(vals: &[f64], fit: LagFit, from_right: bool, residual: LagResidual) -> f64 {
    let m = vals.len() as f64;
    let mid = 0.5 * (m - 1.0);
    let slope = fit.slope.value();
    let squares = vals.iter().enumerate().map(|(i, &v)| {
        let offset = slope * (i as f64 - mid);
        let res = match residual {
            LagResidual::Centered => (v - fit.mean) - offset,
            LagResidual::Predicted => v - (fit.mean + offset),
        };
        res * res
    });
    let sse = if from_right { squares.rev().sum::<f64>() } else { squares.sum::<f64>() };
    sse / m
}

// For centered observations y, fitted changes p and residuals r = y - p,
// the normal equation gives sum(r*p) = 0. Thus mean(r*y) and
// mean(r*(y+p)) both measure the unexplained variance, mean(r*r).
// Accumulate both from the outer edge of the segment toward the split.
fn lag_error_projections(vals: &[f64], fit: LagFit, from_right: bool) -> (f64, f64) {
    let m = vals.len() as f64;
    let mid = 0.5 * (m - 1.0);
    let slope = fit.slope.value();
    let terms = vals.iter().enumerate().map(|(i, &v)| {
        let y = v - fit.mean;
        let p = slope * (i as f64 - mid);
        let r = y - p;
        (r * y, r * (y + p))
    });
    let add = |(a, b), (x, y)| (a + x, b + y);
    let (covariance, variance) = if from_right {
        terms.rev().fold((0.0, 0.0), add)
    } else {
        terms.fold((0.0, 0.0), add)
    };
    (covariance / m, variance / m)
}

// On three equally spaced lags the residuals are proportional to
// [1, -2, 1]. Project onto that vector directly (squared norm six)
// to check the saving independently of the rounded mean and slope.
fn three_lag_mse(a: f64, b: f64, c: f64) -> f64 {
    let end = (a + c - 2.0 * b) / 6.0;
    let middle = -2.0 * end;
    (end * end + middle * middle + end * end) / 3.0
}

// Increase in squared error when extending a line by one equally
// spaced lag. The prediction is (m+1)/2 steps from the center. For
// leverage h = 1/m + ((m+1)/2)^2 / Sxx the refit retains 1/(1+h)
// of the squared prediction error, or m(m-1)/((m+1)(m+2)).
fn lag_extension_sse(values: &[f64], next: f64, prepend: bool) -> f64 {
    let m = values.len() as f64;
    let fit = lag_fit(values, prepend);
    let rise = fit.slope.value() * ((m + 1.0) * 0.5);
    let predicted = if prepend {
        fit.mean - rise
    } else {
        fit.mean + rise
    };
    let residual = next - predicted;
    residual * residual * ((m * (m - 1.0)) / ((m + 1.0) * (m + 2.0)))
}

/// Check for a hill or valley against the flanking lags at their original
/// indices. Excel 20625 rejects ties in either the centered moments
/// (fb1 det12a0 row 61) or the raw regression equation (dc-9ikqp).
fn flank_turns(
    u: &[f64],
    indices: &[usize],
    split: usize,
    paired_lag: impl Fn(usize) -> f64,
    normalized_lag: impl Fn(usize) -> Option<f64>,
    (left, left_lags): (LagSlope, &[f64]),
    (right, right_lags): (LagSlope, &[f64]),
) -> (bool, bool) {
    use std::cmp::Ordering::{Greater, Less};

    let turns = |up: LagSlope, down: LagSlope, flank: LagSlope| up.above(flank) && flank.above(down);
    if indices.len() < 2 {
        return (turns(left, right, LagSlope::FLAT), turns(right, left, LagSlope::FLAT));
    }
    let mf = indices.len() as f64;
    let (mut sx, mut sy, mut xx, mut xy) = (0.0, 0.0, 0.0, 0.0);
    for &i in indices {
        let x = i as f64;
        sx += x;
        sy += u[i];
        xx += x * x;
        xy += x * u[i];
    }
    let (mx, my) = (sx / mf, sy / mf);
    let (mut sxx, mut sxy) = (0.0, 0.0);
    for &i in indices {
        let dx = i as f64 - mx;
        sxx += dx * dx;
        sxy += dx * (u[i] - my);
    }
    let centered = LagSlope { sxy, sxx };
    // At side slope p/q the raw normal equation is
    // q (m Σxy) - p (m Σxx - (Σx)²) = q (Σx Σy).
    // Keep the offset on the right. On det12c640 row 114 both sides
    // round to -47.25343049854547. Subtracting the offset from m Σxy
    // first gives a spurious rise and period six instead of zero.
    let raw = |side: LagSlope, sy: f64, xy: f64| {
        let lhs = side.sxx * (mf * xy) - side.sxy * (mf * xx - sx * sx);
        lhs.partial_cmp(&(side.sxx * (sx * sy)))
    };
    let hill = |up, down| {
        turns(up, down, centered)
            && raw(up, sy, xy) == Some(Less)
            && raw(down, sy, xy) == Some(Greater)
    };
    let (peak, valley) = (hill(left, right), hill(right, left));
    if !peak && !valley {
        return (false, false);
    }

    let mut sum = 0.0;
    let mut cross = 0.0;
    for &i in indices {
        let v = paired_lag(i);
        sum += v;
        cross += i as f64 * v;
    }
    let flank_mean = sum / mf;

    // On three consecutive lags the fitted slope is exactly half the
    // endpoint difference. Check that chord with lag products paired
    // from opposite ends, so reversing the samples preserves each sum.
    if left_lags.len() == 3 || right_lags.len() == 3 {
        let chord = |i| {
            let (a, b, c) = (paired_lag(i), paired_lag(i + 1), paired_lag(i + 2));
            // Subtract the fitted line from the flank. Its remaining slope
            // is the difference of the two slopes. In fb1 det12a160 row 14
            // the raw comparison differs by one ULP but both residual
            // products round to -26.35545853063446. Excel 20625 keeps zero.
            let mean = (a + b + c) / 3.0;
            let slope = (c - a) * 0.5;
            let mut residual_sum = 0.0;
            let mut residual_cross = 0.0;
            for &j in indices {
                let dx = j as f64 - (i + 1) as f64;
                let residual = paired_lag(j) - (mean + dx * slope);
                residual_sum += residual;
                residual_cross += j as f64 * residual;
            }
            if mf * residual_cross == sx * residual_sum {
                return Some(std::cmp::Ordering::Equal);
            }
            // For three consecutive indices around x, 3 Σxx - (Σx)² = 6
            // at any origin. Measure heights from the flank mean and
            // sum the endpoints first (fb1 det12b800 row 148).
            let (first, mid, last) = (a - flank_mean, b - flank_mean, c - flank_mean);
            let side = |x: f64| {
                let xy = (x - 1.0) * first + (x + 1.0) * last + x * mid;
                LagSlope {
                    sxy: 3.0 * xy - (3.0 * x) * (first + last + mid),
                    sxx: 6.0,
                }
            };
            // With both coordinates relative to the flank centroid, the
            // raw equation ties on det12a160 row 21 and its reversal.
            // Confirm the tie using centered moments of the standardized
            // correlations. Both products round to 5.7594538588281114 on
            // row 21. They differ by two ULPs on the reversal, where
            // Excel 20625 keeps six (fb1 confirm93000 row 20).
            let relative = side((i + 1) as f64 - mx);
            if raw(relative, sum, cross) == Some(std::cmp::Ordering::Equal)
                && let Some(lags) = indices
                    .iter()
                    .copied()
                    .map(&normalized_lag)
                    .collect::<Option<Vec<_>>>()
            {
                let mean = lags.iter().sum::<f64>() / mf;
                let xy = indices
                    .iter()
                    .zip(lags)
                    .map(|(&j, v)| (j as f64 - mx) * (v - mean))
                    .sum::<f64>();
                if relative.sxy * sxx == relative.sxx * xy {
                    return Some(std::cmp::Ordering::Equal);
                }
            }
            // Otherwise use local indices 0, 1, 2 (det12a160 row 27).
            raw(side(1.0), sum, cross)
        };
        let rising = if peak { Less } else { Greater };
        if (left_lags.len() == 3 && chord(split - 2) != Some(rising))
            || (right_lags.len() == 3 && chord(split) != Some(rising.reverse()))
        {
            return (false, false);
        }
    }

    // Subtracting a constant height leaves the slope unchanged. For a
    // three-lag chord, measure the flank from the middle lag and use
    // the endpoint difference directly. In fb1 det12a0 row 20 this
    // reverses the apparent rise and Excel 20625 keeps four. Subtracting
    // the middle height from each endpoint before taking their difference
    // also reverses det12c480 row 96, where Excel keeps eight.
    let relative_slope = |start: usize, len: usize, side: LagSlope| {
        let origin = paired_lag(if len == 3 { start + 1 } else { start });
        let height = |i| paired_lag(i) - origin;
        let (mut sum, mut cross) = (0.0, 0.0);
        for &i in indices {
            let v = height(i);
            sum += v;
            cross += i as f64 * v;
        }
        let moment = if len == 3 {
            paired_lag(start + 2) - paired_lag(start)
        } else {
            // Pair equidistant lags relative to the first height. In
            // det12a0 row 7 the apparent fall over lags 9..13 disappears.
            let mid = (len - 1) as f64 * 0.5;
            (0..len / 2)
                .map(|i| (mid - i as f64) * (height(start + len - 1 - i) - height(start + i)))
                .sum::<f64>()
        };
        (moment * (mf * xx - sx * sx)).partial_cmp(&(side.sxx * (mf * cross - sx * sum)))
    };
    let rising = if peak { Greater } else { Less };
    if relative_slope(split + 1 - left_lags.len(), left_lags.len(), left) != Some(rising)
        || relative_slope(split, right_lags.len(), right) != Some(rising.reverse())
    {
        return (false, false);
    }

    let flank_xy = indices.iter().map(|&i| (i as f64 - mx) * (paired_lag(i) - flank_mean)).sum::<f64>();
    let flank_slope = flank_xy / sxx;
    if left_lags.len() == right_lags.len() {
        // Reflected sides have the same regression denominator. Subtract
        // the fitted flank and compare the two numerators with zero,
        // accumulating both from the outside toward the split. On fb1
        // det12a0 row 6 the right products tie at 25.52732903983997.
        // Starting at the split loses eight on det12c320 row 68.
        let len = left_lags.len();
        let residual_turn = |right: bool| {
            let (mut sx, mut sy, mut xy) = (0.0, 0.0, 0.0);
            for offset in (0..len).rev() {
                let i = if right {
                    split + offset
                } else {
                    split - offset
                };
                let x = i as f64;
                let residual = paired_lag(i) - (flank_mean + (x - mx) * flank_slope);
                sx += x;
                sy += residual;
                xy += x * residual;
            }
            (len as f64 * xy).partial_cmp(&(sx * sy))
        };
        let turn =
            residual_turn(false) == Some(rising) && residual_turn(true) == Some(rising.reverse());
        return (turn && peak, turn && valley);
    }

    // Compare the fitted lines over the same unit interval, centered
    // on the flanking lags. In exact arithmetic each change is its slope.
    // Form the intercept first. In fb1 det12a0 row 3 both changes round
    // to 0.008213937974920926 and Excel 20625 keeps four. On det12c480
    // row 97 the paired products preserve a strict rise and period eight.
    let change = |mid: f64, mean: f64, slope: f64| {
        let intercept = mean - mid * slope;
        let at = |x: f64| intercept + x * slope;
        at(mx + 0.5) - at(mx - 0.5)
    };
    let flank_change = change(mx, flank_mean, flank_slope);
    let side_turn = |start: usize, len: usize, side: LagSlope| {
        let lags = start..start + len;
        let mid = start as f64 + (len - 1) as f64 * 0.5;
        let mean = lags.clone().map(&paired_lag).sum::<f64>() / len as f64;
        let xy = lags.map(|i| (i as f64 - mid) * (paired_lag(i) - mean)).sum::<f64>();
        change(mid, mean, xy / side.sxx).partial_cmp(&flank_change)
    };
    let left_turn = side_turn(split + 1 - left_lags.len(), left_lags.len(), left);
    let right_turn = side_turn(split, right_lags.len(), right);
    match (left_turn, right_turn) {
        (Some(Greater), Some(Less)) => (peak, false),
        (Some(Less), Some(Greater)) => (false, valley),
        _ => (false, false),
    }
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

fn sum_lag_products(samples: &[f64], lag: usize) -> f64 {
    let mut sums = [0.0, 0.0];
    for (index, (&left, &right)) in samples.iter().zip(&samples[lag..]).enumerate() {
        sums[index % 2] += left * right;
    }
    sums[0] + sums[1]
}

// Pair products at opposite ends of the overlap before accumulating.
fn paired_lag_sum(samples: &[f64], lag: usize, mean: f64) -> f64 {
    let count = samples.len() - lag;
    let product = |i: usize| (samples[i] - mean) * (samples[i + lag] - mean);
    let mut sum = 0.0;
    for i in 0..count / 2 {
        sum += product(i) + product(count - 1 - i);
    }
    if count % 2 == 1 {
        sum += product(count / 2);
    }
    sum
}

// Difference of two mean lag products on standardized samples. Subtract
// contributions at the same starting sample before summing. The longer
// lag runs out first, leaving only the crest's contribution at the end.
fn lag_drop(samples: &[f64], crest: usize, lag: usize) -> f64 {
    let crest_count = samples.len() - crest;
    let lag_count = samples.len() - lag;
    let mut drop = 0.0;
    for i in 0..crest_count {
        let peak = samples[i] * samples[i + crest] / crest_count as f64;
        drop += if i < lag_count {
            peak - samples[i] * samples[i + lag] / lag_count as f64
        } else {
            peak
        };
    }
    drop
}

// The spectral calculation stores each product separately. Both an overflow
// and a subnormal product contribute zero (dc-uekq2, Excel 20625).
fn spectral_store(value: f64) -> f64 {
    if value.is_normal() { value } else { 0.0 }
}

fn spectral_power(re: f64, im: f64) -> f64 {
    stored(spectral_store(re * re) + spectral_store(im * im))
}

// The cosine taper covers a tenth of each end. Its mean square over
// a ramp is 3/8, giving an energy correction of 0.8 + 0.2 * 3/8 = 7/8.
// Excel uses this divisor even when the number of tapered points rounds down.
fn periodogram_divisor(n: usize) -> f64 {
    n as f64 * 0.875
}

struct Periodograms {
    power: Vec<f64>,
    standardized_power: Vec<f64>,
    paired_mean: f64,
    lost_power: bool,
}

fn periodograms(samples: &[f64], deviation: f64) -> Periodograms {
    let n = samples.len();
    let divisor = periodogram_divisor(n);
    let mut power = vec![0.0; n / 2 + 1];
    let mut standardized = vec![0.0; power.len()];
    let scaled: Vec<_> = samples.iter().map(|&v| if deviation > 0.0 { v / deviation } else { 0.0 }).collect();
    let mut lost_power = false;
    let mut paired_total = 0.0;
    for (k, slot) in power.iter_mut().enumerate().skip(1) {
        let (mut re, mut im) = (0.0, 0.0);
        let (mut scaled_re, mut scaled_im) = (0.0, 0.0);
        let (mut paired_re, mut paired_im) = (scaled[0], 0.0);
        for (t, &v) in samples.iter().enumerate() {
            let angle = -2.0 * std::f64::consts::PI * ((k * t) % n) as f64 / n as f64;
            let (cos, sin) = (excel_cos(angle), excel_sin(angle));
            re += v * cos;
            im += v * sin;
            scaled_re += scaled[t] * cos;
            scaled_im += scaled[t] * sin;
            // Samples t and n-t have conjugate phase factors. Pair them
            // before multiplication for an independent sum of bin powers.
            if t > 0 && t < n - t {
                paired_re += (scaled[t] + scaled[n - t]) * cos;
                paired_im += (scaled[t] - scaled[n - t]) * sin;
            }
        }
        // The unpaired midpoint has phase k*pi.
        if n % 2 == 0 {
            let midpoint = scaled[n / 2];
            paired_re += if k % 2 == 0 { midpoint } else { -midpoint };
        }
        // On radix-two lengths the Nyquist bin is exactly real. A rounded
        // sin(pi) can otherwise supply a spurious runner-up after overflow.
        if n.is_power_of_two() && 2 * k == n {
            im = 0.0;
            scaled_im = 0.0;
        }
        // Keep the common scale for ratios and ranks, but a density that
        // vanished on division cannot compete.
        let bin = |re, im| {
            let energy = spectral_power(re, im);
            if (energy / divisor).is_normal() { energy } else { 0.0 }
        };
        *slot = bin(re, im);
        standardized[k] = bin(scaled_re, scaled_im);
        paired_total += bin(paired_re, paired_im);
        lost_power |= *slot != re * re + im * im;
    }
    Periodograms {
        power,
        standardized_power: standardized,
        paired_mean: paired_total / (n / 2) as f64,
        lost_power,
    }
}

fn spectral_outlier(power: &[f64], top: usize, n: usize) -> bool {
    // Excel 20625 keeps the autocorrelation peak when the spectral
    // z-score rounds to exactly 2.5. Multiplying the deviation by 2.5
    // first can put that same peak above the cutoff (dc-9ikqp).
    let exceeds_cutoff = |excess: f64, variance: f64| {
        let deviation = variance.max(0.0).sqrt();
        if deviation == 0.0 {
            excess > 0.0
        } else {
            excess / deviation > 2.5
        }
    };
    let count = (power.len() - 1) as f64;
    let divisor = periodogram_divisor(n);
    let peak = power[top] / divisor;
    let (total, squares) = power[1..].iter().fold((0.0, 0.0), |(sum, squares), &bin| {
        let density = bin / divisor;
        (stored(sum + density), stored(squares + spectral_store(density * density)))
    });
    let mean = spectral_store(total / count);
    let variance = spectral_store(squares / (count - 1.0)) - spectral_store(mean * mean);
    // Normalizing by the peak cancels the scale at which the second
    // moment vanishes. Keep the density score alone at the range limits.
    let square = peak * peak;
    if !(square / (count * count)).is_normal() || !(square * count).is_finite() {
        return exceeds_cutoff(peak - mean, variance);
    }
    // Require a strict outlier in density units as well as a strict
    // normalized score. At 18 points the peak can equal the rounded
    // upper bound even when the normalized score exceeds 2.5. Excel
    // keeps lag five in that tie (fb1 confirm54, dc-9ikqp).
    if peak <= mean + 2.5 * variance.max(0.0).sqrt() {
        return false;
    }
    // Measure the excess in bin order. For the variance, accumulate
    // both moments of the smaller bins before adding the unit peak.
    // Adding it early can absorb the low bits of several squared terms
    // and move a score of 2.5 above the cutoff (fb1 det12a0 row 38).
    let mut total = 0.0;
    let (mut rest, mut squares) = (0.0, 0.0);
    for (k, &bin) in power.iter().enumerate().skip(1) {
        let normalized = bin / power[top];
        total += normalized;
        if k != top {
            rest += normalized;
            squares += normalized * normalized;
        }
    }
    let excess = 1.0 - total / count;
    let mean = (rest + 1.0) / count;
    let normalized_variance = (squares + 1.0) / (count - 1.0) - mean * mean;
    // Variance scales with the square of the peak. Normalizing before
    // or after taking moments can round the score to opposite sides of
    // the strict test. Excel keeps five when either score ties at 2.5
    // (fb1 confirm54224 row 4 and confirm54032 row 18, dc-9ikqp).
    let rescaled_variance = variance / square;
    exceeds_cutoff(excess, normalized_variance.max(rescaled_variance))
}

/// Compare peak / second >= (2n - 3) / n without rounding the cutoff
/// or the product. At n = 26 a rounded product admits peaks just below
/// 49/26, while a strict comparison loses an exact tie (fb1 det12d,
/// Excel 16.0.20625). The periodogram keeps only normal positive powers.
fn dominant_bin(peak: f64, second: f64, n: usize) -> bool {
    if second == 0.0 {
        return false;
    }
    if peak >= 2.0 * second {
        return true;
    }
    // The powers are less than a factor of two apart, so aligning
    // their 53-bit significands takes at most one extra bit.
    const UNIT: u64 = 1 << 52;
    let significand = |v: f64| ((v.to_bits() & (UNIT - 1)) | UNIT) as u128;
    let shift = (peak.to_bits() >> 52) - (second.to_bits() >> 52);
    let n = n as u128;
    (significand(peak) << shift) * n >= significand(second) * (2 * n - 3)
}

/// The automatic period of FORECAST.ETS.SEASONALITY and seasonality 1.
/// Measured on Excel 20527 / 20625 (eng24, ig1, sx1, Carbon cb24, dc-j9k.68,
/// dc-j9k.106, dc-j9k.107):
/// - n = 5..10: dominant-bin ratio `>= 2 - 3/n` on the cosine-tapered residual
///   periodogram (no taper below 10; `floor(n/10)` end points from 10).
/// - n >= 11: AUTOPERIOD (Vlachos, Yu & Castelli 2005) over nonzero bins at or above the mean
///   `k >= 2` with rounded period `p_bin in 3..=floor(2n/5)`. Each bin maps to
///   ACF core `[a, b]` and hill window `[max(1, a), min(n-1, b+2)]`, validated
///   by a 2-segment piecewise-linear hill (minimizing sum of segment MSEs)
///   whose left/right slopes bracket the flanking slope (0 when the left flank
///   is empty), peak unbiased ACF `> 0.45`, short-window `p_bin` checks,
///   trimming the two extra lags for short peaks, doubled-window tail
///   confirmation (`a >= 2 && 2*right < n`, searching
///   `[(2*a).max(cand+2)..=2*right]`, including a short peak just beyond the core),
///   and valley subharmonic recovery for `p_bin >= 5`. A full doubled
///   window can also confirm the first window's interior peak when the
///   strongest spectral bin is its second harmonic and the first peak
///   correlation is strictly above 0.45. A direct long peak needs a
///   top-three or isolated bin before comparing overlapping peaks.
/// - Two-regime spectral competition: `sp = dominant_period` (`p_top <= 5`) or
///   `outlier_period` (`p_top >= 6`, 2.5-sigma spectral outlier) enters the
///   candidate set when no ACF-validated candidate has `p >= 6`. Two long
///   peaks compete on power with the dominant short period. A short
///   peak from the leading bin paired with a long peak also competes
///   on power with the spectral period. Other ties break by
///   fundamental amplitude on trailing whole cycles of raw `y` (strict `>`, keeping
///   the earlier candidate).
/// - If no ACF candidate remains, a longer bin can supply a short interior peak
///   when the next four lags have a declining fitted slope. Such peaks compete
///   with the spectral period on fundamental amplitude.
fn detect_period(y: &[f64]) -> usize {
    const MIN_PEAK_CORRELATION: f64 = 0.45;
    const MAX_SHORT_PERIOD: usize = 5;
    let n = y.len();
    let last_lag = 2 * n / 5;
    if last_lag < 2 {
        return 0;
    }
    let e = detrended(y);
    let mean = e.iter().sum::<f64>() / n as f64;
    let mut d: Vec<f64> = e.iter().map(|v| v - mean).collect();
    let lag_product = |samples: &[f64], lag: usize| {
        samples.iter().zip(&samples[lag..]).map(|(&left, &right)| left * right).sum::<f64>()
    };
    let mut denominator = lag_product(&d, 0);
    if denominator == 0.0 || denominator.is_nan() {
        return 0;
    }

    let ends = n / 10;
    let mut te: Vec<f64> = if n >= 10 {
        (0..n)
            .map(|t| {
                let j = t.min(n - 1 - t);
                let w = if j >= ends {
                    1.0
                } else {
                    // Keep the cosine even for a one-point ramp. At the
                    // stored pi/2 the weight rounds just below 0.5. Using
                    // exactly half moves the spectral z-score above 2.5
                    // on fb1 det12c0 row 41 (Excel 20625 keeps five).
                    0.5 * (1.0 - excel_cos(std::f64::consts::PI * (j as f64 + 0.5) / ends as f64))
                };
                e[t] * w
            })
            .collect()
    } else {
        e
    };
    let te_mean = te.iter().sum::<f64>() / n as f64;
    for v in &mut te {
        *v -= te_mean;
    }

    let half = n / 2;
    let sum = d.iter().fold(0.0, |sum, &v| stored(sum + spectral_store(v * v)));
    let variance = spectral_store(sum / (n - 1) as f64);
    let deviation = variance.sqrt();
    let Periodograms {
        mut power,
        standardized_power,
        paired_mean,
        lost_power,
    } = periodograms(&te, deviation);
    if n == 5 && !lost_power && denominator.is_normal() {
        // Measured five-point boundary (eng21 five_quadric: 22 switch points
        // on 12 residual planes fit one quadric to 7e-7): period two exactly
        // when the residual periodogram at frequency two exceeds 1.4 times
        // the one at frequency one.
        let r = |k| lag_product(&d, k) / denominator;
        let c1 = r(1) + r(4);
        let c2 = r(2) + r(3);
        let (w1, w2) = (excel_cos(2.0 * std::f64::consts::PI / 5.0), excel_cos(4.0 * std::f64::consts::PI / 5.0));
        let p1 = 1.0 + 2.0 * c1 * w1 + 2.0 * c2 * w2;
        let p2 = 1.0 + 2.0 * c1 * w2 + 2.0 * c2 * w1;
        return if p2 > 1.4 * p1 { 2 } else { 0 };
    }

    let top = argmax_slice(&power, 1, half);
    let runner_up = |bins: &[f64], leader: usize| {
        (1..=half).filter(|&k| k != leader).map(|k| bins[k]).fold(0.0_f64, f64::max)
    };
    let mut second = runner_up(&power, top);
    // The short-period ratio needs two surviving bins.
    let dominant = dominant_bin(power[top], second, n);
    let p_top = (n as f64 / top as f64 - 0.5 - 1e-12).ceil() as usize;
    let dominant_period = if dominant && p_top >= 2 && p_top <= last_lag.min(5) { p_top } else { 0 };
    if n <= 10 {
        return dominant_period;
    }

    let outlier_period = if (6..=last_lag).contains(&p_top) && power[top] > 0.0 && spectral_outlier(&power, top, n) {
        p_top
    } else {
        0
    };

    // The raw spectrum can still nominate a period when no sample
    // variance remains to standardize the autocorrelation search.
    if variance == 0.0 {
        return dominant_period.max(outlier_period);
    }
    let raw_peak = power[top];
    // In particular, summing the bins for the mean can overflow even
    // when the individual powers fit.
    let rescale = lost_power || !denominator.is_finite() || !power.iter().sum::<f64>().is_finite();
    if rescale {
        // The standardized spectrum can retain bins lost in the raw
        // series. Its runner-up is the one the hill search compares.
        if !denominator.is_finite() {
            for v in &mut d {
                *v /= deviation;
            }
            denominator = lag_product(&d, 0);
        }
        power.clone_from(&standardized_power);
        let strongest = argmax_slice(&power, 1, half);
        second = runner_up(&power, strongest);
    }

    let mut u = Vec::with_capacity(n);
    let mut lag_products = Vec::with_capacity(n);
    u.push(1.0);
    lag_products.push(denominator);
    for k in 1..n {
        let product = lag_product(&d, k);
        lag_products.push(product);
        u.push((product / denominator) * n as f64 / (n - k) as f64);
    }

    // At the qualification cutoff, Excel readbacks also track the rounded
    // covariance of the standardized deviations. Keep the strict comparison
    // against the original autocorrelation so an exact cutoff stays rejected.
    let rms = (sum_lag_products(&d, 0) / n as f64).sqrt();
    let standardized = (rms.is_finite() && rms > 0.0)
        .then(|| d.iter().map(|value| value / rms).collect::<Vec<_>>());
    let standardized_correlation = |lag: usize| {
        standardized.as_ref().map(|samples| sum_lag_products(samples, lag) / (n - lag) as f64)
    };
    let standardized_energy = standardized.as_ref().map(|samples| lag_product(samples, 0));
    // The stored standardized samples can have a rounded lag-zero
    // product other than n. Normalize by their measured energy.
    let normalized_lag = |lag: usize| {
        standardized.as_ref().zip(standardized_energy).map(|(samples, energy)| {
            (lag_product(samples, lag) / energy) * n as f64 / (n - lag) as f64
        })
    };
    let qualifies = |lag: usize| {
        u[lag] > MIN_PEAK_CORRELATION
            && standardized_correlation(lag).is_none_or(|value| value > MIN_PEAK_CORRELATION)
            && normalized_lag(lag).is_none_or(|value| value > MIN_PEAK_CORRELATION)
    };
    let paired_product =
        |lag: usize| (paired_lag_sum(&d, lag, 0.0) / denominator) * n as f64 / (n - lag) as f64;
    // Overlapping sides and flanks share the same paired correlations.
    let paired = vec![std::cell::OnceCell::new(); n];
    let paired_lag = |lag: usize| *paired[lag].get_or_init(|| paired_product(lag));
    let adjusted_lag = |k: usize| lag_products[k] * (n as f64 / (n - k) as f64) / denominator;
    let doubled_tail_declines = |peak: usize| {
        let (a, b) = (peak + 1, peak + 2);
        // A one-step fall can disappear when measured from the crest.
        // In fb1 laggen250 row 122 both drops round to 0.8129080577430594
        // and the standardized lags reverse order. Excel 20625 rejects
        // four. In laggen250 row 146 the standardized lags tie but
        // pairing the products reverses them.
        if b >= n || u[a].partial_cmp(&u[b]) != Some(std::cmp::Ordering::Greater) {
            return false;
        }
        let tied = u[peak] - u[a] == u[peak] - u[b];
        let da = paired_lag(peak) - paired_lag(a);
        let db = paired_lag(peak) - paired_lag(b);
        if !tied && da != db {
            // With distinct drops, reject a fall if the raw slope at
            // the two lag indices is positive in both normalizations.
            // In fb1 det12a0 row 133, Σxy rounds to -4.854438657221677
            // and mean(x) Σy to -4.854438657221678 either way. A tie
            // in either comparison leaves the direct order intact.
            let rises =
                |x: f64, y: f64| a as f64 * x + b as f64 * y > (a + b) as f64 * 0.5 * (x + y);
            return !(rises(u[a], u[b]) && rises(adjusted_lag(a), adjusted_lag(b)));
        }
        if tied {
            // In laggen25160 row 11 both lag comparisons tie. Taking the
            // difference before summing gives 0.7653393923291194 then
            // 0.7653393923291193. Excel rejects four.
            if paired_lag(a) < paired_lag(b)
                || standardized
                    .as_ref()
                    .is_some_and(|z| lag_drop(z, peak, a) > lag_drop(z, peak, b))
            {
                return false;
            }
            if da != db {
                // Fit the two distinct drops at their original lag indices.
                // A positive slope requires Σxy > mean(x) Σy. In det12a0
                // row 127 the left moment rounds below the right by one ULP.
                let xy = a as f64 * da + b as f64 * db;
                let midpoint = (a + b) as f64 * 0.5;
                if xy <= midpoint * (da + db) {
                    return false;
                }
            }
        }
        if da == db
            && let Some(z) = &standardized
        {
            // Equal drops have zero slope. Resolve their order on the
            // standardized samples, whose rounded mean can be nonzero.
            // The paired means reverse on mirror250 row 81 but keep the
            // fall on the scaled history in row 82.
            let mean = z.iter().sum::<f64>() / n as f64;
            let covariance = |lag| paired_lag_sum(z, lag, mean) / (n - lag) as f64;
            if covariance(a) < covariance(b) {
                return false;
            }
        }
        normalized_lag(a)
            .zip(normalized_lag(b))
            .is_none_or(|(x, y)| x >= y)
    };

    let check_hill = |a: usize, b: usize, left: usize, right: usize| -> (bool, usize, bool) {
        use LagResidual::{Centered, Predicted};

        if right < left + 4 {
            return (false, left, false);
        }
        let flat = LagFit {
            mean: 0.0,
            slope: LagSlope::FLAT,
        };
        let (mut best_err, mut best_sl, mut best_sr, mut best_t) =
            (f64::INFINITY, flat, flat, left + 2);
        let mut best_left = 0.0;
        for t in (left + 2)..=(right - 2) {
            let sl = lag_fit(&u[left..=t], false);
            let sr = lag_fit(&u[t..=right], false);
            let mse_l = lag_mse(&u[left..=t], sl, false, Centered);
            let mse_r = lag_mse(&u[t..=right], sr, false, Centered);
            let total = mse_l + mse_r;
            let reflected_split = t > best_t && best_t - left == right - t;
            let adjacent_tie = total == best_err && reflected_split && t == best_t + 1;
            if total < best_err || adjacent_tie {
                // Reflected splits exchange the two segment lengths. Compare
                // like lengths from the outside in, keeping the earlier split
                // on a tie. At lags 7 and 11 in fb1 det12a0 row 85 the two
                // changes are both 0.017509152389340837. The totals alone
                // favor 11 by one ULP and lose period eight (Excel 20625).
                if reflected_split {
                    let from_right = |split, fit| lag_mse(&u[split..=right], fit, true, Centered);
                    let old_right = from_right(best_t, best_sr);
                    let new_right = from_right(t, sr);
                    // Adjacent splits move the boundary by one lag. When
                    // the totals tie, compare the cost of extending each
                    // side by that lag. In fb1 det12a160 row 5 the left
                    // extension costs one ULP less. Excel 20625 takes six.
                    if adjacent_tie && mse_l - best_left >= old_right - new_right {
                        continue;
                    }
                    let increase = mse_l - old_right;
                    if increase >= best_left - new_right {
                        continue;
                    }
                    // At the two extreme splits, reject a reversal in the
                    // three-lag projection. A tie there leaves the fitted
                    // comparison intact (fb1 det12b800 rows 42 and 37
                    // respectively, Excel 20625).
                    if best_t == left + 2 {
                        let before = three_lag_mse(u[left], u[left + 1], u[best_t]);
                        let after = three_lag_mse(u[t], u[t + 1], u[right]);
                        // Reflect the entire long fit for this projection.
                        // In det12a0 row 75 summing the centered products
                        // from the right changes the moment by one ULP.
                        // The increase then exceeds the three-lag saving
                        // and Excel keeps the earlier split (period eight).
                        let long_right = &u[best_t..=right];
                        let reflected = lag_fit(long_right, true);
                        let saving = before - after;
                        if mse_l - lag_mse(long_right, reflected, true, Centered) > saving {
                            continue;
                        }
                        // Rounding the predicted heights before subtraction
                        // can also reverse the comparison. In det12a0 row 78
                        // the increase moves from 0.016164506279221447 to
                        // 0.016164506279221502, above the saving of
                        // 0.01616450627922148. Excel 20625 keeps period eight.
                        let predicted = lag_mse(&u[left..=t], sl, false, Predicted)
                            - lag_mse(long_right, reflected, true, Predicted);
                        if predicted > saving {
                            continue;
                        }
                        // Only accept a reversal in the projected error if
                        // both forms agree. In fb1 det12a0 row 76 both give
                        // 0.016164504377802202 against a saving of
                        // 0.016164504377802195. Excel 20625 keeps eight.
                        // On det12c160 rows 105 and 113 opposite forms
                        // reverse alone and Excel keeps four on each.
                        let (cov_l, var_l) = lag_error_projections(&u[left..=t], sl, false);
                        let (cov_r, var_r) = lag_error_projections(long_right, reflected, true);
                        if cov_l - cov_r > saving && var_l - var_r > saving {
                            continue;
                        }
                        // Both long fits contain best_t..=t. With more
                        // than two points this shared fit can have its
                        // own error. Cancel it before adding the two
                        // outer lags on each side. In fb1 det12a0 row
                        // 73 the resulting increase exceeds the saving
                        // by one ULP. Excel 20625 keeps period eight.
                        if t - best_t > 1 {
                            let shared = &u[best_t..=t];
                            let extra_left = lag_extension_sse(shared, u[best_t - 1], true)
                                + lag_extension_sse(&u[best_t - 1..=t], u[left], true);
                            let extra_right = lag_extension_sse(shared, u[t + 1], false)
                                + lag_extension_sse(&u[best_t..=t + 1], u[right], false);
                            if (extra_left - extra_right) / (t - left + 1) as f64 > saving {
                                continue;
                            }
                        }
                    }
                }
                best_left = mse_l;
                (best_err, best_sl, best_sr, best_t) = (total, sl, sr, t);
            }
        }
        let lfs = a.saturating_sub(3).max(2);
        let flank = if lfs >= a {
            Vec::new()
        } else {
            (lfs..a).chain((b + 1)..(b + 4).min(n)).collect()
        };
        let (hill, valley) = flank_turns(
            &u,
            &flank,
            best_t,
            paired_lag,
            normalized_lag,
            (best_sl.slope, &u[left..=best_t]),
            (best_sr.slope, &u[best_t..=right]),
        );
        (hill, best_t, valley)
    };

    let mean_power = power[1..].iter().sum::<f64>() / half as f64;
    // Dividing the samples by their deviation before the transform
    // can preserve a tie lost when the raw components are squared.
    // Bin four falls one ULP short in both det12a0 row 54 and det12d160
    // row 53. Only the former reaches the standardized mean, and Excel
    // gives nine and four respectively (dc-9ikqp, Excel 20625).
    let standardized_mean = standardized_power[1..].iter().sum::<f64>() / half as f64;
    // Keep a bin reaching either mean, using its original power for
    // both comparisons. In det12a0 row 52 bin four ties the paired
    // mean at 24.705067646764387, while row 54 ties only the direct
    // mean. Excel 20625 gives nine on both. Pairing the candidate
    // too loses period four on det12d160 row 53 (dc-9ikqp).
    let standardized_mean = if !rescale && paired_mean.is_normal() {
        standardized_mean.min(paired_mean)
    } else {
        standardized_mean
    };
    let eligible_power = |k: usize| {
        let score = power[k];
        score > 0.0
            && (score >= mean_power
                || (standardized_power[k] > 0.0 && standardized_power[k] >= standardized_mean))
    };
    let is_peak = |lag: usize| lag > 0 && lag + 1 < n && u[lag] > u[lag - 1] && u[lag] > u[lag + 1];
    let tail_declines = |lag: usize| {
        // Correct each product sum for its overlap before normalizing
        // by the lag-zero energy. In fb1 det12a0 row 95 this raises
        // lags six and seven by one ULP and lowers nine by one. The
        // fitted slope changes sign and Excel 20625 keeps five.
        let adjusted = [1, 2, 3, 4].map(|i| adjusted_lag(lag + i));
        let slope = lag_fit(&adjusted, false).slope.value();
        // A fall means increasing drops from the crest. The centered
        // lag weights doubled are [-3, -1, 1, 3].
        let weighted = |[a, b, c, d]: [f64; 4]| (3.0 * a + b, 3.0 * d + c);
        // On relative drops from the positive peak, the sign of the
        // slope is the sign of the first moment about offset 1.5.
        let relative_moment = || {
            let peak = u[lag];
            let drops = [1, 2, 3, 4].map(|i| (peak - u[lag + i]) / peak);
            let [a, b, c, d] = drops;
            let moment = b + 2.0 * c + 3.0 * d;
            let midpoint = 1.5 * (a + b + c + d);
            (moment, midpoint, drops)
        };
        if slope == 0.0 {
            // In fb1 det12a0 row 96 the moment exceeds the midpoint by
            // one ULP and Excel 20625 keeps five. On a second tie compare
            // the centered weights directly (det12c640 row 42).
            let (moment, midpoint, drops) = relative_moment();
            let (early, late) = weighted(drops);
            return moment > midpoint || (moment == midpoint && late > early);
        }
        let declines = if slope.is_finite() {
            slope < 0.0
        } else {
            lag_fit(&u[lag + 1..=lag + 4], false).slope.value() < 0.0
        };
        let tail = [1, 2, 3, 4].map(|i| paired_lag(lag + i));
        // A decline needs both the fitted fall and no reversal in the
        // weighted drops. Resolve equal weights with the relative moment.
        // In det12a0 row 159 both weights round to 2.1132759758382056
        // but the moment falls one ULP short and Excel keeps zero.
        // In det12c0 row 158 the moment rises but so does the fitted tail.
        let peak = paired_lag(lag);
        let (early, late) = weighted(tail.map(|v| peak - v));
        if !declines || early > late {
            return false;
        }
        let (moment, midpoint, _) = relative_moment();
        if early == late {
            if moment == midpoint
                && let Some(samples) = &standardized
            {
                // Both comparisons tie in fb1 det12a0 row 101. Subtract
                // the overlapping products before summing each drop.
                // The late weight is then one ULP smaller, reversing
                // the fitted fall. An exact tie retains the fitted sign.
                let (early, late) = weighted([1, 2, 3, 4].map(|i| lag_drop(samples, lag, lag + i)));
                return late >= early;
            }
            return moment >= midpoint;
        }
        // If the relative moment does not confirm the fall, check the
        // centroid of the drops at offsets 1 through 4. A declining
        // tail puts it beyond 2.5. In fb1 det12a0 row 112 the cross
        // product ties, but the quotient rounds just below 2.5.
        if moment <= midpoint
            && let Some(samples) = &standardized
        {
            let height = |k| paired_lag_sum(samples, k, 0.0) / (n - k) as f64;
            let peak = height(lag);
            let [a, b, c, d] = [1, 2, 3, 4].map(|i| (peak - height(lag + i)) / peak);
            let sum = a + b + c + d;
            if sum > 0.0 && (a + 2.0 * b + 3.0 * c + 4.0 * d) / sum < 2.5 {
                return false;
            }
        }
        true
    };
    let second_harmonic_bin = |lag: usize| (2.0 * n as f64 / lag as f64).round() as usize;
    let fundamental_bin = |lag: usize| (n as f64 / lag as f64).round() as usize;
    let eleven_bin = fundamental_bin(11);
    let hill_bounds = |p_bin: usize| {
        let (inv_p, inv_n) = (1.0 / p_bin as f64, 1.0 / n as f64);
        let a = ((1.0 / (inv_p + inv_n) + 0.5).floor() as usize).saturating_sub(1);
        // The slow edge has period np/(n-p). Subtracting rounded
        // reciprocals drops the last lag at exact halves, including
        // 7.5 at n=15, p=5 and 19.5 at n=39, p=13.
        let upper = n as f64 * p_bin as f64 / (n - p_bin) as f64;
        let b = upper.round() as usize - 1;
        let left = a.max(1);
        let right = (b + 2).min(n - 1);
        (left, b, right)
    };

    // Rank frequencies separately even when their rounded periods
    // coincide. At n=28 bins 7 and 8 both count against bin 3. A bin
    // outside the top three can still support a long peak when its
    // amplitude exceeds twice each neighbor's (four times the power).
    // Moving either neighbor across that boundary displaced lag 11,
    // while moving bin 6 across it kept 11 (dc-fl2j2).
    let bin_period = |k: usize| (n as f64 / k as f64 + 0.5).floor() as usize;
    let mut strongest = [0.0; 3];
    let mut consider = |mut score: f64| {
        for slot in &mut strongest {
            if score > *slot {
                std::mem::swap(slot, &mut score);
            }
        }
    };
    for (k, &score) in power.iter().enumerate().skip(2) {
        if (4..=last_lag).contains(&bin_period(k)) && eligible_power(k) {
            consider(score);
        }
    }
    let long_peak_floor = strongest[2];
    let isolated = |k: usize| power[k] > 4.0 * power[k - 1].max(power[k + 1]);
    let supports_long_peak = |k: usize| power[k] >= long_peak_floor || isolated(k);
    let mut candidates = Vec::new();
    let mut fallbacks = Vec::new();
    // Keep interior crests from ranked or isolated bins even when
    // they cannot nominate the period directly. A later, shorter
    // window can end at the same lag.
    let mut interior_crests = Vec::new();
    let mut long_core = None;
    let mut leading_bin_confirms_short = false;
    let mut left_edge_peak = None;
    let mut first_is_harmonic = false;
    let mut valley_confirms_short = false;
    let mut doubled_scores = None;
    let adjacent_to_short = dominant_period + 1;
    let mut dominant_bin_checked_three = false;
    let mut separate_bin_confirms_four = false;
    let mut neighboring_four_bins = [false; 2];
    let mut eleven_bin_confirms_eleven = false;
    let mut narrow_spectral_peak = false;
    let mut wide_window_confirms_adjacent = false;
    let mut three_support_right = None;
    for k in 2..=half {
        if !eligible_power(k) {
            continue;
        }
        let p_bin = bin_period(k);
        if p_bin < 3 || p_bin > last_lag {
            continue;
        }
        let (left, b, right) = hill_bounds(p_bin);
        let a = left;
        // Frequencies increase, so the last covering window is the
        // nearest longer period. Five can cover lag three when four
        // is below the mean. If both cover it, use four (dc-fl2j2).
        if p_bin > 3 && left <= 3 {
            three_support_right = Some(right);
        }
        let mut full_window_peak = 0;
        let (mut pk, mut best_t, mut valley) = (0usize, left, false);
        let mut hill;
        let narrow = right < left + 4;
        if narrow {
            // A window shorter than the five lags of two three-lag segments
            // is tested on the five lags centred on its crest, as a wider
            // window is tested on its own lags (sweep280 stats r10: walks,
            // trends and AR(1) histories of 36 to 150 points, where a
            // declining or flat autocorrelation took lag four as a hill).
            pk = if p_bin == 3 {
                3
            } else if p_bin <= MAX_SHORT_PERIOD {
                // The two extension lags are for fitting. In a short
                // window [4, 5, 6, 7] they cannot nominate six instead
                // of five. Five still needs a declining tail below.
                argmax_slice(&u, left, b.max(p_bin).min(n - 1))
            } else {
                argmax_slice(&u, left, right)
            };
            // Only a wider fit can confirm a long peak directly. A peak
            // at half the lag can belong to a shorter cycle, so leave
            // that choice to the doubled window below.
            let supported = pk <= MAX_SHORT_PERIOD || interior_crests.contains(&pk);
            hill = supported && pk >= 2 && pk + 2 < n && check_hill(pk - 2, pk + 2, pk - 2, pk + 2).0;
            if !hill {
                pk = 0;
            }
        } else {
            let peak = argmax_slice(&u, left, right);
            (hill, best_t, valley) = check_hill(a, b, left, right);
            if hill {
                pk = if p_bin <= 4 {
                    argmax_slice(&u, left, b.max(p_bin).min(n - 1))
                } else {
                    peak
                };
                if p_bin == 4 {
                    full_window_peak = peak;
                }
            } else if p_bin <= 5 {
                // Keep the crest of the full window. After trimming one
                // extra lag, try trimming both if the core still spans
                // two segments of at least three points.
                // This recovers the lag-four hills of dc-j9k.839 without
                // hiding a stronger crest at the last lag.
                if matches!(peak, 4 | 5)
                    && peak < right
                    && is_peak(peak)
                    && (right - 1 < left + 4
                        || check_hill(a, b.saturating_sub(1), left, right - 1).0
                        || (b >= left + 4 && check_hill(a, b - 2, left, b).0))
                {
                    (pk, hill) = (peak, true);
                }
            }
        }

        if hill {
            // Compare the two crests of the independently supported long cycle
            // in the standardized series before selecting a candidate.
            if k == eleven_bin && outlier_period == 6 && n >= 6 * 11 && top + 1 == second_harmonic_bin(11)
                && matches!(pk, 11 | 12) && left <= 11 && 12 <= right
                && let Some(samples) = &standardized
            {
                let eleven = lag_product(samples, 11) / (n - 11) as f64;
                let twelve = lag_product(samples, 12) / (n - 12) as f64;
                pk = if eleven >= twelve { 11 } else { 12 };
            }
            if pk > MAX_SHORT_PERIOD && (left + 1..right).contains(&pk) && supports_long_peak(k) {
                push_unique(&mut interior_crests, pk);
            }
            let first = (3..=last_lag).contains(&pk).then_some(pk);
            let next_lag = b.max(p_bin) + 1;
            let spillover = (p_bin > 3
                && next_lag <= right.min(last_lag).min(MAX_SHORT_PERIOD)
                && pk != next_lag
                && argmax_slice(&u, left, right) == next_lag)
                .then_some(next_lag);
            for cand in first.into_iter().chain(spillover) {
                let displaced_four = p_bin == 4 && cand == 4 && full_window_peak > cand;
                if displaced_four && full_window_peak > last_lag {
                    continue;
                }
                // A crest needs the autocorrelation to rise into it: a lag
                // at the foot of a falling stretch is no hill, also at a
                // window's first lag (sweep280 stats r10 walk1, walk2).
                if !qualifies(cand) || u[cand] <= u[cand - 1] {
                    continue;
                }
                // A longer hill normally needs more than half the runner-up
                // power to compete with an outlier. If the runner-up is the
                // lower bin of the same fundamental, the upper bin competes
                // on rank. At n=39, lag 11 straddles bins 3 and 4. With bin
                // 3 second, Excel switches when bin 4 passes the third bin.
                if outlier_period != 0 && cand > outlier_period && power[k] <= 0.5 * second
                    && !(k == n.div_ceil(cand) && power[n / cand] == second)
                {
                    continue;
                }
                if cand == MAX_SHORT_PERIOD && !narrow && !is_peak(cand) {
                    continue;
                }
                let mut t_ok = if cand >= 6 {
                    true
                } else if cand == 4 {
                    // A displaced crest needs confirmation in the doubled window.
                    // When the bin's unrounded period reaches five, its odd second
                    // crest must win under both autocorrelation calculations.
                    let odd_crest = 2 * cand + 1;
                    !displaced_four && 6 < n && u[5] > u[6]
                        && (n < (cand + 1) * k
                            || u[odd_crest] <= u[cand]
                            || standardized_correlation(odd_crest)
                                .zip(standardized_correlation(cand))
                                .is_some_and(|(odd, first)| odd <= first))
                } else if cand == MAX_SHORT_PERIOD {
                    // The tail can decline even when six exceeds five.
                    // In that case five needs the doubled crest below.
                    is_peak(cand) && tail_declines(cand)
                } else {
                    false
                };
                if !t_ok && cand <= 5 && a >= 2 && 2 * right < n && (cand == 3 || cand >= p_bin) {
                    // Use the same window that lets three compete. A
                    // larger crest at fourteen can displace seven here.
                    let confirmation_right = if cand == 3 {
                        three_support_right.unwrap_or(right).max(right)
                    } else {
                        right
                    };
                    let (s_lo, s_hi) = ((2 * a).max(cand + 2), (2 * confirmation_right).min(n - 1));
                    if s_lo <= s_hi {
                        let pk2 = argmax_slice(&u, s_lo, s_hi);
                        dominant_bin_checked_three |= k == top && p_bin == 3 && cand == 3;
                        let p3_ok = cand != 3
                            || (u[3] > u[2] && 6 < n && u[4] > u[5] && u[4] > u[6] && pk2 == 7);
                        t_ok = p3_ok && pk2 / 2 == cand && doubled_tail_declines(pk2);
                    }
                }
                if t_ok {
                    // The three-lag bin alone is too short for a two-segment
                    // hill. Its doubled crest can confirm the long cycle, but
                    // three needs another eligible bin spanning that lag
                    // to compete on amplitude (dc-fjnew, nl25-s1-027 and -028).
                    if cand == 3 && three_support_right.is_none() {
                        continue;
                    }
                    if cand > MAX_SHORT_PERIOD {
                        // Neither endpoint establishes both sides of a
                        // crest. A peak at the start can still be confirmed
                        // by a later bin in its doubled window.
                        if cand == right || !supports_long_peak(k) {
                            continue;
                        }
                        if cand == left {
                            left_edge_peak = Some(cand);
                            continue;
                        }
                        if cand <= b {
                            long_core = Some((cand, k));
                        }
                    }
                    push_unique(&mut candidates, cand);
                    leading_bin_confirms_short |= k == top && cand <= MAX_SHORT_PERIOD;
                    separate_bin_confirms_four |= k != top && cand == 4;
                    if cand == 4 && (top + 1..=top + 2).contains(&k) {
                        neighboring_four_bins[k - top - 1] = true;
                    }
                    eleven_bin_confirms_eleven |= k == eleven_bin && cand == 11;
                    if cand == adjacent_to_short {
                        narrow_spectral_peak |= k == top && right < left + 4;
                        wide_window_confirms_adjacent |= right >= left + 4;
                    }
                }
            }
        }
        // A narrow window can borrow a neighboring peak from an earlier
        // fit. Its own spectral outlier can still compete if the doubled
        // window confirms the shorter cycle (dc-fl2j2).
        let narrow_outlier = narrow && k == top && p_bin == outlier_period;
        if (!hill || narrow_outlier) && p_bin >= MAX_SHORT_PERIOD {
            let peak = argmax_slice(&u, left, right);
            if p_bin > MAX_SHORT_PERIOD
                && (left + 1..right).contains(&peak)
                && (3..=last_lag.min(MAX_SHORT_PERIOD)).contains(&peak)
                && is_peak(peak)
                && u[peak] >= MIN_PEAK_CORRELATION
                && tail_declines(peak)
            {
                push_unique(&mut fallbacks, peak);
            }
            let doubled_left = 2 * a;
            let doubled_right = (2 * right).min(n - 1);
            let start = if valley { best_t } else { doubled_left };
            // An odd crest just beyond the core can confirm the lower
            // half period directly. In the 31-point histories, when lag
            // 11 overtakes lag 22 in the valley window, five competes
            // with six even without a hill over the full doubled window.
            let odd_crest = 2 * dominant_period + 1;
            valley_confirms_short |= valley && dominant_period != 0
                && (b + 1..right).contains(&odd_crest)
                && supports_long_peak(k) && qualifies(dominant_period)
                && is_peak(odd_crest) && argmax_slice(&u, start, doubled_right) == odd_crest;
            let starts = std::iter::once(start).chain((start != doubled_left).then_some(doubled_left));
            for doubled_start in starts {
                if doubled_right < doubled_start + 4
                    || !check_hill(doubled_start, doubled_right - 2, doubled_start, doubled_right).0
                {
                    continue;
                }
                let confirmed_period = |peak: usize| {
                    let period = peak / 2;
                    if !(6..=last_lag).contains(&period) || !qualifies(period) {
                        return None;
                    }
                    // Map the adjacent lags at the midpoint directly to the second harmonic.
                    // Rounding the fundamental bin first can skip the strongest bin.
                    let upper_period = peak.div_ceil(2);
                    // For an odd doubled lag a crest centered on the bin
                    // can support its lower neighbor (8 and 7 at n=32).
                    // At the slow edge the lower lag is the last core
                    // lag and the upper lag is the first extension. The
                    // doubled crest can confirm that boundary (21 for
                    // 10 and 11). Inside the core require the lower
                    // period's own bin or an earlier core. At n=39 bin 3
                    // centers on 13, so its crest at 12 alone cannot
                    // establish 11 (bin 4).
                    let supports_upper = period == b || p_bin == upper_period || k == fundamental_bin(period)
                        || long_core.is_some_and(|(longer, _)| longer == upper_period);
                    let harmonic = doubled_start == doubled_left
                        && (second_harmonic_bin(upper_period)..=second_harmonic_bin(period)).contains(&top)
                        && (period..=upper_period).contains(&(2 * p_top))
                        && (left + 1..right).contains(&period)
                        && (is_peak(period) || (supports_upper && is_peak(upper_period)));
                    // At n=26 the first hill starts at lag six. The next
                    // bin confirms six when lag 12 beats both 17 and 22,
                    // even though six is inside its core (dc-fl2j2).
                    let supported = period >= b
                        || (doubled_start == doubled_left && left_edge_peak == Some(period));
                    let crest = is_peak(period) || (narrow_outlier && period == outlier_period);
                    ((supported && crest) || harmonic).then_some(period)
                };
                let peak = argmax_slice(&u, doubled_start, doubled_right);
                let half_peak = peak / 2;
                if doubled_start == doubled_left && (left + 1..right).contains(&half_peak) && supports_long_peak(k) {
                    push_unique(&mut interior_crests, half_peak);
                }
                let found = confirmed_period(peak).or_else(|| {
                    // Combining the lag-count and variance factors before applying
                    // them to the lag product can change which crest wins near a tie.
                    let scores = doubled_scores.get_or_insert_with(|| {
                        let normalization = n as f64 / denominator;
                        lag_products
                            .iter()
                            .enumerate()
                            .map(|(lag, &product)| {
                                let weight = excel_x87_mul(normalization, ((n - lag) as f64).recip());
                                if weight.is_normal() { product * weight } else { u[lag] }
                            })
                            .collect::<Vec<_>>()
                    });
                    confirmed_period(argmax_slice(scores, doubled_start, doubled_right))
                });
                if let Some(period) = found {
                    // A maximum at the last lag has no descending side.
                    // A fit starting at the valley can also hide the
                    // rising side. At the slow edge require a complete
                    // window with the crest inside it (dc-fl2j2).
                    if period >= b && (period == right || doubled_start != doubled_left)
                        && !interior_crests.contains(&period)
                    {
                        continue;
                    }
                    // A long bin can recover a crest at the slow edge
                    // only if the complete doubled window confirms the
                    // hill. Starting at the valley alone can admit lag 11
                    // when the fit over lags 10..=24 rejects it (n=31).
                    if p_bin > MAX_SHORT_PERIOD && period >= b
                        && (!supports_long_peak(k)
                            || (doubled_start != doubled_left
                                && !check_hill(doubled_left, doubled_right - 2, doubled_left, doubled_right).0))
                    {
                        continue;
                    }
                    // Without a valley a first nomination inside the core
                    // can come solely from harmonic support. A later
                    // independent long peak takes precedence over it.
                    if candidates.is_empty() {
                        first_is_harmonic = period < b && !valley;
                    }
                    // The doubled fit can be the only fit available. A
                    // confirmed peak on the core boundary still competes
                    // with its half period on the same terms as a direct fit.
                    if narrow && period == b {
                        long_core = Some((period, k));
                    }
                    push_unique(&mut candidates, period);
                    wide_window_confirms_adjacent |= period == adjacent_to_short;
                    break;
                }
            }
        }
    }

    let adjacent_pair = valley_confirms_short && candidates.as_slice() == [adjacent_to_short];
    if adjacent_pair {
        candidates.push(dominant_period);
    }
    // Two independent long peaks compete even with a spectral outlier.
    // Once three full cycles confirm eleven, the six-lag outlier can
    // be its second harmonic. Keep that pair for the band check below.
    let check_eleven = outlier_period == 6 && n >= 3 * 11 && eleven_bin_confirms_eleven;
    if let &[first, second] = candidates.as_slice()
        && !(check_eleven && first.min(second) == 6)
    {
        let both_long = first.min(second) > MAX_SHORT_PERIOD;
        if both_long && first_is_harmonic {
            return second;
        }
        let half_cycle = long_core.is_some_and(|(period, bin)| {
            period == 2 * first.min(second) && isolated(bin) && u[period] > u[period / 2]
        });
        // A short crest in the leading bin's own window competes with
        // the long crest on power. A neighboring bin alone can nominate
        // four beside nine or five beside eleven without that comparison.
        let mixed_pair = leading_bin_confirms_short && first.max(second) > MAX_SHORT_PERIOD;
        if both_long || mixed_pair || (outlier_period == 0 && (half_cycle || adjacent_pair)) {
            // Compare distances to the represented frequencies. At
            // exactly 2.5 cycles Excel selects bin 3 for 10 in 25,
            // but bin 2 for 16 in 40 and 18 in 45.
            let bin_power = |lag: usize| {
                let k = n / lag;
                let frequency = 1.0 / lag as f64;
                let lower = k as f64 / n as f64;
                let upper = (k + 1) as f64 / n as f64;
                power[if k == half || frequency - lower <= upper - frequency { k } else { k + 1 }]
            };
            let (winner, other) = if u[first] >= u[second] { (first, second) } else { (second, first) };
            let (winning_power, other_power) = (bin_power(winner), bin_power(other));
            // Scaling the history changes the raw power but cancels from
            // the two powers divided by the detrended sample variance.
            let power_scale = if rescale { 1.0 } else { variance };
            // The leading bin can be a long-period outlier even when
            // its window peaks at a short lag (six and five at n=34).
            // Compare only against periods distinct from the spectral one.
            let spectral = if mixed_pair { dominant_period.max(outlier_period) } else { dominant_period };
            let competing_power = if other == spectral {
                winning_power
            } else if winner == spectral {
                other_power
            } else {
                winning_power.max(other_power)
            };
            if spectral != 0 && raw_peak > 2.0 * (competing_power / power_scale) {
                return spectral;
            }
            // Overturn the correlation winner only at more than twice its power.
            return if other_power > 2.0 * winning_power { other } else { winner };
        }
    }
    if candidates.is_empty() {
        candidates = fallbacks;
    }
    if !candidates.iter().any(|&p| p >= 6) {
        let sp = if p_top <= 5 { dominant_period } else { outlier_period };
        if sp != 0 {
            push_unique(&mut candidates, sp);
        }
    }
    let Some(&first) = candidates.first() else {
        return 0;
    };
    let mut best_p = first;
    if candidates.len() > 1 {
        let mut best_score = fundamental_amplitude(y, first);
        for &p in &candidates[1..] {
            let s = fundamental_amplitude(y, p);
            if s > best_score {
                (best_p, best_score) = (p, s);
            }
        }
    }
    if best_p > MAX_SHORT_PERIOD {
        // A centered bin needs the full-cycle crest to reach the six-lag
        // crest. Three complete cycles suffice when the bin's upper period
        // edge reaches at most six. Otherwise the centered bin needs four
        // cycles. The adjacent lower bin needs six cycles and independent
        // confirmation of the full-cycle crest.
        if best_p == 6 && check_eleven {
            let harmonic_bin = second_harmonic_bin(11);
            let spectral_period = n as f64 / top as f64;
            // The upper period edge of bin k is n / (k - 0.5).
            let band_ends_by_six = 2 * n <= 6 * (2 * top - 1);
            if (top == harmonic_bin && (n >= 4 * 11 || band_ends_by_six)
                && u[11] >= u[6]
                && (spectral_period - 5.5).abs() < (spectral_period - 6.0).abs())
                || (n >= 6 * 11 && top + 1 == harmonic_bin)
            {
                return 11;
            }
        }
        if dominant_period == 5 && matches!(best_p, 6 | 11)
            && eleven_bin_confirms_eleven && candidates.contains(&6)
        {
            // A confirmed eleven-lag cycle can win when the two leading
            // bins support the adjacent short periods and its own bin
            // exceeds half the runner-up power. Compare the crest gaps
            // again after two long cycles.
            let six_bin = fundamental_bin(6);
            if top == second_harmonic_bin(11)
                && power[six_bin] == second
                && power[eleven_bin] > 0.5 * second
                && u[6] > u[5]
                && u[22] - u[23] > u[6] - u[5]
                && fundamental_amplitude(y, 11) > fundamental_amplitude(y, 5)
            {
                return 11;
            }
        }
        // At an odd peak the short cycle lies between adjacent lags.
        // Both correlations must support the shorter choice from its dominant bin.
        let supports_short_cycle = |peak: usize| {
            let (lower, upper) = (peak / 2, peak.div_ceil(2));
            lower < upper
                && (lower..=upper).contains(&dominant_period)
                && top == second_harmonic_bin(peak)
                && u[lower].min(u[upper]) >= MIN_PEAK_CORRELATION
        };
        // A direct period-three bin already checked the doubled peak.
        // Do not reinstate three if it lost that comparison.
        // The odd-cycle recovery still applies when the dominant bin rounded to four.
        // When another bin confirmed lag four and the next crest shifts from
        // lag five toward lag four, the nine-lag winner still needs more
        // than half the runner-up power in its own bin. With five complete
        // cycles, an exact spectral second harmonic leaves the short cycles
        // competing, as do two neighboring bins that both confirmed four.
        let nine_bin = fundamental_bin(9);
        let exact_long_harmonic = n >= 5 * 9 && top == 2 * nine_bin;
        let short_crest_shifts = best_p == 9
            && dominant_period == 5
            && separate_bin_confirms_four
            && neighboring_four_bins != [true, true]
            && !exact_long_harmonic
            && power[nine_bin] > 0.5 * second
            && u[4] <= u[5]
            && u[13] > u[14];
        if supports_short_cycle(best_p) && !dominant_bin_checked_three && !short_crest_shifts {
            if best_p == 9 && dominant_period == 5 && separate_bin_confirms_four {
                // A bin outside the dominant harmonic's immediate neighbors
                // can support lag four over both competing cycles.
                let four_bin = fundamental_bin(4);
                if four_bin > top + 1
                    && power[four_bin] > power[nine_bin]
                    && fundamental_amplitude(y, 4) > fundamental_amplitude(y, 5)
                {
                    return 4;
                }
            }
            return dominant_period;
        }
        // A narrow window can nominate a peak without testing a full hill.
        // If a wider window did not confirm that peak, compare its odd second
        // cycle against the unrounded dominant spectral period.
        if best_p == adjacent_to_short && narrow_spectral_peak && !wide_window_confirms_adjacent {
            let second_peak = best_p + dominant_period;
            let spectral_period = n as f64 / top as f64;
            let midpoint = second_peak as f64 / 2.0;
            if is_peak(second_peak)
                && supports_short_cycle(second_peak)
                && (spectral_period - midpoint).abs() < (spectral_period - dominant_period as f64).abs()
            {
                return dominant_period;
            }
        }
    }
    best_p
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
/// Returns the initial states and the (extended) history.
fn excel_seasonal_initial(y: &[f64], period: usize) -> (Initial, Vec<f64>) {
    use crate::ported::excel_numeric::{excel_x87_add as add, excel_x87_sub as sub};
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
                tau += regression_slope(&phase);
            }
        }
        tau /= p as f64;
        tau /= p as f64;
        for j in n..start {
            e.push(y[j % p] + (j - j % p) as f64 * tau);
        }
    }
    let m = e.len().min(5 * p);
    let w = 2 * p;
    let len = m - w;
    let pivot = p / 2 - 1;
    let mut sum = 0.0;
    for &v in &e[..w] {
        sum += v;
    }
    let mut trend = Vec::with_capacity(len);
    trend.push(sum / w as f64);
    for t in 1..len {
        sum = (sum - e[t - 1]) + e[t + w - 1];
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
    let seasons: Vec<f64> = raw.iter().map(|&v| v - center).collect();
    let adjusted: Vec<f64> = e.iter().enumerate().map(|(j, &v)| v - seasons[j % p]).collect();
    let level = (y[0] - raw[0]) + center;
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
            true,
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
        nonseasonal_fit(site, y, output, statistic, horizon, confidence, true)
    }
}

/// Keep a measured path's answer; where it is not held, calculate generally.
fn or_general(
    measured: Step<CalcValue>,
    general: impl FnOnce() -> Step<CalcValue>,
) -> Step<CalcValue> {
    match measured {
        Err(Exit::Fault(FunctionFault::NotHeld { .. })) => general(),
        other => other,
    }
}

pub(super) fn evaluate(
    site: &Site<'_>,
    args: &[CalcValue],
    sv: &mut EvalServices<'_>,
    output: Output,
) -> Step<CalcValue> {
    let offset = usize::from(matches!(output, Output::Forecast | Output::Confidence));
    // Excel 20527 coerces the target before inspecting history shape or option domains.
    let target = if offset == 1 { Some(num(site, args, 0)?) } else { None };
    // In the measured serial layout, STAT and SEASONALITY coerce scalar options
    // before rejecting a scalar history against a longer numeric timeline. Keep
    // this to the one-cell history and option kinds covered by controls; an
    // unreadable option keeps its typed refusal.
    if matches!(output, Output::Statistic | Output::Seasonality)
        && let Some(timeline) = args.get(1).and_then(CalcValue::as_array)
        && timeline.shape().cols == 1
        && (2..=32).contains(&timeline.shape().rows)
        && timeline.iter_row_major().all(|v| v.as_number().is_some_and(|n| n.is_finite() && !n.is_subnormal()))
        && !matches!(args[0].core_ref(), CoreRef::Array(_))
        && args[2..].iter().all(|v| match v.core_ref() {
            CoreRef::Number(n) => n.is_finite() && !n.is_subnormal(),
            CoreRef::Error(_) | CoreRef::Text(_) => true,
            _ => false,
        })
    {
        let history = grid(site, args, 0, sv)?;
        if history.rows == 1 && history.cols == 1
            && match history.cells[0].core_ref() {
                CoreRef::Number(n) => n.is_finite() && !n.is_subnormal(),
                CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Error(_) => true,
                _ => false,
            }
        {
            for index in 2..args.len() {
                num(site, args, index)?;
            }
            return fail(WorksheetErrorCode::NA);
        }
    }
    // Excel 20527 checks this unequal-length shape before reading the scalar history,
    // even when that scalar holds an error. Optional scalar coercion can take priority,
    // so admit only the default-argument forms covered by independent controls.
    let default_options = match output {
        Output::Seasonality => args.len() == 2,
        Output::Statistic => args.len() == 3 && args[2].as_number().is_some_and(|n| {
            n.is_finite() && n.fract() == 0.0 && (1.0..=8.0).contains(&n)
        }),
        Output::Forecast | Output::Confidence => args.len() == 3
            && args[0].as_number().is_some_and(|n| n.is_finite() && !n.is_subnormal()),
    };
    let scalar_history = match args.get(offset).map(CalcValue::core_ref) {
        Some(CoreRef::Number(n)) => n.is_finite() && !n.is_subnormal(),
        Some(CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Error(_)) => true,
        _ => false,
    };
    if default_options && scalar_history
        && let Some(timeline) = args.get(offset + 1).and_then(CalcValue::as_array)
    {
        let shape = timeline.shape();
        if shape.cols == 1 && (2..=16).contains(&shape.rows)
            && timeline.iter_row_major().all(|v| v.as_number().is_some_and(|n| n.is_finite() && !n.is_subnormal()))
        {
            return fail(WorksheetErrorCode::NA);
        }
    }
    enum Observations {
        // The values, also as COUNTA reads them (it counts text and logicals), and the times.
        Vectors(Vec<Point>, Vec<Point>, Vec<Point>),
        MatrixPair(Grid, Grid),
    }
    let history = grid(site, args, offset, sv)?;
    let observations = if history.rows > 1 && history.cols > 1 || is_matrix(&args[offset + 1]) {
        Observations::MatrixPair(history, grid(site, args, offset + 1, sv)?)
    } else {
        let y = vector(&history, false)?;
        let counted = vector(&history, true)?;
        let t = vector(&grid(site, args, offset + 1, sv)?, false)?;
        Observations::Vectors(y, counted, t)
    };
    let statistic = if output == Output::Statistic {
        num(site, args, 2)?
    } else {
        8.0
    };
    let confidence = if output == Output::Confidence {
        opt(site, args, 3, 0.95)?
    } else {
        0.0
    };
    let option_start = match output {
        Output::Forecast | Output::Statistic => 3,
        Output::Confidence => 4,
        Output::Seasonality => 2,
    };
    let season = if output == Output::Seasonality {
        1.0
    } else {
        opt(site, args, option_start, 1.0)?
    };
    let completion_at = option_start + usize::from(output != Output::Seasonality);
    let completion = opt(site, args, completion_at, 1.0)?;
    let aggregation = opt(site, args, completion_at + 1, 1.0)?;
    // Excel coerces scalar options before comparing vector lengths. Numeric
    // option domains are checked after the length comparison (dc-j9k.415).
    let (history_count, timeline_count) = match &observations {
        Observations::Vectors(y, _, t) => (y.len(), t.len()),
        Observations::MatrixPair(y, t) => (y.cells.len(), t.cells.len()),
    };
    if history_count != timeline_count {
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
    let (y, t) = match observations {
        // COUNTA counts the text and logicals of the values as it does in a matrix (Excel
        // 16.0.20625, sweep280 stats r9 ets6: `=FORECAST.ETS(9,{1;"a";3;4;5;6;7;8},
        // {1;1;2;3;4;5;6;7},0,1,3)` is 0.7729386482033315, as with TRUE in place of "a").
        Observations::Vectors(_, counted, t) if aggregation == 3.0 => numeric_pairs(counted, t, completion),
        Observations::Vectors(y, _, t) => numeric_pairs(y, t, completion),
        Observations::MatrixPair(y, t) => {
            // Excel checks the paired row-major cells after the options and
            // lengths. At the same position, the history cell takes priority.
            let error = y.cells.iter().zip(&t.cells)
                .find_map(|(value, time)| value.as_error().or_else(|| time.as_error()));
            if let Some(error) = error {
                return fail(error);
            }
            numeric_pairs(vector(&y, aggregation == 3.0)?, vector(&t, false)?, completion)
        }
    };
    let series = prepare(site, y, t, completion, aggregation)?;
    let target = target.unwrap_or(series.last);
    // Both signs of infinite distance in steps forecast at the last
    // slot. The preceding finite quotient still hits the index limit
    // (fb1 bound58 and limit58, Excel 16.0.20625).
    let distance_in_steps = (target - series.last) / series.step;
    let infinite_forecast = output == Output::Forecast && distance_in_steps.is_infinite();
    // Consecutive slots can cover much less time than the original timestamps.
    // This also happens when a regular run has an oversized end gap compressed
    // to one slot. Apply the prehistory limit from the first fitted slot,
    // len - 1 steps before the last, even for targets inside the input range.
    // Excel 16.0.20625, dc-d53zp, 420 probes with -DBL_MAX as the first time
    // and fb1 back27 and translate27 with a distant first or last time.
    let first_horizon = -((series.values.len() - 1) as f64);
    let before_slots = series.check_slot_start && output == Output::Forecast && distance_in_steps < first_horizon;
    if (target < series.first || before_slots) && !infinite_forecast {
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
            return site.number(cancellation_zero(&series, first));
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
        if (-0.999..-0.001).contains(&along) {
            return site.number(0.0);
        }
        return fail(WorksheetErrorCode::Num);
    }
    let horizon = if offset == 1 {
        // 2^31 times a finite positive binary64 step is exact when finite.
        // A rounded subtraction strictly above that representable bound is
        // also above it exactly, even when the subtraction cannot be stored
        // without loss. Excel rejects this horizon before fitting the model.
        let distance_bound = (i32::MAX as f64 + 1.0) * series.step;
        let rounded_distance = target - series.last;
        if distance_bound.is_finite()
            && rounded_distance.is_finite()
            && !infinite_forecast
            && rounded_distance > distance_bound
        {
            return fail(WorksheetErrorCode::Num);
        }
        if output == Output::Confidence && rounded_distance.is_finite()
            && rounded_distance < (i32::MAX as f64) * series.step
        {
            // Excel forms the normal probability from a stored x87 complement.
            // When it rounds to one half, the confidence interval is zero.
            let tail = crate::ported::excel_numeric::excel_x87_sub(1.0, confidence);
            let probability = crate::ported::excel_numeric::excel_x87_sub(1.0, tail / 2.0);
            if probability == 0.5 {
                return site.number(0.0);
            }
        }
        // An inexact subtraction or division takes Excel's binary64 horizon
        // (the rounded quotient), which then snaps within 0.001 of a
        // timestamp: bank2 rows with targets one ULP from a timestamp.
        let exact_distance = exact_sum(target, -series.last);
        let distance = exact_distance.unwrap_or(target - series.last);
        let calendar = series.calendar.and_then(|k| calendar_horizon(series.last, target, k));
        let h = calendar.unwrap_or(distance / series.step);
        // The first dated period may start after serial zero even with
        // zero as the first supplied time.
        if calendar.is_some() && h <= first_horizon - 1.0 {
            return fail(WorksheetErrorCode::Num);
        }
        // A target whose distance from the last time overflows in steps forecasts at the last
        // slot (lane cbn1, run 7, Excel 16.0.20625: times -1e-307, DBL_MAX, 0.001 forecast the
        // fitted value of the last slot for every target from -10 to 1e300; with 8.94e303 for DBL_MAX,
        // a finite 8.9e306 steps before it, target 10 is #NUM!; re-asked fuzz seed 20261217 +1,091
        // FORECAST.ETS rows, none lost).
        let h = if infinite_forecast && calendar.is_none() { 0.0 } else { h };
        let exact_division = calendar.is_none() && exact_distance.is_some()
            && h * series.step == distance
            && (h.fract() == 0.0 || h.mul_add(series.step, -distance) == 0.0);
        if !exact_division && !matches!(output, Output::Forecast | Output::Confidence) {
            return Err(unfinished(site));
        }
        if h == f64::INFINITY {
            return fail(WorksheetErrorCode::Num);
        }
        if h.fract() != 0.0 && (!matches!(output, Output::Forecast | Output::Confidence) || h >= i32::MAX as f64) {
            return Err(unfinished(site));
        }
        // Both target functions share this signed-32-bit future-index limit,
        // including the confidence-zero case (three translated/scaled timelines).
        if h > i32::MAX as f64 {
            return fail(WorksheetErrorCode::Num);
        }
        h
    } else {
        0.0
    };
    if output == Output::Statistic && statistic == 8.0 {
        return site.number(series.step);
    }
    if output == Output::Confidence && confidence == 0.0 {
        return site.number(0.0);
    }
    if matches!(output, Output::Forecast | Output::Confidence) && horizon.fract() != 0.0 {
        let lower_horizon = horizon.floor();
        let fraction = horizon - lower_horizon;
        // The interval is NUM at the last timestamp itself, and its forecast
        // variance grows linearly from zero across the first step.
        if output == Output::Confidence && lower_horizon == 0.0 {
            if fraction <= 0.001 {
                return fail(WorksheetErrorCode::Num);
            }
            if 1.0 - fraction <= 0.001 {
                return evaluate_fitted(site, &series, output, statistic, confidence, season, 1.0);
            }
            return evaluate_fitted(site, &series, output, statistic, confidence, season, horizon);
        }
        // Excel snaps targets within 0.001 of a timeline point; otherwise
        // FORECAST.ETS interpolates the two fitted forecasts with stored x87
        // operations and CONFINT interpolates the forecast error variance. The distance to the next
        // point is measured exactly, not as 1 - fraction (lane cbn1: horizon -0.00099999999999998
        // snaps to the last timestamp, a re-asked fuzz row).
        // A calendar horizon does not snap (two points 40000.25, 40365.0: the target 0.25 day before
        // the next year's mark answers h = 1 - 0.25/365, not 1).
        let snap = series.calendar.is_none();
        if snap && fraction <= 0.001 {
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
        return site.number(cancellation_zero(&series, excel_x87_add(lower, increment)));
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
            return site.number(cancellation_zero(series, v));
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
    let scale = series.values.iter().fold(0.0_f64, |m, y| m.max(y.abs()));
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
    or_general(
        evaluate_measured(site, series, output, statistic, confidence, season, horizon),
        || general(site, &series.values, season, output, statistic, horizon, confidence),
    )
}

fn evaluate_measured(
    site: &Site<'_>,
    series: &Series,
    output: Output,
    statistic: f64,
    confidence: f64,
    season: f64,
    horizon: f64,
) -> Step<CalcValue> {
    if !series.preparation_exact {
        return Err(unfinished(site));
    }
    // R46's adjacent/exponent controls identify the detector's minimum
    // history: lag two first becomes available at five prepared observations.
    // This does not identify the detector or fitted model for longer histories.
    if output == Output::Seasonality && series.values.len() <= 4 {
        return site.number(0.0);
    }
    // Fresh controls cover strict curvature with direct observations, shuffled
    // timelines, translations and scale changes. Other detector shapes and
    // the seasonal fitted model remain on their existing paths.
    if output == Output::Seasonality
        && series.directly_observed
        && strictly_curved_five(&series.values)
    {
        return site.number(0.0);
    }
    // R47 paired questions identify the nonseasonal fit before five prepared
    // observations, including explicit period two at length four. Admit its
    // proved zero-innovation region. Rounded short initialization and nonzero
    // confidence/statistic differences still keep the other short fits open.
    // Measured (dc-6332.5): every prepared history of four or fewer points is
    // fitted nonseasonally, whether the period is automatic, explicit two or zero.
    let short_history = series.values.len() <= 4;
    let explicit = (season > 1.0 && !short_history)
        .then(|| explicit_period_is_seasonal(series.values.len(), season));
    let nonseasonal_mode = season == 0.0 || short_history || explicit == Some(false);
    // The five-point curvature detector above identifies no seasonality for
    // these directly observed histories. The existing nonseasonal forecast
    // agrees with independent Excel controls for exact-scaled histories and
    // when an exact centered numerator verifies the initial slope. Other
    // histories and confidence intervals retain their existing refusals.
    if season == 1.0 && series.directly_observed && horizon >= 1.0
        && strictly_curved_five(&series.values)
        && (exact_scaled_history(&series.values).is_some()
            || exact_centered_five_slope(&series.values))
        && output == Output::Forecast
    {
        return nonseasonal(site, &series.values, output, statistic, horizon, confidence);
    }
    // Default-confidence controls cover these five-point fits when both the
    // original and extended initial slopes are verified. Keep horizons below
    // the signed-32-bit variance wrap boundary covered by this route.
    if season == 1.0 && series.directly_observed && horizon >= 1.0
        && horizon < 2.0_f64.powi(30) && horizon.fract() == 0.0
        && confidence == 0.95 && output == Output::Confidence
        && strictly_curved_five(&series.values)
        && resolved_five_point_curvature(&series.values)
        && verified_five_point_extension(&series.values)
    {
        return nonseasonal(site, &series.values, output, statistic, horizon, confidence);
    }
    if season == 1.0 && !nonseasonal_mode {
        match exact_seasonal(site, &series.values, 2, output, statistic, horizon, true) {
            Ok(value) => return Ok(value),
            Err(Exit::Fault(FunctionFault::NotHeld { .. })) => {}
            Err(why) => return Err(why),
        }
    }
    if season > 1.0 && !nonseasonal_mode {
        return exact_seasonal(
            site,
            &series.values,
            season as usize,
            output,
            statistic,
            horizon,
            false,
        );
    }
    let trend = match exact_trend(&series.values) {
        Some(trend) => trend,
        None => {
            if nonseasonal_mode {
                return nonseasonal(site, &series.values, output, statistic, horizon, confidence);
            }
            return Err(unfinished(site));
        }
    };
    if output == Output::Seasonality {
        return site.number(0.0);
    }
    match output {
        Output::Forecast => {
            let product = horizon * trend;
            // The trend's quantum is at least 2^-900 and h is an integer, so
            // a nonzero multiplication residue cannot underflow here.
            if !product.is_finite() || horizon.mul_add(trend, -product) != 0.0 {
                return Err(unfinished(site));
            }
            site.number(
                exact_sum(*series.values.last().unwrap(), product)
                    .ok_or_else(|| unfinished(site))?,
            )
        }
        Output::Confidence => site.number(0.0),
        Output::Statistic => site.number(match statistic as u8 {
            1 => 0.9,
            2 => 0.001,
            3 => f64::EPSILON,
            _ => 0.0,
        }),
        Output::Seasonality => unreachable!(),
    }
}
