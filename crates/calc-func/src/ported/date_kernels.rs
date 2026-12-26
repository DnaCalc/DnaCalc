//! The date and time kernels ported from OxFunc (crates/oxfunc_core/src/functions/ at 6fca3518):
//! date_fn.rs, date_parts_family.rs, date_week_family.rs, date_value_family.rs (DAYS360 and
//! DATEDIF), day_count_common.rs, workday_networkdays_family.rs and
//! discount_bill_yearfrac_family.rs (YEARFRAC), with the OxFunc surface layer removed.
//!
//! Every kernel here counts serials in the 1900 date system, as OxFunc's do; the date family
//! fragment (`catalogue/dates.rs`) converts a 1904-system serial to and from it
//! ([`OFFSET_1904`]).

use crate::excel_version::{Change, ExcelVersion};
use crate::locale::{DateSystem, excel_serial_from_ymd, ymd_from_excel_serial};
use crate::value::WorksheetErrorCode;
use std::collections::BTreeSet;

type W = WorksheetErrorCode;

/// The largest serial, 31 December 9999, in the 1900 system.
pub(crate) const MAX_SERIAL_1900: i64 = 2_958_465;

/// The 1900-system serial of 1 January 1904, serial 0 of the 1904 system.
pub(crate) const OFFSET_1904: f64 = 1462.0;

pub(crate) use super::text_kernels::date_integer_floor;

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m, d)
}

/// The 1900 serial of a date, with Excel's 29 February 1900 and day 0 of January 1900, for any
/// day of the month (a day past the month's end runs into the next month).
pub(crate) fn serial_unbounded_1900(year: i64, month: i64, day: i64) -> i64 {
    let base = days_from_civil(1899, 12, 31);
    let month_start = days_from_civil(year, month, 1) - base;
    let month_start = if month_start >= 60 {
        month_start + 1
    } else {
        month_start
    };
    month_start + day - 1
}

/// The year, month and day of a whole 1900 serial (0 is 0 January 1900, 60 is 29 February 1900).
pub(crate) fn ymd_1900(serial: i64) -> (i64, i64, i64) {
    if serial == 0 {
        return (1900, 1, 0);
    }
    if serial == 60 {
        return (1900, 2, 29);
    }
    let adjusted = if serial > 60 { serial - 1 } else { serial };
    civil_from_days(days_from_civil(1899, 12, 31) + adjusted)
}

pub(crate) fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub(crate) fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

// --- DATE and TIME (date_fn.rs, date_parts_family.rs) ------------------------------------------

/// DATE in the 1900 system: years below 1900 offset by 1900, the month normalized into the
/// year, and the day running on. The input year must stay below 10000 and never wraps, which older
/// versions of Excel take another way ([`Change::DateYearRange`]). Each
/// argument is a whole number by the x87 floor of x + 2^31 (date_integer_floor); a month
/// outside -32767 to 32766 is #NUM!, and a day outside the 16-bit range counts as 32767
/// (Excel 16.0.20625, cfr2 N07: `=DATE(-1,13,1)` is 1, `=DATE(2000,32767,1)` and
/// `=DATE(5000,-32768,1)` #NUM!, `=DATE(2000,1,-32769)` and `=DATE(2000,1,32768)` both 69292,
/// DATE(2000,1,32767)).
pub(crate) fn date(
    raw_year: f64,
    raw_month: f64,
    raw_day: f64,
    system: DateSystem,
    version: ExcelVersion,
) -> Result<f64, W> {
    if !raw_year.is_finite() || !raw_month.is_finite() || !raw_day.is_finite() {
        return Err(W::Num);
    }
    let original_year = date_integer_floor(raw_year);
    let year = if version.has(Change::DateYearRange) {
        // 10000 is refused even when a negative month would bring it back into range, and large
        // negative years do not narrow to a valid year. A negative input saturated to i64::MIN
        // remains outside the serial range; the checked month arithmetic below handles it
        // without overflow.
        if original_year >= 10_000.0 {
            return Err(W::Num);
        }
        original_year as i64
    } else if original_year >= 10_000.0 {
        10_000
    } else {
        // The year as a 32-bit integer, of which 16 bits are kept.
        i64::from(original_year as i32 as i16)
    };
    let year = year + if year < 1900 { 1900 } else { 0 };
    let month = date_integer_floor(raw_month);
    if !(-32_767.0..32_767.0).contains(&month) {
        return Err(W::Num);
    }
    let month = month as i64;
    let day = date_integer_floor(raw_day);
    let day = if (-32_768.0..=32_767.0).contains(&day) {
        day as i64
    } else {
        32_767
    };
    let month_index = year
        .checked_mul(12)
        .and_then(|v| v.checked_add(month - 1))
        .ok_or(W::Num)?;
    let normalized_year = month_index.div_euclid(12);
    let normalized_month = month_index.rem_euclid(12) + 1;
    if !(1900..=9999).contains(&normalized_year) {
        return Err(W::Num);
    }
    let serial = serial_unbounded_1900(normalized_year, normalized_month, day);
    if !(0..=MAX_SERIAL_1900).contains(&serial) {
        return Err(W::Num);
    }
    match system {
        DateSystem::System1900 => Ok(serial as f64),
        DateSystem::System1904 => {
            // A 1904 workbook has no 29 February 1900; a date before 1 January 1904 is #NUM!.
            let serial = serial as f64 - OFFSET_1904;
            if serial < 0.0 {
                Err(W::Num)
            } else {
                Ok(serial)
            }
        }
    }
}

