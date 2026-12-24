//! The date and time family fragment ported from OxFunc (functions/ at 6fca3518): date_fn.rs,
//! date_parts_family.rs, date_value_family.rs, date_week_family.rs, day_count_common.rs,
//! workday_networkdays_family.rs, discount_bill_yearfrac_family.rs's YEARFRAC, now_fn.rs and
//! today_fn.rs. The kernels are in [`crate::ported::date_kernels`] and count in the 1900 date
//! system; this fragment converts the serials of a 1904 workbook to and from it.
//!
//! Serial dates count in the date system of the call's environment
//! ([`crate::locale::CalcEnvironment`]); a call without one is refused as not modelled, and so
//! are NOW and TODAY when the environment holds no clock. A date given as text is read as VALUE
//! reads it ([`crate::value_text`]), which needs the environment's locale profile.
//!
//! EDATE, EOMONTH and WEEKNUM's date give #VALUE! for a logical and #N/A for an omitted
//! argument. Fn7 measures #N/A for omitted required WORKDAY and NETWORKDAYS arguments too;
//! a blank reference supplies serial zero. A holiday list reads the numbers its cells hold.

use super::kit::{fail, num, num_as_stored, opt_flag, out, read, read_opt, reject_logical, text_arg, values};
use crate::call::EvalServices;
use crate::kernel::{Exit, Site, Step};
use crate::locale::{CalcEnvironment, DateSystem};
use crate::ported::date_kernels::{self as k, OFFSET_1904, WeekendMask};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};
use std::collections::BTreeSet;

type W = WorksheetErrorCode;

use calc_catalogue::ported::dates::{CODE, ENTRIES as DECLARATIONS};

/// The call's environment, or the refusal of a call that has none.
fn environment<'a>(site: &'a Site<'_>) -> Step<&'a CalcEnvironment> {
    site.environment().ok_or_else(|| site.not_modelled(None))
}

fn system(site: &Site<'_>) -> Step<DateSystem> {
    environment(site).map(|environment| environment.date_system)
}

/// A serial of the call's date system as a 1900 serial; a negative serial stays negative.
fn to_1900(system: DateSystem, serial: f64) -> f64 {
    match system {
        DateSystem::System1904 if serial >= 0.0 => serial + OFFSET_1904,
        _ => serial,
    }
}

/// A 1900 serial as a serial of the call's date system: before 1 January 1904 is #NUM! there.
fn from_1900(system: DateSystem, serial: f64) -> Result<f64, W> {
    match system {
        DateSystem::System1900 => Ok(serial),
        DateSystem::System1904 => {
            let serial = serial - OFFSET_1904;
            if serial < 0.0 {
                Err(W::Num)
            } else {
                Ok(serial)
            }
        }
    }
}

/// Argument `index` as a date of the call's system, read as a 1900 serial.
fn date_arg(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    let system = system(site)?;
    Ok(to_1900(system, num(site, a, index)?))
}

/// A date argument under OxFunc's strict rule: a logical is #VALUE!, an omitted one #N/A.
fn strict_date_arg(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    match a[index].core_ref() {
        CoreRef::Logical(_) => fail(W::Value),
        CoreRef::Missing => fail(W::NA),
        _ => date_arg(site, a, index),
    }
}

/// A number argument under the strict rule.
fn strict_num(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    match a[index].core_ref() {
        CoreRef::Logical(_) => fail(W::Value),
        CoreRef::Missing => fail(W::NA),
        _ => num(site, a, index),
    }
}

/// Fn7's required WORKDAY/NETWORKDAYS slots: omitted is #N/A; a blank reads as zero.
fn present_num(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    match a[index].core_ref() {
        CoreRef::Missing => fail(W::NA),
        _ => num(site, a, index),
    }
}

/// A serial result of a 1900 kernel, in the call's system.
fn serial_out(site: &Site<'_>, result: Result<f64, W>) -> Step<CalcValue> {
    let system = system(site)?;
    out(site, result.and_then(|serial| from_1900(system, serial)))
}

