//! EUROCONVERT, the function of the Euro Currency Tools add-in (EUROTOOL.XLAM).
//!
//! Excel knows the name only while that add-in is loaded: a bare `=EUROCONVERT(...)` is #NAME? in
//! Excel's default state (dc-h9u, the dcj9k_r26_scalar oracle rows), and a workbook reaches it
//! through a library link: the file form is `[1]!EUROCONVERT(...)`, a single-cell dynamic array,
//! with `[1]` an `xlLibrary` external link to EUROTOOL.XLAM. So the entry's surface is
//! [`SURFACE`], which no bare call resolves to, and CalcFml lowers a call qualified by a link to
//! that add-in to this kernel ([`crate::Catalogue::euro_tool_call`]). DNA Calc holds the add-in's behaviour itself, as Excel does with the
//! add-in loaded; a workbook recalculated in Excel without the add-in gives #NAME? instead.
//!
//! Measured in Excel 16.0.20527 (64-bit), `Formula2` with EUROTOOL.XLAM opened read-only,
//! 2026-11-07; the workbook is `crates/calc-host/tests/fixtures/euroconvert/measured.xlsx`:
//!
//! - **Currencies.** Seventeen national units plus EUR, in any letter case and untrimmed: the
//!   eleven original members, GRD, SIT, MTL, CYP, SKK and EEK. LVL, LTL, HRK, BGN, XEU and others
//!   are #VALUE!. [`UNITS`] holds each fixed rate and its rounding places.
//! - **The calculation.** The same unit gives the number unchanged. Otherwise the amount in euro
//!   is the number itself from EUR, and otherwise rounding of number / rate to19 places, which keeps15
//!   significant digits and at most 19 places; a triangulation precision rounds that to its
//!   places (not when the source is EUR). The target amount is the euro amount times the target's
//!   rate. Full precision returns it; else it is rounded to the target's places.
//!   Its decimal publication is direct, unlike worksheet ROUND's radix16 scaling.
//! - **Overflow.** The add-in's rounding gives 0 for a rounded amount beyond binary64, so a
//!   number / rate beyond it gives 0, and a target amount beyond it gives 0 when rounded and #NUM!
//!   at full precision, where it is returned unrounded. A finite amount whose rounded decimal lies
//!   past DBL_MAX (DBL_MAX itself, kept to 15 digits) is beyond binary64 by the same rule, and so
//!   is Excel's number past the largest given as the number ([`amount`]): rounded it is 0, the
//!   same unit or full precision from EUR give it back, #NUM!. How Excel hands that number to the
//!   add-in is not measured; the rule needs no condition of its own for it.
//! - **Floating-point status.** While a formula's status is raised the call is refused
//!   ([`crate::float_status`]'s rule for an operation not measured there): no host with the
//!   add-in loaded has answered it yet.
//! - **The result.** Every result returns to Excel by one route ([`given_back`]): beyond binary64
//!   it is #NUM!, and a subnormal is kept as the same unit's number is (not measured).
//! - **Text.** Number text is read with the host's number settings (decimal and group
//!   separators, currency symbol and its side), as the add-in reads with the operating system's;
//!   only the en-ZA host's reading is measured ([`read_number`]).
//! - **Arguments.** Every argument is read once as the add-in reads a single value, so nothing
//!   lifts: an array, a multi-cell range and any worksheet error are #VALUE!, as is a call with
//!   fewer than three or more than five arguments. See [`amount`], [`flag`] and [`places`].

use super::kit::{self, grid};
use super::rounding::nearest_digits_exact as nearest_digits;

use crate::call::{EvalServices, FunctionFault};
use crate::kernel::{Exit, Site, Step};
use crate::locale::{CurrencyPlacement, CurrencySpacing, FormatProfile, LocaleId, format_profile};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};

pub(super) use calc_catalogue::euro_tools::SURFACE;
use calc_catalogue::euro_tools::{CODE, ENTRIES as DECLARATIONS, EUROCONVERT};