pub(crate) fn time(hour: f64, minute: f64, second: f64) -> Result<f64, W> {
    if !hour.is_finite() || !minute.is_finite() || !second.is_finite() {
        return Err(W::Num);
    }
    // Excel (live, dc-wzxr3): each argument is taken as a whole number by the x87 sum x + 2^31.
    let (hour, minute, second) = (date_integer_floor(hour), date_integer_floor(minute), date_integer_floor(second));
    if !(-32768.0..=32767.0).contains(&hour)
        || !(-32768.0..=32767.0).contains(&minute)
        || !(-32768.0..=32767.0).contains(&second)
    {
        return Err(W::Num);
    }
    let total_seconds = hour * 3600.0 + minute * 60.0 + second;
    if total_seconds < 0.0 {
        return Err(W::Num);
    }
    Ok((total_seconds / 86_400.0).rem_euclid(1.0))
}

// --- parts (date_parts_family.rs) --------------------------------------------------------------

/// The year, month and day of a 1900 serial, rounded to the nearest second first.
pub(crate) fn serial_to_ymd(serial: f64) -> Result<(i64, i64, i64), W> {
    Ok(ymd_1900(rounded_serial(serial)?))
}

fn rounded_serial(serial: f64) -> Result<i64, W> {
    if serial < 0.0 {
        return Err(W::Num);
    }
    whole_serial(serial + 0.5 / 86_400.0)
}

/// HOUR, MINUTE and SECOND: the serial rounded to the nearest second by adding half a second in
/// binary64, then the hours, minutes and seconds of its fraction, each a binary64 product floored
/// (Excel 16.0.20625, cfr2 N07: `=SECOND(0.5/86400)` is 1, `=SECOND(5.5/86400)` 5,
/// `=SECOND(45000+86399.5/86400)` 0, `=MINUTE(59.5/86400)` 0, `=HOUR(3599.5/86400)` 1, and
/// `=HOUR(2958465.999999)` #NUM!, its rounding past the last day).
pub(crate) fn hms(serial: f64) -> Result<(f64, f64, f64), W> {
    let rounded = serial + 0.5 / 86_400.0;
    if !serial.is_finite() || serial < 0.0 || rounded >= (MAX_SERIAL_1900 + 1) as f64 {
        return Err(W::Num);
    }
    let fractional = rounded - rounded.floor();
    let hours = fractional * 24.0;
    let hour = hours.floor();
    let minutes = (hours - hour) * 60.0;
    let minute = minutes.floor();
    let second = ((minutes - minute) * 60.0).floor();
    Ok((hour, minute, second))
}

pub(crate) fn days(end_serial: f64, start_serial: f64) -> Result<f64, W> {
    let range = 0.0..(MAX_SERIAL_1900 + 1) as f64;
    if !range.contains(&end_serial) || !range.contains(&start_serial) {
        return Err(W::Num);
    }
    Ok(end_serial.trunc() - start_serial.trunc())
}

// --- months and weeks (date_week_family.rs) -----------------------------------------------------

pub(crate) fn whole_serial(n: f64) -> Result<i64, W> {
    if !(0.0..(MAX_SERIAL_1900 + 1) as f64).contains(&n) {
        return Err(W::Num);
    }
    Ok(n.trunc() as i64)
}

fn whole(n: f64) -> Result<i64, W> {
    if !n.is_finite() {
        return Err(W::Num);
    }
    Ok(n.trunc() as i64)
}

fn shifted_month(year: i64, month: i64, offset: i64) -> Result<(i64, i64), W> {
    let month_index = year
        .checked_mul(12)
        .and_then(|v| v.checked_add(month - 1))
        .and_then(|v| v.checked_add(offset))
        .ok_or(W::Num)?;
    Ok((month_index.div_euclid(12), month_index.rem_euclid(12) + 1))
}

/// Excel 16.0.20625 (dc-j9k.608): EDATE and EOMONTH answer #NUM! for a negative target year or one above
/// the 32-bit limit (dc-j9k.737: the old 141071 cap was the wrapped year 10000), otherwise keep the year modulo 65536.
fn wrapped_target_year(year: i64) -> Result<i64, W> {
    if !(0..=i64::from(i32::MAX)).contains(&year) {
        return Err(W::Num);
    }
    Ok(year & 0xFFFF)
}

pub(crate) fn edate(serial: f64, months: f64) -> Result<f64, W> {
    let serial = whole_serial(serial)?;
    let months = whole(months)?;
    let (year, month, day) = ymd_1900(serial);
    let (year, month) = shifted_month(year, month, months)?;
    let unwrapped = year;
    let year = wrapped_target_year(year)?;
    if !(1900..=9999).contains(&year) {
        return Err(W::Num);
    }
    // The month length comes from the year before the wrap (67436 is a leap year, so 1900 + 65536 has a 29th).
    let day = day.min(days_in_month(unwrapped, month));
    excel_serial_from_ymd(DateSystem::System1900, year, month, day).ok_or(W::Num)
}

