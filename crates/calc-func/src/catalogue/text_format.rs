//! The text functions that read or write number formats, dates and other text forms, ported from
//! OxFunc (functions/ at 6fca3518): value_fn.rs, text_fn.rs, fixed_fn.rs, dollar_fn.rs,
//! number_regex_translate_family.rs, valuetotext_fn.rs, array_text_split_family.rs,
//! text_delim_family.rs, text_compat_locale_family.rs (ASC and DBCS; JIS is held as absent from Excel on
//! Windows), web_text_xml_family.rs and hyperlink_fn.rs. A call whose result is not modelled is refused as not modelled.

use super::kit::{fail, flag, grid, num, num_with_subnormal, scalar_error, text_arg};
use crate::call::EvalServices;
use crate::coerce::{self, Numeric, Stop};
use crate::format::{self, Failure};
use crate::kernel::{Exit, Site, Step};
use crate::locale::LocaleId;
use crate::locale::{CalcEnvironment, FormatProfile};
use crate::ported::text_kernels as tk;
use crate::ported::text_more::{self as k, Delimited, Side};
use crate::value::{ArrayShape, CalcArray, ExcelText};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};
use crate::value_text::{self, MAX_READER_TEXT, ReadContext, Reading, Unread};

use calc_catalogue::ported::text_format::{CODE, ENTRIES as DECLARATIONS};

/// Text argument `index` read as VALUE reads it under the call's locale profile
/// ([`crate::value_text`]): #VALUE! for text the grammar does not read and for a value that is
/// not text; an error is the result; refused without a profile.
pub(super) fn read_value(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<Reading> {
    match a[index].core_ref() {
        CoreRef::Text(text) => {
            // DATEVALUE and TIMEVALUE share VALUE's limit, including
            // spaces around the date or between fields (Excel 20625).
            if text.len_utf16_code_units() > MAX_READER_TEXT {
                return fail(WorksheetErrorCode::Value);
            }
            // Empty text and ASCII words without digits are not number, date, or time
            // strings, even without a locale profile. A blank cell is distinct.
            if text.utf16_code_units().iter().all(|&unit| {
                unit == u16::from(b' ')
                    || (u16::from(b'A')..=u16::from(b'Z')).contains(&unit)
                    || (u16::from(b'a')..=u16::from(b'z')).contains(&unit)
            }) {
                return fail(WorksheetErrorCode::Value);
            }
            // With the captured dot/NBSP separators, the shared decimal grammar already
            // identifies numeric-only text. DATEVALUE and TIMEVALUE reject that reading,
            // without needing the unrecorded date ordering or currency symbol.
            if site.environment().is_none_or(|env| env.profile.is_none())
                && site.number_separators() == Some((".", "\u{a0}"))
                && let Ok(Numeric::Decimal(decimal)) = coerce::number(&a[index])
            {
                return Ok(Reading::Number(site.argument(index, decimal.nearest())?));
            }
            if site.environment().is_none_or(|env| env.profile.is_none())
                && site.number_separators().is_some_and(|(decimal, group)| {
                    value_text::rejected_comma_number(text.utf16_code_units(), decimal, group)
                        || value_text::rejected_comparison_number(text.utf16_code_units(), decimal, group)
                })
            {
                return fail(WorksheetErrorCode::Value);
            }
            let environment = site.environment().ok_or_else(|| site.not_modelled(None))?;
            let profile = environment
                .profile
                .as_ref()
                .ok_or_else(|| site.not_modelled(None))?;
            let context = ReadContext {
                profile,
                date_system: environment.date_system,
                now: environment.now,
            };
            value_text::read(text.utf16_code_units(), &context).map_err(|unread| match unread {
                Unread::Rejected => Exit::Error(WorksheetErrorCode::Value),
                Unread::NotModelled => site.not_modelled(Some(index)),
            })
        }
        CoreRef::Error(code) => fail(code),
        _ if a[index].callable_value().is_some() => Err(site.not_modelled(Some(index))),
        _ => fail(WorksheetErrorCode::Value),
    }
}

/// VALUE: a number as it is, a blank as 0, a logical #VALUE!, text read as number text, a date
/// or a time.
fn value(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    match a[0].core_ref() {
        CoreRef::Number(_) | CoreRef::Empty | CoreRef::Missing => {
            site.number(site.number_argument(0, &a[0])?)
        }
        CoreRef::Logical(_) => fail(WorksheetErrorCode::Value),
        CoreRef::Text(_) => {
            if let Ok(Numeric::Decimal(decimal)) = coerce::number(&a[0]) {
                return site.number(site.argument(0, decimal.nearest())?);
            }
            let reading = read_value(site, a, 0)?;
            site.number(reading.value())
        }
        _ => read_value(site, a, 0).and_then(|reading| site.number(reading.value())),
    }
}

/// The call's environment and its locale profile, or the refusal of a call without them.
fn profile<'a>(site: &'a Site<'_>) -> Step<(&'a CalcEnvironment, &'a FormatProfile)> {
    let environment = site.environment().ok_or_else(|| site.not_modelled(None))?;
    let profile = environment
        .profile
        .as_ref()
        .ok_or_else(|| site.not_modelled(None))?;
    Ok((environment, profile))
}

fn rendered(site: &Site<'_>, result: Result<String, Failure>) -> Step<CalcValue> {
    match result {
        Ok(text) => {
            // Excel TEXT, FIXED, and DOLLAR reject formatted outputs exceeding
            // 255 UTF-16 code units with `#VALUE!` (dc-ztvv.26.14 / cb28 S1f/S2d/S3c).
            if text.encode_utf16().count() > format::TEXT_OUTPUT_LIMIT {
                return fail(WorksheetErrorCode::Value);
            }
            Ok(crate::catalogue::kit::text_value(&text))
        }
        Err(Failure::Value) => fail(WorksheetErrorCode::Value),
        Err(Failure::NotModelled) => Err(site.not_modelled(None)),
    }
}