attach_family! {
    code: CODE; declarations: DECLARATIONS;
    EUROCONVERT => Eager(euroconvert);
}

/// Each unit's fixed rate to the euro and the places a converted amount rounds to.
const UNITS: [(&str, f64, i32); 18] = [
    ("BEF", 40.3399, 0),
    ("LUF", 40.3399, 0),
    ("DEM", 1.95583, 2),
    ("ESP", 166.386, 0),
    ("FRF", 6.55957, 2),
    ("IEP", 0.787564, 2),
    ("ITL", 1936.27, 0),
    ("NLG", 2.20371, 2),
    ("ATS", 13.7603, 2),
    ("PTE", 200.482, 0),
    ("FIM", 5.94573, 2),
    ("GRD", 340.75, 0),
    ("SIT", 239.64, 2),
    ("MTL", 0.4293, 2),
    ("CYP", 0.585274, 2),
    ("SKK", 30.126, 2),
    ("EEK", 15.6466, 2),
    ("EUR", 1.0, 2),
];

/// The index of EUR in [`UNITS`].
const EURO: usize = 17;

/// A quotient keeps15 significant digits and at most19 places, published directly.
const QUOTIENT_PLACES: f64 = 19.0;

fn value_error<T>() -> Step<T> {
    Err(Exit::Error(WorksheetErrorCode::Value))
}

/// Argument `index` as one value: a single-cell reference reads its cell; an array or a range of
/// more than one cell is #VALUE!, as is an error.
fn single(
    site: &Site<'_>,
    arguments: &[CalcValue],
    index: usize,
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    if matches!(arguments[index].core_ref(), CoreRef::Array(_)) {
        return value_error();
    }
    let held = grid(site, arguments, index, services)?;
    if held.rows != 1 || held.cols != 1 {
        return value_error();
    }
    let value = held
        .cells
        .into_iter()
        .next()
        .unwrap_or_else(CalcValue::empty);
    if matches!(value.core_ref(), CoreRef::Error(_)) {
        return value_error();
    }
    Ok(value)
}

/// A unit code: text only, matched whole in any letter case. Its index in [`UNITS`].
fn unit(value: &CalcValue) -> Step<usize> {
    let CoreRef::Text(text) = value.core_ref() else {
        return value_error();
    };
    let text = text.to_string_lossy();
    UNITS
        .iter()
        .position(|(code, ..)| code.eq_ignore_ascii_case(&text))
        .map_or_else(value_error, Ok)
}

/// The operating system's number settings the add-in reads text with: the host profile's, or,
/// when the call names none, those of the measured host (decimal `.`, group space, currency `R`
/// before the amount), with any separators the host supplies.
fn host_settings(site: &Site<'_>) -> FormatProfile {
    if let Some(profile) = site
        .environment()
        .and_then(|environment| environment.profile.as_ref())
    {
        return *profile;
    }
    let measured = format_profile(LocaleId::CurrentExcelHost);
    site.number_separators()
        .and_then(|(decimal, group)| measured.with_separators(decimal, group))
        .unwrap_or(measured)
}

/// Text read as the add-in reads a number, with the host's number settings ([`read_number`]).
/// `None` when the text is not a number, which is #VALUE!.
fn host_number(site: &Site<'_>, text: &str) -> Option<f64> {
    read_number(text, &host_settings(site))
}

/// `text` without the sign at its start, which goes into `sign` when none was read yet.
fn signed_start<'t>(text: &'t str, sign: &mut Option<f64>) -> &'t str {
    match (sign.is_none(), text.as_bytes().first()) {
        (true, Some(b'+')) => {
            *sign = Some(1.0);
            &text[1..]
        }
        (true, Some(b'-')) => {
            *sign = Some(-1.0);
            &text[1..]
        }
        _ => text,
    }
}