pub(crate) fn eomonth(serial: f64, months: f64) -> Result<f64, W> {
    let serial = whole_serial(serial)?;
    let months = whole(months)?;
    let (year, month, _) = ymd_1900(serial);
    let (year, month) = shifted_month(year, month, months)?;
    let unwrapped = year;
    let year = wrapped_target_year(year)?;
    if !(1900..=9999).contains(&year) {
        return Err(W::Num);
    }
    excel_serial_from_ymd(
        DateSystem::System1900,
        year,
        month,
        days_in_month(unwrapped, month),
    )
    .ok_or(W::Num)
}

fn weekday_sunday_one_based(serial: i64) -> i64 {
    (serial - 1).rem_euclid(7) + 1
}

fn remap_weekday(sunday_one_based: i64, return_type: i64) -> Option<f64> {
    match return_type {
        1 => Some(sunday_one_based as f64),
        2 | 11 => Some(((sunday_one_based + 5) % 7 + 1) as f64),
        3 => Some(((sunday_one_based + 5) % 7) as f64),
        12..=17 => {
            let start_day = (return_type - 10).rem_euclid(7) + 1;
            Some(((sunday_one_based - start_day).rem_euclid(7) + 1) as f64)
        }
        _ => None,
    }
}

fn weekday_of(serial: i64, return_type: i64) -> Result<f64, W> {
    remap_weekday(weekday_sunday_one_based(serial), return_type).ok_or(W::Num)
}

pub(crate) fn weekday(serial: f64, return_type: Option<f64>) -> Result<f64, W> {
    if serial < 0.0 {
        return Err(W::Num);
    }
    let serial = whole_serial(serial + 0.5 / 86_400.0)?;
    let return_type = whole(date_integer_floor(return_type.unwrap_or(1.0)))?;
    weekday_of(serial, return_type)
}

fn iso_weeknum_serial(serial: i64) -> Result<f64, W> {
    let weekday_monday = weekday_of(serial, 2)? as i64;
    let thursday = serial + (4 - weekday_monday);
    let (iso_year, _, _) =
        ymd_from_excel_serial(DateSystem::System1900, thursday as f64).ok_or(W::Num)?;
    let jan4 = serial_unbounded_1900(iso_year, 1, 4);
    let jan4_weekday = weekday_of(jan4, 2)? as i64;
    let first_monday = jan4 - (jan4_weekday - 1);
    Ok(((serial - first_monday).div_euclid(7) + 1) as f64)
}

pub(crate) fn weeknum(serial: f64, return_type: Option<f64>) -> Result<f64, W> {
    let serial = whole_serial(serial)?;
    let return_type = whole(date_integer_floor(return_type.unwrap_or(1.0)))?;
    if return_type == 21 {
        return iso_weeknum_serial(serial);
    }
    if remap_weekday(1, return_type).is_none() || return_type == 3 {
        return Err(W::Num);
    }
    let (year, _, _) = ymd_1900(serial);
    let jan1 = serial_unbounded_1900(year, 1, 1);
    let jan1_weekday = weekday(jan1 as f64, Some(return_type as f64))? as i64;
    let week1_start = jan1 - (jan1_weekday - 1);
    Ok(((serial - week1_start).div_euclid(7) + 1) as f64)
}

pub(crate) fn isoweeknum(serial: f64) -> Result<f64, W> {
    iso_weeknum_serial(whole_serial(serial)?)
}

// --- DAYS360 and DATEDIF (date_value_family.rs) -------------------------------------------------

fn excel_days_in_month(year: i64, month: i64) -> i64 {
    if year == 1900 && month == 2 {
        29
    } else {
        days_in_month(year, month)
    }
}

fn is_last_day_of_february(year: i64, month: i64, day: i64) -> bool {
    month == 2 && day == excel_days_in_month(year, month)
}