/// A unary kernel of a date.
fn of_date(site: &Site<'_>, a: &[CalcValue], kernel: fn(f64) -> Result<f64, W>) -> Step<CalcValue> {
    let serial = date_arg(site, a, 0)?;
    out(site, kernel(serial))
}

/// The weekend of WORKDAY.INTL and NETWORKDAYS.INTL: Saturday and Sunday when the call leaves it
/// out, a code, or a mask of seven 0 and 1 characters from Monday.
fn weekend(site: &Site<'_>, a: &[CalcValue], index: usize, workday: bool) -> Step<WeekendMask> {
    let Some(value) = a.get(index) else {
        return Ok(WeekendMask::saturday_sunday());
    };
    match value.core_ref() {
        CoreRef::Missing => Ok(WeekendMask::saturday_sunday()),
        // An error value is no weekend: WORKDAY.INTL's #NUM!, NETWORKDAYS.INTL's #VALUE! (Excel
        // 16.0.20430, 2026-10-25, dc-6au: `=WORKDAY.INTL(1,1,#REF!)` and `(1,1,#DIV/0!)` #NUM!,
        // `=NETWORKDAYS.INTL(1,1,#REF!)` and `(1,1,#DIV/0!)` #VALUE!).
        CoreRef::Error(_) if workday => fail(W::Num),
        CoreRef::Error(_) => fail(W::Value),
        CoreRef::Text(text) => {
            let mask =
                WeekendMask::from_mask_text(&text.to_string_lossy()).ok_or(Exit::Error(W::Value))?;
            if mask.is_all_days() && workday {
                return fail(W::Value);
            }
            Ok(mask)
        }
        _ => {
            let code = num(site, a, index)?;
            if !code.is_finite() {
                return fail(W::Num);
            }
            WeekendMask::from_number(code.trunc() as i64).ok_or(Exit::Error(W::Num))
        }
    }
}

/// The holidays a list gives, as 1900 serials: each number it holds (blank cells in a reference or an
/// array are skipped; text there is read as a number or date, so "45001" and "2023-03-16" are holidays and
/// "bad" and "" are #VALUE!; a logical is #VALUE!, given directly too; Excel 16.0.20625, dc-2ay90 and
/// 2026-12-16: `=WORKDAY(45000,5,TRUE)` and `=NETWORKDAYS(45000,45010,TRUE)` are #VALUE!; another
/// direct value is read as a number). A reference of several areas is #VALUE!
/// (`=NETWORKDAYS(45000,45010,(E1,E2))`).
///
/// Each holiday is checked as a date before the next one is read, so the first that fails decides
/// (Excel 16.0.20625, sweep280 holi1 and holi2, 2026-12-17: `=NETWORKDAYS(45000,45010,{-1,#N/A})`
/// and `{-1,"abc"}` are #NUM!, `{#N/A,-1}` #N/A and `{"abc",-1}` #VALUE!).
///
/// With `blank_is_zero` (WORKDAY.INTL) a blank cell of a reference is the serial 0,
/// whether or not the cell reader visits it (Excel 16.0.20625, 2026-12-16: `=WORKDAY.INTL(1,-1,11,D1)`
/// over a blank D1 is #NUM!, as over {0}, while NETWORKDAYS.INTL skips the blank:
/// `=NETWORKDAYS.INTL(0,2,11,D1:D2)` is 2).
fn holidays(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
    blank_is_zero: bool,
) -> Step<BTreeSet<i64>> {
    let mut found = BTreeSet::new();
    let mut visited = 0u64;
    holiday_numbers(site, a, index, sv, &mut |number| {
        visited += 1;
        let n = match number {
            Some(n) => n,
            None if blank_is_zero => 0.0,
            None => return Ok(()),
        };
        found.insert(k::whole_serial(to_1900(system(site)?, n)).map_err(Exit::Error)?);
        Ok(())
    })?;
    if blank_is_zero
        && let Some(reference) = a.get(index).and_then(CalcValue::as_reference)
        && visited < reference.areas()[0].cell_count()
    {
        found.insert(k::whole_serial(to_1900(system(site)?, 0.0)).map_err(Exit::Error)?);
    }
    Ok(found)
}