/// TEXT: a number (or text that reads as one) rendered with the code, other text through the
/// code's text section.
fn text(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    // Excel propagates argument errors before trying to interpret a format. A logical
    // format is invalid even when the workbook's locale is unavailable.
    for value in a {
        if let CoreRef::Error(code) = value.core_ref() {
            return fail(code);
        }
    }
    if matches!(a[1].core_ref(), CoreRef::Logical(_)) {
        return fail(WorksheetErrorCode::Value);
    }
    // Excel 16.0.20625.20142 (dc-ukqev): a code longer than 255 characters is #VALUE! whatever
    // it holds ("a" x 255 is the weekday name, "a" x 256 #VALUE!).
    if let CoreRef::Text(code) = a[1].core_ref()
        && code.len_utf16_code_units() > format::TEXT_OUTPUT_LIMIT
    {
        return fail(WorksheetErrorCode::Value);
    }
    if let CoreRef::Text(code) = a[1].core_ref()
        && code.utf16_code_units().iter()
            .filter(|&&unit| unit == u16::from(b'['))
            .nth(1)
            .is_some()
        && format::has_repeated_format_tag(&code.to_string_lossy())
    {
        return fail(WorksheetErrorCode::Value);
    }
    // Excel 16.0.20527: a numeric format argument has no text section, so a
    // logical value is returned as text without consulting the host locale.
    if let (CoreRef::Logical(value), CoreRef::Number(code)) =
        (a[0].core_ref(), a[1].core_ref())
    {
        if code.is_finite() {
            return Ok(crate::catalogue::kit::text_value(if value {
                "TRUE"
            } else {
                "FALSE"
            }));
        }
    }
    if let (CoreRef::Text(text), CoreRef::Number(code)) = (a[0].core_ref(), a[1].core_ref()) {
        // Numeric format arguments contain no text section. When the shared
        // coercion already decides that this text cannot be a number, Excel
        // returns the original text without needing a format profile.
        if code.is_finite()
            && (matches!(
                coerce::number(&a[0]),
                Err(Stop::Error(WorksheetErrorCode::Value))
            ) || (site.environment().is_some_and(|env| env.profile.is_none())
                && site.number_separators().is_some_and(|(decimal, group)| {
                    value_text::rejected_comma_number(text.utf16_code_units(), decimal, group)
                })))
        {
            return Ok(a[0].clone());
        }
    }
    if a[0].is_excel_overflow() {
        let code = text_arg(site, a, 1)?.to_string_lossy();
        let mut fallback = crate::locale::format_profile(LocaleId::EnUs);
        if site
            .environment()
            .and_then(|e| e.profile.as_ref())
            .is_none()
            && let Some((decimal, group)) = site.number_separators()
            && let Some(custom) = fallback.with_separators(decimal, group)
        {
            fallback = custom;
        }
        let profile = site
            .environment()
            .and_then(|e| e.profile.as_ref())
            .unwrap_or(&fallback);
        return rendered(
            site,
            format::text_overflow(
                profile,
                a[0].as_number().expect("qualified overflow number"),
                &code,
            ),
        );
    }
    // Excel 20527 with space grouping and Excel 20625 with comma grouping reject
    // plain exponent number text such as 1e2, even with no other locale facts.
    if matches!(
        a[0].core_ref(),
        CoreRef::Number(_) | CoreRef::Empty | CoreRef::Missing
    ) || matches!(coerce::number(&a[0]), Ok(Numeric::Decimal(_)))
    {
        if let CoreRef::Text(code) = a[1].core_ref() {
            if site
                .number_separators()
                .is_some_and(|(decimal, group)| {
                    (decimal == "." && group == ",")
                        || value_text::measured_dot_space_separators(decimal, group)
                })
                && format::invalid_plain_exponent_code(&code.to_string_lossy())
            {
                num_with_subnormal(site, a, 0)?;
                return fail(WorksheetErrorCode::Value);
            }
        }
    }
    // These codes read only their supplied decimal separator, when present;
    // the same renderer handles numbers and plain decimal text read by coercion.
    if site
        .environment()
        .and_then(|e| e.profile.as_ref())
        .is_none()
        && (matches!(
            a[0].core_ref(),
            CoreRef::Number(_) | CoreRef::Empty | CoreRef::Missing
        ) || matches!(coerce::number(&a[0]), Ok(Numeric::Decimal(_))))
        && matches!(
            a[1].core_ref(),
            CoreRef::Number(_) | CoreRef::Text(_) | CoreRef::Empty
        )
    {
        let code = text_arg(site, a, 1)?.to_string_lossy();
        let known_decimal = site.number_separators().is_some_and(|(decimal, group)| {
            decimal == "." && group != "." && format::plain_decimal_code(&code)
        });
        let known_scientific_decimal = site.number_separators().is_some_and(|(decimal, group)| {
            decimal == "." && group != "."
                && (format::literal_scientific_decimal_code(&code)
                    || (group == "," && format::plain_scientific_code(&code)))
        });
        let known_alpha_literal = site.number_separators().is_some_and(|(decimal, group)| {
            format::plain_letter_literal_code(&code, decimal, group)
        });
        // "General" in any letter case is the General format, never a date code: it shows no
        // group separator, so the decimal separator is the only locale fact it reads (Excel
        // 16.0.20625.20174, dc-j9k.824: negative numbers too, with comma or no-break-space
        // grouping).
        let known_general = code.eq_ignore_ascii_case("general")
            && site
                .number_separators()
                .is_some_and(|(decimal, group)| decimal == "." && group != ".");
        if !known_general
            && matches!(a[0].core_ref(), CoreRef::Number(number) if number < 0.0)
            && site.number_separators().is_some_and(|(decimal, group)| {
                format::plain_datetime_code(&code, decimal, group)
            })
        {
            num_with_subnormal(site, a, 0)?;
            return fail(WorksheetErrorCode::Value);
        }
        let known_literal = !format::integer_code(&code)
            && site.number_separators().is_some_and(|(decimal, group)| {
                format::literal_integer_code(&code, decimal, group)
            });
        let comma_profile = site
            .number_separators()
            .filter(|&(decimal, group)| decimal == "." && group == ",")
            .and_then(|(decimal, group)| crate::locale::format_profile(LocaleId::EnZa).with_separators(decimal, group))
            .filter(|profile| format::active_comma_code(&code, profile) || format::active_fraction_code(&code, profile));
        if code.is_empty()
            || format::integer_code(&code)
            || known_decimal
            || known_literal
            || known_scientific_decimal
            || known_alpha_literal
            || known_general
            || comma_profile.is_some()
            || format::quoted_literal_code(&code)
            || format::literal_scientific_code(&code)
        {
            let number = num_with_subnormal(site, a, 0)?;
            let system = site
                .environment()
                .map_or(crate::locale::DateSystem::System1900, |e| e.date_system);
            let mut format_profile =
                comma_profile.unwrap_or_else(|| crate::locale::format_profile(LocaleId::EnZa));
            if known_decimal
                || known_literal
                || known_scientific_decimal
                || known_alpha_literal
                || known_general
            {
                let (decimal, group) = site.number_separators().expect("known decimal separators");
                format_profile = format_profile
                    .with_separators(decimal, group)
                    .ok_or_else(|| site.not_modelled(None))?;
            }
            return rendered(site, format::text(&format_profile, system, number, &code));
        }
    }
    if let (Some(environment), CoreRef::Number(_), CoreRef::Text(code)) =
        (site.environment(), a[0].core_ref(), a[1].core_ref())
    {
        if environment.profile.is_none() {
            let number = num_with_subnormal(site, a, 0)?;
            return rendered(
                site,
                format::text_declared_date_locale(
                    environment.date_system,
                    number,
                    &code.to_string_lossy(),
                    site.number_separators(),
                ),
            );
        }
    }
    let (environment, profile) = profile(site)?;
    let code = text_arg(site, a, 1)?.to_string_lossy();
    let number = match a[0].core_ref() {
        CoreRef::Number(_) | CoreRef::Empty | CoreRef::Missing => num_with_subnormal(site, a, 0)?,
        CoreRef::Error(code) => return fail(code),
        CoreRef::Logical(_) | CoreRef::Text(_) => {
            let as_number = if matches!(a[0].core_ref(), CoreRef::Text(_)) {
                match site.number_argument(0, &a[0]) {
                    Ok(n) => Some(n),
                    Err(Exit::Error(WorksheetErrorCode::Value)) => None,
                    Err(other) => return Err(other),
                }
            } else {
                None
            };
            match as_number {
                Some(n) => n,
                None => {
                    let shown = text_arg(site, a, 0)?.to_string_lossy();
                    return rendered(site, format::text_of_text(&shown, &code, profile));
                }
            }
        }
        _ => return Err(site.not_modelled(Some(0))),
    };
    rendered(
        site,
        format::text(profile, environment.date_system, number, &code),
    )
}

/// The places of FIXED and DOLLAR: 2 when the call leaves them out.
fn places(site: &Site<'_>, a: &[CalcValue]) -> Step<f64> {
    if a.len() < 2 || a[1].is_missing() {
        return Ok(2.0);
    }
    let number = num(site, a, 1)?;
    // Excel 20527 uses the shared tolerant integer boundary on the magnitude.
    Ok(crate::ported::text_kernels::date_integer_floor(number.abs()).copysign(number))
}

fn checked_places(places: f64) -> Step<i32> {
    if places > 127.0 {
        return fail(WorksheetErrorCode::Value);
    }
    Ok(places.max(-400.0) as i32)
}

fn fixed(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let number = num(site, a, 0)?;
    let places = places(site, a)?;
    let no_commas = a.len() > 2 && flag(site, a, 2)?;
    let places = checked_places(places)?;
    let profile = site
        .environment()
        .and_then(|environment| environment.profile.as_ref());
    rendered(
        site,
        format::fixed_with_separators(profile, site.number_separators(), number, places, no_commas),
    )
}

fn dollar(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let number = num(site, a, 0)?;
    // W111 locale-profile 00193: unlike FIXED, an explicit placeholder means zero places.
    let places = if a.get(1).is_some_and(CalcValue::is_missing) {
        0.0
    } else {
        places(site, a)?
    };
    let mut negative_places = places.is_sign_negative();
    // Excel 20625 en-ZA (dc-0ufsf) keeps the minus on a rounded zero when
    // the decimal point plus the places underflows a signed 32-bit position.
    // Places bottom out at -INT_MAX. The point of 0.001 is -2, that of
    // 0.0001 is -3, so their last signed zeros are one place apart.
    // No normal binary64 has a decimal point farther left than -307.
    if number < 0.0 && places < f64::from(i32::MIN) - f64::from(f64::MIN_10_EXP) {
        let fifteen = crate::number_text::decimal(number.abs());
        let point = fifteen.magnitude() + 1;
        let position = (places as i32).max(-i32::MAX);
        // The 15-digit reading of DBL_MIN itself falls below the normal range.
        negative_places = position.checked_add(point).is_some()
            || fifteen.text().parse::<f64>().unwrap_or(0.0) < f64::MIN_POSITIVE;
    }
    let places = checked_places(places)?;
    let (_, profile) = profile(site)?;
    rendered(site, format::dollar(profile, number, places, negative_places))
}

/// An optional argument: `None` when the call does not reach it or leaves it empty.
fn given(a: &[CalcValue], index: usize) -> bool {
    a.get(index).is_some_and(|value| !value.is_missing())
}

/// A 0-or-1 flag argument (match modes, formats): another number is #VALUE!.
fn binary_flag(site: &Site<'_>, a: &[CalcValue], index: usize, tolerant: bool) -> Step<bool> {
    let n = flag_number(site, a, index)?;
    binary(n, tolerant)
}