pub(crate) fn days360(start: f64, end: f64, european: bool) -> Result<f64, W> {
    let (sy, sm, mut sd) = serial_to_ymd(start)?;
    let (ey, em, mut ed) = serial_to_ymd(end)?;
    if european {
        if sd == 31 {
            sd = 30;
        }
        if ed == 31 {
            ed = 30;
        }
    } else {
        if sd == 31 || is_last_day_of_february(sy, sm, sd) {
            sd = 30;
        }
        if ed == 31 {
            if sd < 30 {
                let (ny, nm) = if em == 12 { (ey + 1, 1) } else { (ey, em + 1) };
                return Ok((ny - sy) as f64 * 360.0 + (nm - sm) as f64 * 30.0 + (1 - sd) as f64);
            }
            ed = 30;
        }
        // The end's last day of February stays as it is, also when the start's is one
        // (sweep280 money r17 N18, Excel 16.0.20625: DAYS360(DATE(2023,2,28),DATE(2023,2,28))
        // is -2, DAYS360(DATE(2023,2,28),DATE(2024,2,29)) 359).
    }
    Ok((ey - sy) as f64 * 360.0 + (em - sm) as f64 * 30.0 + (ed - sd) as f64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DateDiffUnit {
    Y,
    M,
    D,
    Ym,
    Yd,
    Md,
}

pub(crate) fn datedif_unit(unit: &str) -> Result<DateDiffUnit, W> {
    match unit.to_ascii_uppercase().as_str() {
        "Y" => Ok(DateDiffUnit::Y),
        "M" => Ok(DateDiffUnit::M),
        "D" => Ok(DateDiffUnit::D),
        "YM" => Ok(DateDiffUnit::Ym),
        "YD" => Ok(DateDiffUnit::Yd),
        "MD" => Ok(DateDiffUnit::Md),
        _ => Err(W::Num),
    }
}

fn last_day_of_previous_month(year: i64, month: i64) -> i64 {
    let (y, m) = if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    };
    excel_days_in_month(y, m)
}

pub(crate) fn datedif(start_serial: f64, end_serial: f64, unit: DateDiffUnit) -> Result<f64, W> {
    // Excel validates the rounded calendar serials. The order check and unit D use truncated days.
    let rounded_start = rounded_serial(start_serial)?;
    let rounded_end = rounded_serial(end_serial)?;
    let start = start_serial.trunc();
    let end = end_serial.trunc();
    if end < start {
        return Err(W::Num);
    }
    let (sy, sm, sd) = ymd_1900(rounded_start);
    let (ey, em, ed) = ymd_1900(rounded_end);
    let month_span = em - sm - i64::from(ed < sd);
    let remaining_days = || {
        let days = if ed < sd {
            ed + last_day_of_previous_month(ey, em) - sd
        } else {
            ed - sd
        };
        days as f64
    };
    match unit {
        DateDiffUnit::D => Ok(end - start),
        DateDiffUnit::Y => {
            let mut years = ey - sy;
            if (em, ed) < (sm, sd) {
                years -= 1;
            }
            Ok(years as f64)
        }
        DateDiffUnit::M => Ok(((ey - sy) * 12 + month_span) as f64),
        DateDiffUnit::Ym => Ok(month_span.rem_euclid(12) as f64),
        DateDiffUnit::Yd => {
            // The YM whole months from the start's month, then the MD days. The walk meets at most
            // one February: the start year's has its calendar's length, the next year's 29 days
            // when that year divides by 4, 2100 too (Excel's answers: the witness bank's 3,270 rows,
            // sweep280 money r10 YD1 and YD2: `=DATEDIF(DATE(2100,1,15),DATE(2100,6,1),"YD")` is 137,
            // `=DATEDIF(DATE(2099,4,1),DATE(2101,3,15),"YD")` 349).
            let walked: i64 = (0..month_span.rem_euclid(12))
                .map(|k| {
                    let (year, month) = (sy + (sm - 1 + k) / 12, (sm - 1 + k) % 12 + 1);
                    match month {
                        2 if year > sy => 28 + i64::from(year % 4 == 0),
                        _ => excel_days_in_month(year, month),
                    }
                })
                .sum();
            Ok((walked as f64) + remaining_days())
        }
        DateDiffUnit::Md => Ok(remaining_days()),
    }
}

// --- WORKDAY and NETWORKDAYS (workday_networkdays_family.rs) -----------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WeekendMask {
    monday_first: [bool; 7],
}

impl WeekendMask {
    pub(crate) const fn saturday_sunday() -> Self {
        Self {
            monday_first: [false, false, false, false, false, true, true],
        }
    }

    pub(crate) fn from_number(code: i64) -> Option<Self> {
        let monday_first = match code {
            1 => [false, false, false, false, false, true, true],
            2 => [true, false, false, false, false, false, true],
            3 => [true, true, false, false, false, false, false],
            4 => [false, true, true, false, false, false, false],
            5 => [false, false, true, true, false, false, false],
            6 => [false, false, false, true, true, false, false],
            7 => [false, false, false, false, true, true, false],
            11 => [false, false, false, false, false, false, true],
            12 => [true, false, false, false, false, false, false],
            13 => [false, true, false, false, false, false, false],
            14 => [false, false, true, false, false, false, false],
            15 => [false, false, false, true, false, false, false],
            16 => [false, false, false, false, true, false, false],
            17 => [false, false, false, false, false, true, false],
            _ => return None,
        };
        Some(Self { monday_first })
    }

    /// A mask of seven 0 and 1 characters, Monday first.
    pub(crate) fn from_mask_text(text: &str) -> Option<Self> {
        if text.len() != 7 || !text.chars().all(|ch| ch == '0' || ch == '1') {
            return None;
        }
        let mut monday_first = [false; 7];
        for (idx, ch) in text.chars().enumerate() {
            monday_first[idx] = ch == '1';
        }
        Some(Self { monday_first })
    }

    pub(crate) fn is_all_days(&self) -> bool {
        self.monday_first.iter().all(|bit| *bit)
    }

    fn contains_serial(&self, serial: i64) -> bool {
        let monday_idx = ((weekday_sunday_one_based(serial) + 5).rem_euclid(7)) as usize;
        self.monday_first[monday_idx]
    }
}

