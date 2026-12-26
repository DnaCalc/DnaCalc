//! The serial number of the ISO 8601 date a cell of type `d` holds (ISO/IEC 29500-1, 18.17.4 and
//! 18.18.11).

/// The days from 1 January 1970 to the date in the proleptic Gregorian calendar; `None` when the
/// calendar has no such day.
fn days(year: i64, month: i64, day: i64) -> Option<i64> {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let length = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if !(1..=length).contains(&day) {
        return None;
    }
    let shifted = if month > 2 { year } else { year - 1 };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    Some(era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468)
}

fn digits(text: &str, length: usize) -> Option<i64> {
    (text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())?
}

/// The part of a day `hh:mm`, `hh:mm:ss` or `hh:mm:ss.fff` is, a `Z` after it ignored.
fn time(text: &str) -> Option<f64> {
    let text = text.strip_suffix('Z').unwrap_or(text);
    let mut parts = text.split(':');
    let hour = digits(parts.next()?, 2).filter(|hour| *hour < 24)?;
    let minute = digits(parts.next()?, 2).filter(|minute| *minute < 60)?;
    let seconds = match parts.next() {
        None => 0.0,
        Some(seconds) => {
            let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
            let whole = digits(whole, 2).filter(|second| *second < 60)?;
            digits(fraction, fraction.len()).filter(|_| (1..=12).contains(&fraction.len()))?;
            whole as f64 + format!("0.{fraction}").parse::<f64>().ok()?
        }
    };
    let time = ((hour * 3600 + minute * 60) as f64 + seconds) / 86_400.0;
    parts.next().is_none().then_some(time)
}

/// The days from 1 January 1970, `None` for a time alone, and the part of the day `text` says: a date, a date and time
/// joined by `T`, or a time. `None` for any other text and a time zone other than `Z`: Excel repairs a workbook with one.
fn read(text: &str) -> Option<(Option<i64>, f64)> {
    let text = text.trim_matches([' ', '\t', '\r', '\n']);
    let (date, clock) = match text.split_once('T') {
        Some((date, clock)) => (date, Some(clock)),
        None if text.contains(':') => return Some((None, time(text)?)),
        None => (text, None),
    };
    let mut parts = date.split('-');
    let year = digits(parts.next()?, 4)?;
    let month = digits(parts.next()?, 2)?;
    let day = digits(parts.next()?, 2)?;
    if parts.next().is_some() {
        return None;
    }
    let days = match (year, month, day) {
        // Excel's calendar has the day, whose serial number is 60.
        (1900, 2, 29) => return Some((Some(LEAP_DAY_1900), clock.map_or(Some(0.0), time)?)),
        _ => days(year, month, day)?,
    };
    Some((Some(days), clock.map_or(Some(0.0), time)?))
}

/// Stands for 29 February 1900, a day no calendar has.
const LEAP_DAY_1900: i64 = i64::MIN;

/// The serial number of a transitional workbook's date `text`. `None` for a text [`read`] doesn't know and for a date
/// before the date system begins.
pub(crate) fn serial(text: &str, date1904: bool) -> Option<f64> {
    let (date, clock) = read(text)?;
    let Some(days) = date else {
        return Some(clock);
    };
    let day = match (days, date1904) {
        (LEAP_DAY_1900, false) => 60,
        (LEAP_DAY_1900, true) => return None,
        (days, true) => days + 24_107,
        (days, false) => {
            // The days before 29 February 1900 count one less.
            let serial = days + 25_569;
            if serial > 60 { serial } else { serial - 1 }
        }
    };
    let first = i64::from(!date1904);
    (day >= first).then_some(day as f64 + clock)
}

/// The serial number of a strict workbook's date `text`. Excel counts there from 30 December 1899 without the day that
/// never was, so that 28 February 1900 is 60 and 1 January 1900 is 2, and a workbook counting from 1904 has 0 for all
/// that comes before, a time alone included (16.0.20729.20116, 26 Dec 2026).
pub(crate) fn strict_serial(text: &str, date1904: bool) -> Option<f64> {
    let (date, clock) = read(text)?;
    if date == Some(LEAP_DAY_1900) {
        return None;
    }
    let serial = date.map_or(0, |days| days + 25_569) as f64 + clock;
    if date1904 {
        Some((serial - 1462.0).max(0.0))
    } else {
        (serial >= 0.0).then_some(serial)
    }
}

#[cfg(test)]
mod tests {
    use super::{serial, strict_serial};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn iso_dates_have_the_serial_numbers_of_their_date_system() {
        for (text, expected) in [
            ("1900-01-01", 1.0),
            ("1900-02-28", 59.0),
            ("1900-02-29", 60.0),
            ("1900-03-01", 61.0),
            ("1904-01-01", 1462.0),
            ("2012-03-04T12:00:00Z", 40972.5),
            (" 2012-03-04T06:00 ", 40972.25),
            ("9999-12-31T00:00:00.000", 2_958_465.0),
            ("18:00:00", 0.75),
        ] {
            assert_eq!(serial(text, false), Some(expected), "{text}");
        }
        assert_eq!(serial("1904-01-01", true), Some(0.0));
        assert_eq!(serial("1904-01-02T12:00:00", true), Some(1.5));
        for text in [
            "", "soon", "2012-3-4", "2012-02-30", "1899-12-31", "2012-03-04T24:00:00",
            "2012-03-04T12:00:00+02:00", "2012-03-04 12:00:00", "2012-03-04T", "12:00:00.", "+012-03-04",
        ] {
            assert_eq!(serial(text, false), None, "{text}");
        }
        assert_eq!(serial("1903-12-31", true), None);
        // As Excel read them in a strict workbook that counts from 1900 and in one that counts from 1904.
        for (text, from_1900, from_1904) in [
            ("2012-03-04", 40972.0, 39510.0),
            ("2012-03-04T12:00:00Z", 40972.5, 39510.5),
            ("12:00:00", 0.5, 0.0),
            ("1904-01-01", 1462.0, 0.0),
            ("1900-03-01", 61.0, 0.0),
            ("1900-02-28", 60.0, 0.0),
            ("1900-01-01", 2.0, 0.0),
            ("1899-12-31", 1.0, 0.0),
            ("1899-12-30T12:00:00", 0.5, 0.0),
        ] {
            assert_eq!((strict_serial(text, false), strict_serial(text, true)), (Some(from_1900), Some(from_1904)), "{text}");
        }
        for text in ["1900-02-29", "2012-02-30", "2012-03-04T12:00:00+02:00", "2012-03-04 12:00:00"] {
            assert_eq!(strict_serial(text, false), None, "{text}");
        }
    }
}