/// `text` without the sign at its end, which goes into `sign` when none was read yet.
fn signed_end<'t>(text: &'t str, sign: &mut Option<f64>) -> &'t str {
    match (sign.is_none(), text.as_bytes().last()) {
        (true, Some(b'+')) => {
            *sign = Some(1.0);
            &text[..text.len() - 1]
        }
        (true, Some(b'-')) => {
            *sign = Some(-1.0);
            &text[..text.len() - 1]
        }
        _ => text,
    }
}

/// Number text read with `host`'s decimal separator, digit grouping separator and currency
/// symbol; measured on the en-ZA host (decimal `.`, group space, currency `R` before):
/// spaces round the text and inside parentheses go, the group separator may stand between two
/// digits left of the decimal separator (`"1 000"`; Windows' digit grouping symbol separates the
/// groups of digits left of the decimal), a sign may lead or trail (`"1-"` is -1), parentheses
/// negate (`"(5)"`), the currency symbol may stand on its side of the amount (`"R5"`; after it, as
/// `"5 €"`, where the locale writes it there, with the locale's space between allowed), and the
/// one sign outside or inside the symbol, as Windows' negative currency formats write it (`"-R5"`,
/// `"R-5"`, `"R5-"`, `"5 €-"`, `"5- €"`), an exponent is E or D with a
/// sign or none, and `&H` and `&O` are unsigned (`"&HFFFF"` is 65535). Another separator, `$`, `%`,
/// dates, `"1e"`, `"1 e 3"`, `"1.2 3"`, `"--1"`, `"(-5)"` and `"-(5)"` are not read.
fn read_number(text: &str, host: &FormatProfile) -> Option<f64> {
    let text = text.trim_matches(' ');
    if let Some(body) = text.strip_prefix('&') {
        let (radix, digits) = match body.chars().next()? {
            'h' | 'H' => (16, &body[1..]),
            'o' | 'O' => (8, &body[1..]),
            _ => return None,
        };
        return u64::from_str_radix(digits, radix)
            .ok()
            .map(|value| value as f64);
    }
    let (negated, body) = match text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) => (true, inner.trim_matches(' ')),
        None => (false, text),
    };
    let spacing: &[char] = match host.currency_spacing {
        CurrencySpacing::None => &[],
        CurrencySpacing::Space => &[' '],
        CurrencySpacing::NarrowNoBreakSpace => &['\u{202f}'],
    };
    let currency = Some(host.currency_symbol).filter(|symbol| !symbol.is_empty());
    let (before, after) = match host.currency_placement {
        CurrencyPlacement::Before => (currency, None),
        CurrencyPlacement::After => (None, currency),
    };
    let mut sign = None;
    let mut body = signed_end(signed_start(body, &mut sign), &mut sign);
    if let Some(rest) = before.and_then(|symbol| body.strip_prefix(symbol)) {
        body = rest.trim_start_matches(spacing);
    }
    if let Some(rest) = after.and_then(|symbol| body.strip_suffix(symbol)) {
        body = rest.trim_end_matches(spacing);
    }
    let body = signed_end(signed_start(body, &mut sign), &mut sign);
    if negated && sign.is_some() {
        return None;
    }
    let sign = sign.unwrap_or(1.0);
    let (mantissa, exponent) = match body.find(['e', 'E', 'd', 'D']) {
        Some(at) => (&body[..at], Some(&body[at + 1..])),
        None => (body, None),
    };
    let (point, group) = (host.decimal_separator, host.thousands_separator);
    let mut decimal = String::with_capacity(mantissa.len());
    let mut points = 0;
    let mut rest = mantissa;
    while let Some(first) = rest.chars().next() {
        if first.is_ascii_digit() {
            decimal.push(first);
            rest = &rest[1..];
        } else if !point.is_empty() && rest.starts_with(point) {
            points += 1;
            decimal.push('.');
            rest = &rest[point.len()..];
        } else if !group.is_empty()
            && points == 0
            && rest.starts_with(group)
            && decimal.ends_with(|c: char| c.is_ascii_digit())
            && rest[group.len()..].starts_with(|c: char| c.is_ascii_digit())
        {
            rest = &rest[group.len()..];
        } else {
            return None;
        }
    }
    if points > 1 || !decimal.bytes().any(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if let Some(exponent) = exponent {
        let unsigned = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        decimal.push('e');
        decimal.push_str(exponent);
    }
    let value: f64 = decimal.parse().ok()?;
    Some(if negated { -value } else { sign * value })
}