/// Gives `take` each number a holiday list holds, in order, and nothing for a blank: an error value, a
/// logical or text that is no number ends the reading there.
fn holiday_numbers(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
    take: &mut dyn FnMut(Option<f64>) -> Step<()>,
) -> Step<()> {
    if index >= a.len() || a[index].is_missing() {
        return Ok(());
    }
    let list = &a[index];
    if matches!(list.core_ref(), CoreRef::Logical(_))
        || list.as_reference().is_some_and(|reference| reference.areas().len() > 1)
    {
        return fail(W::Value);
    }
    values(site, a, index, index + 1, sv, &mut |held, value| {
        take(if held {
            match value.core_ref() {
                CoreRef::Number(n) => Some(n),
                CoreRef::Error(code) => return fail(code),
                // Text is read as an argument reads it (a number or a date; "" and the rest #VALUE!), Excel
                // 16.0.20625, rf7 broker probes; a logical is #VALUE!.
                CoreRef::Text(_) => Some(site.number_argument(index, value)?),
                CoreRef::Logical(_) => return fail(W::Value),
                CoreRef::Array(_) | CoreRef::Reference(_) => {
                    return Err(site.not_modelled(Some(index)));
                }
                _ => None,
            }
        } else {
            Some(site.number_argument(index, value)?)
        })
    })
}

/// EDATE and EOMONTH, once they have read the months, take a start date from day 1 on apart into
/// its year, month and day, and that leaves a later WEEKNUM no week start, whatever the result
/// (Excel 16.0.20625, sweep280 money r13 ED1 to ED5, each asked twice: after `0*WEEKNUM(43000,2)`,
/// `0*EDATE(1,0)`, `0*EDATE(45000,"2")`, `0*IFERROR(EDATE(1,-1),0)`, `0*EOMONTH(1,1)` and
/// `0*IFERROR(EDATE(45000,1E300),0)` make `WEEKNUM(43000,99)` #NUM!). Day 0, January 0 1900, is no
/// calendar day and is not taken apart: `EDATE(0,13)`, `EDATE(0.999,1)` and `EOMONTH(0,1)` leave
/// the week start, as a start or months that ends the call first does (`EDATE(-1,1)`,
/// `EDATE(43000,"y")`, `EDATE(45000,1/0)`, `EOMONTH(43000,"y")`: 39).
fn month_start_taken_apart(sv: &mut EvalServices<'_>, start: f64) {
    if start >= 1.0
        && let Some(week) = sv.week_state()
    {
        week.set_week_start(Some(None));
    }
}

