//! GET.WORKSPACE(37): English formula syntax with the current Windows regional
//! settings. This desktop host currently has one English interface language.
#[cfg(windows)]
use calc_value::{ArrayShape, CalcArray, ExcelText};
use calc_value::CalcValue;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocaleInfoEx(name: *const u16, kind: u32, output: *mut u16, count: i32) -> i32;
}

#[cfg(windows)]
fn regional(kind: u32) -> Result<String, String> {
    let mut buffer = [0u16; 128];
    let count = unsafe {
        GetLocaleInfoEx(
            std::ptr::null(),
            kind,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    if count <= 0 {
        return Err(format!(
            "dc-snz.2: Windows regional setting {kind}: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(String::from_utf16_lossy(&buffer[..count as usize - 1]))
}

/// The name of the current user's regional format, such as `en-ZA`.
#[cfg(windows)]
pub fn windows_region() -> Result<String, String> {
    const LOCALE_SNAME: u32 = 0x5c;
    regional(LOCALE_SNAME)
}

/// The current user's decimal, thousands and list separators, including Windows overrides.
#[cfg(windows)]
pub fn windows_separators() -> Result<[String; 3], String> {
    Ok([regional(0x0e)?, regional(0x0f)?, regional(0x0c)?])
}

/// The current user's short date pattern, including a Windows override.
#[cfg(windows)]
pub fn windows_short_date() -> Result<String, String> {
    const LOCALE_SSHORTDATE: u32 = 0x1f;
    regional(LOCALE_SSHORTDATE)
}

/// The current user's leading zero for a single-digit hour.
#[cfg(windows)]
pub fn windows_time_leading_zero() -> Result<bool, String> {
    const LOCALE_ITLZERO: u32 = 0x25;
    Ok(number(LOCALE_ITLZERO)? != 0)
}

/// Whether the current user's Windows time pattern uses a 24-hour clock.
#[cfg(windows)]
pub fn windows_24_hour_clock() -> Result<bool, String> {
    Ok(number(0x23)? != 0)
}

/// Windows currency symbol, positive pattern and negative pattern, including user overrides.
#[cfg(windows)]
pub fn windows_currency() -> Result<(String, u32, u32), String> {
    Ok((regional(0x14)?, number(0x1b)?, number(0x1c)?))
}

#[cfg(windows)]
fn number(kind: u32) -> Result<u32, String> {
    regional(kind)?
        .parse()
        .map_err(|_| format!("invalid Windows regional number {kind}"))
}
#[cfg(windows)]
fn text(value: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(value))
}
#[cfg(windows)]
fn num(value: u32) -> CalcValue {
    CalcValue::number(f64::from(value))
}

#[cfg(windows)]
pub(crate) fn settings() -> Result<CalcValue, String> {
    let decimal = regional(0x0e)?;
    // Excel's legacy international array uses an ordinary space for NBSP grouping.
    let thousands = regional(0x0f)?.replace('\u{a0}', " ");
    let (currency, positive, negative) = windows_currency()?;
    let negative_style = match negative {
        0 | 4 | 14 | 15 => 0,
        1 | 5 | 8 | 9 => 1,
        2 | 6 | 12 | 13 => 2,
        3 | 7 | 10 | 11 => 3,
        _ => return Err("dc-snz.2: unknown Windows currency format".into()),
    };
    let date_order = number(0x21)?;
    let array_column = if decimal == "," { "\\" } else { "," };
    let mut values = vec![
        num(1),
        num(number(0x05)?),
        text(&decimal),
        text(&thousands),
        text(&regional(0x0c)?),
        text("R"),
        text("C"),
        text("r"),
        text("c"),
        text("["),
        text("]"),
        text("{"),
        text("}"),
        text(array_column),
        text(";"),
        text("@"),
        text(&regional(0x1d)?),
        text(&regional(0x1e)?),
        text("y"),
        text("m"),
        text("d"),
        text("h"),
        text("m"),
        text("s"),
        text(&currency),
        text("General"),
        num(number(0x19)?),
        num(negative_style),
        num(number(0x11)?),
        num(3),
        num(3),
        num(date_order),
    ];
    values.extend(
        [
            windows_24_hour_clock()?,
            false,                     // English worksheet function names
            number(0x0d)? == 0,        // metric
            positive == 3,             // postfix currency symbol preceded by a space
            matches!(positive, 0 | 2), // currency before amount
            negative_style != 0,
            true,
            true, // currency trailing/leading zeros
            number(0x27)? != 0,
            number(0x26)? != 0,
            number(0x24)? != 0,
            date_order == 0,
            windows_time_leading_zero()?,
        ]
        .into_iter()
        .map(CalcValue::logical),
    );
    values.push(text("en-US"));
    Ok(CalcValue::array(
        CalcArray::new(
            ArrayShape {
                rows: 1,
                cols: values.len(),
            },
            values,
        )
        .ok_or("invalid international settings shape")?,
    ))
}

/// GET.WORKSPACE(37) reads the Windows regional settings; no other host has them to report.
#[cfg(not(windows))]
pub(crate) fn settings() -> Result<CalcValue, String> {
    Err("dc-snz.2: GET.WORKSPACE(37) international settings need the Windows regional settings".into())
}