/// The number to convert: a blank is 0, TRUE is -1 and FALSE 0, and text is [`host_number`]; text
/// that reads past binary64 is #NUM! (measured: `"1E400"` is #NUM! even at full precision, where a
/// quotient past binary64 would round to 0), as converting it to a Double fails. A number is taken
/// as it is, Excel's number past the largest too, which [`rounded`] and [`given_back`] then meet as
/// any amount beyond binary64.
fn amount(site: &Site<'_>, value: &CalcValue) -> Step<f64> {
    match value.core_ref() {
        CoreRef::Number(number) => Ok(number),
        CoreRef::Logical(logical) => Ok(if logical { -1.0 } else { 0.0 }),
        CoreRef::Empty | CoreRef::Missing => Ok(0.0),
        CoreRef::Text(text) => match host_number(site, &text.to_string_lossy()) {
            Some(number) if number.is_finite() => Ok(number),
            Some(_) => Err(Exit::Error(WorksheetErrorCode::Num)),
            None => value_error(),
        },
        _ => value_error(),
    }
}

/// full_precision: absent, blank and zero are FALSE; any other number is TRUE, and text is
/// `TRUE` or `FALSE` in any letter case or a number.
fn flag(site: &Site<'_>, value: &CalcValue) -> Step<bool> {
    match value.core_ref() {
        CoreRef::Logical(logical) => Ok(logical),
        CoreRef::Number(number) => Ok(number != 0.0),
        CoreRef::Empty | CoreRef::Missing => Ok(false),
        CoreRef::Text(text) => {
            let text = text.to_string_lossy();
            if text.eq_ignore_ascii_case("TRUE") {
                Ok(true)
            } else if text.eq_ignore_ascii_case("FALSE") {
                Ok(false)
            } else {
                match host_number(site, &text) {
                    Some(number) => Ok(number != 0.0),
                    None => value_error(),
                }
            }
        }
        _ => value_error(),
    }
}

/// triangulation_precision, when given: a number or numeric text, rounded to an integer with
/// halves to even; below 3 is #VALUE!, and past 16 bits #NUM!. A logical or a blank cell is #VALUE!.
fn places(site: &Site<'_>, value: &CalcValue) -> Step<Option<i32>> {
    let number = match value.core_ref() {
        CoreRef::Missing => return Ok(None),
        CoreRef::Number(number) => number,
        CoreRef::Text(text) => match host_number(site, &text.to_string_lossy()) {
            Some(number) => number,
            None => return value_error(),
        },
        _ => return value_error(),
    };
    let nearest = number.round_ties_even();
    if !(-32768.0..=32767.0).contains(&nearest) {
        return Err(Exit::Error(WorksheetErrorCode::Num));
    }
    if nearest < 3.0 {
        return value_error();
    }
    Ok(Some(nearest as i32))
}

fn convert(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    if !(3..=5).contains(&arguments.len()) {
        return value_error();
    }
    let number = single(site, arguments, 0, services)?;
    let source = single(site, arguments, 1, services)?;
    let target = single(site, arguments, 2, services)?;
    let full = match arguments.get(3).filter(|value| !value.is_missing()) {
        Some(_) => flag(site, &single(site, arguments, 3, services)?)?,
        None => false,
    };
    let triangulation = match arguments.get(4).filter(|value| !value.is_missing()) {
        Some(_) => places(site, &single(site, arguments, 4, services)?)?,
        None => None,
    };
    let source_unit = unit(&source)?;
    let target_unit = unit(&target)?;
    let (_, source_rate, _) = UNITS[source_unit];
    let (_, target_rate, target_places) = UNITS[target_unit];
    let (from_euro, to_euro) = (source_unit == EURO, target_unit == EURO);
    let number = amount(site, &number)?;
    site.binary64()?;
    if source_unit == target_unit {
        return given_back(site, number);
    }
    let mut euro = number;
    if !from_euro {
        euro = rounded(site, number / source_rate, QUOTIENT_PLACES)?;
        if let Some(places) = triangulation {
            euro = rounded(site, euro, f64::from(places))?;
        }
    }
    let converted = if to_euro { euro } else { euro * target_rate };
    if full {
        return given_back(site, converted);
    }
    given_back(site, rounded(site, converted, f64::from(target_places))?)
}