pub(crate) fn serial_from_number(value: f64) -> Result<i64, W> {
    if !value.is_finite() {
        return Err(W::Num);
    }
    let serial = value.trunc() as i64;
    if !(0..=MAX_SERIAL_1900).contains(&serial) {
        return Err(W::Num);
    }
    Ok(serial)
}

fn is_business_day(serial: i64, weekend: WeekendMask, holidays: &BTreeSet<i64>) -> bool {
    !weekend.contains_serial(serial) && !holidays.contains(&serial)
}

pub(crate) fn workday(
    start_serial: f64,
    days: f64,
    weekend: WeekendMask,
    holidays: &BTreeSet<i64>,
) -> Result<f64, W> {
    if weekend.is_all_days() {
        return Err(W::Value);
    }
    let start = serial_from_number(start_serial)?;
    if !days.is_finite() {
        return Err(W::Num);
    }
    let mut remaining = days.floor() as i64;
    if remaining == 0 {
        return Ok(start as f64);
    }
    let step = if remaining > 0 { 1 } else { -1 };
    let mut current = start;
    while remaining != 0 {
        current += step;
        if !(0..=MAX_SERIAL_1900).contains(&current) {
            return Err(W::Num);
        }
        if is_business_day(current, weekend, holidays) {
            remaining -= step;
        }
    }
    Ok(current as f64)
}

pub(crate) fn networkdays(
    start_serial: f64,
    end_serial: f64,
    weekend: WeekendMask,
    holidays: &BTreeSet<i64>,
) -> Result<f64, W> {
    let start = serial_from_number(start_serial)?;
    let end = serial_from_number(end_serial)?;
    if weekend.is_all_days() {
        return Ok(0.0);
    }
    let (lo, hi, sign) = if start <= end {
        (start, end, 1.0)
    } else {
        (end, start, -1.0)
    };
    // Whole weeks hold the same business days, so only the remainder is walked.
    let per_week = (0..7)
        .filter(|&offset| !weekend.contains_serial(lo + offset))
        .count() as i64;
    let span = hi - lo + 1;
    let weeks = span / 7;
    let mut count = weeks * per_week;
    for serial in lo + weeks * 7..=hi {
        if !weekend.contains_serial(serial) {
            count += 1;
        }
    }
    count -= holidays
        .range(lo..=hi)
        .filter(|&&serial| !weekend.contains_serial(serial))
        .count() as i64;
    Ok(sign * count as f64)
}

// --- YEARFRAC (discount_bill_yearfrac_family.rs, day_count_common.rs) --------------------------

/// NASD US (30/360) day count between two 1900 serials.
fn us_30_360(start: i64, end: i64) -> f64 {
    let (sy, sm, mut sd) = ymd_1900(start);
    let (ey, em, mut ed) = ymd_1900(end);
    // YEARFRAC basis 0 uses Gregorian February ends. It decides whether an end day of 31
    // rolls to day 1 of the next month using the original start day.
    let start_last_feb = sm == 2 && sd == days_in_month(sy, sm);
    let end_last_feb = em == 2 && ed == days_in_month(ey, em);
    if ed == 31 && sd >= 30 {
        ed = 30;
    }
    if sd == 31 || start_last_feb {
        sd = 30;
    }
    if end_last_feb && start_last_feb {
        ed = 30;
    }
    ((ey - sy) * 360 + (em - sm) * 30 + (ed - sd)) as f64
}

fn eu_30_360(start: i64, end: i64) -> f64 {
    let (sy, sm, mut sd) = ymd_1900(start);
    let (ey, em, mut ed) = ymd_1900(end);
    if sd == 31 {
        sd = 30;
    }
    if ed == 31 {
        ed = 30;
    }
    ((ey - sy) * 360 + (em - sm) * 30 + (ed - sd)) as f64
}