/// The number a 0-or-1 flag argument reads as, `None` when the call does not give it.
fn flag_number(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<Option<f64>> {
    if !given(a, index) {
        return Ok(None);
    }
    num(site, a, index).map(Some)
}

/// A flag read by [`flag_number`]: false when not given, else 0 or 1 once truncated (or floored
/// with the date arguments' tolerance), any other number #VALUE!.
fn binary(n: Option<f64>, tolerant: bool) -> Step<bool> {
    let Some(n) = n else { return Ok(false) };
    if !n.is_finite() {
        return fail(WorksheetErrorCode::Value);
    }
    match if tolerant { tk::date_integer_floor(n) } else { n.trunc() } {
        0.0 => Ok(false),
        1.0 => Ok(true),
        _ => fail(WorksheetErrorCode::Value),
    }
}

/// A logical flag read as Excel reads a logical argument: any non-zero number is TRUE, while
/// numeric text such as `"0.5"` is `#VALUE!` (TEXTSPLIT's `ignore_empty`, Excel 16.0.20625,
/// ww21, dc-j9k.226; fuzz sweep dc-j9k.192-.197).
fn logical_flag(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<bool> {
    if !given(a, index) {
        return Ok(false);
    }
    flag(site, a, index)
}

/// The texts a delimiter argument gives: a single text, or each cell of an array or reference.
fn delimiters(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
    split_array_blanks: bool,
) -> Step<Vec<ExcelText>> {
    // A union of areas is #VALUE! (Excel 16.0, sweep280 grid: TEXTBEFORE, TEXTAFTER and TEXTSPLIT
    // with the delimiter (A1:A2,B1:B3)).
    if super::kit::is_union(&a[index]) {
        return fail(WorksheetErrorCode::Value);
    }
    let g = grid(site, a, index, sv)?;
    let mut out = Vec::with_capacity(g.cells.len());
    for value in &g.cells {
        if matches!(value.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_)) {
            return Err(site.not_modelled(Some(index)));
        }
        // An empty element of an array expression arrives at TEXTSPLIT as zero;
        // an empty cell of a referenced range remains an empty delimiter.
        if split_array_blanks && matches!(a[index].core_ref(), CoreRef::Array(_))
            && matches!(value.core_ref(), CoreRef::Empty)
        {
            out.push(ExcelText::from_interop_assignment("0"));
            continue;
        }
        let units = site.argument(index, coerce::text(value))?;
        out.push(ExcelText::from_utf16_code_units(units.into_owned()));
    }
    Ok(out)
}

fn text_delim(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    side: Side,
) -> Step<CalcValue> {
    // The arguments are read in order, an error or a value that reads as no number the result as
    // it is met; only then are the values checked (Excel 16.0, 2026-12-16, sweep280
    // text/textbefore.txt: TEXTBEFORE("a","-","bad",1/0) is #VALUE!, TEXTBEFORE(#N/A,#DIV/0!)
    // #N/A; Excel 20527, admit2-special-TEXTBEFORE-0069: match_mode 2 then match_end #NULL! is
    // #NULL!).
    let text = text_arg(site, a, 0)?;
    let delimiters = delimiters(site, a, 1, sv, false)?;
    // The instance is floored with the tolerance of the date arguments, for one delimiter or
    // several: -0.5 is -1 and 0.9999999999999999 is 1 (Excel 16.0, 2026-12-16, sweep280
    // text/textbefore.txt, with "-", a cell, {"-"}, {"-","b"} and a range).
    let instance = if given(a, 2) {
        let n = num(site, a, 2)?;
        tk::date_integer_floor(n) as isize
    } else {
        1
    };
    let mode = flag_number(site, a, 3)?;
    let end = flag_number(site, a, 4)?;
    let case_insensitive = binary(mode, false)?;
    let match_end = binary(end, false)?;
    // An explicitly supplied instance counts possible start positions of the shortest delimiter,
    // rather than just text units: beyond len(text) - len(shortest) + 1 it is #VALUE!, for one
    // delimiter (a one-cell array as a scalar, dc-j9k.159, .160) or several in any order (Excel
    // 16.0.20625, lt2 dc-6hlvj: 1,512 Touchstone probes; dc-j9k.173, .174 for all longer than the
    // text). An empty delimiter among them removes the bound. An omitted instance has its own rules.
    if given(a, 2) && !delimiters.iter().any(|d| d.len_utf16_code_units() == 0) {
        let text_len = text.len_utf16_code_units();
        let Some(shortest) = delimiters.iter().map(ExcelText::len_utf16_code_units).min() else {
            return fail(WorksheetErrorCode::Value);
        };
        if shortest > text_len || instance.unsigned_abs() > text_len - shortest + 1 {
            return fail(WorksheetErrorCode::Value);
        }
    }
    // fn1 Excel 16.0.20527: an explicitly supplied instance is validated against the empty
    // input before fallback/match_end. An empty delimiter still returns empty text.
    if given(a, 2)
        && text.len_utf16_code_units() == 0
        && !delimiters.iter().any(|d| d.len_utf16_code_units() == 0)
    {
        return fail(WorksheetErrorCode::Value);
    }
    match k::delimited(
        side,
        &text,
        &delimiters,
        instance,
        case_insensitive,
        match_end,
    ) {
        Delimited::Text(found) => Ok(CalcValue::text(found)),
        Delimited::BadInstance => fail(WorksheetErrorCode::Value),
        Delimited::NotFound if a.len() > 5 => {
            if a[5].is_missing() {
                fail(WorksheetErrorCode::NA)
            } else {
                // Excel 16.0.20625 (dc-j9k.807, 36 Touchstone probes): the value comes back as text, a
                // blank cell as empty text, with one delimiter or several.
                let units = site.argument(5, coerce::text(&a[5]))?;
                Ok(CalcValue::text(ExcelText::from_utf16_code_units(units.into_owned())))
            }
        }
        Delimited::NotFound => fail(WorksheetErrorCode::NA),
    }
}

/// An array result, or its single cell when it has one.
fn array_or_cell(site: &Site<'_>, rows: Vec<Vec<CalcValue>>) -> Step<CalcValue> {
    if rows.len() == 1 && rows[0].len() == 1 {
        return Ok(rows.into_iter().next().unwrap().into_iter().next().unwrap());
    }
    CalcArray::from_rows(rows)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(None))
}

fn textsplit(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let columns = if a[1].is_missing() {
        None
    } else {
        Some(delimiters(site, a, 1, sv, true)?)
    };
    let rows_by = if given(a, 2) {
        Some(delimiters(site, a, 2, sv, true)?)
    } else {
        None
    };
    if columns.is_none() && rows_by.is_none() {
        return fail(WorksheetErrorCode::Value);
    }
    let ignore_empty = logical_flag(site, a, 3)?;
    // match_mode truncates and must then be 0 or 1 (Excel 20527, dc-j9k.546, .547: 2, -1, 3, 255, 1e10
    // and 1e100 are #VALUE!; 0.5, -0.9999 and 1.9 are accepted). ignore_empty takes any number.
    let case_insensitive = binary_flag(site, a, 4, false)?;
    if columns.iter().chain(rows_by.iter()).flatten().any(|d| d.len_utf16_code_units() == 0) {
        return fail(WorksheetErrorCode::Value);
    }
    // pad_with is one value: an array or a range of several cells is #VALUE! (Excel 16.0,
    // 2026-12-16, sweep280 text/textsplit.txt: pad_with {1,2}); a blank cell pads with 0.
    let pad = match a.get(5) {
        None => CalcValue::error(WorksheetErrorCode::NA),
        Some(value) if value.is_missing() => CalcValue::error(WorksheetErrorCode::NA),
        Some(value) if value.callable_value().is_some() => value.clone(),
        Some(_) => {
            let g = grid(site, a, 5, sv)?;
            match g.cells.as_slice() {
                [value] if matches!(value.core_ref(), CoreRef::Empty) => CalcValue::number(0.0),
                [value] => value.clone(),
                _ => return fail(WorksheetErrorCode::Value),
            }
        }
    };
    // Empty input has no text to split. Excel's typed Value2 observation
    // w111typed-00282-textsplit-arg1-empty-text is #VALUE!, not a cell of empty text (dc-zsn.7).
    if text.len_utf16_code_units() == 0 {
        return fail(WorksheetErrorCode::Value);
    }
    let mut rows: Vec<Vec<CalcValue>> = k::split_grid(&text, columns.as_deref(), rows_by.as_deref(), ignore_empty, case_insensitive)
        .into_iter()
        .map(|row| row.into_iter().map(CalcValue::text).collect())
        .collect();
    if rows.is_empty() {
        return fail(WorksheetErrorCode::Calc);
    }
    let width = rows.iter().map(Vec::len).max().unwrap_or(1);
    for row in &mut rows {
        while row.len() < width {
            row.push(pad.clone());
        }
    }
    array_or_cell(site, rows)
}

/// A value's text as VALUETOTEXT and ARRAYTOTEXT write it, concise or strict (text quoted).
fn value_text(site: &Site<'_>, index: usize, value: &CalcValue, strict: bool) -> Step<String> {
    // A LAMBDA is written λ, a function given by its name that name (Excel 16.0.20625, sweep280
    // misc1: `=VALUETOTEXT(SUM,1)` is "SUM" in quotes, `=ARRAYTOTEXT(HSTACK(LAMBDA(x,x),1))` λ, 1).
    if let Some(callable) = value.callable_value() {
        let name = match callable.summary() {
            "LAMBDA" => "λ",
            name => name,
        };
        return Ok(if strict { format!("\"{name}\"") } else { name.to_owned() });
    }
    Ok(match value.core_ref() {
        CoreRef::Number(_) => String::from_utf16_lossy(&site.argument(index, coerce::text(value))?),
        CoreRef::Text(t) if strict => format!("\"{}\"", t.to_string_lossy().replace('"', "\"\"")),
        CoreRef::Text(t) => t.to_string_lossy(),
        CoreRef::Logical(b) => if b { "TRUE" } else { "FALSE" }.to_owned(),
        CoreRef::Error(code) => k::error_literal(code).to_owned(),
        CoreRef::Empty | CoreRef::Missing => String::new(),
        CoreRef::Array(_) | CoreRef::Reference(_) => return Err(site.not_modelled(Some(index))),
    })
}