/// The add-in's rounding of an amount to `places`: a rounded amount beyond binary64 is 0
/// (measured both for number / rate and for the target amount). That holds for the decimal the
/// rounding reaches as much as for an amount already beyond binary64: DBL_MAX keeps 15 digits as
/// 1.79769313486232E+308, which lies past DBL_MAX, so it rounds to 0 as an overflowed amount does.
fn rounded(site: &Site<'_>, amount: f64, places: f64) -> Step<f64> {
    let rounded = if amount.is_finite() {
        nearest_digits(site, amount, places)?
    } else {
        amount
    };
    Ok(if rounded.is_finite() { rounded } else { 0.0 })
}

/// The add-in's result as Excel takes it back: every result returns by the one route, the same
/// unit's number unchanged as much as a converted amount, so a subnormal is kept as it is (as the
/// same unit's number is) and an amount beyond binary64 is #NUM!.
fn given_back(site: &Site<'_>, amount: f64) -> Step<CalcValue> {
    kit::out_with_subnormal(site, Ok(amount))
}

fn euroconvert(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(EUROCONVERT, services);
    Site::finish(convert(&site, arguments, services))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The measured host's readings (Excel 16.0.20527 with EUROTOOL.XLAM, en-ZA host with decimal
    // `.`, group space and currency `R`; calc-host's euroconvert literals).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reads_number_text_with_the_measured_host_settings() {
        let host = format_profile(LocaleId::CurrentExcelHost);
        let read = |text: &str| read_number(text, &host);
        assert_eq!(read(" 1 000.5 "), Some(1000.5));
        assert_eq!(read("1-"), Some(-1.0));
        assert_eq!(read("(5)"), Some(-5.0));
        assert_eq!(read("R5"), Some(5.0));
        assert_eq!(read("2D3"), Some(2000.0));
        assert_eq!(read("&HFFFF"), Some(65535.0));
        assert_eq!(read("-R5"), Some(-5.0));
        assert_eq!(read("R-5"), Some(-5.0));
        assert_eq!(read("R5-"), Some(-5.0));
        assert_eq!(read("+R5"), Some(5.0));
        assert_eq!(read("(R5)"), Some(-5.0));
        for unread in [
            "1,5", "$5", "5%", "1e", "1 e 3", "--1", "(-5)", "-(5)", "1.2.3", "1.2 3", "-R-5",
            "(-R5)",
        ] {
            assert_eq!(read(unread), None, "{unread}");
        }
    }

    // Best effort for an unmeasured locale: the same grammar over its own settings.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reads_number_text_with_another_locale_settings() {
        let host = format_profile(LocaleId::DeDe);
        let read = |text: &str| read_number(text, &host);
        assert_eq!(
            read(&format!(
                "1{}000{}5",
                host.thousands_separator, host.decimal_separator
            )),
            Some(1000.5)
        );
        assert_eq!(
            read(&format!(
                "2{}5 {}",
                host.decimal_separator, host.currency_symbol
            )),
            Some(2.5)
        );
        assert_eq!(
            read(&format!(
                "2{}5 {}-",
                host.decimal_separator, host.currency_symbol
            )),
            Some(-2.5)
        );
        assert_eq!(read(&format!("{}5", host.currency_symbol)), None);
    }
}