pub(crate) fn yearfrac(start_date: f64, end_date: f64, basis: i64) -> Result<f64, W> {
    if start_date.trunc() < 0.0 || end_date.trunc() < 0.0 {
        return Err(W::Num);
    }
    let serial = |value: f64| -> Result<i64, W> {
        if !value.is_finite() {
            return Err(W::Value);
        }
        let serial = value.trunc() as i64;
        if !(0..=MAX_SERIAL_1900).contains(&serial) {
            return Err(W::Value);
        }
        Ok(serial)
    };
    let (mut start, mut end) = (serial(start_date)?, serial(end_date)?);
    if end < start {
        std::mem::swap(&mut start, &mut end);
    }
    match basis {
        0 => Ok(us_30_360(start, end) / 360.0),
        1 => super::day_count_common::excel_actual_actual_fraction(start, end),
        2 => Ok((end - start) as f64 / 360.0),
        3 => Ok((end - start) as f64 / 365.0),
        4 => Ok(eu_30_360(start, end) / 360.0),
        _ => Err(W::Num),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: f64, month: f64, day: f64, system: DateSystem) -> Result<f64, W> {
        super::date(year, month, day, system, ExcelVersion::NEWEST)
    }

    /// Excel 16.0.20625 (dc-j9k.737, Touchstone): the year wraps modulo 65536 for any target year up to the 32-bit
    /// limit; there is no 141071 cap (that was the wrapped year 10000). Fuzz fuzz-EOMONTH-r02-000275.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn edate_eomonth_wrap_year_beyond_old_cap() {
        let f = f64::from_bits;
        assert_eq!(eomonth(1.0, f(0x41a7ea16e32998c1)), Ok(f(0x413fcc3300000000)));
        assert_eq!(eomonth(1.0, 200608625.0), Ok(2083891.0));
        assert_eq!(eomonth(1.0, 200608624.0), Ok(f(0x413fcc1500000000)));
        assert_eq!(eomonth(50000.0, 200608625.0), Ok(f(0x414047b600000000)));
        assert_eq!(edate(1.0, 200608625.0), Ok(f(0x413fcc1600000000)));
        assert_eq!(edate(40000.0, 200608625.0), Ok(f(0x4140342a80000000)));
        assert_eq!(eomonth(1.0, 2359296.0), Ok(31.0));
        assert_eq!(eomonth(1.0, 12884901888.0), Ok(31.0));
        assert_eq!(eomonth(1.0, 25769017344.0), Ok(31.0));
        assert_eq!(edate(1.0, 25769017344.0), Ok(1.0));
        assert_eq!(eomonth(1.0, 25769017356.0), Ok(f(0x4078d00000000000)));
        // Year 2^31 and beyond, and negative years, stay #NUM!.
        assert_eq!(eomonth(1.0, 25769803776.0), Err(W::Num));
        assert_eq!(edate(1.0, 25769803776.0), Err(W::Num));
        assert_eq!(eomonth(1.0, 1e15), Err(W::Num));
        assert_eq!(eomonth(1.0, 200000000.0), Err(W::Num));
        assert_eq!(eomonth(2958465.0, -786432.0), Err(W::Num));
    }

    /// Excel 16.0.20625 (dc-j9k.608, ww29 lx1 and ex7 bisection through the broker): EDATE and EOMONTH keep
    /// the target year modulo 65536 and answer #NUM! when the target year exceeds 141071 (month index above
    /// 141071 * 12 + 11) or is negative; the month length is taken before the wrap (1900 + 65536 is a leap year).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn edate_eomonth_wrap_year_modulo_65536_with_cap() {
        assert_eq!(edate(2175.0, 786432.0), Ok(2175.0));
        assert_eq!(edate(59.0, 786432.0), Ok(59.0));
        assert_eq!(edate(60.0, 786432.0), Ok(60.0));
        assert_eq!(eomonth(2175.0, 786432.0), Ok(f64::from_bits(0x40a1200000000000)));
        assert_eq!(eomonth(59.0, 786432.0), Ok(60.0));
        assert_eq!(eomonth(60.0, 786432.0), Ok(60.0));
        assert_eq!(eomonth(2175.0, 1652585.0), Ok(f64::from_bits(0x4142877500000000)));
        assert_eq!(edate(2175.0, 1654237.0), Ok(f64::from_bits(0x4142e9a200000000)));
        // The sweep representative (fuzz-EDATE-r02-000268).
        assert_eq!(
            edate(f64::from_bits(0x40a1000000000000), f64::from_bits(0x4139376900d96934)),
            Ok(f64::from_bits(0x4142876d00000000))
        );
        // Cap: last admitted month index is December of year 141071.
        assert_eq!(edate(2175.0, 1669992.0), Ok(f64::from_bits(0x4146923800000000)));
        assert_eq!(edate(2175.0, 1669993.0), Err(W::Num));
        assert_eq!(edate(1.0, 1670063.0), Ok(f64::from_bits(0x4146923180000000)));
        assert_eq!(edate(1.0, 1670064.0), Err(W::Num));
        assert_eq!(edate(60.0, 1670062.0), Ok(f64::from_bits(0x4146923f80000000)));
        assert_eq!(edate(60.0, 1670063.0), Err(W::Num));
        assert_eq!(edate(2958465.0, 1572864.0), Ok(f64::from_bits(0x4146924080000000)));
        assert_eq!(edate(2958465.0, 1572865.0), Err(W::Num));
        assert_eq!(eomonth(1.0, 1670063.0), Ok(f64::from_bits(0x4146924080000000)));
        assert_eq!(eomonth(1.0, 1670064.0), Err(W::Num));
        for months in [2_000_000.0, 134217728.0, 2146764000.0, 2147483647.0, 2147483648.0] {
            assert_eq!(edate(2175.0, months), Err(W::Num), "{months}");
            assert_eq!(eomonth(2175.0, months), Err(W::Num), "{months}");
        }
        // Month length is taken from the year before the wrap (Excel 16.0.20625, rf7 broker, 38 rows): Feb 1964
        // + 65536 years (67500, not leap) ends on the 28th, Feb 2100 (67636, leap) on a 29th that rolls to 1 March.
        assert_eq!(eomonth(23417.0, 786432.0), Ok(f64::from_bits(0x40d6e2c000000000))); // 1964-02-28
        assert_eq!(eomonth(23407.0, 786433.0), Ok(f64::from_bits(0x40d6e2c000000000))); // 1964-02-28
        assert_eq!(eomonth(73091.0, 786432.0), Ok(f64::from_bits(0x40f1d96000000000))); // 2100-03-01
        assert_eq!(eomonth(73081.0, 786433.0), Ok(f64::from_bits(0x40f1d96000000000))); // 2100-03-01
        assert_eq!(eomonth(36566.0, 786432.0), Ok(f64::from_bits(0x40e1dd2000000000))); // 2000-02-29
        assert_eq!(eomonth(36556.0, 786433.0), Ok(f64::from_bits(0x40e1dd2000000000))); // 2000-02-29
        assert_eq!(eomonth(42.0, 786432.0), Ok(60.0)); // 60
        assert_eq!(eomonth(32.0, 786433.0), Ok(f64::from_bits(0x4056c00000000000))); // 1900-03-31
        assert_eq!(eomonth(109615.0, 786432.0), Ok(f64::from_bits(0x40fac42000000000))); // 2200-03-01
        assert_eq!(eomonth(109605.0, 786433.0), Ok(f64::from_bits(0x40fac42000000000))); // 2200-03-01
        assert_eq!(eomonth(146129.0, 786433.0), Ok(f64::from_bits(0x4101d77000000000))); // 2300-03-01
        assert_eq!(eomonth(146139.0, 786432.0), Ok(f64::from_bits(0x4101d77000000000))); // 2300-03-01
        assert_eq!(eomonth(23408.0, 786432.0), Ok(f64::from_bits(0x40d6e2c000000000))); // 1964-02-28
        assert_eq!(eomonth(96456.0, 786433.0), Ok(f64::from_bits(0x40f78e4000000000))); // 2164-02-28
        assert_eq!(eomonth(96457.0, 786432.0), Ok(f64::from_bits(0x40f78e4000000000))); // 2164-02-28
        assert_eq!(eomonth(242553.0, 786433.0), Ok(f64::from_bits(0x410d9ca800000000))); // 2564-02-28
        assert_eq!(eomonth(242554.0, 786432.0), Ok(f64::from_bits(0x410d9ca800000000))); // 2564-02-28
        assert_eq!(eomonth(182653.0, 786433.0), Ok(f64::from_bits(0x41064cd000000000))); // 2400-02-29
        assert_eq!(eomonth(182654.0, 786432.0), Ok(f64::from_bits(0x41064cd000000000))); // 2400-02-29
        assert_eq!(edate(23417.0, 786432.0), Ok(f64::from_bits(0x40d6de4000000000))); // 1964-02-10
        assert_eq!(edate(23407.0, 786433.0), Ok(f64::from_bits(0x40d6e2c000000000))); // 1964-02-28
        assert_eq!(edate(73091.0, 786432.0), Ok(f64::from_bits(0x40f1d83000000000))); // 2100-02-10
        assert_eq!(edate(73081.0, 786433.0), Ok(f64::from_bits(0x40f1d96000000000))); // 2100-03-01
        assert_eq!(edate(36566.0, 786432.0), Ok(f64::from_bits(0x40e1dac000000000))); // 2000-02-10
        assert_eq!(edate(36556.0, 786433.0), Ok(f64::from_bits(0x40e1dd2000000000))); // 2000-02-29
        assert_eq!(edate(42.0, 786432.0), Ok(f64::from_bits(0x4045000000000000))); // 42
        assert_eq!(edate(32.0, 786433.0), Ok(f64::from_bits(0x404e800000000000))); // 61
        assert_eq!(edate(109615.0, 786432.0), Ok(f64::from_bits(0x40fac2f000000000))); // 2200-02-10
        assert_eq!(edate(109605.0, 786433.0), Ok(f64::from_bits(0x40fac42000000000))); // 2200-03-01
        assert_eq!(edate(146129.0, 786433.0), Ok(f64::from_bits(0x4101d77000000000))); // 2300-03-01
        assert_eq!(edate(146139.0, 786432.0), Ok(f64::from_bits(0x4101d6d800000000))); // 2300-02-10
        assert_eq!(edate(23408.0, 786432.0), Ok(f64::from_bits(0x40d6dc0000000000))); // 1964-02-01
        assert_eq!(edate(96456.0, 786433.0), Ok(f64::from_bits(0x40f78e4000000000))); // 2164-02-28
        assert_eq!(edate(96457.0, 786432.0), Ok(f64::from_bits(0x40f78c9000000000))); // 2164-02-01
        assert_eq!(edate(242553.0, 786433.0), Ok(f64::from_bits(0x410d9ca800000000))); // 2564-02-28
        assert_eq!(edate(242554.0, 786432.0), Ok(f64::from_bits(0x410d9bd000000000))); // 2564-02-01
        assert_eq!(edate(182653.0, 786433.0), Ok(f64::from_bits(0x41064cd000000000))); // 2400-02-29
        assert_eq!(edate(182654.0, 786432.0), Ok(f64::from_bits(0x41064bf000000000))); // 2400-02-01
        // Negative target years are #NUM! (no wrap).
        for months in [-700000.0, -786432.0, -2147483648.0, -2147483649.0] {
            assert_eq!(edate(2175.0, months), Err(W::Num), "{months}");
            assert_eq!(eomonth(2175.0, months), Err(W::Num), "{months}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn date_keeps_the_1900_leap_day_and_normalizes_months() {
        assert_eq!(date(1900.0, 1.0, 1.0, DateSystem::System1900), Ok(1.0));
        assert_eq!(date(1900.0, 2.0, 29.0, DateSystem::System1900), Ok(60.0));
        assert_eq!(date(2024.0, 13.0, 1.0, DateSystem::System1900), Ok(45658.0));
        assert_eq!(
            date(2024.0, 1.0, 15.0, DateSystem::System1904),
            Ok(45306.0 - 1462.0)
        );
        assert_eq!(
            date(1903.0, 12.0, 31.0, DateSystem::System1904),
            Err(W::Num)
        );
    }

    /// Excel (sweep280 money N24, DT4A, DT4D): a day of either sign past the 16-bit range counts
    /// as 32767, -DBL_MAX too: `=DATE(2024,1,B2)` with B2 = -(2^1023*(2-2^-52)) is 78058, as are
    /// DBL_MAX and -1E+300.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn date_day_past_the_16_bit_range_counts_as_32767() {
        let s = DateSystem::System1900;
        assert_eq!(date(2024.0, 1.0, -f64::MAX, s), Ok(78058.0));
        assert_eq!(date(2024.0, 1.0, f64::MAX, s), Ok(78058.0));
        assert_eq!(date(2024.0, 1.0, -1e300, s), Ok(78058.0));
    }

    /// Excel (live, dc-j9k.392/.393/.394): each argument is floored, not truncated, and the floor must be in
    /// -32768..=32767.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn time_floors_its_arguments() {
        assert_eq!(time(-0.0005306, -0.4777, 0.0), Err(W::Num));
        assert_eq!(time(0.0, 0.0, -0.9), Err(W::Num));
        assert_eq!(time(0.9, 0.9, 0.0), Ok(0.0));
        assert_eq!(time(284.0, -39.99999952316284, 332.00000000000006).map(f64::to_bits), Ok(0x3fe9e696f1f7a800));
        assert_eq!(time(30363.0, -32768.0, -32767.5).map(f64::to_bits), Ok(0x3fefaf98d76b5800));
        assert_eq!(time(0.0, -32768.5, 0.0), Err(W::Num));
        assert_eq!(time(32768.0, 0.0, 0.0), Err(W::Num));
        assert_eq!(time(32767.9, 0.0, 0.0).map(f64::to_bits), Ok(0x3fd2aaaaaaaab000));
    }

    /// Touchstone, Excel 16.0.20625.20142, 2026-12-06 (dc-wzxr3): an argument just below a whole
    /// number counts as that number. The floor is of RN53(RN64(x + 2^31)), so the snap reaches
    /// 2^-22 + 2^-33 below a positive whole number and 2^-23 + 2^-34 below zero or a negative one.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn time_floors_each_argument_after_the_x87_offset_sum() {
        let f = f64::from_bits;
        let cases: [([f64; 3], Result<u64, W>); 12] = [
            ([1.0, -2.4e-240, -599.55], Ok(0x3fa1c71c71c71c72)),
            ([-2.8e-73, 0.2815, 3.9e-7], Ok(0)),
            ([78.00000000000006, 214.99999999999994, 186.0000019], Ok(0x3fd9b17e4b17e4b0)),
            ([f(0xbe80020000000000), 40.0, 3.0], Ok(0x3f9c7ae147ae147b)),
            ([f(0xbe80020000000001), 40.0, 3.0], Err(W::Num)),
            ([1.0, 2.0, f(0xbe80020000000000)], Ok(0x3fa60b60b60b60b6)),
            ([1.0, 2.0, f(0xbe80020000000001)], Ok(0x3fa609dc598153d1)),
            ([f(0x3fefffff7ff00000), 40.0, 3.0], Ok(0x3fb1c962fc962fc9)),
            ([30000.0, f(0x3fefffff7ff00000), 7.0], Ok(0x3f49690e08600000)),
            ([30000.0, f(0xc0e0000000004008), 7.0], Ok(0x3fcf4c9c413b8000)),
            ([1.0, 2.0, f(0xc0e0000000004008)], Err(W::Num)),
            ([f(0x40dffffffffeffe0), 40.0, 3.0], Err(W::Num)),
        ];
        for ([h, m, s], want) in cases {
            assert_eq!(time(h, m, s).map(f64::to_bits), want, "TIME({h:e}, {m:e}, {s:e})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn networkdays_matches_a_day_by_day_walk() {
        let holidays: BTreeSet<i64> = [45005, 45006, 45100].into_iter().collect();
        for weekend in [1, 2, 7, 11, 17] {
            let mask = WeekendMask::from_number(weekend).unwrap();
            for (s, e) in [
                (45000, 45030),
                (45030, 45000),
                (45001, 45001),
                (45000, 45200),
            ] {
                let (lo, hi) = (s.min(e), s.max(e));
                let walked = (lo..=hi)
                    .filter(|&d| is_business_day(d, mask, &holidays))
                    .count() as f64;
                let sign = if s <= e { 1.0 } else { -1.0 };
                assert_eq!(
                    networkdays(s as f64, e as f64, mask, &holidays),
                    Ok(sign * walked),
                    "{weekend} {s} {e}"
                );
            }
        }
    }
}