fn valuetotext(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let strict = binary_flag(site, a, 1, true)?;
    let shown = value_text(site, 0, &a[0], strict)?;
    Ok(crate::catalogue::kit::text_value(&shown))
}

fn arraytotext(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    // An array that is one error value is the result; an error inside an array is shown (Excel
    // 16.0.20430, 2026-10-25, dc-6au: `=ARRAYTOTEXT(#REF!)` #REF!, `=ARRAYTOTEXT(#DIV/0!,1)`
    // #DIV/0!, `=ARRAYTOTEXT({1,#N/A})` "1, #N/A").
    if a[0].callable_value().is_none()
        && let CoreRef::Error(code) = a[0].core_ref()
    {
        return fail(code);
    }
    if a[0].is_missing() {
        return fail(WorksheetErrorCode::Value);
    }
    // An array of references (OFFSET or INDIRECT lifted over an array, dc-b1l) is #CALC! once the
    // format reads as a number, whatever number (Excel 16.0.20527 through Touchstone sheet cases,
    // 2026-11-17, family reference-arrays: `=ARRAYTOTEXT(OFFSET(A1,{0;1},0),5)` and `,-1)` #CALC!,
    // `,"x")` #VALUE!, `,NA())` #N/A, `=ARRAYTOTEXT(INDIRECT({"A1";"A1,B1"}))` #CALC!, while
    // `=ARRAYTOTEXT({1;2},5)` is #VALUE!).
    if a[0].as_array().is_some_and(|array| {
        array
            .iter_row_major()
            .any(|cell| cell.as_reference().is_some())
    }) {
        if given(a, 1) {
            num(site, a, 1)?;
        }
        return fail(WorksheetErrorCode::Calc);
    }
    let g = grid(site, a, 0, sv)?;
    // A one-cell reference is read as the cell's value: an error there is the result whatever the
    // format, and a blank cell is #VALUE! (Excel 16.0.20527, Touchstone 2026-11-25).
    if a[0].as_reference().is_some() && g.cells.len() == 1 {
        match g.cells[0].core_ref() {
            CoreRef::Error(code) => return fail(code),
            CoreRef::Empty | CoreRef::Missing => return fail(WorksheetErrorCode::Value),
            _ => {}
        }
    }
    let strict = binary_flag(site, a, 1, true)?;
    let mut parts = Vec::with_capacity(g.cells.len());
    let array = a[0].as_array().filter(|_| a[0].callable_value().is_none());
    for (at, value) in g.cells.iter().enumerate() {
        // The grid reads a LAMBDA as #VALUE!, which its text is not.
        let held = match array {
            Some(array) => array.get(at / g.cols, at % g.cols).unwrap_or(value),
            None if a[0].callable_value().is_some() => &a[0],
            None => value,
        };
        parts.push(value_text(site, 0, held, strict)?);
    }
    let shown = if strict {
        let rows: Vec<String> = parts
            .chunks(g.cols.max(1))
            .map(|row| row.join(","))
            .collect();
        format!("{{{}}}", rows.join(";"))
    } else {
        parts.join(", ")
    };
    Ok(crate::catalogue::kit::text_value(&shown))
}

/// NUMBERVALUE: the separators default to the locale's.
fn numbervalue(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    if text.len_utf16_code_units() > MAX_READER_TEXT {
        return fail(WorksheetErrorCode::Value);
    }
    // A separator is its text's first UTF-16 unit. A slot that is present but left empty
    // (NUMBERVALUE(x,,",")) is empty text, #VALUE! as "" is (Excel 16.0.20625.20206, lane fxo4
    // 2026-12-12: =NUMBERVALUE("12.34",,) and =NUMBERVALUE("1,234.5",,",") are #VALUE!).
    let separator = |index: usize| -> Step<Option<u16>> {
        if index >= a.len() {
            return Ok(None);
        }
        let first = if a[index].is_missing() {
            None
        } else {
            text_arg(site, a, index)?.utf16_code_units().first().copied()
        };
        match first {
            Some(c) => Ok(Some(c)),
            None => fail(WorksheetErrorCode::Value),
        }
    };
    let given_decimal = separator(1)?;
    let given_group = separator(2)?;
    let (decimal, group) = match (given_decimal, given_group) {
        (Some(decimal), Some(group)) => (Some(decimal), Some(group)),
        (given_decimal, given_group) => {
            let (locale_decimal, locale_group) =
                site.number_separators().ok_or_else(|| site.not_modelled(None))?;
            let locale_decimal = locale_decimal.encode_utf16().next();
            let decimal = given_decimal.or(locale_decimal);
            // The default group is the locale's thousands separator as International reports
            // it, a space where Application's is a no-break space; a decimal that is that
            // separator moves the group to the locale's decimal (Excel 16.0.20625.20206 with "."
            // and U+00A0, lane fxo4 2026-12-12: NUMBERVALUE("12.34", " ") and ("12.34", " x") are
            // 1234, ("1.234.567", " ") 1234567, (".5", " ") 5 and ("12,34", " ") #VALUE!, as with
            // the group "."; ("12.34", U+00A0) and ("12.34", TAB) are 12.34).
            let group = given_group.or_else(|| {
                let group = locale_group
                    .encode_utf16()
                    .next()
                    .map(|c| if c == 0xa0 { 0x20 } else { c });
                if group.is_some() && group == decimal {
                    locale_decimal
                } else {
                    group
                }
            });
            (decimal, group)
        }
    };
    // This is a final argument error; the host VALUE grammar cannot recover it.
    if decimal.is_some() && decimal == group {
        return fail(WorksheetErrorCode::Value);
    }
    // Excel 20625 (dc-3k5n) checks equality even for two high surrogates.
    // Replacing or removing just the high unit in the amount leaves
    // a low surrogate. Neither reader accepts it, even without a locale.
    for unit in [decimal, group].into_iter().flatten() {
        if (0xd800..=0xdbff).contains(&unit) && text.utf16_code_units().contains(&unit) {
            return fail(WorksheetErrorCode::Value);
        }
    }
    let scalar = |unit: u16| char::from_u32(u32::from(unit));
    let decimal = decimal.and_then(scalar);
    let group = group.and_then(scalar);
    // Excel 20527 en-ZA (dc-7ofm locale answers): text the separators cannot read falls back to
    // the host's VALUE grammar (R12 is 12, (12) is -12).
    // The host reads the text with the group separator removed before the first decimal
    // separator and each decimal separator as the host's (dc-iuwct.35, fresh answers: 19 of 21
    // then 11 of 11 frozen predictions; ("%1e3", ".", "e") is 0.13 as "%13", ("1e-3", ".", "e")
    // the date "1-3", ("1e-3", "e", ",") #VALUE! as "1.-3", ("1e3,0", "e", ",") #VALUE! as
    // "1.3,0", ("12.34", 25569) #VALUE! as "1..34"). The separators "." "," " " and U+00A0 are
    // no exception (dc-rw9wi, Excel 16.0.20625.20142 on the "." "," host: ("1,5/3", ".", ",") is
    // the date "15/3", ("R1,5", ",", ".") 1.5 as "R1.5", ("1,234.5", ",", ".") #VALUE! as
    // "1.234.5").
    let host_reader = site
        .environment()
        .and_then(|environment| environment.profile.as_ref())
        .filter(|profile| value_text::measured_host_reader(profile));
    // Only ASCII spaces, tabs, line feeds and carriage returns are ignored in the text. Any other
    // space, control or format character is #VALUE! unless it is a separator, whatever the
    // separators (Excel 16.0.20625.20206, lane fxo4 2026-12-12: "12" & c & "34" for U+00A0, U+1680,
    // U+2002, U+2003, U+2007, U+2009, U+2028, U+202F, U+205F, U+3000, U+0085, VT, FF, U+00AD,
    // U+180E, U+200B, U+200C and U+FEFF is #VALUE!, and 12.34 with c as the decimal separator).
    // A group character is removed only before the explicit decimal.
    // After it a Unicode space or control survives as invalid text, even
    // without a locale profile (Excel 20625, dc-3k5n).
    let mut before_decimal = true;
    if text.to_string_lossy().chars().any(|ch| {
        if k::numbervalue_ignores(ch) {
            return false;
        }
        if Some(ch) == decimal {
            before_decimal = false;
            return false;
        }
        !(before_decimal && Some(ch) == group)
            && (ch.is_whitespace() || ch.is_control() || is_format_character(ch))
    }) {
        return fail(WorksheetErrorCode::Value);
    }
    let result = match k::numbervalue(&text, decimal, group) {
        // A numeric range error is final, including a zero coefficient. The host
        // grammar fallback must not admit the same rejected exponent as VALUE.
        Err(k::NumberValueError::Range) => return fail(WorksheetErrorCode::Value),
        result => result.map_err(|_| WorksheetErrorCode::Value),
    };
    if result.is_ok() || !matches!(a[0].core_ref(), CoreRef::Text(_)) {
        return out_number(site, result);
    }
    // Both measured host profiles and the partial time readings below
    // use a decimal point. Explicit argument separators do not establish
    // the host's separators.
    if host_reader.is_none() {
        if !coerce::holds_digit(&text) {
            return out_number(site, result);
        }
        if site.environment().is_some_and(|env| env.profile.is_some())
            || !matches!(site.number_separators(), Some((".", "," | " " | "\u{a0}")))
        {
            return Err(site.not_modelled(Some(0)));
        }
    }
    // The measured host admits the same currency, digit and date grammar as
    // VALUE after ASCII spaces and trailing percents are removed. Keep the
    // existing numeric parser and its percent arithmetic for its prior forms.
    let mut after_decimal = false;
    let compact: String = text
        .to_string_lossy()
        .chars()
        .filter(|&ch| !k::numbervalue_ignores(ch))
        .filter_map(|ch| {
            if Some(ch) == decimal {
                after_decimal = true;
                Some('.')
            } else if Some(ch) == group && !after_decimal {
                None
            } else {
                Some(ch)
            }
        })
        .collect();
    // Live Excel 16.0.20527 en-ZA (dc-iuwct.44, 17/17 frozen predictions): NUMBERVALUE strips
    // ASCII spaces and trailing percents before falling back to the VALUE grammar, including
    // slash dates ("1/3" -> 46025, "1 1/2" -> "11/2" = 46328, "2024/01/05" -> 45296,
    // "1e/3" with group "e" -> 46025) and colon times ("12:30" -> 0.520833..., "12:30%" ->
    // 0.00520833...); space-separated date+time or AM/PM ("1-3 12:00", "12:30 pm") become
    // #VALUE! because spaces were already removed.
    let base = compact.trim_end_matches('%');
    let percent_count = (compact.len() - base.len()) as u32;
    if host_reader.is_none() {
        // Excel 20625 (dc-3k5n). A standalone numeric time uses no
        // calendar, clock or currency facts. Keep refusing other forms.
        return match value_text::numeric_time(base) {
            Ok(time) => site.number(k::numbervalue_percent(time, percent_count)),
            Err(Unread::Rejected) => fail(WorksheetErrorCode::Value),
            Err(Unread::NotModelled) => Err(site.not_modelled(Some(0))),
        };
    }
    // Percent signs and group separators alone are 0, as percent signs alone are (Excel
    // 16.0.20625.20206, lane fxo4 2026-12-12: ("%,", ".", ",") and ("%.", ",", ".") are 0).
    if base.is_empty() {
        return site.number(0.0);
    }
    let value = super::kit::text_value(base);
    match read_value(site, &[value], 0) {
        Ok(reading) => site.number(k::numbervalue_percent(reading.value(), percent_count)),
        Err(Exit::Error(WorksheetErrorCode::Value)) => out_number(site, result),
        Err(other) => Err(other),
    }
}