fn workday(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    intl: bool,
) -> Step<CalcValue> {
    reject_logical(&a[0])?;
    let sys = system(site)?;
    let start = super::kit::checked_date_serial(to_1900(sys, present_num(site, a, 0)?))?;
    reject_logical(&a[1])?;
    if a[1].is_missing() {
        return fail(W::NA);
    }
    let days = num_as_stored(site, a, 1)?;
    // Live Excel (dc-j9k.236-.239, dc-shqi1, and 2026-12-16 for WORKDAY: `=WORKDAY(61,-100,#N/A)`
    // and `=WORKDAY(2958465,1,#N/A)` are #NUM!, `=WORKDAY(45000,-0.5,#N/A)` #N/A): the target's
    // range is checked first (against the 1904 origin in 1904 mode), zero days (0 <= days < 1)
    // return the start without reading the weekend or the holidays, and negative fractional days
    // read them.
    // Days past the double range are #NUM! only once the weekend and the holidays have been read
    // (dc-6tn5f, A1 = ROUND(8E+307*2,-308): `=WORKDAY(45000,A1,"x")` and
    // `=WORKDAY.INTL(45000,A1,"x",45003)` are #VALUE!, `=WORKDAY.INTL(45000,A1,1,#N/A)` #N/A).
    let past_range = days.is_nan();
    let min_serial = if sys == DateSystem::System1904 { OFFSET_1904 } else { 0.0 };
    let target = start.trunc() + days.floor();
    if !past_range && !(min_serial..=k::MAX_SERIAL_1900 as f64).contains(&target) {
        return fail(W::Num);
    }
    if days.floor() == 0.0 {
        return serial_out(site, Ok(start.trunc()));
    }
    if intl {
        // A single holiday, given directly or in one cell, is converted to a number before the weekend is
        // decoded; a list is read after it (Excel 16.0.20625, sweep280 holi2, 2026-12-17: beside the
        // weekend 99 or "abc" the holiday #N/A is #N/A and "abc" #VALUE!, while {#N/A} and a range with
        // #N/A leave the weekend's #NUM! or #VALUE!, and so does the single date -1).
        let single = a.get(3).is_some_and(|list| {
            list.as_array().is_none()
                && list.as_reference().is_none_or(|reference| reference.areas()[0].cell_count() == 1)
        });
        if single {
            holiday_numbers(site, a, 3, sv, &mut |_| Ok(()))?;
        }
        let mask = weekend(site, a, 2, true)?;
        let holidays = holidays(site, a, 3, sv, true)?;
        if past_range {
            return fail(W::Num);
        }
        return serial_out(site, k::workday(start, days, mask, &holidays));
    }
    let mask = WeekendMask::saturday_sunday();
    let holidays = holidays(site, a, 2, sv, false)?;
    if past_range {
        return fail(W::Num);
    }
    serial_out(site, k::workday(start, days, mask, &holidays))
}

fn networkdays(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    intl: bool,
) -> Step<CalcValue> {
    // NETWORKDAYS.INTL decodes its weekend before reading either date.
    let (mask, list) = if intl {
        (weekend(site, a, 2, false)?, 3)
    } else {
        (WeekendMask::saturday_sunday(), 2)
    };
    reject_logical(&a[0])?;
    let system = system(site)?;
    let start = super::kit::checked_date_serial(to_1900(system, present_num(site, a, 0)?))?;
    reject_logical(&a[1])?;
    let end = super::kit::checked_date_serial(to_1900(system, present_num(site, a, 1)?))?;
    let holidays = holidays(site, a, list, sv, false)?;
    out(site, k::networkdays(start, end, mask, &holidays))
}

/// The optional return type of WEEKNUM.
fn return_type(site: &Site<'_>, a: &[CalcValue]) -> Step<Option<f64>> {
    match a.get(1) {
        Some(value) if !value.is_missing() => strict_num(site, a, 1).map(Some),
        _ => Ok(None),
    }
}