/// A Unicode format character (general category Cf) of the BMP.
fn is_format_character(ch: char) -> bool {
    matches!(
        ch,
        '\u{00ad}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061c}'
            | '\u{06dd}'
            | '\u{070f}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
    )
}

fn out_number(site: &Site<'_>, result: Result<f64, WorksheetErrorCode>) -> Step<CalcValue> {
    match result {
        Ok(n) => site.number(n),
        Err(code) => fail(code),
    }
}

/// The case sensitivity of the REGEX functions: 0 (the default) case-sensitive, 1 not.
fn case_sensitive(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<bool> {
    Ok(!binary_flag(site, a, index, false)?)
}

fn regex(
    site: &Site<'_>,
    text: &ExcelText,
    pattern: &ExcelText,
    case_sensitive: bool,
    first_only: bool,
) -> Step<k::RegexMatches> {
    regex_up_to(site, text, pattern, case_sensitive, first_only.then_some(1))
}

/// The first `limit` matches, every match for `None`.
fn regex_up_to(
    site: &Site<'_>,
    text: &ExcelText,
    pattern: &ExcelText,
    case_sensitive: bool,
    limit: Option<usize>,
) -> Step<k::RegexMatches> {
    if !tk::is_well_formed(text) || !tk::is_well_formed(pattern) {
        return Err(site.not_modelled(None));
    }
    k::regex_matches_up_to(
        &text.to_string_lossy(),
        &pattern.to_string_lossy(),
        case_sensitive,
        limit,
    )
    .map_err(|error| match error {
        k::PatternError::Invalid => Exit::Error(WorksheetErrorCode::Value),
        k::PatternError::Unsupported => site.not_modelled(Some(1)),
    })
}

fn regextest(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let pattern = text_arg(site, a, 1)?;
    let sensitive = case_sensitive(site, a, 2)?;
    let k::RegexMatches { found, .. } = regex(site, &text, &pattern, sensitive, true)?;
    Ok(CalcValue::logical(!found.is_empty()))
}

fn regex_text(chars: &[char], (start, end): (usize, usize)) -> CalcValue {
    crate::catalogue::kit::text_value(&chars[start..end].iter().collect::<String>())
}

fn regex_row(mut cells: Vec<CalcValue>) -> CalcValue {
    if cells.len() == 1 {
        return cells.pop().expect("one match");
    }
    CalcValue::array(
        CalcArray::new(
            ArrayShape {
                rows: 1,
                cols: cells.len(),
            },
            cells,
        )
        .expect("a nonempty row of matches"),
    )
}

fn regexextract(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let pattern = text_arg(site, a, 1)?;
    let mode = if given(a, 2) {
        num(site, a, 2)?.trunc()
    } else {
        0.0
    };
    let sensitive = case_sensitive(site, a, 3)?;
    let k::RegexMatches {
        chars,
        found,
        group_count,
        ..
    } = regex(site, &text, &pattern, sensitive, mode == 0.0 || mode == 2.0)?;
    match (mode as i64, found.as_slice()) {
        (0 | 1, []) => fail(WorksheetErrorCode::NA),
        (0, [first, ..]) => Ok(regex_text(&chars, first.whole)),
        // Fn5 regex003..005 settle the horizontal shape. Lifted fn2 roots078/079
        // retain each call's first cell through the existing evaluator.
        (1, matches) => Ok(regex_row(
            matches
                .iter()
                .map(|m| regex_text(&chars, m.whole))
                .collect(),
        )),
        // A group-free pattern is Value even without a match (fn5 regex001/006).
        (2, _) if group_count == 0 => fail(WorksheetErrorCode::Value),
        (2, [first, ..]) => Ok(regex_row(
            first
                .groups
                .iter()
                .map(|group| {
                    group.map_or_else(
                        || CalcValue::error(WorksheetErrorCode::NA),
                        |range| regex_text(&chars, range),
                    )
                })
                .collect(),
        )),
        (2, []) => fail(WorksheetErrorCode::NA),
        _ => fail(WorksheetErrorCode::Value),
    }
}

/// A piece of a REGEXREPLACE replacement, as PCRE2's extended substitution reads it.
enum RegexReplacement {
    Literal(String),
    /// A group by number, 0 the whole match.
    Group(usize),
    /// A group by name.
    Named(String),
}

/// The replacement's pieces, or `Err(true)` for a replacement PCRE2 rejects (#VALUE!, once a
/// substitution is made) and `Err(false)` for syntax not modelled. Excel 16.0.20625 through
/// Touchstone (lane fxc1, 2026-12-11): `$n`, `${n}` and `${name}` are groups (`$0` the match,
/// `$01` group 1), `$$` a dollar; `$` before anything else, an unclosed `${`, a trailing
/// backslash and an unknown letter escape (`\y`) are #VALUE!; `\\`, `\$`, `\.` and other
/// non-alphanumeric escapes are the character, `\n \t \r \f \e \a` controls, `\x41` and
/// `\x{41}` a code point, `\1` group 1. Case forcing (`\U \L \u \l \E`) and `\Q` are not modelled.
fn regex_replacement(replacement: &str) -> Result<Vec<RegexReplacement>, bool> {
    let chars: Vec<char> = replacement.chars().collect();
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut index = 0;
    let digits = |from: usize| chars[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let flush = |literal: &mut String, parts: &mut Vec<RegexReplacement>| {
        if !literal.is_empty() {
            parts.push(RegexReplacement::Literal(std::mem::take(literal)));
        }
    };
    while index < chars.len() {
        let ch = chars[index];
        index += 1;
        match ch {
            '$' => match chars.get(index) {
                Some('$') => {
                    literal.push('$');
                    index += 1;
                }
                Some(c) if c.is_ascii_digit() => {
                    let count = digits(index);
                    let text: String = chars[index..index + count].iter().collect();
                    flush(&mut literal, &mut parts);
                    parts.push(RegexReplacement::Group(text.parse().map_err(|_| false)?));
                    index += count;
                }
                Some('{') => {
                    let close = chars[index..].iter().position(|&c| c == '}').ok_or(true)?;
                    let inside: String = chars[index + 1..index + close].iter().collect();
                    flush(&mut literal, &mut parts);
                    if !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit()) {
                        parts.push(RegexReplacement::Group(inside.parse().map_err(|_| false)?));
                    } else if !inside.is_empty()
                        && inside.chars().all(|c| c.is_alphanumeric() || c == '_')
                    {
                        parts.push(RegexReplacement::Named(inside));
                    } else {
                        return Err(false);
                    }
                    index += close + 1;
                }
                _ => return Err(true),
            },
            '\\' => {
                let Some(&next) = chars.get(index) else {
                    return Err(true);
                };
                index += 1;
                match next {
                    'n' => literal.push('\n'),
                    't' => literal.push('\t'),
                    'r' => literal.push('\r'),
                    'f' => literal.push('\u{000c}'),
                    'e' => literal.push('\u{001b}'),
                    'a' => literal.push('\u{0007}'),
                    'x' => {
                        let (hex, used): (String, usize) = if chars.get(index) == Some(&'{') {
                            let close = chars[index..].iter().position(|&c| c == '}').ok_or(false)?;
                            (chars[index + 1..index + close].iter().collect(), close + 1)
                        } else {
                            let count = chars[index..].iter().take(2).take_while(|c| c.is_ascii_hexdigit()).count();
                            (chars[index..index + count].iter().collect(), count)
                        };
                        let code = u32::from_str_radix(&hex, 16).map_err(|_| false)?;
                        literal.push(char::from_u32(code).ok_or(false)?);
                        index += used;
                    }
                    c @ '1'..='9' if digits(index) == 0 => {
                        flush(&mut literal, &mut parts);
                        parts.push(RegexReplacement::Group(c as usize - '0' as usize));
                    }
                    'y' => return Err(true),
                    c if c.is_ascii_alphanumeric() => return Err(false),
                    c => literal.push(c),
                }
            }
            c => literal.push(c),
        }
    }
    flush(&mut literal, &mut parts);
    Ok(parts)
}

fn regexreplace(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let pattern = text_arg(site, a, 1)?;
    let replacement = text_arg(site, a, 2)?.to_string_lossy();
    let parts = regex_replacement(&replacement);
    if matches!(parts, Err(false)) {
        return Err(site.not_modelled(Some(2)));
    }
    let occurrence = if given(a, 3) {
        num(site, a, 3)?.trunc()
    } else {
        0.0
    };
    let sensitive = case_sensitive(site, a, 4)?;
    // A positive occurrence scans no further than that match.
    let limit = (occurrence > 0.0).then_some(occurrence as usize);
    let k::RegexMatches {
        chars,
        found,
        group_count,
        group_names,
    } = if pattern.utf16_code_units().is_empty() {
        if !tk::is_well_formed(&text) {
            return Err(site.not_modelled(None));
        }
        let chars: Vec<char> = text.to_string_lossy().chars().collect();
        let found = empty_regex_replace_matches(&chars, text.utf16_code_units().len(), limit)?
            .into_iter()
            .map(|whole| k::RegexMatch {
                whole,
                groups: Vec::new(),
            })
            .collect();
        k::RegexMatches {
            chars,
            found,
            group_count: 0,
            group_names: Vec::new(),
        }
    } else {
        regex_up_to(site, &text, &pattern, sensitive, limit)?
    };

    let selected = if occurrence == 0.0 {
        found.as_slice()
    } else {
        let index = if occurrence > 0.0 {
            Some(occurrence as usize - 1)
        } else {
            found.len().checked_sub((-occurrence) as usize)
        };
        index
            .and_then(|i| found.get(i))
            .map(std::slice::from_ref)
            .unwrap_or_default()
    };
    // The replacement is read only when a substitution is made: a group it names that the
    // pattern lacks, or syntax PCRE2 rejects, is #VALUE! then and harmless without a match.
    let parts = match parts {
        _ if selected.is_empty() => Vec::new(),
        Ok(parts) => parts,
        Err(_) => return fail(WorksheetErrorCode::Value),
    };
    let mut groups_by_part = Vec::with_capacity(parts.len());
    for part in &parts {
        groups_by_part.push(match part {
            RegexReplacement::Literal(_) => None,
            RegexReplacement::Group(group) if *group > group_count => {
                return fail(WorksheetErrorCode::Value);
            }
            RegexReplacement::Group(group) => Some(*group),
            RegexReplacement::Named(name) => {
                match group_names.iter().position(|named| named.as_deref() == Some(name.as_str())) {
                    Some(index) => Some(index + 1),
                    None => return fail(WorksheetErrorCode::Value),
                }
            }
        });
    }
    let mut out = String::new();
    let mut cursor = 0;
    for found in selected {
        let (start, end) = found.whole;
        out.extend(chars[cursor..start].iter());
        for (part, group) in parts.iter().zip(&groups_by_part) {
            match (part, group) {
                (RegexReplacement::Literal(literal), _) => out.push_str(literal),
                (_, Some(0)) => out.extend(chars[start..end].iter()),
                // A group that took no part in the match is empty (`[$1]` for `(a)?b` on "b").
                (_, Some(group)) => {
                    if let Some((from, to)) = found.groups[*group - 1] {
                        out.extend(chars[from..to].iter());
                    }
                }
                (_, None) => {}
            }
        }
        cursor = end;
    }
    out.extend(chars[cursor..].iter());
    Ok(crate::catalogue::kit::text_value(&out))
}

fn empty_regex_replace_matches(
    chars: &[char],
    utf16_len: usize,
    limit: Option<usize>,
) -> Step<Vec<(usize, usize)>> {
    let skip_leading_lf = utf16_len == 13 && chars.first() == Some(&'\n');
    let mut matches = vec![(0, 0)];
    for (index, &ch) in chars.iter().enumerate() {
        if limit == Some(matches.len()) {
            break;
        }
        // Excel's next UTF-16 offset lands inside the surrogate pair. A positive
        // occurrence can finish before the scan reaches that offset.
        if ch.len_utf16() == 2 {
            return fail(WorksheetErrorCode::Value);
        }
        let boundary = index + 1;
        // Excel visits the boundary inside CRLF, skips the one after LF in the
        // interior of the text, and visits the end of the text even after CRLF.
        let after_internal_crlf =
            ch == '\n' && index > 0 && chars[index - 1] == '\r' && boundary < chars.len();
        if !after_internal_crlf && !(skip_leading_lf && index == 0) {
            matches.push((boundary, boundary));
        }
    }
    Ok(matches)
}

/// ASC and DBCS change character widths only under a double-byte language; under every other
/// profile Excel gives the text as it is (Excel 16.0.20527 under en-ZA, the catalogue's sheet
/// dczsn3_bytes: full-width and half-width forms, kana, CJK and Hangul are kept). Under the
/// ja-JP, ko-KR and zh-CN profiles they are refused (bead dc-zsn.3).
fn width_conversion(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    // A formed error is independent of the language needed for width conversion.
    scalar_error(&a[0])?;
    // No editing language can change the width of a string with no characters.
    // Retained Excel captures independently confirm ASC("") and DBCS("").
    if matches!(a[0].core_ref(), CoreRef::Text(text) if text.utf16_code_units().is_empty()) {
        return Ok(a[0].clone());
    }
    // A blank cell is read as empty text by both width conversions.
    if matches!(a[0].core_ref(), CoreRef::Empty) {
        return Ok(crate::catalogue::kit::text_value(""));
    }
    let (_, profile) = profile(site)?;
    if matches!(profile.id, LocaleId::JaJp | LocaleId::KoKr | LocaleId::ZhCn) {
        return Err(site.not_modelled(None));
    }
    Ok(CalcValue::text(text_arg(site, a, 0)?))
}

/// PHONETIC under a language with no phonetic guide is #N/A, for a text cell and a blank one
/// alike (Excel under en-ZA: PHONETIC of a blank cell, and of a cell holding x in the catalogue
/// oracle's capture). Under Japanese it is not modelled.
fn phonetic(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let (_, profile) = profile(site)?;
    if matches!(profile.id, LocaleId::JaJp) {
        return Err(site.not_modelled(None));
    }
    let _ = (a, sv);
    fail(WorksheetErrorCode::NA)
}

/// HYPERLINK: the friendly name as it is, or the link location.
fn hyperlink(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let location = text_arg(site, a, 0)?;
    match a.get(1) {
        Some(value) if !value.is_missing() => match value.core_ref() {
            CoreRef::Empty => Ok(CalcValue::number(0.0)),
            CoreRef::Array(_) | CoreRef::Reference(_) => Err(site.not_modelled(Some(1))),
            _ if value.callable_value().is_some() => Err(site.not_modelled(Some(1))),
            _ => Ok(value.clone()),
        },
        _ => Ok(CalcValue::text(location)),
    }
}

/// BAHTTEXT's words: the digits 0 to 9, the places from tens to hundred thousands, and the
/// others, in Thai.
const THAI_DIGITS: [&str; 10] = [
    "\u{0e28}\u{0e39}\u{0e19}\u{0e22}\u{0e4c}",
    "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}",
    "\u{0e2a}\u{0e2d}\u{0e07}",
    "\u{0e2a}\u{0e32}\u{0e21}",
    "\u{0e2a}\u{0e35}\u{0e48}",
    "\u{0e2b}\u{0e49}\u{0e32}",
    "\u{0e2b}\u{0e01}",
    "\u{0e40}\u{0e08}\u{0e47}\u{0e14}",
    "\u{0e41}\u{0e1b}\u{0e14}",
    "\u{0e40}\u{0e01}\u{0e49}\u{0e32}",
];
const THAI_PLACES: [&str; 6] = [
    "",
    "\u{0e2a}\u{0e34}\u{0e1a}",
    "\u{0e23}\u{0e49}\u{0e2d}\u{0e22}",
    "\u{0e1e}\u{0e31}\u{0e19}",
    "\u{0e2b}\u{0e21}\u{0e37}\u{0e48}\u{0e19}",
    "\u{0e41}\u{0e2a}\u{0e19}",
];
const THAI_MILLION: &str = "\u{0e25}\u{0e49}\u{0e32}\u{0e19}";
const THAI_ET: &str = "\u{0e40}\u{0e2d}\u{0e47}\u{0e14}";
const THAI_YI: &str = "\u{0e22}\u{0e35}\u{0e48}";
const THAI_BAHT: &str = "\u{0e1a}\u{0e32}\u{0e17}";
const THAI_EXACT: &str = "\u{0e16}\u{0e49}\u{0e27}\u{0e19}";
const THAI_SATANG: &str = "\u{0e2a}\u{0e15}\u{0e32}\u{0e07}\u{0e04}\u{0e4c}";
const THAI_MINUS: &str = "\u{0e25}\u{0e1a}";

/// A whole number (decimal digits, no leading zero) in Thai words: groups of six digits joined by
/// the word for a million; a one in the units after any other digit is "et", a two in the tens is
/// "yi", and a one in the tens is the tens word alone.
fn thai_number(digits: &str) -> String {
    let bytes = digits.as_bytes();
    let mut out = String::new();
    let length = bytes.len();
    for (at, &byte) in bytes.iter().enumerate() {
        let digit = usize::from(byte - b'0');
        let from_right = length - 1 - at;
        let place = from_right % 6;
        if digit != 0 {
            match place {
                0 if digit == 1 && at > 0 => out.push_str(THAI_ET),
                1 if digit == 1 => {}
                1 if digit == 2 => out.push_str(THAI_YI),
                _ => out.push_str(THAI_DIGITS[digit]),
            }
            out.push_str(THAI_PLACES[place]);
        }
        if place == 0 && from_right > 0 {
            out.push_str(THAI_MILLION);
        }
    }
    out
}

/// BAHTTEXT: the number rounded to satang (two places, from its 15-digit reading, a half away
/// from zero) in Thai words. Retained BAHTTEXT readings keep the original negative sign
/// even when rounding leaves zero baht and zero satang; signed zero itself has no minus word.
fn bahttext(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let n = num(site, a, 0)?;
    let (whole, fraction) = format::digits(n, 2);
    let satang = fraction.trim_start_matches('0');
    let negative = n < 0.0;
    let mut out = String::new();
    if negative {
        out.push_str(THAI_MINUS);
    }
    if !whole.is_empty() {
        out.push_str(&thai_number(&whole));
        out.push_str(THAI_BAHT);
    }
    if satang.is_empty() {
        if whole.is_empty() {
            out.push_str(THAI_DIGITS[0]);
            out.push_str(THAI_BAHT);
        }
        out.push_str(THAI_EXACT);
    } else {
        out.push_str(&thai_number(satang));
        out.push_str(THAI_SATANG);
    }
    Ok(crate::catalogue::kit::text_value(&out))
}

/// ENCODEURL: the text's UTF-8 bytes with every byte but the ASCII letters, digits, `-`, `.` and
/// `_` written as `%` and two upper-case hex digits; a number or logical is first read as text, as
/// `&` reads it. A result longer than a cell's text is #VALUE!. Excel 16.0.20430 (dc-uar, the
/// catalogue oracle's sheet dcuar_text): `~` is encoded, `ENCODEURL("a b")` is `a%20b`,
/// `ENCODEURL(1E+20)` is `1E%2B20`, and `LEN(ENCODEURL(REPT("é",10000)))` is #VALUE!. Text that is
/// not valid UTF-16 (a lone surrogate) is refused as not modelled.
fn encodeurl(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = super::kit::text(site, a, 0)?;
    let mut out: Vec<u16> = Vec::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_') {
            out.push(u16::from(byte));
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push(u16::from(b'%'));
            out.push(u16::from(HEX[usize::from(byte >> 4)]));
            out.push(u16::from(HEX[usize::from(byte & 15)]));
        }
        if out.len() > crate::value::EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
            return fail(WorksheetErrorCode::Value);
        }
    }
    Ok(CalcValue::text(ExcelText::from_utf16_code_units(out)))
}

/// FILTERXML (dc-uar), ported from OxFunc (web_text_xml_family.rs at 6fca3518, which used
/// sxd-document and sxd-xpath) and fitted to Excel 16.0.20527, measured through the catalogue
/// oracle's dcuar_text rows on 2026-10-29:
///
/// - Invalid XML or XPath, a result that is not a node set, and an empty node set give #VALUE!.
/// - An element's value is its own text children, joined (`<b>x<c>y</c>z</b>` is `xz`).
///   Ordinary whitespace-only text is discarded before XPath evaluation. CDATA and inherited
///   `xml:space="preserve"` retain whitespace. Nodes without a value and nodes other than
///   elements or attributes give #VALUE! in their own spill cell (Excel 16.0.20625, dc-j9k.172).
/// - Names match by namespace prefix as the document declares them (`//p:b` finds `<p:b>` where
///   `xmlns:p` is declared), and a name without a prefix finds an element of the document's
///   default namespace; a prefix the document does not declare is #VALUE!.
/// - Each value reads as a cell entry would: a number (digits beyond the 15th significant one
///   dropped, `3.14159265358979323` is 3.14159265358979), a date, a time, a percentage, a
///   currency amount or a fraction under the call's locale profile ([`crate::value_text`]),
///   `TRUE` or `FALSE` in any case as a logical; any other text stays text (`#N/A` too).
/// - Several nodes give a column.
fn filterxml(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let value = |exit| Exit::Error(exit);
    let xml = super::kit::text(site, a, 0)?;
    let path = super::kit::text(site, a, 1)?;
    let declared = filterxml_namespaces(&xml);
    // The default namespace is left out, so that a name without a prefix finds its elements.
    let xml = filterxml_without_default_namespace(&xml);
    for prefix in filterxml_prefixes(&path) {
        if !declared.iter().any(|(declared, _)| *declared == prefix) {
            return fail(WorksheetErrorCode::Value);
        }
    }
    // sxd parses CDATA and the pieces of character data around references as Text.
    // Mark their origins until the pieces have been joined into XPath text nodes.
    let mut marker = String::from("\u{e000}\u{e000}");
    while xml.contains(&marker) {
        marker.push('\u{e000}');
    }
    let cdata_marker = format!("{marker}C");
    let reference_marker = format!("{marker}R");
    let xml = filterxml_mark_text_sources(&xml, &cdata_marker, &reference_marker);
    let package =
        sxd_document::parser::parse(&xml).map_err(|_| value(WorksheetErrorCode::Value))?;
    let document = package.as_document();
    let reference_whitespace =
        filterxml_normalize_text(document, &cdata_marker, &reference_marker);
    let expression = sxd_xpath::Factory::new()
        .build(&path)
        .ok()
        .flatten()
        .ok_or(value(WorksheetErrorCode::Value))?;
    let mut context = sxd_xpath::Context::new();
    for (prefix, uri) in &declared {
        context.set_namespace(prefix, uri);
    }
    let result = expression
        .evaluate(&context, document.root())
        .map_err(|_| value(WorksheetErrorCode::Value))?;
    let sxd_xpath::Value::Nodeset(nodes) = result else {
        return fail(WorksheetErrorCode::Value);
    };
    let nodes = nodes.document_order();
    if nodes.is_empty() {
        return fail(WorksheetErrorCode::Value);
    }
    let mut cells = Vec::with_capacity(nodes.len());
    for node in nodes {
        use sxd_xpath::nodeset::Node;
        let text = match node {
            Node::Element(element) if !reference_whitespace.contains(&element) => Some(
                element
                    .children()
                    .into_iter()
                    .filter_map(|child| child.text())
                    .map(|text| text.text())
                    .collect::<String>(),
            ),
            Node::Attribute(attribute) if !filterxml_xml_whitespace(attribute.value()) => {
                Some(attribute.value().to_owned())
            }
            _ => None,
        };
        let cell = match text.as_deref().filter(|text| !text.is_empty()) {
            Some(text) => match filterxml_value(site, text) {
                Ok(cell) => cell,
                Err(Exit::Error(code)) => CalcValue::error(code),
                Err(fault) => return Err(fault),
            },
            None => CalcValue::error(WorksheetErrorCode::Value),
        };
        cells.push(vec![cell]);
    }
    if cells.len() == 1 {
        return Ok(cells.remove(0).remove(0));
    }
    CalcArray::from_rows(cells)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(None))
}