/// The calculation's clock as a 1900 serial, or the refusal of a call without one.
fn now(site: &Site<'_>) -> Step<f64> {
    environment(site)?
        .now
        .filter(|now| now.is_finite() && *now >= 0.0)
        .ok_or_else(|| site.not_modelled(None))
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 date_fn |s, a, sv| {
        let system = system(s)?;
        let [y, m, d] = read(s, a)?.judged()?;
        // On a sheet with the Lotus evaluation option a month or day outside the calendar's is no date of a
        // neighbouring month (Excel 16.0.20625.20232, 2026-12-24: days 0 and 32, months 0 and 13, 31 November
        // and 29 February 2026 are #NUM!, 29 February 2024 and 31 January a date).
        if sv.lotus_evaluation() {
            let next = |m, d| k::date(y, m, d, DateSystem::System1900);
            let days = || Some(next(m + 1.0, 1.0).ok()? - next(m, 1.0).ok()?);
            if !((1.0..13.0).contains(&m) && d >= 1.0 && days().is_none_or(|days| d < days + 1.0)) {
                return fail(W::Num);
            }
        }
        out(s, k::date(y, m, d, system))
    }
    2 time_fn |s, a, sv| {
        let [h, m, sec] = read(s, a)?.judged()?;
        out(s, k::time(h, m, sec))
    }
    3 year_fn |s, a, sv| {
        of_date(s, a, |x| k::serial_to_ymd(x).map(|(y, _, _)| y as f64))
    }
    4 month_fn |s, a, sv| {
        of_date(s, a, |x| k::serial_to_ymd(x).map(|(_, m, _)| m as f64))
    }
    5 day_fn |s, a, sv| {
        of_date(s, a, |x| k::serial_to_ymd(x).map(|(_, _, d)| d as f64))
    }
    6 hour_fn |s, a, sv| {
        of_date(s, a, |x| k::hms(x).map(|(h, _, _)| h))
    }
    7 minute_fn |s, a, sv| {
        of_date(s, a, |x| k::hms(x).map(|(_, m, _)| m))
    }
    8 second_fn |s, a, sv| {
        of_date(s, a, |x| k::hms(x).map(|(_, _, sec)| sec))
    }
    9 days_fn |s, a, sv| {
        if let Some(code) = a.iter().find_map(CalcValue::as_error) {
            return fail(code);
        }
        // The end is read and its range checked before the start is read: DAYS("-1","") is #NUM! (Excel 16.0.20625,
        // function fuzzer, 2026-12-24), as DAYS(E1,"x") is for a number past Excel's largest.
        let end = super::kit::checked_date_serial(date_arg(s, a, 0)?)?;
        let start = date_arg(s, a, 1)?;
        out(s, k::days(end, start))
    }
    10 days360_fn |s, a, sv| {
        // The start, the end and the method are read in turn, and the first error or unreadable
        // text is the result (sweep280 money r17 DY1, Excel 16.0.20625: DAYS360("x",#DIV/0!) and
        // DAYS360(1,"x",#N/A) are #VALUE!, DAYS360(1,#N/A,"x") #N/A). Then a number past Excel's
        // largest in any of them, the method too, is #NUM! (money r9 D360, E1 =ROUND(8E+307*2,-308):
        // DAYS360(45306,45382,E1) and with -E1 are #NUM!, DAYS360(45306,E1,"x") #VALUE!, while
        // the largest double as method is TRUE).
        let system = system(s)?;
        let dates = read(s, a)?;
        let european = opt_flag(s, a, 2, false)?;
        let [start, end] = dates.judged()?;
        if a.get(2).is_some_and(CalcValue::is_excel_overflow) {
            return fail(W::Num);
        }
        out(s, k::days360(to_1900(system, start), to_1900(system, end), european))
    }
    11 datedif_fn |s, a, sv| {
        // The start, the end and the unit are read in turn; the first error or unreadable value is
        // the result, and the dates' range is checked after (sweep280 money r10 D1, A3 "bad", A5
        // #DIV/0!: `=DATEDIF(A3,A5,"D")` and `=DATEDIF(45000,A3,A5)` are #VALUE!,
        // `=DATEDIF(-1,A5,"D")` #DIV/0!, `=DATEDIF(45100,45000,A5)` #DIV/0!).
        let system = system(s)?;
        let dates = read(s, a)?;
        let unit = text_arg(s, a, 2)?;
        let [start, end] = dates.judged()?.map(|date| to_1900(system, date));
        let unit = k::datedif_unit(&unit.to_string_lossy()).map_err(Exit::Error)?;
        out(s, k::datedif(start, end, unit))
    }
    12 datevalue_fn |s, a, sv| {
        let reading = super::text_format::read_date(s, a, 0)?;
        match reading {
            crate::value_text::Reading::DateTime(serial) => s.number(serial.floor()),
            crate::value_text::Reading::Number(_) => fail(W::Value),
        }
    }
    13 timevalue_fn |s, a, sv| {
        let reading = super::text_format::read_date(s, a, 0)?;
        match reading {
            crate::value_text::Reading::DateTime(serial) => s.number(serial - serial.floor()),
            crate::value_text::Reading::Number(_) => fail(W::Value),
        }
    }
    14 edate_fn |s, a, sv| {
        // A start date out of range is #NUM! before the months are read, as in EOMONTH (Excel
        // 16.0.20625, sweep280 relate: `=EDATE(-5,"x")` and `=EDATE(2958466,#N/A)` are #NUM!).
        let start = super::kit::checked_date_serial(strict_date_arg(s, a, 0)?)?;
        let months = strict_num(s, a, 1)?;
        month_start_taken_apart(sv, start);
        serial_out(s, k::edate(start, months))
    }
    15 eomonth_fn |s, a, sv| {
        // Live Excel (16.0.20625, dc-j9k.109): an out-of-range start_date returns #NUM! before
        // evaluating months (logical, nonnumeric text, or worksheet error); valid starts still
        // propagate months errors.
        let start = super::kit::checked_date_serial(strict_date_arg(s, a, 0)?)?;
        let months = strict_num(s, a, 1)?;
        month_start_taken_apart(sv, start);
        serial_out(s, k::eomonth(start, months))
    }
    16 weekday_fn |s, a, sv| {
        let system = system(s)?;
        // An explicit placeholder is read as zero, where WEEKNUM keeps its default.
        let (serial, kind) = (read(s, a)?, read_opt(s, a, 1, [1.0])?);
        let ([serial], [kind]) = (serial.judged()?, kind.judged()?);
        out(s, k::weekday(to_1900(system, serial), Some(kind)))
    }
    17 weeknum_fn |s, a, sv| {
        // Q3, dc-1943, dc-amhpx: a return type whose whole number is below 0 or 22 and up reads the week start the
        // pass's last WEEKNUM or ISOWEEKNUM left ([`crate::WeekState`]); refused where the
        // evaluation does not know it.
        let result = (|| {
            let serial = strict_date_arg(s, a, 0)?;
            // Excel 16.0.20625 (Touchstone, fzd1, dc-j9k.789; 14 date arguments against 9 return
            // types): a date outside 0 to 2958465 is #NUM! before the return type is read, so an
            // error or text there does not show.
            if !(0.0..(k::MAX_SERIAL_1900 + 1) as f64).contains(&serial) {
                return fail(W::Num);
            }
            let kind = return_type(s, a)?;
            if kind.is_some_and(|v| !(0.0..22.0).contains(&k::date_integer_floor(v)))
            {
                return match sv.week_state().and_then(|week| week.week_start()) {
                    None => Err(s.not_modelled(Some(1))),
                    Some(None) => fail(W::Num),
                    Some(Some(start)) => out(s, k::weeknum(serial, Some(f64::from(start)))),
                };
            }
            let left = match k::date_integer_floor(kind.unwrap_or(1.0)) {
                t if t == 1.0 || t == 17.0 => Some(1),
                t if t == 2.0 || t == 11.0 || t == 21.0 => Some(2),
                _ => None,
            };
            let value = out(s, k::weeknum(serial, kind))?;
            if let Some(week) = sv.week_state() {
                week.set_week_start(Some(left));
            }
            Ok(value)
        })();
        if let (Err(crate::kernel::Exit::Error(_)), Some(week)) = (&result, sv.week_state()) {
            week.set_week_start(Some(None));
        }
        result
    }
    18 isoweeknum_fn |s, a, sv| {
        let serial = date_arg(s, a, 0)?;
        let result = out(s, k::isoweeknum(serial));
        if let Some(week) = sv.week_state() {
            // An erroring ISOWEEKNUM's effect is not measured: unknown after it.
            week.set_week_start(if result.is_ok() { Some(Some(2)) } else { None });
        }
        result
    }
    19 workday_fn |s, a, sv| {
        workday(s, a, sv, false)
    }
    20 workday_intl_fn |s, a, sv| {
        workday(s, a, sv, true)
    }
    21 networkdays_fn |s, a, sv| {
        networkdays(s, a, sv, false)
    }
    22 networkdays_intl_fn |s, a, sv| {
        networkdays(s, a, sv, true)
    }
    23 yearfrac_fn |s, a, sv| {
        let basis = if a.len() > 2 && !a[2].is_missing() { super::kit::num_without_logical(s, a, 2)? } else { 0.0 };
        if !(0.0..5.0).contains(&basis) {
            return fail(W::Num);
        }
        let start = super::kit::checked_date_serial(strict_date_arg(s, a, 0)?)?;
        let end = super::kit::checked_date_serial(strict_date_arg(s, a, 1)?)?;
        // In a workbook with 1904 dates YEARFRAC counts from and to the day after each date (Excel
        // 16.0.20625.20232, 2026-12-24, eleven pairs with each basis: 1 January to 31 December 2002 is 359/360,
        // 15 January to 31 March 75/360 and 29 February 2004 to 28 February 2005 with basis 1 is 1, where a
        // 1900 workbook has 1, 76/360 and 364/365), DAYS360 not. A public pair of workbooks holds the first.
        let later = f64::from(u8::from(system(s)? == DateSystem::System1904));
        out(s, k::yearfrac(start + later, end + later, basis as i64))
    }
    24 now_fn |s, a, sv| {
        let now = now(s)?;
        serial_out(s, Ok(now))
    }
    25 today_fn |s, a, sv| {
        let now = now(s)?;
        serial_out(s, Ok(now.floor()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::call::{FunctionCallScratch, PreparedArguments, invoke};
    use crate::catalogue::{Notation, catalogue};
    use crate::value::{ExcelText, NumericMode};

    struct SliceArgs<'a>(&'a [CalcValue]);

    impl PreparedArguments for SliceArgs<'_> {
        fn count(&self) -> usize {
            self.0.len()
        }
        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }

    fn call(name: &str, args: &[CalcValue]) -> CalcValue {
        let target = catalogue()
            .resolve_surface(Notation::Call, name)
            .expect("declared function");
        let env = CalcEnvironment::dates(DateSystem::System1900);
        let mut services = EvalServices::new(&NumericMode::Fast).with_environment(&env);
        let mut scratch = FunctionCallScratch::default();
        invoke(target, &mut SliceArgs(args), &mut services, &mut scratch)
            .expect("function call succeeds")
    }

    /// Excel (cfr2 B09-bonds): DATE reads all three arguments before rejecting Excel's overflow
    /// number with #NUM!, so a later argument's error or unreadable text decides first.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn date_reads_later_arguments_past_overflow_number() {
        let overflow = call("ROUND", &[CalcValue::number(8e307 * 2.0), CalcValue::number(-308.0)]);
        assert!(overflow.is_excel_overflow());
        let bad = CalcValue::text(ExcelText::from_interop_assignment("abc"));
        let one = CalcValue::number(1.0);
        let year = CalcValue::number(2024.0);
        assert_eq!(call("DATE", &[overflow.clone(), bad.clone(), one.clone()]), CalcValue::error(W::Value));
        assert_eq!(call("DATE", &[overflow.clone(), CalcValue::error(W::NA), one.clone()]), CalcValue::error(W::NA));
        assert_eq!(call("DATE", &[year.clone(), overflow.clone(), bad]), CalcValue::error(W::Value));
        assert_eq!(call("DATE", &[overflow.clone(), one.clone(), one.clone()]), CalcValue::error(W::Num));
        assert_eq!(call("DATE", &[year.clone(), overflow.clone(), one.clone()]), CalcValue::error(W::Num));
        assert_eq!(call("DATE", &[year, one, overflow]), CalcValue::error(W::Num));
    }
}