fn filterxml_xml_whitespace(text: &str) -> bool {
    text.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

fn filterxml_mark_text_sources(xml: &str, cdata_marker: &str, reference_marker: &str) -> String {
    let mut output = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        let (text, markup) = rest.split_at(start);
        if text.contains('&') {
            output.push_str(reference_marker);
        }
        output.push_str(text);
        let special = [("<![CDATA[", "]]>"), ("<!--", "-->"), ("<?", "?>")]
            .into_iter()
            .find_map(|(open, close)| markup.strip_prefix(open).map(|body| (open, body, close)));
        let end = if let Some((open, body, close)) = special {
            body.find(close).map(|end| open.len() + end + close.len())
        } else {
            let mut quote = None;
            markup.bytes().enumerate().find_map(|(at, byte)| {
                match (quote, byte) {
                    (Some(expected), byte) if expected == byte => quote = None,
                    (None, b'\'' | b'"') => quote = Some(byte),
                    (None, b'>') => return Some(at + 1),
                    _ => {}
                }
                None
            })
        };
        let Some(end) = end else {
            output.push_str(markup);
            return output;
        };
        let (tag, tail) = markup.split_at(end);
        if let Some(body) = tag.strip_prefix("<![CDATA[") {
            output.push_str("<![CDATA[");
            output.push_str(cdata_marker);
            output.push_str(body);
        } else {
            output.push_str(tag);
        }
        rest = tail;
    }
    output.push_str(rest);
    output
}

fn filterxml_normalize_text<'d>(
    document: sxd_document::dom::Document<'d>,
    cdata_marker: &str,
    reference_marker: &str,
) -> std::collections::HashSet<sxd_document::dom::Element<'d>> {
    use sxd_document::dom::ChildOfElement;
    let space = ("http://www.w3.org/XML/1998/namespace", "space");
    let mut reference_whitespace = std::collections::HashSet::new();
    let mut elements: Vec<_> = document
        .root()
        .children()
        .into_iter()
        .filter_map(|child| child.element().map(|element| (element, false)))
        .collect();
    while let Some((element, inherited)) = elements.pop() {
        let preserve = match element.attribute_value(space) {
            Some("preserve") => true,
            Some("default") => false,
            _ => inherited,
        };
        let mut has_element_text = false;
        let mut has_reference_whitespace = false;
        let mut children = element.children().into_iter().peekable();
        while let Some(child) = children.next() {
            match child {
                ChildOfElement::Element(child) => elements.push((child, preserve)),
                ChildOfElement::Text(text) => {
                    if let Some(cdata) = text.text().strip_prefix(cdata_marker) {
                        text.set_text(cdata);
                        has_element_text |= !cdata.is_empty();
                        continue;
                    }
                    let referenced = text.text().strip_prefix(reference_marker);
                    let mut combined = referenced.unwrap_or_else(|| text.text()).to_owned();
                    while let Some(ChildOfElement::Text(next)) = children.peek()
                        && !next.text().starts_with(cdata_marker)
                    {
                        combined.push_str(next.text());
                        next.remove_from_parent();
                        children.next();
                    }
                    if preserve || !filterxml_xml_whitespace(&combined) {
                        text.set_text(&combined);
                        has_element_text |= !combined.is_empty();
                    } else if referenced.is_some() {
                        // A whitespace character reference is visible to XPath even when
                        // the element has no value to put in a worksheet cell.
                        text.set_text(&combined);
                        has_reference_whitespace = true;
                    } else {
                        text.remove_from_parent();
                    }
                }
                _ => {}
            }
        }
        if has_reference_whitespace && !has_element_text {
            reference_whitespace.insert(element);
        }
    }
    reference_whitespace
}

/// The namespace prefixes the document declares (`xmlns:p="uri"`), with their URIs.
fn filterxml_namespaces(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find("xmlns:") {
        rest = &rest[at + 6..];
        let Some(eq) = rest.find('=') else { break };
        let prefix = rest[..eq].trim().to_owned();
        let after = rest[eq + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            continue;
        };
        if let Some(end) = after[1..].find(quote) {
            out.push((prefix, after[1..1 + end].to_owned()));
        }
    }
    out
}

/// The XML without its default namespace declarations (`xmlns="uri"`).
fn filterxml_without_default_namespace(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find("xmlns") {
        let after = &rest[at + 5..];
        let trimmed = after.trim_start();
        if let Some(value) = trimmed.strip_prefix('=') {
            let value = value.trim_start();
            if let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'')
                && let Some(end) = value[1..].find(quote)
            {
                out.push_str(&rest[..at]);
                rest = &value[1 + end + 1..];
                continue;
            }
        }
        out.push_str(&rest[..at + 5]);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The namespace prefixes an XPath expression's names use (`p` of `//p:b`), outside its string
/// literals; an axis (`child::`) is not one.
fn filterxml_prefixes(path: &str) -> Vec<String> {
    let chars: Vec<char> = path.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != c {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | '-' | '.'))
            {
                i += 1;
            }
            if chars.get(i) == Some(&':') && chars.get(i + 1) != Some(&':') {
                out.push(chars[start..i].iter().collect());
            }
            if chars.get(i) == Some(&':') && chars.get(i + 1) == Some(&':') {
                i += 2;
            }
            continue;
        }
        i += 1;
    }
    out
}

/// A node's value as FILTERXML gives it, read as a cell entry would read it (see [`filterxml`]).
fn filterxml_value(site: &Site<'_>, text: &str) -> Step<CalcValue> {
    let trimmed = text.trim_matches(' ');
    if trimmed.eq_ignore_ascii_case("TRUE") || trimmed.eq_ignore_ascii_case("FALSE") {
        return Ok(CalcValue::logical(trimmed.eq_ignore_ascii_case("TRUE")));
    }
    let shown = crate::catalogue::kit::text_value(text);
    match coerce::number(&crate::catalogue::kit::text_value(&fifteen_digits(trimmed))) {
        Ok(Numeric::Number(n)) => return site.number(n),
        Ok(Numeric::Decimal(decimal)) => {
            if let Ok(n) = decimal.nearest() {
                return site.number(n);
            }
            return Ok(shown);
        }
        Err(_) => {}
    }
    let environment = site.environment().ok_or_else(|| site.not_modelled(None))?;
    let profile = environment
        .profile
        .as_ref()
        .ok_or_else(|| site.not_modelled(None))?;
    let context = ReadContext {
        profile,
        date_system: environment.date_system,
        now: environment.now,
    };
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.len() > crate::value::EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
        return fail(WorksheetErrorCode::Value);
    }
    match value_text::read(&units, &context) {
        Ok(reading) => site.number(reading.value()),
        Err(Unread::Rejected) => Ok(shown),
        Err(Unread::NotModelled) => Err(site.not_modelled(None)),
    }
}

/// Decimal text with the digits after its 15th significant one written as 0, as a cell entry
/// keeps 15 (`3.14159265358979323` as `3.14159265358979000`); other text unchanged.
fn fifteen_digits(text: &str) -> String {
    let mut seen = 0;
    let mut in_exponent = false;
    text.chars()
        .map(|c| {
            if c == 'e' || c == 'E' {
                in_exponent = true;
            }
            if in_exponent || !c.is_ascii_digit() {
                return c;
            }
            if seen == 0 && c == '0' {
                return c;
            }
            seen += 1;
            if seen > 15 { '0' } else { c }
        })
        .collect()
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 value_fn |s, a, sv| { value(s, a) }
    2 text_fn |s, a, sv| { text(s, a) }
    3 fixed_fn |s, a, sv| { fixed(s, a) }
    4 dollar_fn |s, a, sv| { dollar(s, a) }
    5 numbervalue_fn |s, a, sv| { numbervalue(s, a) }
    6 valuetotext_fn |s, a, sv| { valuetotext(s, a) }
    7 arraytotext_fn |s, a, sv| { arraytotext(s, a, sv) }
    8 bahttext_fn |s, a, sv| { bahttext(s, a) }
    9 asc_fn |s, a, sv| { width_conversion(s, a) }
    10 dbcs_fn |s, a, sv| { width_conversion(s, a) }
    // JIS: Excel 16.0.20527 for Windows answers #NAME? to every call (the fn1-jis bank rows,
    // text, number, logical and empty arguments alike), so the name is held as absent. JIS is not in the dispatch table (Excel holds no such name), and
    // its member number sits apart from the table's so that no neighbouring ID resolves to an
    // entry the table does not admit.
    100 jis_fn |s, a, sv| { fail(WorksheetErrorCode::Name) }
    // PHONETIC's reference takes only an operand that may give one (dc-mx3x, Excel 16.0.20527,
    // 2026-11-07, Formula2 and Formula alike): `=PHONETIC(2)`, `=PHONETIC({1,2})` and
    // `=PHONETIC(1+1)` are refused, `=PHONETIC(B1)` and `=PHONETIC(INDEX(B1:B3,0))` enter.
    12 phonetic_fn |s, a, sv| { phonetic(s, a, sv) }
    13 textbefore_fn |s, a, sv| { text_delim(s, a, sv, Side::Before) }
    14 textafter_fn |s, a, sv| { text_delim(s, a, sv, Side::After) }
    15 textsplit_fn |s, a, sv| { textsplit(s, a, sv) }
    16 regextest_fn |s, a, sv| { regextest(s, a) }
    17 regexextract_fn |s, a, sv| { regexextract(s, a) }
    18 regexreplace_fn |s, a, sv| { regexreplace(s, a) }
    19 encodeurl_fn |s, a, sv| { encodeurl(s, a) }
    20 filterxml_fn |s, a, sv| { filterxml(s, a) }
    21 hyperlink_fn |s, a, sv| { hyperlink(s, a) }
    // USDOLLAR: the legacy name of DOLLAR (BIFF 204); Excel 20625 answers it as DOLLAR, in the
    // locale's currency (R1.00 under en-ZA; gt2 bank row USDOLLAR, dc-7fjrd).
    22 usdollar_fn |s, a, sv| { dollar(s, a) }
}
