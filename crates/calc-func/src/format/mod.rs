//! The number-format engine that TEXT, FIXED and DOLLAR render with, ported from OxFml
//! (crates/oxfml_core/src/format/ at 15daac5: engine.rs, number.rs, general.rs, datetime.rs and
//! locale_tables.rs) and adapted to what Excel 16.0.20430 gave on this machine (Windows locale
//! en-ZA with `.` as the decimal separator and a space as the group separator), read ad hoc
//! through COM for about 70 TEXT, FIXED and DOLLAR calls:
//!
//! - A format code reads the locale's own separators: the decimal separator is the decimal
//!   point, and the group separator groups digits between digit placeholders and divides by 1000
//!   when it follows the last one. Any other character, a `,` under en-ZA included, is a literal
//!   written where it stands (`TEXT(1234567.891,"#,##0")` is `1234,568`).
//! - Digits use the shared15-significant-digit conversion (whose remaining midpoint
//!   departures are counted under dc-b1l.25), then round a half away
//!   from zero, to the places the code shows; a negative number whose rounding is zero shows no
//!   minus sign; DOLLAR retains the negative sign when its decimal places are non-negative.
//! - Sections: one for every number; two for the non-negative and the negative numbers (the
//!   second without a minus sign); three adding zero; a fourth for text; a condition in brackets
//!   chooses its section. Colors in brackets are dropped; locale tags select date names; `[$R-1C09]` writes `R`.
//! - `General` writes at most 11 characters besides the sign, switching to `d.ddddE+xx` for a
//!   number too large or too small for that.
//! - Dates and times (y, m, d, h, s, AM/PM, elapsed [h], [m], [s]) through [`datetime`]; a negative
//!   number under a date code is #VALUE!.
//!
//! A fraction (`?/?`, `??/16`, `# ?/?`, `# ??/??`) renders as [`FractionLayout`] says. A literal
//! inside the decimal places and letters that are format tokens elsewhere (`B`, `e`, `g`, `A/P`)
//! are not modelled and refuse the call. Under a host whose group separator is a space (en-ZA) a
//! fraction with an integer part is #VALUE!, as Excel gave it.

pub(crate) mod cell_info;
mod code_check;
mod datetime;
mod names;
mod numerals;
mod tagged_hijri_names;
mod tagged_names;
mod um_al_qura;

use self::numerals::NumberingStyle;
use crate::decimal::{Direction, ExactDecimal};
use crate::locale::{
    CurrencyNegativePattern, CurrencyPlacement, CurrencySpacing, DateSystem, FormatProfile,
    LocaleId,
};

/// Why a value has no text under a code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// Excel gives #VALUE!.
    Value,
    /// Excel's text is not modelled.
    NotModelled,
}

type Rendered = Result<String, Failure>;

pub(crate) const TEXT_OUTPUT_LIMIT: usize = 255;

/// The host profiles measured by the scalar formatting questions.
fn measured_host(profile: &FormatProfile) -> bool {
    matches!(profile.id, LocaleId::EnZa | LocaleId::CurrentExcelHost)
}

/// A literal atom exactly naming the measured currency ignores ASCII case.
/// Quoted longer words stay literal; unquoted characters arrive one at a time.
fn currency_literal<'a>(profile: &FormatProfile, text: &'a str) -> &'a str {
    if measured_host(profile) && profile.currency_symbol == "R" && text.eq_ignore_ascii_case("R") {
        profile.currency_symbol
    } else {
        text
    }
}

/// Whether `rest` starts with a weekday token (`aaa`, `AAAA`): three or more of one letter `c`.
fn weekday_run(rest: &str, c: char) -> bool {
    rest.chars().take_while(|&x| x == c).count() >= 3
}

/// The AM or PM designator of a locale.
pub(crate) fn designator(profile: &FormatProfile, am: bool) -> &'static str {
    let lower = matches!(profile.id, LocaleId::EnZa | LocaleId::CurrentExcelHost);
    match (am, lower) {
        (true, true) => "am",
        (false, true) => "pm",
        (true, false) => "AM",
        (false, false) => "PM",
    }
}

// --- digits -------------------------------------------------------------------------------------

/// An integer format code uses only zero placeholders, literal digits and an
/// optional literal minus sign; none of these reads the locale.
pub(crate) fn integer_code(code: &str) -> bool {
    let digits = code.strip_prefix('-').unwrap_or(code);
    !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit())
}

/// Integer placeholders and literal punctuation whose meaning is established
/// by the supplied decimal and grouping separators.
pub(crate) fn literal_integer_code(code: &str, decimal: &str, group: &str) -> bool {
    let mut digit = false;
    for c in code.chars() {
        if c.is_ascii_digit() {
            digit = true;
        } else if !matches!(c, '-' | ',') || decimal.contains(c) || group.contains(c) {
            return false;
        }
    }
    digit
}

/// A code whose decimal token is `.` and whose group token is `,` or the space: Excel reads both
/// the same way, the group token taking the comma's roles (grouping, scaling, one literal per run).
fn dot_comma_code(profile: &FormatProfile) -> bool {
    profile.format_code_decimal_token == "." && matches!(profile.format_code_group_token, "," | " ")
}

/// Numeric and literal comma formats that can render with the recorded separators alone.
pub(crate) fn active_comma_code(code: &str, profile: &FormatProfile) -> bool {
    dot_comma_code(profile)
        && code.contains(',')
        && sections(code).iter().all(|section| {
            let Ok(section) = strip_tokens(section) else {
                return false;
            };
            if section.locale_declared {
                return false;
            }
            match items(&section.code, profile) {
                Ok(tokens) => !tokens.iter().any(|item| matches!(item, Item::General | Item::TextPlaceholder)),
                Err(Failure::Value) => true,
                Err(Failure::NotModelled) => matches!(fraction_layout(&section.code, profile), Ok(Some(_)) | Err(Failure::Value)),
            }
        })
}

pub(crate) fn active_fraction_code(code: &str, profile: &FormatProfile) -> bool {
    dot_comma_code(profile)
        && code.contains('/')
        && sections(code).iter().all(|section| {
            strip_tokens(section).is_ok_and(|section| {
                !section.locale_declared
                    && matches!(fraction_layout(&section.code, profile), Ok(Some(_)) | Err(Failure::Value))
            })
        })
}

/// A quoted atom reads no format punctuation. A lower-case currency symbol may
/// be written using the host's currency spelling.
pub(crate) fn quoted_literal_code(code: &str) -> bool {
    code.strip_prefix('"')
        .and_then(|code| code.strip_suffix('"'))
        .is_some_and(|text| !text.contains('"') && text != "r")
}

/// A decimal code whose only tokens are digits, a literal sign and the known
/// decimal point. It reads no other locale facts.
pub(crate) fn plain_decimal_code(code: &str) -> bool {
    let code = code.strip_prefix('-').unwrap_or(code);
    let Some((whole, fraction)) = code.split_once('.') else {
        return false;
    };
    whole.bytes().all(|c| c.is_ascii_digit()) && fraction.bytes().all(|c| c.is_ascii_digit())
}

/// ASCII letter literals whose meaning does not read the recorded separators or
/// any date, era or AM/PM token.
pub(crate) fn plain_letter_literal_code(code: &str, decimal: &str, group: &str) -> bool {
    !code.is_empty()
        && code.chars().all(|c| {
            c.is_ascii_alphabetic()
                && !"ymdhsbegap".contains(c.to_ascii_lowercase())
                && !decimal.contains(c)
                && !group.contains(c)
        })
}

/// Plain codes with an invalid exponent marker. Excel 20527 controls cover
/// unquoted uppercase E and lowercase scientific-looking codes under several
/// explicit date-display locales; quoted and escaped markers are not included.
pub(crate) fn invalid_plain_exponent_code(code: &str) -> bool {
    if code.bytes().all(|c| c.is_ascii_alphabetic()) && code.contains('E') {
        return !code.eq_ignore_ascii_case("general");
    }
    let code = code.strip_prefix('-').or_else(|| code.strip_prefix('+')).unwrap_or(code);
    let Some((position, marker)) = code.char_indices().find(|(_, c)| matches!(c, 'e' | 'E')) else {
        return false;
    };
    let mantissa = &code[..position];
    let exponent = &code[position + 1..];
    if marker == 'E' && (exponent.starts_with('+') || exponent.starts_with('-')) {
        return false;
    }
    let exponent = exponent.strip_prefix('+').or_else(|| exponent.strip_prefix('-')).unwrap_or(exponent);
    !mantissa.is_empty()
        && !exponent.is_empty()
        && mantissa.bytes().all(|c| c.is_ascii_digit())
        && exponent.bytes().all(|c| c.is_ascii_digit())
}

/// Letter-only date/time codes with a standard date or time token and no
/// punctuation whose interpretation might require the rest of the locale.
pub(crate) fn plain_datetime_code(code: &str, decimal: &str, group: &str) -> bool {
    code.chars().all(|c| {
        (c.is_ascii_alphabetic() || c == ' ')
            && !decimal.contains(c)
            && !group.contains(c)
    }) && code.chars().any(|c| "ymdhs".contains(c.to_ascii_lowercase()))
        && matches!(
            datetime::classify_datetime_format(code, '.'),
            datetime::DateTimeFormat::DateTime | datetime::DateTimeFormat::NamedDateTime
        )
}

/// A scientific code with literal digits instead of mantissa placeholders.
fn literal_scientific_parts(code: &str) -> Option<(&str, bool, &str)> {
    let (mantissa, exponent) = code.split_once('E')?;
    let digits = mantissa.strip_prefix('-').unwrap_or(mantissa);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.is_empty()
        || !whole.bytes().all(|c| (b'1'..=b'9').contains(&c))
        || !fraction.bytes().all(|c| c.is_ascii_digit())
        || (digits.contains('.') && fraction.is_empty())
    {
        return None;
    }
    let (plus, exponent) = match exponent.as_bytes().first()? {
        b'+' => (true, &exponent[1..]),
        b'-' => (false, &exponent[1..]),
        _ => return None,
    };
    if exponent.is_empty() || !exponent.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((mantissa, plus, exponent))
}

pub(crate) fn literal_scientific_code(code: &str) -> bool {
    literal_scientific_parts(code)
        .is_some_and(|(mantissa, _, exponent)| !mantissa.contains('.') && exponent.contains('0'))
}

/// Decimal mantissas are literal when their point is the recorded decimal token.
pub(crate) fn literal_scientific_decimal_code(code: &str) -> bool {
    literal_scientific_parts(code).is_some_and(|(mantissa, _, _)| mantissa.contains('.'))
}

/// Scientific codes that need only the recorded numeric punctuation.
pub(crate) fn plain_scientific_code(code: &str) -> bool {
    let code = code.strip_prefix('-').unwrap_or(code).trim_end_matches('%');
    let Some((mantissa, exponent)) = code.split_once('E') else {
        return false;
    };
    let Some(exponent) = exponent.strip_prefix(['+', '-']) else {
        return false;
    };
    let digit = |c: u8| c.is_ascii_digit() || matches!(c, b'#' | b'?');
    !mantissa.is_empty()
        && mantissa.bytes().all(|c| digit(c) || c == b'.')
        && !exponent.is_empty()
        && exponent.bytes().all(digit)
}

/// Excel 16.0.20527: zero placeholders in a decimal mantissa hold the
/// significant digits; the exponent moves past them. With no placeholders,
/// rounding to zero significant places carries if the leading digit is at
/// least five. Literal digits in the exponent stay in place while its zero
/// placeholders hold the exponent.
fn literal_scientific(profile: &FormatProfile, value: f64, code: &str) -> Rendered {
    let (mantissa, plus, pattern) = literal_scientific_parts(code).ok_or(Failure::NotModelled)?;
    let places = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.bytes().filter(|&c| c == b'0').count());
    let (exponent, digits) = literal_significand(value, places);
    let mut digits = digits.chars();
    let mantissa: String = mantissa
        .chars()
        .map(|c| if c == '0' { digits.next().expect("one digit per placeholder") } else { c })
        .collect();
    let items: Vec<Item> = pattern
        .chars()
        .map(|c| {
            if c == '0' {
                Item::Digit(c)
            } else {
                Item::Literal(c.to_string())
            }
        })
        .collect();
    let refs: Vec<&Item> = items.iter().collect();
    let whole = if exponent == 0 {
        String::new()
    } else {
        exponent.abs().to_string()
    };
    let shown = integer_part(profile, &whole, &refs, false, None)?;
    let sign = if exponent < 0 {
        "-"
    } else if plus {
        "+"
    } else {
        ""
    };
    Ok(format!(
        "{}{mantissa}E{sign}{shown}",
        if value < 0.0 { "-" } else { "" }
    ))
}

fn literal_significand(value: f64, places: usize) -> (i64, String) {
    if value == 0.0 {
        return (0, "0".repeat(places));
    }
    let decimal = fifteen(value.abs());
    let digits = decimal.coefficient.digits();
    let point = digits.len() as i64 + decimal.exponent as i64;
    if places > 0 {
        let (shown, carry) = significant(&decimal, places);
        (point + carry, shown)
    } else if digits.as_bytes()[0] >= b'5' {
        (point + 1, String::new())
    } else {
        (1, String::new())
    }
}

/// The magnitude of `x` rounded to 15 significant digits and then to `places` decimal places
/// (negative places round to tens, hundreds and so on), a half away from zero, as its integer
/// digits (no leading zero; empty for zero) and exactly `max(places, 0)` decimal digits.
pub(crate) fn digits(x: f64, places: i32) -> (String, String) {
    let first = fifteen(x.abs());
    let rounded = first.round_at(-places, Direction::Nearest).unwrap_or(first);
    split(&rounded, places.max(0) as usize)
}

/// FIXED/TEXT and concatenation share their first 15-digit conversion (`number_text::decimal`).
fn fifteen(x: f64) -> ExactDecimal {
    crate::number_text::decimal(x)
}

/// A decimal's integer digits (without leading zeros) and `places` decimal digits.
fn split(decimal: &ExactDecimal, places: usize) -> (String, String) {
    if decimal.coefficient.is_zero() {
        return (String::new(), "0".repeat(places));
    }
    let digits = decimal.coefficient.digits();
    let exponent = decimal.exponent;
    let (whole, fraction) = if exponent >= 0 {
        (
            format!("{digits}{}", "0".repeat(exponent as usize)),
            String::new(),
        )
    } else {
        let point = digits.len() as i64 + exponent as i64;
        if point <= 0 {
            (
                String::new(),
                format!("{}{digits}", "0".repeat((-point) as usize)),
            )
        } else {
            let point = point as usize;
            (digits[..point].to_owned(), digits[point..].to_owned())
        }
    };
    let whole = whole.trim_start_matches('0').to_owned();
    let mut fraction = fraction;
    fraction.truncate(places);
    while fraction.len() < places {
        fraction.push('0');
    }
    (whole, fraction)
}

fn grouped(whole: &str, separator: &str) -> String {
    if whole.len() <= 3 {
        return whole.to_owned();
    }
    let mut out = String::new();
    let first = whole.len() % 3;
    if first > 0 {
        out.push_str(&whole[..first]);
    }
    let mut at = first;
    while at < whole.len() {
        if !out.is_empty() {
            out.push_str(separator);
        }
        out.push_str(&whole[at..at + 3]);
        at += 3;
    }
    out
}

// --- FIXED and DOLLAR -----------------------------------------------------------------------------

/// FIXED: the number rounded to `places`, grouped unless `no_commas`.
/// A missing profile refuses only when the output would contain a locale separator.
pub(crate) fn fixed(
    profile: Option<&FormatProfile>,
    value: f64,
    places: i32,
    no_commas: bool,
) -> Rendered {
    fixed_with_separators(profile, None, value, places, no_commas)
}

/// A recorded decimal separator also suffices when no grouping is needed.
pub(crate) fn fixed_with_separators<'a>(
    profile: Option<&'a FormatProfile>,
    separators: Option<(&'a str, &'a str)>,
    value: f64,
    places: i32,
    no_commas: bool,
) -> Rendered {
    let decimal_separator = if places > 0 {
        Some(
            profile
                .map(|p| p.decimal_separator)
                .or_else(|| separators.map(|s| s.0))
                .ok_or(Failure::NotModelled)?,
        )
    } else {
        None
    };
    let (whole, fraction) = digits(value, places);
    let negative = value < 0.0 && (whole.chars().chain(fraction.chars()).any(|c| c != '0'));
    let whole = if whole.is_empty() {
        "0".to_owned()
    } else {
        whole
    };
    let whole = if no_commas || whole.len() <= 3 {
        whole
    } else {
        grouped(
            &whole,
            profile.ok_or(Failure::NotModelled)?.thousands_separator,
        )
    };
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&whole);
    if let Some(separator) = decimal_separator {
        out.push_str(separator);
        out.push_str(&fraction);
    }
    Ok(out)
}

/// DOLLAR: the number in the locale's currency format, rounded to `places`. `negative_places`
/// says the places argument was below zero before truncation (-0.8 truncates to 0 places but,
/// as for -1, a negative value that rounds to zero shows no minus: Excel 20527, en-ZA).
pub(crate) fn dollar(
    profile: &FormatProfile,
    value: f64,
    places: i32,
    negative_places: bool,
) -> Rendered {
    let magnitude = fixed(Some(profile), value.abs(), places, false)?;
    let spacing = match profile.currency_spacing {
        CurrencySpacing::None => "",
        CurrencySpacing::Space => " ",
        CurrencySpacing::NarrowNoBreakSpace => "\u{202F}",
    };
    let symbol = profile.currency_symbol;
    let body = match profile.currency_placement {
        CurrencyPlacement::Before => format!("{symbol}{spacing}{magnitude}"),
        CurrencyPlacement::After => format!("{magnitude}{spacing}{symbol}"),
    };
    let negative =
        value < 0.0
            && (!negative_places || magnitude.chars().any(|c| c.is_ascii_digit() && c != '0'));
    if !negative {
        return Ok(body);
    }
    Ok(match profile.currency_negative_pattern {
        CurrencyNegativePattern::LeadingMinus | CurrencyNegativePattern::MinusBeforeSymbol => {
            format!("-{body}")
        }
        CurrencyNegativePattern::TrailingMinus => format!("{body}-"),
        CurrencyNegativePattern::Parentheses => format!("({body})"),
    })
}

// --- General --------------------------------------------------------------------------------------

/// The General format's text: at most 11 characters besides the sign, as a cell of Excel's
/// standard column width shows a number. Public as [`crate::general_format`] for an app that
/// shows a value as a cell would.
pub fn general(profile: &FormatProfile, value: f64) -> String {
    const WIDTH: i64 = 11;
    if !value.is_finite() {
        if !value.is_nan() {
            return "#NUM!".to_owned();
        }
        // Excel 16.0.20527 (dc-j9k.57): qualified exponent-field-2047 overflow numbers use the
        // same Q0.64 15-digit conversion and 11-character General scientific layout as finite
        // numbers, without a minus sign (since NaN < 0 is false).
        let first = crate::number_text::overflow_decimal(value);
        let length = first.coefficient.digits().len() as i64;
        let point = length + first.exponent as i64;
        let mut exponent = point - 1;
        let exponent_width = if exponent.abs() >= 100 { 3 } else { 2 };
        let places = WIDTH - 2 - 2 - exponent_width;
        let (mantissa, carry) = significant(&first, places as usize + 1);
        exponent += carry;
        let (head, tail) = mantissa.split_at(1);
        let tail = tail.trim_end_matches('0');
        let mut out = head.to_owned();
        if !tail.is_empty() {
            out.push_str(profile.decimal_separator);
            out.push_str(tail);
        }
        out.push_str(&format!(
            "E{}{:02}",
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        ));
        return out;
    }
    if value == 0.0 || value.is_subnormal() {
        return "0".to_owned();
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let magnitude = value.abs();
    let first = fifteen(magnitude);
    let length = first.coefficient.digits().len() as i64;
    // The value is 0.d1d2... * 10^point. Below 1e-4 (point <= -4), Excel keeps fixed notation
    // only when all trimmed significant digits fit within the 11-character unsigned width
    // (dc-iuwct.48: 56/56 frozen Touchstone predictions on Excel 16.0.20527.20196).
    let point = length + first.exponent as i64;
    let trimmed = first.coefficient.digits().trim_end_matches('0').len() as i64;
    let fixed_fits = point <= WIDTH && (point >= -3 || 2 - point + trimmed <= WIDTH);
    if fixed_fits {
        let places = if point >= WIDTH {
            0
        } else {
            WIDTH - point.max(1) - 1
        };
        let (whole, fraction) = digits(magnitude, places as i32);
        let fraction = fraction.trim_end_matches('0');
        let whole = if whole.is_empty() {
            "0".to_owned()
        } else {
            whole
        };
        if whole.len() as i64 <= WIDTH && (whole != "0" || !fraction.is_empty()) {
            let mut out = format!("{sign}{whole}");
            if !fraction.is_empty() {
                out.push_str(profile.decimal_separator);
                out.push_str(fraction);
            }
            return out;
        }
    }
    // Scientific: d.dddddE+xx, the mantissa's places filling what the exponent leaves.
    let mut exponent = point - 1;
    let exponent_width = if exponent.abs() >= 100 { 3 } else { 2 };
    let places = WIDTH - 2 - 2 - exponent_width;
    let (mantissa, carry) = significant(&first, places as usize + 1);
    exponent += carry;
    let (head, tail) = mantissa.split_at(1);
    let tail = tail.trim_end_matches('0');
    let mut out = format!("{sign}{head}");
    if !tail.is_empty() {
        out.push_str(profile.decimal_separator);
        out.push_str(tail);
    }
    out.push_str(&format!(
        "E{}{:02}",
        if exponent < 0 { '-' } else { '+' },
        exponent.abs()
    ));
    out
}

/// The first `count` significant digits of a non-zero decimal, rounded a half away from zero, and
/// 1 when the rounding carried into a new leading digit (the digits are then 1 and zeros).
fn significant(decimal: &ExactDecimal, count: usize) -> (String, i64) {
    let digits = decimal.coefficient.digits();
    if digits.len() <= count {
        return (format!("{digits}{}", "0".repeat(count - digits.len())), 0);
    }
    let dropped = (digits.len() - count) as i32;
    let rounded = decimal
        .round_at(decimal.exponent + dropped, Direction::Nearest)
        .expect("digits below the position");
    let out = rounded.coefficient.digits();
    if out.len() > count {
        (out[..count].to_owned(), 1)
    } else {
        (out, 0)
    }
}

// --- format codes ---------------------------------------------------------------------------------

/// Whether a section is a text section: an `@` outside quotes and escapes, and no digit placeholder.
fn is_text_section(section: &str) -> bool {
    let (mut quoted, mut escaped, mut at_sign, mut digit) = (false, false, false, false);
    for ch in section.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' | '_' | '*' if !quoted => escaped = true,
            '"' => quoted = !quoted,
            '@' if !quoted => at_sign = true,
            '0' | '#' | '?' if !quoted => digit = true,
            _ => {}
        }
    }
    at_sign && !digit
}

/// Whether a section has an `@` outside quotes, escapes, `_x` and `*x` (Excel 16.0.20625:
/// TEXT("a", "\"@\"") and TEXT("a", " *@") are "a", the text as it is).
fn has_text_placeholder(section: &str) -> bool {
    let (mut quoted, mut escaped) = (false, false);
    section.chars().any(|ch| {
        if escaped {
            escaped = false;
            return false;
        }
        match ch {
            '\\' | '_' | '*' if !quoted => escaped = true,
            '"' => quoted = !quoted,
            '@' if !quoted => return true,
            _ => {}
        }
        false
    })
}

/// The text a section of literals alone writes: quoted text, escaped characters, a space for
/// `_x`, nothing for `*x`, and one space for a run of spaces.
fn literal_section(section: &str) -> String {
    let chars: Vec<char> = section.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    while let Some(&ch) = chars.get(at) {
        match ch {
            '"' => {
                let close = chars[at + 1..].iter().position(|&c| c == '"').map_or(chars.len(), |p| at + 1 + p);
                out.extend(&chars[at + 1..close]);
                at = close + 1;
            }
            '\\' => {
                out.extend(chars.get(at + 1));
                at += 2;
            }
            '_' => {
                out.push(' ');
                at += 2;
            }
            '*' => at += 2,
            ' ' => {
                out.push(' ');
                while chars.get(at) == Some(&' ') {
                    at += 1;
                }
            }
            _ => {
                out.push(ch);
                at += 1;
            }
        }
    }
    out
}

/// `code` with each run of group separators outside quotes, escapes, `_x` and `*x` written as one token.
fn collapse_group_runs(code: &str, group: char) -> String {
    let (mut quoted, mut escaped, mut after_group) = (false, false, false);
    let mut out = String::with_capacity(code.len());
    for ch in code.chars() {
        let is_group = !quoted && !escaped && ch == group;
        if is_group && after_group {
            continue;
        }
        if escaped {
            escaped = false;
        } else if ch == '"' {
            quoted = !quoted;
        } else if !quoted && matches!(ch, '\\' | '_' | '*') {
            escaped = true;
        }
        after_group = is_group;
        out.push(ch);
    }
    out
}

/// The sections of a code, split at `;` outside quotes and escapes.
fn sections(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut escaped) = (false, false);
    for ch in code.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            // `_` and `*` take the next character too (Excel 16.0.20625: "Y_;" is one section).
            '\\' | '_' | '*' if !quoted => {
                current.push(ch);
                escaped = true;
            }
            '"' => {
                current.push(ch);
                quoted = !quoted;
            }
            ';' if !quoted => out.push(std::mem::take(&mut current)),
            _ => current.push(ch),
        }
    }
    out.push(current);
    out
}

/// A format code's sections, split at `;` outside quotes and escapes.
pub fn format_sections(code: &str) -> Vec<String> {
    sections(code)
}

/// A bracketed token at the start of `text`: its inside and the rest.
fn bracket(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix('[')?;
    let close = rest.find(']')?;
    Some((&rest[..close], &rest[close + 1..]))
}

fn is_condition(token: &str) -> bool {
    token.starts_with(['<', '>', '='])
}

fn is_elapsed(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    !lower.is_empty()
        && lower.chars().all(|c| matches!(c, 'h' | 'm' | 's'))
        && lower.chars().all(|c| Some(c) == lower.chars().next())
}

fn condition_holds(token: &str, value: f64) -> Option<bool> {
    let (op, rest) = ["<=", ">=", "<>", "<", ">", "="]
        .iter()
        .find_map(|op| token.strip_prefix(op).map(|rest| (*op, rest)))?;
    let threshold: f64 = rest.trim().parse().ok()?;
    Some(match op {
        "<" => value < threshold,
        "<=" => value <= threshold,
        ">" => value > threshold,
        ">=" => value >= threshold,
        "=" => value == threshold,
        _ => value != threshold,
    })
}

/// The leading condition of a section, if it has one.
fn condition_of(section: &str) -> Option<String> {
    let mut rest = section;
    while let Some((token, after)) = bracket(rest) {
        if is_condition(token) {
            return Some(token.to_owned());
        }
        rest = after;
    }
    None
}

/// Apply the digit set to a field generated by the number or date renderer.
fn append_decimal_digits(out: &mut String, field: &str, digits: Option<&str>) {
    if digits.is_some() {
        out.extend(field.chars().map(|character| decimal_digit(character, digits)));
    } else {
        out.push_str(field);
    }
}

fn decimal_digit(character: char, digits: Option<&str>) -> char {
    if let Some(digits) = digits && character.is_ascii_digit() {
        let index = usize::from(character as u8 - b'0');
        digits.chars().nth(index).expect("ten decimal digits")
    } else {
        character
    }
}

/// A section with its bracketed tokens resolved: colors dropped, locale recorded for names, a currency tag
/// `[$sym-xxxx]` written as its symbol (quoted), conditions dropped, elapsed-time tokens kept.
/// The locale tag's LCID (`[$-407]`), when it is written as one, travels with its locale: names
/// under a tag are measured per LCID (names.rs).
struct Stripped {
    code: String,
    name_locale: Option<crate::locale::LocaleId>,
    name_lcid: Option<u16>,
    locale_declared: bool,
    packed_calendar: Option<u8>,
    locale_position: Option<usize>,
    numbering: Option<NumberingStyle>,
}

fn strip_tokens(section: &str) -> Result<Stripped, Failure> {
    let mut out = String::new();
    let mut name_locale = None;
    let mut name_lcid = None;
    let mut locale_declared = false;
    let mut currency_tag_seen = false;
    let mut elapsed_seen = false;
    let mut packed_calendar = None;
    let mut locale_position = None;
    let mut numbering = None;
    let mut chars = section.chars().peekable();
    let (mut quoted, mut escaped) = (false, false);
    while let Some(ch) = chars.next() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' => {
                out.push(ch);
                escaped = true;
            }
            '"' => {
                out.push(ch);
                quoted = !quoted;
            }
            '[' if !quoted => {
                let mut token = String::new();
                for next in chars.by_ref() {
                    if next == ']' {
                        break;
                    }
                    token.push(next);
                }
                if is_elapsed(&token) {
                    if elapsed_seen {
                        return Err(Failure::Value);
                    }
                    elapsed_seen = true;
                    out.push('[');
                    out.push_str(&token);
                    out.push(']');
                } else if let Some(body) = token.strip_prefix('$') {
                    if currency_tag_seen {
                        return Err(Failure::Value);
                    }
                    currency_tag_seen = true;
                    let (symbol, locale) = body.split_once('-').unwrap_or((body, ""));
                    if !locale.is_empty() {
                        locale_declared = true;
                        locale_position = Some(out.chars().count());
                        use crate::locale::LocaleId;
                        // The packed locale tag carries the calendar in the third byte
                        // and the name locale in its low word.
                        let locale_value = u32::from_str_radix(locale, 16).ok();
                        numbering = locale_value.and_then(NumberingStyle::from_locale);
                        let packed_locale = locale_value
                            .filter(|value| matches!((value >> 16) & 0xff, 1..=7 | 9..=13 | 16 | 21 | 23));
                        let default_calendar = locale_value
                            .filter(|value| value >> 24 != 0 && (value >> 16) & 0xff == 0);
                        packed_calendar = packed_locale.map(|value| (value >> 16) as u8);
                        name_lcid = packed_locale.or(default_calendar)
                            .map(|value| value as u16)
                            .or_else(|| u16::from_str_radix(locale, 16).ok())
                            .or_else(|| {
                                tagged_names::BY_TAG
                                    .iter()
                                    .find(|(tag, _)| tag.eq_ignore_ascii_case(locale))
                                    .map(|&(_, lcid)| lcid)
                            });
                        name_locale = name_lcid
                            .and_then(LocaleId::from_excel_lcid)
                            .or_else(|| LocaleId::from_bcp47_language_tag(locale));
                    }
                    if !symbol.is_empty() {
                        out.push('"');
                        out.push_str(symbol);
                        out.push('"');
                    }
                } else if is_condition(&token) || token.chars().all(|c| c.is_ascii_alphanumeric()) {
                    // A color ([Red], [Color10]) or a condition.
                } else {
                    return Err(Failure::NotModelled);
                }
            }
            _ => out.push(ch),
        }
    }
    Ok(Stripped { code: out, name_locale, name_lcid, locale_declared, packed_calendar, locale_position, numbering })
}

/// Each section, even an inactive one, allows one currency or locale tag and one elapsed field.
pub(crate) fn has_repeated_format_tag(code: &str) -> bool {
    code.match_indices('[').nth(1).is_some()
        && sections(code).iter().any(|section| matches!(strip_tokens(section), Err(Failure::Value)))
}

/// The section a number is rendered with, and whether that section shows the number's sign
/// itself (so its magnitude is rendered).
fn choose(sections: &[String], value: f64) -> Result<(String, bool), Failure> {
    let (index, magnitude) = choose_index(sections, value)?;
    Ok((sections[index].clone(), magnitude))
}

/// [`choose`] as the section's index in `sections`.
fn choose_index(sections: &[String], value: f64) -> Result<(usize, bool), Failure> {
    // A second section that is the text section (`# ?/?;@`) leaves one section for every number
    // (Excel 16.0.20430 shows -0.5 as `- 1/2` under `# ?/?;@`).
    // So does a third (Excel 16.0.20625: TEXT(0, ";;@") is empty, the first section's).
    let count = match sections {
        [_, second] if is_text_section(second) => 1,
        [_, _, third] if is_text_section(third) => 2,
        _ => sections.len(),
    };
    let numeric = count.min(3);
    if sections[..numeric].iter().any(|s| condition_of(s).is_some()) {
        let mut fallback = None;
        for (index, section) in sections[..numeric].iter().enumerate() {
            match condition_of(section) {
                Some(token) => {
                    if condition_holds(&token, value).ok_or(Failure::NotModelled)? {
                        return Ok((index, false));
                    }
                }
                None => {
                    if fallback.is_none() {
                        fallback = Some(index);
                    }
                }
            }
        }
        return fallback.map(|i| (i, false)).ok_or(Failure::NotModelled);
    }
    Ok(match numeric {
        1 => (0, false),
        2 => {
            if value < 0.0 {
                (1, true)
            } else {
                (0, false)
            }
        }
        _ => {
            if value > 0.0 && !crate::catalogue::excel_hi16_zero(value) {
                (0, false)
            } else if value < 0.0 {
                (1, true)
            } else {
                (2, false)
            }
        }
    })
}

/// One element of a numeric section.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    /// `0`, `#` or `?`.
    Digit(char),
    /// The locale's group separator.
    Group,
    /// The locale's decimal separator.
    Point,
    /// `E+`, `E-`, `e+` or `e-`.
    Exponent(bool),
    /// `%`.
    Percent,
    /// An active text placeholder, distinguished from a quoted or escaped `@`.
    TextPlaceholder,
    /// Unquoted `General` keyword within a section.
    General,
    /// An unquoted digit in a format that reads the active comma.
    LiteralDigit(char),
    Literal(String),
}

/// A section's items, with quoted text, escapes, `_x` (a space) and `*x` (nothing) resolved.
fn items(section: &str, profile: &FormatProfile) -> Result<Vec<Item>, Failure> {
    let decimal = profile.format_code_decimal_token;
    let group = profile.format_code_group_token;
    let active_comma = dot_comma_code(profile) && section.contains(group);
    let chars: Vec<char> = section.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    let mut exponent_literals = false;
    let mut calendar_with_commas = false;
    let literal = |out: &mut Vec<Item>, text: &str| {
        let text = currency_literal(profile, text);
        match out.last_mut() {
            Some(Item::Literal(existing)) => existing.push_str(text),
            _ => out.push(Item::Literal(text.to_owned())),
        }
    };
    while at < chars.len() {
        let ch = chars[at];
        let rest: String = chars[at..].iter().collect();
        match ch {
            '"' => {
                let close = chars[at + 1..]
                    .iter()
                    .position(|c| *c == '"')
                    .ok_or(Failure::NotModelled)?;
                let text: String = chars[at + 1..at + 1 + close].iter().collect();
                literal(&mut out, &text);
                at += close + 2;
            }
            '\\' => {
                let next = chars.get(at + 1).ok_or(Failure::NotModelled)?;
                let text = next.to_string();
                match out.last_mut() {
                    Some(Item::Literal(existing)) => existing.push_str(&text),
                    _ => out.push(Item::Literal(text)),
                }
                at += 2;
            }
            '_' => {
                literal(&mut out, " ");
                at += 2;
            }
            '*' => at += 2,
            '0' | '#' | '?' => {
                out.push(Item::Digit(ch));
                at += 1;
            }
            '1'..='9' if active_comma || exponent_literals || dot_comma_code(profile) => {
                out.push(Item::LiteralDigit(ch));
                at += 1;
            }
            'b' | 'B' if active_comma => {
                calendar_with_commas = true;
                at += 1;
            }
            '%' => {
                out.push(Item::Percent);
                at += 1;
            }
            '@' => {
                out.push(Item::TextPlaceholder);
                at += 1;
            }
            _ if rest
                .get(..7)
                .is_some_and(|head| head.eq_ignore_ascii_case("general")) =>
            {
                out.push(Item::General);
                at += 7;
            }
            // Excel 20527 en-ZA: a lowercase e exponent (`0.000e+00`, `0e-0`, `0.0e0`) is #VALUE!.
            'e' if (measured_host(profile) || dot_comma_code(profile))
                && chars.get(at + 1).is_some_and(|c| matches!(c, '+' | '-') || c.is_ascii_digit()) =>
            {
                return Err(Failure::Value);
            }
            'E' | 'e' if matches!(chars.get(at + 1), Some('+' | '-')) => {
                out.push(Item::Exponent(chars[at + 1] == '+'));
                exponent_literals = dot_comma_code(profile);
                at += 2;
            }
            _ if rest.starts_with(decimal) => {
                out.push(Item::Point);
                at += decimal.chars().count();
            }
            _ if !group.is_empty() && rest.starts_with(group) => {
                out.push(Item::Group);
                at += group.chars().count();
            }
            '/' => return Err(Failure::NotModelled),
            'E' if measured_host(profile) => return Err(Failure::Value),
            c if c.is_ascii_alphabetic() => {
                // A letter that is a token in some other format (dates, eras, A/P) is not modelled.
                if "ymdhsbegYMDHSBEG".contains(c)
                    || (matches!(c, 'a' | 'A') && (!measured_host(profile) || weekday_run(&rest, c)))
                {
                    return Err(Failure::NotModelled);
                }
                literal(&mut out, &c.to_string());
                at += 1;
            }
            c => {
                literal(&mut out, &c.to_string());
                at += 1;
            }
        }
    }
    if calendar_with_commas {
        return Err(if out.iter().any(|item| matches!(item, Item::Digit(_))) {
            Failure::Value
        } else {
            Failure::NotModelled
        });
    }
    Ok(out)
}

#[derive(Default)]
struct CommaLayout {
    grouping: bool,
    scale: i32,
}

fn comma_digit(item: &Item) -> bool {
    matches!(item, Item::Digit(_) | Item::LiteralDigit(_))
}

/// A run after a digit contributes grouping when it joins two integer digits,
/// or scaling at the end of the integer or mantissa. A run after a literal
/// writes one comma. Keep quoted or escaped digits as literal text.
fn resolve_commas(items: &mut Vec<Item>, group: &str) -> Result<CommaLayout, Failure> {
    let exponent = items.iter().position(|item| matches!(item, Item::Exponent(_)));
    let end = exponent.unwrap_or(items.len());
    let point = items[..end].iter().position(|item| *item == Item::Point).unwrap_or(end);
    let mut layout = CommaLayout::default();
    let mut out = Vec::with_capacity(items.len());
    let mut at = 0;
    while let Some(item) = items.get(at) {
        if *item != Item::Group {
            out.push(item.clone());
            at += 1;
            continue;
        }
        let start = at;
        while items.get(at) == Some(&Item::Group) {
            at += 1;
        }
        let before = start.checked_sub(1).map(|p| &items[p]);
        let after = items.get(at);
        if before.is_some_and(|item| comma_digit(item) || *item == Item::Point) {
            if start >= end {
                if after.is_some_and(comma_digit) {
                    return Err(Failure::Value);
                }
            } else if exponent.is_none() && !after.is_some_and(comma_digit) && {
                // A run not followed by a digit scales, unless a literal follows it with a digit
                // or a point somewhere after that literal; then it is dropped (Excel 16.0.20625
                // en-ZA, lane fxc2's separator labs, 67,000 of 67,000 rows: TEXT(1234567.891,
                // "1 .0") is 11234.6, "0 .a0" 1234567.a9, "0 ,0" 123456,8, ". .0" 1234..6,
                // ".0 a." 1234567.9a., ".0 a" 1234.6a, TEXT(-1, "13 a..Z") -13a1..Z).
                let rest = &items[at..end];
                !rest
                    .iter()
                    .position(|item| matches!(item, Item::Literal(_)))
                    .is_some_and(|literal| rest[literal + 1..].iter().any(|item| comma_digit(item) || *item == Item::Point))
            } {
                layout.scale += (at - start) as i32;
            } else if start < point && before.is_some_and(comma_digit) && after.is_some_and(comma_digit) {
                layout.grouping = true;
            }
        } else {
            out.push(Item::Literal(group.to_owned()));
        }
    }
    *items = out;
    Ok(layout)
}

fn scaled_magnitude(value: f64, items: &[Item], scale_groups: i32) -> f64 {
    let percents = items.iter().filter(|item| **item == Item::Percent).count() as i32;
    let magnitude = value.abs() * 100f64.powi(percents);
    if scale_groups > 0 {
        magnitude / 1000f64.powi(scale_groups)
    } else {
        magnitude
    }
}

/// Renders a number with a numeric section's items.
fn numeric(
    profile: &FormatProfile,
    value: f64,
    items: &[Item],
    show_minus: bool,
    comma: Option<CommaLayout>,
    decimal_digits: Option<&str>,
) -> Rendered {
    let exponent_at = items.iter().position(|i| matches!(i, Item::Exponent(_)));
    let active_exponent = exponent_at.filter(|_| dot_comma_code(profile));
    let scientific_tokens = active_exponent.is_some();
    let first = items[..active_exponent.unwrap_or(items.len())]
        .iter()
        .position(|i| matches!(i, Item::Digit(_)))
        .or(active_exponent)
        .ok_or(Failure::NotModelled)?;
    let last = items
        .iter()
        .rposition(|i| matches!(i, Item::Digit(_)))
        .unwrap_or(first);
    let mantissa_end = exponent_at.unwrap_or_else(|| {
        if comma.is_some() {
            items.iter().rposition(|item| comma_digit(item) || *item == Item::Point).unwrap_or(last) + 1
        } else {
            last + 1
        }
    });
    let point_at = items[..mantissa_end].iter().position(|i| *i == Item::Point);
    // Group separators right after the last mantissa placeholder divide by 1000 each.
    let mut scale_groups = comma.as_ref().map_or(0, |layout| layout.scale);
    let mut cursor = items[..mantissa_end]
        .iter()
        .rposition(|i| matches!(i, Item::Digit(_)))
        .map(|p| p + 1)
        .unwrap_or(mantissa_end);
    while items.get(cursor) == Some(&Item::Group) {
        scale_groups += 1;
        cursor += 1;
    }
    let scale_end = cursor;
    let mantissa_last = items[..mantissa_end]
        .iter()
        .rposition(|i| matches!(i, Item::Digit(_)))
        .unwrap_or(first);
    let integer_end = point_at.unwrap_or(if comma.is_some() { mantissa_end } else { mantissa_last + 1 });
    // A group separator beside a literal in the integer part (dc-b1l, Excel 16.0.20430 on
    // 2026-10-25, the catalogue oracle's dcuar_text rows): one that follows a literal and precedes
    // a placeholder is written as the separator's text, a literal (TEXT(5415485.8,"##- 0") is
    // 541548- 6); one that follows a placeholder and precedes a literal is dropped and groups
    // nothing (TEXT(843124.584,"0# ,0") is 84312,5). One between two placeholders groups.
    let separator = Item::Literal(profile.thousands_separator.to_owned());
    let integer_items: Vec<Item> = items[first..integer_end.max(first)]
        .iter()
        .enumerate()
        .filter_map(|(at, item)| {
            let all = &items[first..integer_end.max(first)];
            if *item != Item::Group {
                return Some(item.clone());
            }
            let before = at.checked_sub(1).map(|p| &all[p]);
            let after = all.get(at + 1);
            match (before, after) {
                (Some(Item::Literal(_)), Some(Item::Digit(_))) => Some(separator.clone()),
                (Some(Item::Digit(_)), Some(Item::Literal(_))) => None,
                _ => Some(Item::Group),
            }
        })
        .collect();
    let integer: Vec<&Item> = integer_items.iter().collect();
    let mut fraction_literals: Vec<(usize, String)> = Vec::new();
    let fraction: Vec<char> = match point_at {
        Some(p) => {
            let mut places = Vec::new();
            for item in &items[p + 1..mantissa_end] {
                match item {
                    Item::Digit(c) => places.push(*c),
                    Item::Group => {}
                    Item::Literal(text) => fraction_literals.push((places.len(), text.clone())),
                    Item::LiteralDigit(digit) => fraction_literals.push((places.len(), digit.to_string())),
                    // A second point is a literal (Excel 16.0.20625: TEXT(-1, ",..0") is -,1..0).
                    Item::Point | Item::Percent if scientific_tokens || dot_comma_code(profile) => {
                        fraction_literals.push((places.len(), literal_text(item, profile)?));
                    }
                    _ => return Err(Failure::NotModelled),
                }
            }
            places
        }
        None => Vec::new(),
    };
    // A literal among the decimal places stands after as many of them as precede it in the code
    // (Excel 16.0.20430, dc-uar: TEXT(1234567.891,"# ##0.0,0") is 1 234 567.8,9), whatever
    // the places write (Excel 16.0.20625: TEXT(1.25, ".a#") is 1.a3, TEXT(0, ".a?") is ".a ").
    let grouping = integer.iter().enumerate().any(|(at, i)| {
        **i == Item::Group
            && integer[at + 1..]
                .iter()
                .any(|j| matches!(j, Item::Digit(_)))
    });
    let prefix: String = items[..first]
        .iter()
        .map(|i| literal_text(i, profile))
        .collect::<Result<String, Failure>>()?;
    let suffix_from = match exponent_at {
        Some(e) if scientific_tokens => items[e + 1..].iter().rposition(comma_digit).map_or(e + 1, |i| e + i + 2),
        Some(_) => last + 1,
        None => scale_end.max(mantissa_end),
    };
    let suffix: String = items[suffix_from..]
        .iter()
        .map(|i| literal_text(i, profile))
        .collect::<Result<String, Failure>>()?;

    let scaled = if scientific_tokens { value.abs() } else { scaled_magnitude(value, items, scale_groups) };
    // A number the percent signs carry past the binary64 range has no digits: #VALUE! (Excel
    // 16.0.20625, sweep280 numbers/TEXT-panic.txt: TEXT(1E+307,"0%"), TEXT(1E+307,"#,##0%") and
    // TEXT(1.7976931348623157E+308,"0,,%") are #VALUE!, while TEXT(1E+307,"0.0E+00%") is
    // 1.0E+307%, its percent sign scaling nothing).
    if !scaled.is_finite() {
        return Err(Failure::Value);
    }
    let comma_grouping = comma.is_some_and(|layout| layout.grouping);
    let places = fraction.len() as i32;

    let (body, nonzero) = match exponent_at {
        Some(e) => scientific(
            profile,
            value,
            scaled,
            &integer,
            point_at.map(|_| (fraction.as_slice(), fraction_literals.as_slice())),
            &items[e..suffix_from],
            comma_grouping,
            decimal_digits,
        )?,
        None => {
            let (whole, frac) = digits(scaled, places);
            let nonzero = whole.chars().chain(frac.chars()).any(|c| c != '0');
            let whole_text = if comma_grouping {
                comma_grouped_integer_part(profile, &whole, &integer, decimal_digits)?
            } else {
                integer_part(profile, &whole, &integer, grouping, decimal_digits)?
            };
            let mut body = whole_text;
            if point_at.is_some() {
                body.push_str(profile.decimal_separator);
                let shown = decimal_places(&frac, &fraction);
                let mut start = 0;
                for (after, literal) in &fraction_literals {
                    let end = (*after).min(shown.len());
                    append_decimal_digits(&mut body, &shown[start..end].concat(), decimal_digits);
                    body.push_str(literal);
                    start = end;
                }
                append_decimal_digits(&mut body, &shown[start..].concat(), decimal_digits);
            }
            (body, nonzero)
        }
    };
    let minus = if show_minus && value < 0.0 && nonzero {
        "-"
    } else {
        ""
    };
    Ok(format!("{minus}{prefix}{body}{suffix}"))
}

fn literal_text(item: &Item, profile: &FormatProfile) -> Result<String, Failure> {
    Ok(match item {
        Item::Literal(text) => text.clone(),
        Item::LiteralDigit(digit) => digit.to_string(),
        Item::Percent => "%".to_owned(),
        Item::Group => profile.thousands_separator.to_owned(),
        Item::Point => profile.decimal_separator.to_owned(),
        Item::Digit(_) | Item::Exponent(_) | Item::TextPlaceholder | Item::General => {
            return Err(Failure::NotModelled);
        }
    })
}

/// Group the integer at three-place intervals, including required leading zeros
/// and the alignment spaces introduced by `?`. Literal digits occupy no place.
fn comma_grouped_integer_part(
    profile: &FormatProfile,
    whole: &str,
    pattern: &[&Item],
    decimal_digits: Option<&str>,
) -> Result<String, Failure> {
    let places = pattern.iter().filter(|item| matches!(item, Item::Digit(_))).count();
    let width = places.max(whole.len());
    let mut digits = whole.chars();
    let mut items = pattern.iter().copied();
    let mut out = String::new();
    let (mut seen_digit, mut seen_space) = (false, false);
    for remaining in (1..=width).rev() {
        if remaining < width && remaining % 3 == 0 {
            if seen_digit {
                out.push_str(profile.thousands_separator);
            } else if seen_space {
                out.push(' ');
            }
        }
        let mut placeholder = '#';
        if remaining <= places {
            while let Some(item) = items.next() {
                if let Item::Digit(digit) = item {
                    placeholder = *digit;
                    break;
                }
                out.push_str(&literal_text(item, profile)?);
            }
        }
        match if remaining <= whole.len() { digits.next() } else { Some(placeholder) } {
            Some('?') => {
                out.push(' ');
                seen_space = true;
            }
            Some(digit) if digit.is_ascii_digit() => {
                out.push(decimal_digit(digit, decimal_digits));
                seen_digit = true;
            }
            _ => {}
        }
    }
    for item in items {
        out.push_str(&literal_text(item, profile)?);
    }
    Ok(out)
}

/// The integer part: digits fill the placeholders from the right, the leftmost placeholder takes
/// any digits left over, `0` writes a zero and `?` a space where no digit is left, literals stay
/// where they stand, and grouping writes the locale's group separator between groups of three.
fn integer_part(
    profile: &FormatProfile,
    whole: &str,
    pattern: &[&Item],
    grouping: bool,
    decimal_digits: Option<&str>,
) -> Result<String, Failure> {
    let placeholders: Vec<char> = pattern
        .iter()
        .filter_map(|i| match i {
            Item::Digit(c) => Some(*c),
            _ => None,
        })
        .collect();
    if grouping {
        // A literal among grouped placeholders stands where as many digits are to its right as
        // there are placeholders to its right in the code, the grouping counted on the digits
        // alone (Excel 16.0.20430, dc-uar: TEXT(1234567.891,"# ##0,0") is 1 234 56,8, and
        // TEXT(12,"#-# ##0") is -12). Modelled for `0` and `#` placeholders and literals that do
        // not fall beside a group separator.
        // A group separator beside a literal that the caller did not resolve (one between two
        // literals, or at either end) is not modelled.
        let beside_literal = pattern.iter().enumerate().any(|(at, item)| {
            **item == Item::Group
                && (at == 0
                    || !matches!(pattern[at - 1], Item::Digit(_))
                    || !matches!(pattern.get(at + 1), Some(Item::Digit(_))))
        });
        if beside_literal && pattern.iter().any(|i| matches!(i, Item::Literal(_))) {
            return Err(Failure::NotModelled);
        }
        let mut literals: Vec<(usize, String)> = Vec::new();
        let mut right = 0;
        for item in pattern.iter().rev() {
            match item {
                Item::Digit('?') => return Err(Failure::NotModelled),
                Item::Digit(_) => right += 1,
                Item::Group => {}
                other => {
                    // Literals with no placeholder between them stand together, in the code's
                    // order (dc-b1l: TEXT(503134,"0- 0 #") is 503 1- 34).
                    let text = literal_text(other, profile)?;
                    match literals.last_mut() {
                        Some((count, joined)) if *count == right => joined.insert_str(0, &text),
                        _ => literals.push((right, text)),
                    }
                }
            }
        }
        let zeros = placeholders
            .iter()
            .rev()
            .take_while(|_| true)
            .enumerate()
            .filter(|(_, c)| **c == '0')
            .map(|(at, _)| at + 1)
            .max()
            .unwrap_or(0);
        let mut digits = whole.to_owned();
        while digits.len() < zeros {
            digits.insert(0, '0');
        }
        let mut text = grouped(&digits, profile.thousands_separator);
        // Keep the original grouping and literal placement in ASCII. Track
        // only the generated digits as literals are inserted.
        let mut generated = decimal_digits.map(|_| {
            let last = digits.len().saturating_sub(1);
            let separator_width = profile.thousands_separator.len();
            (0..digits.len()).map(|index| index + (last / 3 - (last - index) / 3) * separator_width)
                .collect::<Vec<_>>()
        });
        // Literals nearest the right first; each goes left of its digits.
        for (count, literal) in &literals {
            let mut seen = 0;
            let mut at = text.len();
            if *count > 0 {
                at = 0;
                for (index, c) in text.char_indices().rev() {
                    if c.is_ascii_digit() {
                        seen += 1;
                        if seen == *count {
                            at = index;
                            break;
                        }
                    }
                }
                // A literal where a group separator falls stands after it (dc-b1l:
                // TEXT(9514218,"0x#0# ###") is 9 x514 218).
                if seen < *count {
                    at = 0;
                }
            }
            text.insert_str(at, literal);
            if let Some(generated) = &mut generated {
                for position in generated.iter_mut().filter(|position| **position >= at) {
                    *position += literal.len();
                }
            }
        }
        if let Some(generated) = generated {
            for position in generated.into_iter().rev() {
                let digit = decimal_digit(char::from(text.as_bytes()[position]), decimal_digits);
                text.replace_range(position..position + 1, digit.encode_utf8(&mut [0; 4]));
            }
        }
        return Ok(text);
    }
    let chars: Vec<char> = whole.chars().collect();
    let mut next = chars.len();
    let mut out: Vec<String> = Vec::new();
    let leftmost = pattern
        .iter()
        .position(|i| matches!(i, Item::Digit(_)))
        .unwrap_or(0);
    for (at, item) in pattern.iter().enumerate().rev() {
        match item {
            Item::Digit(c) => {
                let mut piece = String::new();
                if next > 0 {
                    next -= 1;
                    piece.push(chars[next]);
                    if at == leftmost && next > 0 {
                        let rest: String = chars[..next].iter().collect();
                        piece.insert_str(0, &rest);
                        next = 0;
                    }
                } else if *c == '0' {
                    piece.push('0');
                } else if *c == '?' {
                    piece.push(' ');
                }
                if decimal_digits.is_some() {
                    let mut shaped = String::new();
                    append_decimal_digits(&mut shaped, &piece, decimal_digits);
                    piece = shaped;
                }
                out.push(piece);
            }
            other => out.push(literal_text(other, profile)?),
        }
    }
    out.reverse();
    Ok(out.concat())
}

/// The decimal places: `0` writes its digit, `#` drops a trailing zero, `?` writes a trailing
/// zero as a space.
fn fraction_part(digits: &str, pattern: &[char]) -> String {
    decimal_places(digits, pattern).concat()
}

/// What each decimal place writes: its digit up to the last nonzero digit, and after it a `0`
/// place `0`, a `#` place nothing and a `?` place a space, in any order (Excel 16.0.20625: TEXT(0,
/// ".#0") is .0, TEXT(0, ".?0") is ". 0").
fn decimal_places(digits: &str, pattern: &[char]) -> Vec<String> {
    let last = digits.bytes().rposition(|digit| digit != b'0');
    digits
        .chars()
        .zip(pattern)
        .enumerate()
        .map(|(at, (digit, place))| match place {
            _ if last.is_some_and(|last| at <= last) => digit.to_string(),
            '#' => String::new(),
            '?' => " ".to_owned(),
            _ => digit.to_string(),
        })
        .collect()
}

/// Fraction literals split runs of placeholders. A later significant digit keeps earlier
/// places, while zeros that only fill a later run do not fill earlier optional places.
fn scientific_fraction(digits: &str, pattern: &[char], literals: &[(usize, String)], decimal_digits: Option<&str>) -> String {
    let last_digit = digits.bytes().rposition(|digit| digit != b'0');
    let mut out = String::new();
    let mut start = 0;
    for (end, literal) in literals {
        let run = &digits[start..*end];
        if last_digit.is_some_and(|last| last >= *end) {
            append_decimal_digits(&mut out, run, decimal_digits);
        } else {
            append_decimal_digits(&mut out, &fraction_part(run, &pattern[start..*end]), decimal_digits);
        }
        out.push_str(literal);
        start = *end;
    }
    append_decimal_digits(&mut out, &fraction_part(&digits[start..], &pattern[start..]), decimal_digits);
    out
}

fn scientific_exponent(
    profile: &FormatProfile,
    exponent: i64,
    sign: &str,
    pattern: &[Item],
    decimal_digits: Option<&str>,
) -> Rendered {
    let first = pattern.iter().position(comma_digit).ok_or(Failure::Value)?;
    let prefix = pattern[..first]
        .iter()
        .map(|item| literal_text(item, profile))
        .collect::<Result<String, _>>()?;
    let mut padded = false;
    let pattern: Vec<_> = pattern[first..]
        .iter()
        .map(|item| match item {
            Item::Digit(digit) => {
                padded |= *digit == '0';
                Item::Digit(if padded { '0' } else { '#' })
            }
            other => other.clone(),
        })
        .collect();
    let places: Vec<_> = pattern.iter().collect();
    let digits = exponent.abs().to_string();
    let shown = integer_part(profile, &digits, &places, false, decimal_digits)?;
    Ok(format!("E{prefix}{sign}{shown}"))
}

/// A scientific mantissa and exponent.
fn scientific(
    profile: &FormatProfile,
    raw_value: f64,
    value: f64,
    integer: &[&Item],
    decimal: Option<(&[char], &[(usize, String)])>,
    exponent_items: &[Item],
    grouped: bool,
    decimal_digits: Option<&str>,
) -> Result<(String, bool), Failure> {
    let Some((Item::Exponent(plus), exponent_items)) = exponent_items.split_first() else {
        unreachable!()
    };
    let comma_tokens = dot_comma_code(profile);
    let whole_places: Vec<_> = integer
        .iter()
        .filter_map(|item| match item {
            Item::Digit(c) => Some(*c),
            Item::Group => None,
            _ if comma_tokens => None,
            _ => Some('!'),
        })
        .collect();
    if whole_places.contains(&'!') || (!comma_tokens && whole_places.is_empty()) {
        return Err(Failure::NotModelled);
    }
    // Excel 20625 uses the integer width for the exponent's step. Grouping reserves at least
    // four digits even when the code writes fewer placeholders beside the comma.
    let width = whole_places.len().max(if grouped { 4 } else { 0 });
    let engineering = width > 1 && (comma_tokens || whole_places[0] == '#');
    let (fraction, literals) = decimal.unwrap_or_default();
    let treat_as_zero = value == 0.0 || crate::catalogue::excel_hi16_zero(raw_value);
    let (mantissa, leading, exponent, nonzero) = if treat_as_zero {
        ("0".repeat(width + fraction.len()), width, 0, false)
    } else if value.is_subnormal() {
        // Non-hi16-zero subnormals (positive >= 2^-1026 and all negative subnormals) format as
        // 0.00...E-01 with their sign retained (dc-tfoh7; Excel 16.0.20625.20142).
        ("0".repeat(width + fraction.len()), width, -1, true)
    } else if width == 0 {
        let (exponent, digits) = literal_significand(value, fraction.len());
        (digits, 0, exponent, true)
    } else {
        let first = fifteen(value);
        let point = first.coefficient.digits().len() as i64 + first.exponent as i64;
        let width = width as i64;
        let engineering_leading = |point: i64| point - (point - 1).div_euclid(width) * width;
        let mut leading = if engineering {
            engineering_leading(point)
        } else {
            width.min(point.max(1)).max(1)
        };
        let mut exponent = point - leading;
        let count = leading as usize + fraction.len();
        let (mut digits, carry) = significant(&first, count);
        if carry == 1 {
            exponent += 1;
            if engineering && exponent.rem_euclid(width) != 0 {
                leading = engineering_leading(point + 1);
                exponent = point + 1 - leading;
                digits = format!("1{}", "0".repeat((leading - 1) as usize + fraction.len()));
            }
        }
        (digits, leading as usize, exponent, true)
    };
    let (whole, frac) = mantissa.split_at(leading);
    let mut out = if grouped && !whole_places.is_empty() {
        comma_grouped_integer_part(profile, whole, integer, decimal_digits)?
    } else if comma_tokens {
        integer_part(profile, whole, integer, false, decimal_digits)?
    } else {
        let mut out = String::new();
        append_decimal_digits(&mut out, whole, decimal_digits);
        out
    };
    if (comma_tokens && decimal.is_some()) || !fraction.is_empty() {
        out.push_str(profile.decimal_separator);
        if comma_tokens {
            out.push_str(&scientific_fraction(frac, fraction, literals, decimal_digits));
        } else {
            append_decimal_digits(&mut out, &fraction_part(frac, fraction), decimal_digits);
        }
    }
    let sign = if exponent < 0 { "-" } else if *plus { "+" } else { "" };
    if comma_tokens {
        out.push_str(&scientific_exponent(profile, exponent, sign, exponent_items, decimal_digits)?);
    } else {
        let width = exponent_items.iter().take_while(|item| matches!(item, Item::Digit(_))).count();
        if width == 0 {
            return Err(Failure::NotModelled);
        }
        append_decimal_digits(&mut out, &format!("E{sign}{:0width$}", exponent.abs()), decimal_digits);
    }
    Ok((out, nonzero))
}

/// A fraction section: an optional integer part, then numerator placeholders, `/` and a
/// denominator, with literal text around them (dc-uar for the fraction alone, dc-0f1k.6 for the
/// rest; every behaviour here is a reading of Excel 16.0.20430, `Range.Text` of a cell and the
/// cell's `TEXT` formula, in apps/dna-onecalc/tests/fixtures/formats):
///
/// - A denominator of placeholders (`?`, `#`) or zeros limits the approximation to as many digits
///   as there are placeholders and takes the last convergent of the number's continued fraction,
///   computed in binary64 (`TEXT(0.7,"?/?")` is `2/3`, `TEXT(0.9,"?/?")` is `8/9` since
///   1/(1/0.9-1) is 8.999..., and `TEXT(0.1,"?/?")` is `0/1`). A fixed denominator `d` takes the
///   numerator from the rounded product after a relative correction to the fractional
///   magnitude. An improper fraction corrects the whole magnitude. A denominator of one with
///   an integer field rounds that field to the nearest integer.
/// - Without an integer part the fraction is improper (`1234.5678` under `??/??` is `100000/81`);
///   a value from 2147483647 up, or a numerator above 32767 over a fixed denominator, shows as a
///   row of `#`, which TEXT gives as #VALUE!. With an integer part (`# ?/?`) the integer part is
///   the whole number, the fraction approximates what is left, and a fraction that rounds up to
///   1 carries into the whole number (`2.999` under `# ?/?` is `3`).
/// - A numerator or denominator pads to its placeholders: digits fill the numerator's placeholders
///   from the right (`0` pads with a zero, `?` with a space, `#` with nothing); a denominator of
///   zeros pads on the left, one of `?` and `#` is left-aligned and `?` pads with a space.
/// - A numerator of 0 with an integer part, and no `0` in the numerator, shows no fraction: the
///   fraction's width in spaces when a `?` stands anywhere in the code, nothing otherwise, and the
///   integer part writes `0` for a value that is wholly zero (`0` under `# ?/?` is `0` and four
///   spaces, under `# #/#` just `0`). A `0` in the numerator writes `0/1` instead.
/// - The text between the integer part and the numerator is written as it stands when the integer
///   part wrote anything (a `?` placeholder writes a space); otherwise it is written as spaces of its
///   width when the numerator's first placeholder is `?`, and not at all when it is not.
/// - A minus sign comes first (before any literal text): always with an integer part (`-0` is
///   shown), and without one only for a numerator other than 0. A `%` scales by 100.
struct FractionLayout {
    /// Literal text before the integer part, or before the numerator when there is none.
    prefix: String,
    /// The integer part's placeholders (none: the fraction stands alone).
    integer: Vec<Item>,
    grouping: bool,
    /// Literal text between the integer part and the numerator.
    separator: String,
    numerator: Vec<Item>,
    numerator_suffix: String,
    denominator: DenominatorCalculation,
    denominator_prefix: String,
    denominator_field: Vec<char>,
    denominator_tail: Vec<FractionToken>,
    suffix: String,
    percents: i32,
    denominator_commas: i32,
    /// A point stands before the `/`: the denominator is written as decimal places, from the left.
    decimal_denominator: bool,
    /// A literal after the point separates a numerator field from the integer places.
    separate_field: bool,
    /// The decimal token's text, written for a point after the denominator.
    decimal: &'static str,
}

#[derive(Clone, Copy)]
enum DenominatorCalculation {
    Fixed(u64),
    Approximate(usize),
}

fn numeric_denominator(digits: impl Iterator<Item = u8>) -> DenominatorCalculation {
    // Excel 20625 stores the negative denominator in a signed 16-bit field.
    // A nonnegative encoding selects the number of continued-fraction places.
    let value = digits.fold(0u16, |n, digit| n.wrapping_mul(10).wrapping_add(u16::from(digit)));
    let encoded = value.wrapping_neg() as i16;
    if encoded < 0 {
        DenominatorCalculation::Fixed(u64::from(encoded.unsigned_abs()))
    } else {
        DenominatorCalculation::Approximate(if encoded == 0 { 7 } else { encoded as usize })
    }
}

#[derive(Clone, PartialEq)]
enum FractionToken {
    Literal(String),
    Placeholder(char),
    Group,
    Slash,
    Digit(char),
    Percent,
    /// The decimal token, read before the parts are found (a literal in a fraction).
    Point,
}

/// The fraction `section` writes, if it is one: `Ok(None)` when it has no `/` outside quotes and
/// escapes, `Value` for a code Excel refuses (two fractions, a decimal point, an exponent), and
/// `NotModelled` for the shapes not measured.
fn fraction_layout(
    section: &str,
    profile: &FormatProfile,
) -> Result<Option<FractionLayout>, Failure> {
    let decimal = profile.format_code_decimal_token;
    let group = profile.format_code_group_token;
    let comma_format = dot_comma_code(profile);
    let chars: Vec<char> = section.chars().collect();
    let mut tokens: Vec<FractionToken> = Vec::new();
    let mut at = 0;
    // What makes the code not a fraction Excel shows: known only once a `/` is found.
    let mut refusal: Option<Failure> = None;
    let push_literal = |tokens: &mut Vec<FractionToken>, text: &str| match tokens.last_mut() {
        Some(FractionToken::Literal(existing)) => existing.push_str(text),
        _ => tokens.push(FractionToken::Literal(text.to_owned())),
    };
    while at < chars.len() {
        let ch = chars[at];
        let rest: String = chars[at..].iter().collect();
        match ch {
            '"' => {
                let Some(close) = chars[at + 1..].iter().position(|c| *c == '"') else {
                    refusal = Some(if comma_format && tokens.contains(&FractionToken::Slash) {
                        Failure::Value
                    } else {
                        Failure::NotModelled
                    });
                    break;
                };
                let text: String = chars[at + 1..at + 1 + close].iter().collect();
                push_literal(&mut tokens, &text);
                at += close + 2;
            }
            '\\' => {
                let Some(next) = chars.get(at + 1) else {
                    refusal = Some(Failure::NotModelled);
                    break;
                };
                push_literal(&mut tokens, &next.to_string());
                at += 2;
            }
            '_' => {
                push_literal(&mut tokens, " ");
                at += 2;
            }
            '*' => at += 2,
            '0' | '#' | '?' => {
                tokens.push(FractionToken::Placeholder(ch));
                at += 1;
            }
            '%' => {
                tokens.push(FractionToken::Percent);
                at += 1;
            }
            '/' => {
                tokens.push(FractionToken::Slash);
                at += 1;
            }
            '1'..='9' => {
                tokens.push(FractionToken::Digit(ch));
                at += 1;
            }
            '@' => {
                refusal.get_or_insert(Failure::NotModelled);
                at += 1;
            }
            // Excel 20527 en-ZA: a lowercase e exponent (`0.000e+00`, `0e-0`, `0.0e0`) is #VALUE!.
            'e' if measured_host(profile)
                && chars.get(at + 1).is_some_and(|c| matches!(c, '+' | '-') || c.is_ascii_digit()) =>
            {
                return Err(Failure::Value);
            }
            'E' | 'e' if matches!(chars.get(at + 1), Some('+' | '-')) => {
                refusal.get_or_insert(Failure::Value);
                at += 2;
            }
            _ if rest.starts_with(decimal) => {
                if comma_format {
                    tokens.push(FractionToken::Point);
                } else {
                    refusal.get_or_insert(Failure::Value);
                }
                at += decimal.chars().count();
            }
            _ if !group.is_empty() && rest.starts_with(group) => {
                tokens.push(FractionToken::Group);
                at += group.chars().count();
            }
            c if c.is_ascii_alphabetic() => {
                if "ymdhsbegYMDHSBEG".contains(c)
                    || (matches!(c, 'a' | 'A') && (!measured_host(profile) || weekday_run(&rest, c)))
                {
                    refusal.get_or_insert(Failure::NotModelled);
                }
                push_literal(&mut tokens, &c.to_string());
                at += 1;
            }
            c => {
                push_literal(&mut tokens, &c.to_string());
                at += 1;
            }
        }
    }
    let digit = |token: &FractionToken| {
        matches!(token, FractionToken::Digit(_) | FractionToken::Placeholder(_))
    };
    // A point in a fraction (Excel 16.0.20625 en-ZA, lane fxc2's code lab): before the `/` it is a
    // literal, and no placeholder may follow it there (".0/0" is #VALUE!); after the `/` it may not
    // stand before the first denominator field or right after it ("./a.0", "0/0." and "0/0 ." are
    // #VALUE!, "0/0a." and "Z0/5a_bc0." are not). With
    // a point before the `/`, a space between denominator digits joins them and the denominator is
    // written as decimal places, from the left ("./00" shows 1/2 as "1./20", "0/00" as "1/02").
    let slash_at = tokens.iter().position(|token| *token == FractionToken::Slash);
    let decimal_denominator = slash_at.is_some_and(|slash| tokens[..slash].contains(&FractionToken::Point));
    if let Some(slash) = slash_at {
        // The first denominator field: its digits and the group tokens among and after them.
        let field_start = tokens[slash + 1..].iter().position(digit).map(|at| slash + 1 + at);
        let field_end = field_start.map(|start| {
            tokens[start..]
                .iter()
                .position(|token| !digit(token) && *token != FractionToken::Group)
                .map_or(tokens.len(), |at| start + at)
        });
        if field_end.is_some_and(|end| tokens[slash + 1..=end.min(tokens.len() - 1)].contains(&FractionToken::Point)) {
            return Err(Failure::Value);
        }
    }
    let active_comma = comma_format && tokens.contains(&FractionToken::Group);
    let mut denominator_commas = 0;
    if active_comma {
        let mut out = Vec::with_capacity(tokens.len());
        let mut denominator = false;
        let mut at = 0;
        while let Some(token) = tokens.get(at) {
            let start = at;
            at += 1;
            match token {
                FractionToken::Group => {
                    while tokens.get(at) == Some(&FractionToken::Group) {
                        at += 1;
                    }
                    let before = start.checked_sub(1).map(|p| &tokens[p]);
                    // Whether a token other than a digit or a group stands between the `/` and here:
                    // a group between digits of a later field joins them ("c55/2Zc1 5" shows 12.5
                    // as "c55/25Zc15", the denominator 15), one in the first field is #VALUE!.
                    let later_field = denominator && {
                        let slash = tokens[..start].iter().rposition(|token| *token == FractionToken::Slash).unwrap_or(0);
                        let run = tokens[slash + 1..start]
                            .iter()
                            .rposition(|token| !digit(token) && *token != FractionToken::Group)
                            .map_or(slash + 1, |at| slash + 1 + at);
                        tokens[slash + 1..run].iter().any(digit)
                    };
                    // In the last denominator field a group immediately
                    // before the point scales even if fractional digits
                    // follow. A group after the point scales only at the
                    // end of the digits. With "0/3X2.," Excel gives #VALUE!
                    // for 1, but "2/3X2." for 1e-253 (fb1 txt10k).
                    if denominator && (before.is_some_and(digit) || before == Some(&FractionToken::Point)) {
                        let after = &tokens[at..];
                        let field = after.iter().take_while(|t| digit(t) || matches!(t, FractionToken::Point | FractionToken::Group)).count();
                        if !after.iter().any(|token| digit(token) || *token == FractionToken::Point)
                            || (after.first() == Some(&FractionToken::Point) && !after[field..].iter().any(digit))
                        {
                            denominator_commas += (at - start) as i32;
                        }
                    }
                    if before == Some(&FractionToken::Point) {
                        // Dropped after a point (". /0" is 0./1).
                    } else if before.is_some_and(digit) {
                        if denominator {
                            if tokens.get(at).is_some_and(digit) {
                                if decimal_denominator || later_field {
                                    continue;
                                }
                                return Err(Failure::Value);
                            }
                        } else if tokens.get(at).is_some_and(digit) {
                            out.push(FractionToken::Group);
                        }
                    } else {
                        push_literal(&mut out, group);
                    }
                }
                FractionToken::Slash => {
                    denominator = true;
                    out.push(FractionToken::Slash);
                }
                other => out.push(other.clone()),
            }
        }
        tokens = out;
    }
    // The numerator stands before the first point when no placeholder precedes the point there
    // ("./0" shows 1.25 as "5./4", "0a./0" as "1a1./4", "1./0" as "15./4").
    let mut separate_field = false;
    if let Some(slash) = tokens.iter().position(|token| *token == FractionToken::Slash)
        && let Some(point) = tokens[..slash].iter().position(|token| *token == FractionToken::Point)
    {
        // A digit run after literal text starts a separate numerator field.
        // Its digits are printed after the point, but the numerator value is
        // written before it. "0.4/2" shows 1.25 as "3.4/2", "0.X4/2" as
        // "11.X4/2". A placeholder cannot precede another such field.
        let mut literal = false;
        let mut numerator_place = '#';
        let mut placeholder = false;
        for token in &tokens[point + 1..slash] {
            if digit(token) {
                if literal {
                    if placeholder {
                        return Err(Failure::Value);
                    }
                    separate_field = true;
                    literal = false;
                }
                if let FractionToken::Placeholder(ch) = token {
                    if !separate_field {
                        return Err(Failure::Value);
                    }
                    placeholder = true;
                    if *ch == '0' || (*ch == '?' && numerator_place != '0') {
                        numerator_place = *ch;
                    }
                }
            } else if matches!(token, FractionToken::Literal(_)) {
                literal = true;
            }
        }
        let run_start = tokens[..point]
            .iter()
            .rposition(|token| !digit(token) && *token != FractionToken::Group)
            .map_or(0, |at| at + 1);
        let run = &tokens[run_start..point];
        if !separate_field && run.contains(&FractionToken::Group) {
            return Err(Failure::Value);
        }
        let implicit = !run.iter().any(|token| matches!(token, FractionToken::Placeholder(_)));
        let mut out: Vec<FractionToken> = Vec::with_capacity(tokens.len());
        for (at, token) in tokens.into_iter().enumerate() {
            if at == point && (implicit || separate_field) {
                if separate_field && !implicit {
                    out.push(FractionToken::Literal(String::new()));
                }
                out.push(FractionToken::Placeholder(numerator_place));
            }
            let text_run = (implicit && at >= run_start && at < point) || (at > point && at < slash);
            match token {
                FractionToken::Point if at < slash => push_literal(&mut out, decimal),
                FractionToken::Literal(text) => push_literal(&mut out, &text),
                FractionToken::Group if text_run => {}
                FractionToken::Placeholder('#') if text_run => {}
                FractionToken::Placeholder('?') if text_run => push_literal(&mut out, " "),
                FractionToken::Digit(digit) | FractionToken::Placeholder(digit) if text_run => {
                    push_literal(&mut out, &digit.to_string());
                }
                other => out.push(other),
            }
        }
        tokens = out;
    }
    let slashes: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| matches!(t, FractionToken::Slash))
        .map(|(i, _)| i)
        .collect();
    let slash = match slashes.as_slice() {
        [] => return Ok(None),
        [one] => *one,
        _ => return Err(refusal.unwrap_or(Failure::Value)),
    };
    if let Some(refusal) = refusal {
        return Err(refusal);
    }
    let mut numerator_to = slash;
    while comma_format && numerator_to > 0 && matches!(tokens[numerator_to - 1], FractionToken::Literal(_)) {
        numerator_to -= 1;
    }
    let mut numerator_from = numerator_to;
    while numerator_from > 0
        && (matches!(tokens[numerator_from - 1], FractionToken::Placeholder(_))
            || (comma_format && digit(&tokens[numerator_from - 1])))
    {
        numerator_from -= 1;
    }
    if active_comma && numerator_from > 0 && tokens[numerator_from - 1] == FractionToken::Group {
        return Err(Failure::Value);
    }
    let placeholder = |token: &FractionToken| match token {
        FractionToken::Placeholder(c) => Some(Item::Digit(*c)),
        FractionToken::Digit(c) if comma_format => Some(Item::LiteralDigit(*c)),
        _ => None,
    };
    let numerator: Vec<Item> = tokens[numerator_from..numerator_to]
        .iter()
        .filter_map(placeholder)
        .collect();
    let mut denominator_from = slash + 1;
    while comma_format && matches!(tokens.get(denominator_from), Some(FractionToken::Literal(_) | FractionToken::Percent)) {
        denominator_from += 1;
    }
    let mut denominator_to = denominator_from;
    let mut denominator_field = Vec::new();
    while let Some(token) = tokens.get(denominator_to) {
        match token {
            FractionToken::Placeholder(c) | FractionToken::Digit(c) => denominator_field.push(*c),
            _ => break,
        }
        denominator_to += 1;
    }
    if numerator.is_empty() || denominator_field.is_empty() {
        return Err(Failure::NotModelled);
    }
    let later = &tokens[denominator_to..];
    let denominator = if denominator_field.iter().all(|c| matches!(c, '0' | '?' | '#')) {
        DenominatorCalculation::Approximate(denominator_field.len())
    } else if denominator_field.iter().all(char::is_ascii_digit) {
        if denominator_field.len() > 5 {
            return Err(Failure::Value);
        }
        // The last field after the first: a run of digits and points (Excel 16.0.20625 en-ZA,
        // lane fxc2's lab of "0/4a." and 1-3 more characters). A point alone is a field whose
        // denominator is approximated ("0/4a." shows 0.5 as "1/4a."); in a field with a point the
        // digits after it are added to those before it ("0/4a4.4" is 8ths, "0/4a.19" 10ths),
        // unless a placeholder comes first after the point (then approximated: "0/4a.04").
        let field_token = |token: &FractionToken| digit(token) || *token == FractionToken::Point;
        let last_field = later
            .rsplit(|token| !field_token(token))
            .find(|field| !field.is_empty())
            .filter(|_| comma_format);
        let place = |token: &FractionToken| match token {
            FractionToken::Digit(n) => Some(*n as u8 - b'0'),
            FractionToken::Placeholder('0') => Some(0),
            _ => None,
        };
        match last_field {
            Some(field) if field.contains(&FractionToken::Point) => {
                let point = field.iter().position(|token| *token == FractionToken::Point).unwrap_or(field.len());
                let (whole, decimals) = (&field[..point], &field[point + 1..]);
                let decimals: Vec<&FractionToken> = decimals.iter().filter(|token| digit(token)).collect();
                if decimals.is_empty() {
                    if whole.is_empty() || !whole.iter().any(|token| matches!(token, FractionToken::Digit(_))) {
                        DenominatorCalculation::Approximate(7)
                    } else {
                        numeric_denominator(whole.iter().filter_map(place))
                    }
                } else {
                    // After the point a literal digit is added at the weight 10^-k, k the
                    // placeholders before it there, and the sum is truncated: ".42" is 6, "4.4"
                    // 8, ".019" (1+9)/10 = 1, ".04" 0 (approximate), "1#9" 1, "5.0" 5.
                    let base = whole.iter().filter_map(place).fold(0u16, |n, digit| n.wrapping_mul(10).wrapping_add(u16::from(digit)));
                    let (mut tenths, mut scale) = (0u64, 0u32);
                    for token in &decimals {
                        match token {
                            FractionToken::Digit(n) => tenths += u64::from(*n as u8 - b'0') * 10u64.pow(4u32.saturating_sub(scale)),
                            _ => scale += 1,
                        }
                    }
                    let added = u16::try_from(tenths / 10u64.pow(4)).unwrap_or(u16::MAX);
                    let sum = base.wrapping_add(added);
                    let encoded = sum.wrapping_neg() as i16;
                    if encoded < 0 {
                        DenominatorCalculation::Fixed(u64::from(encoded.unsigned_abs()))
                    } else {
                        DenominatorCalculation::Approximate(if encoded == 0 { 7 } else { encoded as usize })
                    }
                }
            }
            Some(field) => {
                if field.iter().any(|token| matches!(token, FractionToken::Digit(_))) {
                    numeric_denominator(field.iter().filter_map(place))
                } else {
                    DenominatorCalculation::Approximate(7)
                }
            }
            _ => numeric_denominator(denominator_field.iter().map(|digit| *digit as u8 - b'0')),
        }
    } else if comma_format {
        return Err(Failure::Value);
    } else {
        return Err(Failure::NotModelled);
    };
    // When the fraction is hidden, the display field includes later placeholders
    // and intervening punctuation. Literal text after the field stays visible.
    let tail_width = if comma_format {
        let placeholder = later.iter().rposition(|token| matches!(token, FractionToken::Placeholder(_)));
        // After a point before the `/`, the denominator's spare digits are written at a later point.
        let point = later.iter().rposition(|token| *token == FractionToken::Point).filter(|_| decimal_denominator);
        placeholder.max(point).map_or(0, |i| i + 1)
    } else {
        0
    };
    let (denominator_tail, suffix) = later.split_at(tail_width);
    // The integer part: the placeholders (and group separators) before the literal text that
    // precedes the numerator. Without that text the placeholders beside the numerator are its own.
    let head = &tokens[..numerator_from];
    let mut separator_from = head.len();
    while separator_from > 0
        && (matches!(head[separator_from - 1], FractionToken::Literal(_))
            || (comma_format && matches!(head[separator_from - 1], FractionToken::Digit(_))))
    {
        separator_from -= 1;
    }
    let mut integer_from = separator_from;
    while integer_from > 0
        && (matches!(head[integer_from - 1], FractionToken::Placeholder(_) | FractionToken::Group)
            || (comma_format && matches!(head[integer_from - 1], FractionToken::Digit(_))))
    {
        integer_from -= 1;
    }
    if separate_field {
        integer_from = 0;
    }
    let integer_tokens = &head[integer_from..separator_from];
    let first_placeholder = integer_tokens.iter().position(|t| matches!(t, FractionToken::Placeholder(_)));
    let (prefix_to, integer_range, separator_range) = if let Some(first) = first_placeholder.filter(|_| separator_from < head.len()) {
        let start = if comma_format { integer_from + first } else { integer_from };
        (start, start..separator_from, separator_from..head.len())
    } else {
        (head.len(), 0..0, 0..0)
    };
    let text = |tokens: &[FractionToken]| -> Result<(String, i32), Failure> {
        let mut out = String::new();
        let mut percents = 0;
        for token in tokens {
            match token {
                FractionToken::Literal(text) => out.push_str(text),
                FractionToken::Digit(digit) if comma_format => out.push(*digit),
                FractionToken::Point => out.push_str(decimal),
                FractionToken::Group if active_comma => {}
                FractionToken::Percent => {
                    out.push('%');
                    percents += 1;
                }
                _ => return Err(Failure::NotModelled),
            }
        }
        Ok((out, percents))
    };
    let (prefix, p1) = text(&head[..prefix_to])?;
    let (separator, p2) = text(&head[separator_range])?;
    let (numerator_suffix, _) = text(&tokens[numerator_to..slash])?;
    let (denominator_prefix, p3) = text(&tokens[slash + 1..denominator_from])?;
    let (suffix, p4) = text(suffix)?;
    let p5 = denominator_tail.iter().filter(|token| **token == FractionToken::Percent).count() as i32;
    let integer: Vec<_> = head[integer_range.clone()]
        .iter()
        .filter_map(|token| match token {
            FractionToken::Literal(text) if separate_field => Some(Item::Literal(text.clone())),
            _ => placeholder(token),
        })
        .collect();
    let grouping = if active_comma && integer.is_empty() { head } else { integer_tokens }
        .contains(&FractionToken::Group);
    Ok(Some(FractionLayout {
        prefix,
        integer,
        grouping,
        separator,
        numerator,
        numerator_suffix,
        denominator,
        denominator_prefix,
        denominator_field,
        denominator_tail: denominator_tail.to_vec(),
        suffix,
        percents: p1 + p2 + p3 + p4 + p5,
        denominator_commas,
        decimal_denominator,
        separate_field,
        decimal,
    }))
}

fn denominator_placeholders(
    out: &mut String,
    places: &[char],
    digits: &mut std::str::Bytes<'_>,
    decimal_digits: Option<&str>,
) -> bool {
    let mut optional = false;
    let mut padded = false;
    for (i, &place) in places.iter().enumerate() {
        optional |= place == '#';
        if !optional && place == '0' && digits.len() < places.len() - i {
            out.push(decimal_digit('0', decimal_digits));
            padded = true;
        } else if let Some(digit) = digits.next() {
            out.push(decimal_digit(char::from(digit), decimal_digits));
        } else if !optional && place == '?' {
            out.push(' ');
            padded = true;
        }
    }
    padded
}

impl FractionLayout {
    fn denominator_text(&self, denominator: u64, pad_fraction: bool, decimal_digits: Option<&str>) -> String {
        let digits = denominator.to_string();
        let shape = |digit| decimal_digit(digit, decimal_digits);
        let mut remaining = digits.bytes();
        let mut out = String::new();
        let mut padded = if self.denominator_field.iter().any(|c| matches!(c, '1'..='9')) {
            let used = remaining.len().min(self.denominator_field.len());
            out.extend(self.denominator_field[..used].iter().copied().map(shape));
            let missing = self.denominator_field.len() - used;
            remaining = digits[used..].bytes();
            if pad_fraction {
                out.push_str(&" ".repeat(missing));
            } else if !self.decimal_denominator {
                // After a point before the `/` they wait for a later point ("./1a." shows 1234.567
                // as "1234567./1a000.", "5./4a22" shows -1 as "-522./4a22").
                out.extend(remaining.by_ref().map(char::from).map(shape));
            }
            pad_fraction && missing != 0
        } else if self.decimal_denominator {
            // Digits from the left; a later `0` place writes 0, a `?` place a space.
            let mut padded = false;
            for &place in &self.denominator_field {
                match remaining.next() {
                    Some(digit) => out.push(shape(char::from(digit))),
                    None if place == '0' => {
                        out.push(shape('0'));
                        padded = true;
                    }
                    None if place == '?' => {
                        out.push(' ');
                        padded = true;
                    }
                    None => {}
                }
            }
            padded
        } else {
            denominator_placeholders(&mut out, &self.denominator_field, &mut remaining, decimal_digits)
        };
        let mut tail = self.denominator_tail.iter().peekable();
        let mut later_field = false;
        // After a later point the places write by runs of one kind: 0 a zero, # nothing, ? a
        // space, except the first place of the second run, which writes 0; a literal digit ends a
        // run (Excel 16.0.20625 en-ZA, lane fxc2's lab of "0/4a." and 1-3 of 0-9#?, 1,884 of
        // 1,884 codes: "?#" writes " 0", "0#" "00", "##" nothing, "??" two spaces, "#1#" "10").
        let mut after_point = false;
        let mut run: (u32, Option<char>) = (0, None);
        while let Some(token) = tail.next() {
            match token {
                FractionToken::Literal(text) => out.push_str(text),
                FractionToken::Percent => out.push('%'),
                FractionToken::Digit(digit) => {
                    out.push(*digit);
                    run.1 = None;
                }
                FractionToken::Placeholder(place) if after_point && !self.decimal_denominator => {
                    let first = run.1 != Some(*place);
                    if first {
                        run = (run.0 + 1, Some(*place));
                    }
                    match place {
                        '0' => out.push(shape('0')),
                        _ if first && run.0 == 2 => out.push(shape('0')),
                        '?' => out.push(' '),
                        _ => {}
                    }
                }
                FractionToken::Placeholder(first) => {
                    let mut places = vec![*first];
                    while let Some(FractionToken::Placeholder(place)) = tail.peek() {
                        places.push(*place);
                        tail.next();
                    }
                    // Question marks continue the denominator digits. A new zero or
                    // optional digit field writes any digits still pending before padding.
                    if self.decimal_denominator {
                        // After a point before the `/`, each place takes one spare digit
                        // (",.5/X2-a0Z" shows 23.4 as ",198445491.5/X2-a4Z").
                        for place in places {
                            match remaining.next() {
                                Some(digit) => out.push(shape(char::from(digit))),
                                None if place == '0' => out.push(shape('0')),
                                None if place == '?' => out.push(' '),
                                None => {}
                            }
                        }
                        padded = true;
                    } else if *first != '?' {
                        if !self.decimal_denominator {
                            out.extend(remaining.by_ref().map(char::from).map(shape));
                        }
                        if *first == '0' || later_field || !padded {
                            denominator_placeholders(&mut out, &places, &mut "0".bytes(), decimal_digits);
                        }
                        padded = true;
                    } else if remaining.len() == 0 && padded {
                        padded = denominator_placeholders(&mut out, &places, &mut "0".bytes(), decimal_digits);
                    } else {
                        padded = denominator_placeholders(&mut out, &places, &mut remaining, decimal_digits);
                    }
                    later_field = true;
                }
                FractionToken::Point => {
                    out.extend(remaining.by_ref().map(char::from).map(shape));
                    out.push_str(self.decimal);
                    after_point = true;
                    run = (0, None);
                }
                FractionToken::Group | FractionToken::Slash => unreachable!("parsed denominator field"),
            }
        }
        out
    }

    fn trailing_denominator_spaces(&self) -> usize {
        if let Some(question) = self.denominator_field.iter().position(|place| *place == '?') {
            return self.denominator_field.len() - question;
        }
        let Some(question) = self.denominator_tail.iter().position(|token| *token == FractionToken::Placeholder('?')) else {
            return 0;
        };
        let start = self.denominator_tail[..question]
            .iter()
            .rposition(|token| matches!(token, FractionToken::Digit(_) | FractionToken::Placeholder(_)))
            .map_or(0, |i| i + 1);
        self.denominator_tail[start..].iter().map(|token| match token {
            FractionToken::Literal(text) => text.chars().count(),
            _ => 1,
        }).sum()
    }

    fn render(&self, profile: &FormatProfile, value: f64, show_minus: bool, decimal_digits: Option<&str>) -> Rendered {
        // Excel 20625 reduces the combined scale to a decimal exponent modulo 256
        // when a comma follows the denominator. The unscaled fraction then uses the
        // same display limit and continued fraction as other fractions.
        let trailing_scale = self.denominator_commas != 0;
        let x = if trailing_scale {
            let shift = (2 * self.percents - 3 * self.denominator_commas).rem_euclid(256);
            // Read the power into binary64 once before multiplying. Repeated
            // multiplication can move the input across a convergent or range limit.
            let factor = format!("1e{shift}").parse::<f64>().expect("a bounded decimal power");
            let scaled = value.abs() * factor;
            if scaled.is_finite() { scaled } else { 0.0 }
        } else {
            value.abs() * 100f64.powi(self.percents)
        };
        if !x.is_finite() {
            return Err(Failure::Value);
        }
        let mixed = !self.integer.is_empty();
        let whole = if !mixed {
            0.0
        } else if matches!(self.denominator, DenominatorCalculation::Fixed(1)) {
            x
        } else {
            x.floor()
        };
        let rest = x - whole;
        let (mut numerator, denominator) = match self.denominator {
            DenominatorCalculation::Fixed(d) => {
                // At the two inputs below 0.75, an exact epsilon leaves the second input
                // below the midpoint for d=2. The relative correction is just above epsilon,
                // and is added to the magnitude before multiplying by the denominator.
                let bias = f64::EPSILON.next_up().next_up();
                let magnitude = rest + rest * bias;
                let product = magnitude * d as f64;
                let n = if !product.is_finite() {
                    if !trailing_scale {
                        return Err(Failure::Value);
                    }
                    0
                } else {
                    product.round() as u64
                };
                if !mixed && n > 32767 {
                    return Err(Failure::Value);
                }
                (n, d)
            }
            DenominatorCalculation::Approximate(width) => self.approximate(rest, width, mixed)?,
        };
        let mut whole_text = if whole > 0.0 {
            digits(whole, 0).0
        } else {
            String::new()
        };
        if mixed && numerator == denominator {
            // The fraction rounded up to 1: it carries into the whole number.
            whole_text = digits(whole + 1.0, 0).0;
            numerator = 0;
        }
        // The point needs a visible units digit beside the numerator.
        if self.separate_field && whole_text.is_empty()
            && (matches!(self.integer.last(), Some(Item::Digit('#')))
                || (numerator != 0 && matches!(self.integer.last(), Some(Item::Digit('?')))))
        {
            return Err(Failure::Value);
        }
        let minus = if show_minus && value < 0.0 && (mixed || numerator != 0) {
            "-"
        } else {
            ""
        };
        let numerator_pattern: Vec<_> = self.numerator.iter().collect();
        let pad_fraction = self.numerator.contains(&Item::Digit('?'))
            || if self.separate_field {
                self.integer.last() == Some(&Item::Digit('?'))
            } else {
                self.integer.contains(&Item::Digit('?'))
            };
        let denominator_text = self.denominator_text(denominator, pad_fraction, decimal_digits);
        let numerator_text = |n: u64| {
            let digits = n.to_string();
            if !mixed && self.grouping && self.numerator.iter().any(|item| matches!(item, Item::Digit(_))) {
                comma_grouped_integer_part(profile, &digits, &numerator_pattern, decimal_digits)
            } else {
                integer_part(profile, &digits, &numerator_pattern, false, decimal_digits)
            }
        };
        let fraction_text = |n| {
            Ok(format!(
                "{}{}/{}{}",
                numerator_text(n)?,
                self.numerator_suffix,
                self.denominator_prefix,
                denominator_text,
            ))
        };
        if !mixed {
            return Ok(format!("{minus}{}{}{}", self.prefix, fraction_text(numerator)?, self.suffix));
        }
        let blank = numerator == 0 && !self.numerator.contains(&Item::Digit('0'));
        let pads = self.integer.iter().any(|item| matches!(item, Item::Digit('0' | '?')));
        let separator_shows = !whole_text.is_empty() || pads || self.numerator[0] == Item::Digit('?');
        if whole_text.is_empty() && numerator == 0 && (blank || separator_shows) {
            whole_text = "0".to_owned();
        }
        let pattern: Vec<_> = self.integer.iter().collect();
        let integer_text = if self.grouping && dot_comma_code(profile) {
            comma_grouped_integer_part(profile, &whole_text, &pattern, decimal_digits)?
        } else if self.grouping {
            let padded = integer_part(profile, &whole_text, &pattern, false, None)?;
            let grouped = grouped_digits(&padded, profile.thousands_separator);
            let mut shown = String::new();
            append_decimal_digits(&mut shown, &grouped, decimal_digits);
            shown
        } else {
            integer_part(profile, &whole_text, &pattern, false, decimal_digits)?
        };
        let visible_integer = if dot_comma_code(profile) { !integer_text.trim().is_empty() } else { !integer_text.is_empty() };
        let separator = if visible_integer {
            self.separator.clone()
        } else if separator_shows {
            " ".repeat(self.separator.chars().count())
        } else {
            String::new()
        };
        let body = if blank {
            let width = self.separator.chars().count()
                + numerator_text(0)?.chars().count()
                + self.numerator_suffix.chars().count()
                + 1
                + self.denominator_prefix.chars().count()
                + denominator_text.chars().count();
            let spaces = if pad_fraction || self.denominator_field.first() == Some(&'?') {
                width
            } else {
                self.trailing_denominator_spaces()
            };
            // The scaled fraction's width is checked before a missing optional
            // fraction is dropped. Its suffix is subject to the final text limit.
            if trailing_scale && spaces == 0
                && minus.len() + self.prefix.encode_utf16().count() + integer_text.encode_utf16().count() + width
                    > TEXT_OUTPUT_LIMIT
            {
                return Err(Failure::Value);
            }
            " ".repeat(spaces)
        } else {
            format!("{separator}{}", fraction_text(numerator)?)
        };
        Ok(format!(
            "{minus}{}{integer_text}{body}{}",
            self.prefix, self.suffix
        ))
    }

    /// The last convergent of `rest` whose denominator has at most `width` digits.
    fn approximate(&self, rest: f64, width: usize, mixed: bool) -> Result<(u64, u64), Failure> {
        if !mixed && rest >= 2_147_483_647.0 {
            return Err(Failure::Value);
        }
        // The approximation uses at most seven digits, even when the display has more slots.
        convergent(rest, 10u64.pow(width.min(7) as u32) - 1).ok_or(Failure::NotModelled)
    }
}

/// `padded` (digits, and the spaces or zeros a placeholder wrote) with `separator` between groups
/// of three digits counted from the right.
fn grouped_digits(padded: &str, separator: &str) -> String {
    let digit_count = padded.chars().filter(|c| c.is_ascii_digit()).count();
    let mut out = String::new();
    let mut seen = 0;
    for c in padded.chars() {
        if c.is_ascii_digit() {
            if seen > 0 && (digit_count - seen) % 3 == 0 {
                out.push_str(separator);
            }
            seen += 1;
        }
        out.push(c);
    }
    out
}

/// Whether `section` is a fraction with an integer part set off by the group separator, under a
/// locale whose group separator is a space: Excel 16.0.20430 under en-ZA gave #VALUE! for every
/// such code it was given (`# ?/?`, `# ??/??`, `# ???/???`, `# ?/8`, `# ?/100`, `0 ?/?`,
/// `#,##0 ?/?`; dc-uar, the catalogue oracle's sheet dcuar_text).
fn mixed_fraction_under_space_grouping(section: &str, profile: &FormatProfile) -> bool {
    if profile.format_code_group_token != " " {
        return false;
    }
    let Some((whole, fraction)) = section.rsplit_once(' ') else {
        return false;
    };
    let placeholders = |s: &str| !s.is_empty() && s.chars().all(|c| matches!(c, '0' | '#' | '?'));
    whole.chars().any(|c| matches!(c, '0' | '#'))
        && whole.chars().all(|c| matches!(c, '0' | '#' | '?' | ','))
        && fraction.split_once('/').is_some_and(|(top, bottom)| {
            placeholders(top)
                && (placeholders(bottom)
                    || (!bottom.is_empty()
                        && bottom.len() <= 9
                        && bottom.chars().all(|c| c.is_ascii_digit())
                        && !bottom.starts_with('0')))
        })
}

/// The last convergent of `x`'s continued fraction, computed in binary64, whose denominator is
/// at most `largest`.
fn convergent(x: f64, largest: u64) -> Option<(u64, u64)> {
    let (mut h0, mut h1, mut k0, mut k1) = (0f64, 1f64, 1f64, 0f64);
    let mut best = None;
    let mut y = x;
    for _ in 0..64 {
        let a = y.floor();
        let numerator_product = a * h1;
        let k2 = a * k1 + k0;
        // The limit applies before adding the previous numerator. Published
        // convergents can therefore have a numerator above i32::MAX.
        if k2 > largest as f64 || numerator_product >= 2_147_483_648.0 {
            break;
        }
        let h2 = numerator_product + h0;
        (h0, h1, k0, k1) = (h1, h2, k1, k2);
        best = Some((h1 as u64, k1 as u64));
        let rest = y - a;
        if rest == 0.0 {
            break;
        }
        y = 1.0 / rest;
    }
    best
}

/// Why a value has no text as a cell shows it under a number format ([`cell_text`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellFormatError {
    /// The value cannot be shown under the code: a negative number or one past 9999-12-31 under
    /// a date or time code, which Excel's cell shows as a row of `#`.
    Unshowable,
    /// The renderer cannot model this value under the supplied code.
    NotModelled,
}

/// The numeric cell value with Excel's PrecisionAsDisplayed setting enabled.
/// The number format uses invariant OOXML punctuation. The rounding families are
/// measured in the ww36 `pad-matrix.tsv` readback. Unsupported formats return `None`.
pub fn round_displayed_precision(value: f64, code: &str) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some(0.0);
    }
    let sections = sections(code);
    if sections.iter().any(|section| condition_of(section).is_some()) {
        return None;
    }
    let (section, _) = choose(&sections, value).ok()?;
    let code = strip_tokens(&section).ok()?.code;
    let code = code.trim();
    let decimal = crate::number_text::decimal(value);
    if code.eq_ignore_ascii_case("General") {
        return decimal.text().parse().ok();
    }

    let profile = crate::locale::format_profile(crate::locale::LocaleId::EnUs);
    if let Some(fraction) = fraction_layout(code, &profile).ok()? {
        if fraction.percents != 0 || fraction.denominator_commas != 0 {
            return None;
        }
        let DenominatorCalculation::Approximate(width) = fraction.denominator else {
            return None;
        };
        let field = &fraction.denominator_field;
        if !field.iter().all(|c| matches!(c, '?' | '#')) && !field.iter().all(|c| *c == '0') {
            return None;
        }
        let mixed = !fraction.integer.is_empty();
        let magnitude = value.abs();
        let whole = if mixed { magnitude.floor() } else { 0.0 };
        let (numerator, denominator) = fraction.approximate(magnitude - whole, width, mixed).ok()?;
        let numerator = whole * denominator as f64 + numerator as f64;
        // Keep the integer numerator exact until the single binary64 division.
        return (numerator < (1_u64 << 53) as f64)
            .then(|| (numerator / denominator as f64).copysign(value));
    }

    let (mantissa, exponent) = code
        .split_once("E+")
        .or_else(|| code.split_once("E-"))
        .map_or((code, None), |(mantissa, exponent)| (mantissa, Some(exponent)));
    if exponent.is_none()
        && matches!(datetime::classify_datetime_format(code, '.'),
            datetime::DateTimeFormat::DateTime | datetime::DateTimeFormat::NamedDateTime)
    {
        return decimal.text().parse().ok();
    }
    let mantissa = mantissa.strip_prefix('-').unwrap_or(mantissa);
    let percent = mantissa.ends_with('%');
    let mantissa = mantissa.strip_suffix('%').unwrap_or(mantissa);
    let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digit = |c| matches!(c, '0' | '#' | '?');
    if integer.is_empty() || integer.starts_with(',') || integer.ends_with(',')
        || !integer.chars().all(|c| digit(c) || c == ',') || !fraction.chars().all(digit)
    {
        return None;
    }
    let places = i32::try_from(fraction.len()).ok()?;
    let position = if let Some(exponent) = exponent {
        if integer != "0" || percent || exponent.is_empty() || !exponent.bytes().all(|c| c == b'0') {
            return None;
        }
        decimal.magnitude() - places
    } else {
        -places - if percent { 2 } else { 0 }
    };
    let rounded = decimal.round_at(position, Direction::Nearest).unwrap_or(decimal);
    let number = rounded.text().parse::<f64>().ok()?;
    number.is_finite().then_some(if number == 0.0 { 0.0 } else { number })
}

/// Renders a cell's value under the number format `code` (dc-09v). Numbers and text use the
/// same renderer as TEXT. A logical keeps its original spelling.
/// An error or an array gets no text here (`NotModelled`): the caller shows it
/// as it shows it unformatted. The column's width is not applied: a skin that clips or shows `#`
/// for a number wider than its column does so itself.
pub fn cell_text(
    profile: &FormatProfile,
    system: DateSystem,
    value: &crate::value::CalcValue,
    code: &str,
) -> Result<String, CellFormatError> {
    // OOXML cell formats use invariant punctuation. Their output separators still
    // come from the host. Formula TEXT retains its separate localized-code contract.
    let profile = &FormatProfile {
        format_code_decimal_token: ".",
        format_code_group_token: ",",
        format_code_token_policy: crate::locale::FormatCodeTokenPolicy::InvariantExcel,
        ..*profile
    };
    render_cell_text(profile, system, value, code)
}

/// A cell value under a format entered using the selected locale's punctuation.
/// Uses the same value renderer as workbook formats and formula TEXT.
pub fn cell_text_localized(
    profile: &FormatProfile,
    system: DateSystem,
    value: &crate::value::CalcValue,
    code: &str,
) -> Result<String, CellFormatError> {
    render_cell_text(&localized_code_profile(profile), system, value, code)
}

fn render_cell_text(
    profile: &FormatProfile,
    system: DateSystem,
    value: &crate::value::CalcValue,
    code: &str,
) -> Result<String, CellFormatError> {
    use crate::value::CoreRef;
    let failure = |failure: Failure| match failure {
        Failure::Value => CellFormatError::Unshowable,
        Failure::NotModelled => CellFormatError::NotModelled,
    };
    let core = value.core_ref();
    if matches!(core, CoreRef::Number(_) | CoreRef::Text(_)) && has_repeated_format_tag(code) {
        return Err(CellFormatError::Unshowable);
    }
    match core {
        CoreRef::Number(number) if value.is_excel_overflow() => {
            render_text_overflow(profile, number, code).map_err(failure)
        }
        CoreRef::Number(number) => render_text(profile, system, number, code).map_err(failure),
        CoreRef::Text(text) => {
            render_text_of_text(&text.to_string_lossy(), code, profile).map_err(failure)
        }
        CoreRef::Logical(true) => Ok("TRUE".to_owned()),
        CoreRef::Logical(false) => Ok("FALSE".to_owned()),
        CoreRef::Empty => Ok(String::new()),
        _ => Err(CellFormatError::NotModelled),
    }
}

/// The color a number format's section gives the text a cell shows: one of the eight Excel names
/// (`[Red]`), or an entry of the workbook's 56-color palette (`[Color10]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatColor {
    /// Excel's named black format color.
    Black,
    /// Excel's named blue format color.
    Blue,
    /// Excel's named cyan format color.
    Cyan,
    /// Excel's named green format color.
    Green,
    /// Excel's named magenta format color.
    Magenta,
    /// Excel's named red format color.
    Red,
    /// Excel's named white format color.
    White,
    /// Excel's named yellow format color.
    Yellow,
    /// `[ColorN]`, N from 1 to 56: the palette entry a workbook may redefine
    /// (`<indexedColors>`, its entry N + 7).
    Palette(u8),
}

/// Excel's default 56-color palette, `[Color1]` to `[Color56]`. Excel 16.0.20430 showed
/// `[Color10]`, `[Color45]` and `[Color53]` as entries 10, 45 and 53 here (calc-host's
/// `tests/fixtures/dc_09v/excel-shown.json`).
pub const DEFAULT_PALETTE: [&str; 56] = [
    "#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#ff00ff", "#00ffff",
    "#800000", "#008000", "#000080", "#808000", "#800080", "#008080", "#c0c0c0", "#808080",
    "#9999ff", "#993366", "#ffffcc", "#ccffff", "#660066", "#ff8080", "#0066cc", "#ccccff",
    "#000080", "#ff00ff", "#ffff00", "#00ffff", "#800080", "#800000", "#008080", "#0000ff",
    "#00ccff", "#ccffff", "#ccffcc", "#ffff99", "#99ccff", "#ff99cc", "#cc99ff", "#ffcc99",
    "#3366ff", "#33cccc", "#99cc00", "#ffcc00", "#ff9900", "#ff6600", "#666699", "#969696",
    "#003366", "#339966", "#003300", "#333300", "#993300", "#993366", "#333399", "#333333",
];

impl FormatColor {
    /// The color's RGB, as `#rrggbb`: a named color's, or the palette entry's in Excel's default
    /// palette (a workbook that redefines its palette is read by the caller).
    pub const fn rgb(self) -> &'static str {
        match self {
            FormatColor::Palette(index) => DEFAULT_PALETTE[(index as usize).saturating_sub(1) % 56],
            FormatColor::Black => "#000000",
            FormatColor::Blue => "#0000ff",
            FormatColor::Cyan => "#00ffff",
            FormatColor::Green => "#00ff00",
            FormatColor::Magenta => "#ff00ff",
            FormatColor::Red => "#ff0000",
            FormatColor::White => "#ffffff",
            FormatColor::Yellow => "#ffff00",
        }
    }
}

/// The index (from 0, in the code split at `;`) of the section a cell's value is shown with, or
/// `None` when no section applies (the text of a code without a text section, an error, an array).
/// A number meets [`cell_text`]'s rule; a text takes the fourth section, or the only section when
/// it holds `@` (the rule [`cell_color`] and `cell_text` apply to text).
pub fn cell_section(code: &str, value: &crate::value::CalcValue) -> Option<usize> {
    use crate::value::CoreRef;
    let sections = sections(code);
    match value.core_ref() {
        CoreRef::Number(_) if value.is_excel_overflow() => choose_index(&sections, 0.0).ok().map(|c| c.0),
        CoreRef::Number(number) => choose_index(&sections, number).ok().map(|c| c.0),
        CoreRef::Text(_) => text_section_index(&sections),
        _ => None,
    }
}

/// The section a text is shown with: the fourth, or the only section when it holds `@`. The one
/// rule [`cell_section`] and the text renderer share.
fn text_section_index(sections: &[String]) -> Option<usize> {
    // The fourth section, or a last one with `@` (Excel 16.0.20625: TEXT("a", "; @") is " a").
    match sections.get(3) {
        Some(_) => Some(3),
        None if sections.last().is_some_and(|last| has_text_placeholder(last)) => Some(sections.len() - 1),
        None => None,
    }
}

/// Returns the color named by a leading bracketed token in the format section selected for
/// `value`, or `None` when no section or color applies.
pub fn cell_color(code: &str, value: &crate::value::CalcValue) -> Option<FormatColor> {
    use crate::value::CoreRef;
    let sections = sections(code);
    let section = match value.core_ref() {
        CoreRef::Number(_) if value.is_excel_overflow() => choose(&sections, 0.0).ok()?.0,
        CoreRef::Number(number) => choose(&sections, number).ok()?.0,
        CoreRef::Text(_) => match sections.get(3) {
            Some(section) => section.clone(),
            None if sections.len() == 1 && sections[0].contains('@') => sections[0].clone(),
            None => return None,
        },
        _ => return None,
    };
    let mut rest = section.as_str();
    while let Some((token, after)) = bracket(rest) {
        let color = match token.to_ascii_lowercase().as_str() {
            "black" => Some(FormatColor::Black),
            "blue" => Some(FormatColor::Blue),
            "cyan" => Some(FormatColor::Cyan),
            "green" => Some(FormatColor::Green),
            "magenta" => Some(FormatColor::Magenta),
            "red" => Some(FormatColor::Red),
            "white" => Some(FormatColor::White),
            "yellow" => Some(FormatColor::Yellow),
            other => other
                .strip_prefix("color")
                .and_then(|digits| digits.parse::<u8>().ok())
                .filter(|index| (1..=56).contains(index))
                .map(FormatColor::Palette),
        };
        if color.is_some() {
            return color;
        }
        rest = after;
    }
    None
}

/// A declared date-name locale supplies all profile fields used by these date-only
/// sections. Host separators and designators remain unavailable; admit only fields
/// that never read them, then use the same formatter with the locale the code names.
pub(crate) fn text_declared_date_locale(
    system: DateSystem,
    value: f64,
    code: &str,
    separators: Option<(&str, &str)>,
) -> Rendered {
    let sections = sections(code);
    if invalid_datetime_sections(&sections, '.') && invalid_datetime_sections(&sections, ',') {
        return Err(Failure::Value);
    }
    if sections
        .iter()
        .any(|section| condition_of(section).is_some())
    {
        return Err(Failure::NotModelled);
    }
    let (section, _) = choose(&sections, value).map_err(|_| Failure::NotModelled)?;
    let stripped = strip_tokens(&section).map_err(|_| Failure::NotModelled)?;
    let dot_date_format = datetime::classify_datetime_format(&stripped.code, '.');
    let (calendar, body) = calendar_and_body(&section, &stripped, &dot_date_format)?;
    let hijri = calendar.is_some_and(datetime::Calendar::is_hijri);
    let b2_bounds = calendar.is_some_and(datetime::Calendar::has_b2_bounds);
    let lone_elapsed = lone_elapsed_code(if b2_bounds { body.trim() } else { body });
    if value < 0.0 && !lone_elapsed && ['.', ','].into_iter().all(|decimal| {
        datetime::classify_datetime_format(&stripped.code, decimal) != datetime::DateTimeFormat::Other
    }) {
        return Err(Failure::Value);
    }
    let body_lower = body.to_ascii_lowercase();
    let names_available = hijri
        || matches!(calendar, Some(
            datetime::Calendar::PackedGregorian { .. }
            | datetime::Calendar::JapaneseEra(_) | datetime::Calendar::Taiwan(_) | datetime::Calendar::Saka(_)
        ))
        || names::tagged_designator(stripped.name_lcid, true).is_some()
        || !["mmm", "ddd", "aaa"].iter().any(|token| body_lower.contains(token));
    let known_dot = separators.is_some_and(|(decimal, group)| decimal == "." && group != ".");
    let numeric_calendar = body_lower.bytes().all(|byte| {
        matches!(byte, b'y' | b'm' | b'd' | b'a' | b'h' | b's' | b'b' | b'e' | b'g' | b'-' | b',' | b' ')
            || (known_dot && matches!(byte, b'.' | b'0'))
    });
    // Number separators do not supply the host date and time separators.
    // A locale tag alone also leaves literal-only formats to the host profile.
    let tagged_date = stripped.locale_declared && dot_date_format != datetime::DateTimeFormat::Other;
    if (calendar.is_some() || tagged_date) && names_available && (numeric_calendar || lone_elapsed) {
        let mut profile = crate::locale::format_profile(crate::locale::LocaleId::EnZa);
        if let Some((decimal, group)) = separators {
            profile = profile.with_separators(decimal, group).ok_or(Failure::NotModelled)?;
        }
        return text(&profile, system, value, code);
    }
    let locale = stripped.name_locale.ok_or(Failure::NotModelled)?;
    if stripped.code.trim().is_empty()
        || !stripped.code.chars().all(|c| {
            matches!(
                c,
                'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'g' | 'G' | 'e' | 'E' | ' '
            )
        })
    {
        return Err(Failure::NotModelled);
    }
    text(&crate::locale::format_profile(locale), system, value, code)
}

/// TEXT of a qualified exponent-field-2047 overflow number under `code` (dc-j9k.57,
/// Excel 16.0.20527). Section selection and bracket conditions evaluate the overflow NaN as `0.0`.
/// Within the chosen section: `General` (including with literals) and `@` render the unsigned
/// General representation; empty/literal sections render their literals; scientific sections render
/// `0.0`; fixed numeric, date and fraction sections return `#VALUE!`.
pub(crate) fn text_overflow(profile: &FormatProfile, value: f64, code: &str) -> Rendered {
    render_text_overflow(&localized_code_profile(profile), value, code)
}

fn has_general_keyword(section: &str) -> bool {
    let bytes = section.as_bytes();
    let (mut at, mut quoted, mut escaped) = (0, false, false);
    while at < bytes.len() {
        if escaped {
            escaped = false;
            at += 1;
            continue;
        }
        match bytes[at] {
            b'\\' => {
                escaped = true;
                at += 1;
            }
            b'"' => {
                quoted = !quoted;
                at += 1;
            }
            _ if !quoted
                && bytes
                    .get(at..at + 7)
                    .is_some_and(|head| head.eq_ignore_ascii_case(b"general")) =>
            {
                return true;
            }
            _ => at += 1,
        }
    }
    false
}

fn render_text_overflow(profile: &FormatProfile, value: f64, code: &str) -> Rendered {
    use datetime::DateTimeFormat::{DateTime, InvalidDateTime, NamedDateTime};
    if !value.is_nan() {
        return Err(Failure::Value);
    }
    if code.is_empty() {
        return Ok(String::new());
    }
    let sections = sections(code);
    let (section, _) = choose(&sections, 0.0)?;
    let stripped = strip_tokens(&section)?.code;
    if stripped.trim().eq_ignore_ascii_case("general") {
        return Ok(general(profile, value));
    }
    if has_general_keyword(&stripped) {
        let parsed = items(&stripped, profile)?;
        if parsed.iter().any(|i| matches!(i, Item::Digit(_))) {
            return Err(Failure::Value);
        }
        let mut out = String::new();
        for item in &parsed {
            match item {
                Item::General => out.push_str(&general(profile, value)),
                other => out.push_str(&literal_text(other, profile)?),
            }
        }
        return Ok(out);
    }
    let code_decimal = profile
        .format_code_decimal_token
        .chars()
        .next()
        .unwrap_or('.');
    let date_format = datetime::classify_datetime_format(&stripped, code_decimal);
    if matches!(date_format, DateTime | NamedDateTime | InvalidDateTime) {
        return Err(Failure::Value);
    }
    if mixed_fraction_under_space_grouping(&stripped, profile) {
        return Err(Failure::Value);
    }
    if matches!(
        fraction_layout(&stripped, profile),
        Ok(Some(_)) | Err(Failure::Value)
    ) {
        return Err(Failure::Value);
    }
    let mut parsed = items(&stripped, profile)?;
    if !parsed.iter().any(|i| matches!(i, Item::Digit(_))) {
        if measured_host(profile) && profile.format_code_group_token == " " {
            parsed.dedup_by(|a, b| *a == Item::Group && *b == Item::Group);
            for item in &mut parsed {
                if *item == Item::Group {
                    *item = Item::Literal(" ".to_owned());
                }
            }
        }
        if parsed.iter().any(|i| matches!(i, Item::TextPlaceholder)) {
            return Ok(general(profile, value));
        }
        if parsed
            .iter()
            .any(|i| matches!(i, Item::Point | Item::Group | Item::Exponent(_)))
        {
            return Err(Failure::Value);
        }
        return parsed
            .iter()
            .map(|i| literal_text(i, profile))
            .collect::<Result<String, Failure>>();
    }
    if parsed.iter().any(|i| matches!(i, Item::Exponent(_)))
        && !parsed.iter().any(|i| matches!(i, Item::TextPlaceholder))
    {
        return numeric(profile, 0.0, &parsed, false, None, None);
    }
    Err(Failure::Value)
}

/// TEXT of a number under `code`.
pub(crate) fn text(
    profile: &FormatProfile,
    system: DateSystem,
    value: f64,
    code: &str,
) -> Rendered {
    // Excel 16.0.20527: TEXT(-0.1, "") is "-"; positive values
    // produce empty text. This is specific to TEXT's empty code.
    if code.is_empty() && value.is_finite() {
        return Ok(if value < 0.0 { "-" } else { "" }.to_owned());
    }
    if code_rejected(code, profile) {
        return Err(Failure::Value);
    }
    if value.is_finite()
        && (literal_scientific_code(code)
            || (profile.decimal_separator == "."
                && profile.thousands_separator == ","
                && literal_scientific_parts(code).is_some())
            || (profile.decimal_separator == "."
                && profile.thousands_separator != "."
                && literal_scientific_decimal_code(code)))
    {
        return literal_scientific(profile, value, code);
    }
    render_text(&localized_code_profile(profile), system, value, code)
}

// Formula TEXT reads host punctuation in its code; cell_text supplies invariant tokens.
// Both call the same section parser and value renderer.
fn localized_code_profile(profile: &FormatProfile) -> FormatProfile {
    FormatProfile {
        format_code_decimal_token: profile.decimal_separator,
        format_code_group_token: profile.thousands_separator,
        format_code_token_policy: crate::locale::FormatCodeTokenPolicy::LocalizedExcel,
        ..*profile
    }
}

fn invalid_datetime_sections(sections: &[String], decimal: char) -> bool {
    use datetime::DateTimeFormat::{DateTime, InvalidDateTime, NamedDateTime};
    sections.iter().enumerate().any(|(index, section)| {
        strip_tokens(section).is_ok_and(|section| {
            let kind = datetime::classify_datetime_format(&section.code, decimal);
            kind == InvalidDateTime || (index == 3 && matches!(kind, DateTime | NamedDateTime))
        })
    })
}

fn lone_elapsed_code(section: &str) -> bool {
    bracket(section).is_some_and(|(token, rest)| rest.is_empty() && is_elapsed(token))
}

fn calendar_and_body<'a>(
    mut section: &str,
    stripped: &'a Stripped,
    date_format: &datetime::DateTimeFormat,
) -> Result<(Option<datetime::Calendar>, &'a str), Failure> {
    use datetime::Calendar::{
        Gregorian, Hijri, JapaneseEra, KoreanDangi, PackedGregorian, PackedHijri, Saka, Taiwan, ThaiBuddhist,
    };
    use datetime::GregorianNames;

    let (calendar, body) = datetime::calendar_prefix(&stripped.code);
    if let Some(id) = stripped.packed_calendar
        && matches!(date_format, datetime::DateTimeFormat::DateTime | datetime::DateTimeFormat::NamedDateTime)
    {
        // When the active section has no tag, its fields precede the
        // inherited calendar's year shift.
        let position = stripped.locale_position.unwrap_or_else(|| stripped.code.chars().count());
        let prefix_length = stripped.code.len() - body.len();
        let preceded_by_b2 = calendar == Some(Hijri) && position >= 2;
        if !matches!(id, 6 | 23) && preceded_by_b2 && position < prefix_length {
            return Err(Failure::Value);
        }
        let tag = datetime::SolarTag {
            position: position.saturating_sub(prefix_length),
            preceded_by_b2,
        };
        let packed = match id {
            1 => PackedGregorian { tag, names: GregorianNames::Localized },
            2 => PackedGregorian { tag, names: GregorianNames::English },
            3 => JapaneseEra(tag),
            4 => Taiwan(tag),
            5 => KoreanDangi(tag),
            6 | 23 => PackedHijri { um_al_qura: id == 23, preceded_by_b2 },
            7 => ThaiBuddhist(tag),
            9 => PackedGregorian { tag, names: GregorianNames::French },
            10 => PackedGregorian { tag, names: GregorianNames::LevantineArabic },
            11 => PackedGregorian { tag, names: GregorianNames::Arabic },
            12 => PackedGregorian { tag, names: GregorianNames::ArabicFrench },
            13 | 21 => PackedGregorian { tag, names: GregorianNames::Host },
            16 => Saka(tag),
            _ => unreachable!("unsupported packed calendar"),
        };
        return Ok((Some(packed), body));
    }
    if calendar == Some(Hijri) {
        while let Some((token, rest)) = bracket(section) {
            if token.strip_prefix('$').and_then(|tag| tag.split_once('-')).is_some_and(|(_, locale)| !locale.is_empty()) {
                return Ok((Some(Gregorian), body));
            }
            section = rest;
        }
    }
    Ok((calendar, body))
}

fn render_text(profile: &FormatProfile, system: DateSystem, value: f64, code: &str) -> Rendered {
    use datetime::DateTimeFormat::{DateTime, NamedDateTime, Other};
    if !value.is_finite() {
        return Err(Failure::Value);
    }
    let sections = sections(code);
    let (index, signed_section) = choose_index(&sections, value)?;
    let section = &sections[index];
    let mut stripped = strip_tokens(section)?;
    if index != 0 {
        // Locale, calendar and decimal style come from the first section.
        // The tag's position and any currency symbol belong to the active one.
        if let Ok(first) = strip_tokens(&sections[0]) {
            stripped.name_locale = first.name_locale;
            stripped.name_lcid = first.name_lcid;
            stripped.locale_declared = first.locale_declared;
            stripped.packed_calendar = first.packed_calendar;
            stripped.numbering = first.numbering;
        } else {
            stripped.numbering = None;
        }
    }
    let Stripped { name_locale, name_lcid, locale_declared, numbering, .. } = stripped;
    let decimal_digits = numbering.map(|style| style.digits);
    let code_decimal = profile
        .format_code_decimal_token
        .chars()
        .next()
        .unwrap_or('.');
    let mut date_format = datetime::classify_datetime_format(&stripped.code, code_decimal);
    // An exponent made entirely of literal digits can leave no placeholders for the
    // date classifier. Use the numeric lexer to distinguish its E token from an era.
    if date_format == DateTime
        && dot_comma_code(profile)
        && (stripped.code.contains("E+") || stripped.code.contains("E-"))
        && items(&stripped.code, profile).is_ok_and(|tokens| tokens.iter().any(|token| matches!(token, Item::Exponent(_))))
    {
        date_format = Other;
    }
    // Excel validates all sections even when the value uses only one of them.
    if measured_host(profile) && invalid_datetime_sections(&sections, code_decimal) {
        return Err(Failure::Value);
    }
    let (calendar, body) = calendar_and_body(section, &stripped, &date_format)?;
    if calendar.is_some() && body.is_empty() {
        return Ok(if value < 0.0 && !signed_section { "-" } else { "" }.to_owned());
    }
    // After a calendar prefix with no date token, the rest is literal text: the point and `/` too
    // (Excel 16.0.20625 en-ZA: TEXT(1.25, "b1.") is ".", TEXT(-86.4, "b2c.a") is "-c.a").
    if calendar.is_some() && date_format == Other && !has_text_placeholder(body) && measured_host(profile) {
        let literal = literal_section(body);
        return Ok(if value < 0.0 && !signed_section { format!("-{literal}") } else { literal });
    }
    let stripped = body;
    if stripped.trim().eq_ignore_ascii_case("general") {
        let shown = general(profile, if signed_section { value.abs() } else { value });
        if let Some(numbering) = numbering {
            return Ok(numbering.general(&shown, profile.decimal_separator));
        }
        return Ok(shown);
    }
    let magnitude_only = signed_section;
    if measured_host(profile)
        && (calendar.is_some_and(datetime::Calendar::is_hijri)
            || !locale_declared || name_locale != Some(crate::locale::LocaleId::JaJp))
        && datetime::has_invalid_exponent(&stripped)
    {
        return Err(Failure::Value);
    }
    if matches!(date_format, DateTime | NamedDateTime) {
        // Excel 20527 en-ZA: a code that begins with A/P (`A/P h`, `a/p h`) is #VALUE!; after
        // another token, A/P is a literal and hours are 24-hour (`h A/P` gives `18 A/P`).
        if stripped
            .get(..3)
            .is_some_and(|head| head.eq_ignore_ascii_case("a/p"))
            && measured_host(profile)
            && !locale_declared
        {
            return Err(Failure::Value);
        }
        // A run of group tokens writes one (Excel 16.0.20625 en-ZA: TEXT(0, "  Y") is " 00").
        let collapsed = match profile.format_code_group_token {
            " " if measured_host(profile) => Some(collapse_group_runs(stripped, ' ')),
            "," if measured_host(profile) => Some(collapse_group_runs(stripped, ',')),
            _ => None,
        };
        let rendered = datetime::render_with_datetime_tokens(
            profile,
            system,
            value,
            collapsed.as_deref().unwrap_or(stripped),
            name_locale,
            name_lcid,
            !locale_declared,
            calendar,
            numbering,
        )?;
        return Ok(if value < 0.0 && !signed_section { format!("-{rendered}") } else { rendered });
    }
    if mixed_fraction_under_space_grouping(&stripped, profile) {
        return Err(Failure::Value);
    }
    if let Some(layout) = fraction_layout(&stripped, profile)? {
        return layout.render(profile, value, !magnitude_only, decimal_digits);
    }
    let mut items = items(&stripped, profile)?;
    let comma = (dot_comma_code(profile) && stripped.contains(profile.format_code_group_token))
        .then(|| resolve_commas(&mut items, profile.format_code_group_token))
        .transpose()?;
    // Excel 16.0.20527 treats a digit-literal integer part as having an
    // implicit optional placeholder before the decimal: TEXT(4186,"1.0")
    // is "14186.0" and TEXT(0.5977337408497776,"12.34") is "121.34"
    // in the recorded bank. The decimal separator must be the code's token.
    if dot_comma_code(profile) {
        if let Some(point) = items.iter().position(|item| *item == Item::Point)
            && !items[..point].iter().any(|item| matches!(item, Item::Digit(_)))
        {
            items.insert(point, Item::Digit('#'));
        }
    } else if profile.format_code_decimal_token == "." && plain_decimal_code(&stripped) {
        let whole = stripped
            .strip_prefix('-')
            .unwrap_or(&stripped)
            .split_once('.')
            .unwrap()
            .0;
        if !whole.contains('0')
            && let Some(point) = items.iter().position(|item| *item == Item::Point)
        {
            items.insert(point, Item::Digit('#'));
        }
    }
    let scientific_tokens = dot_comma_code(profile) && items.iter().any(|item| matches!(item, Item::Exponent(_)));
    if !scientific_tokens && !items.iter().any(|i| matches!(i, Item::Digit(_))) {
        // Fn8 literal-only controls: a run of ordinary-space grouping tokens
        // writes one space. Numeric grouping and trailing scaling stay below.
        if measured_host(profile) && profile.format_code_group_token == " " {
            items.dedup_by(|a, b| *a == Item::Group && *b == Item::Group);
            for item in &mut items {
                if *item == Item::Group {
                    *item = Item::Literal(" ".to_owned());
                }
            }
        }
        // A section of literals alone writes them (an empty one writes nothing).
        if items
            .iter()
            .any(|i| matches!(i, Item::Point | Item::Group | Item::Exponent(_)))
        {
            return Err(Failure::NotModelled);
        }
        if items.iter().any(|i| matches!(i, Item::TextPlaceholder)) {
            // Fn4 qt001..qt030: active @ and @! select General for numbers,
            // including values whose full numeric text has different precision.
            return Ok(general(
                profile,
                if signed_section { value.abs() } else { value },
            ));
        }
        let literal = items
            .iter()
            .map(|i| literal_text(i, profile))
            .collect::<Result<String, Failure>>()?;
        // Keep the ordinary automatic sign when section selection has not
        // suppressed it, even for quoted text (fn4 qt008), and for an empty section (Excel
        // 16.0.20625: TEXT(-1.25, "\"\"") and TEXT(-1.25, ";@") are -).
        // An integer code without a zero placeholder scales and rounds before deciding
        // whether to show its automatic sign. Quoted literals do not (Excel
        // 16.0.20527: TEXT(-0.1,"365") is "365", but TEXT(-0.1,"\"abc\"") is "-abc").
        // A section with a literal digit is a number section (dc-8aior, Excel 16.0.20625 en-ZA:
        // TEXT(-0.005, "5154Zc") is 5154Zc, TEXT(-1.25, "Z 1") is -Z 1).
        let magnitude = scaled_magnitude(value, &items, comma.as_ref().map_or(0, |layout| layout.scale));
        let rounded_digit_zero = magnitude.is_finite()
            && (integer_code(&stripped)
            || items.iter().any(|item| matches!(item, Item::LiteralDigit(_)))
            || literal_integer_code(
                &stripped,
                profile.decimal_separator,
                profile.thousands_separator,
            ))
            && digits(magnitude, 0).0.is_empty();
        return Ok(
            if value < 0.0 && !signed_section && !rounded_digit_zero {
                format!("-{literal}")
            } else {
                literal
            },
        );
    }
    if items.iter().any(|i| matches!(i, Item::TextPlaceholder)) {
        return Err(Failure::NotModelled);
    }
    numeric(profile, value, &items, !magnitude_only, comma, decimal_digits)
}

/// TEXT of a text value under `code`: the fourth section, or a first section holding `@`, with
/// `@` written as the text; otherwise the text as it is.
pub(crate) fn text_of_text(text: &str, code: &str, profile: &FormatProfile) -> Rendered {
    if code_rejected(code, profile) {
        return Err(Failure::Value);
    }
    let localized = localized_code_profile(profile);
    // Excel reads every number section before it writes a text (Excel 16.0.20625 en-ZA:
    // TEXT("a", "# ?/?"), "0 0/0" and "0//0" are #VALUE!, as they are for a number): a section the
    // number route rejects as it reads it rejects the text too.
    if measured_host(profile) {
        let sections = sections(code);
        let text_index = text_section_index(&sections);
        for (index, section) in sections.iter().enumerate() {
            if Some(index) != text_index
                && section.contains('/')
                && render_text(&localized, DateSystem::System1900, 0.0, section) == Err(Failure::Value)
            {
                return Err(Failure::Value);
            }
        }
    }
    render_text_of_text(text, code, &localized)
}

/// Whether Excel rejects TEXT's `code` before it formats any value (dc-l9ro1): measured on the
/// host whose decimal separator is `.`.
fn code_rejected(code: &str, profile: &FormatProfile) -> bool {
    measured_host(profile) && profile.decimal_separator == "." && code_check::rejected(code, '.')
}
fn render_text_of_text(text: &str, code: &str, profile: &FormatProfile) -> Rendered {
    let sections = sections(code);
    let Some(index) = text_section_index(&sections) else {
        return Ok(text.to_owned());
    };
    let stripped = strip_tokens(&sections[index])?.code;
    let (_, body) = datetime::calendar_prefix(&stripped);
    let mut items = items(body, profile)?;
    // A run of group tokens writes one (Excel 16.0.20625 en-ZA: TEXT("a", "  @") is " a"); an
    // escaped or quoted `@` is a literal (TEXT("a", "@\\@") is "a@").
    items.dedup_by(|a, b| *a == Item::Group && *b == Item::Group);
    let mut out = String::new();
    for item in &items {
        match item {
            Item::TextPlaceholder => out.push_str(text),
            item => out.push_str(&literal_text(item, profile)?),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::format_profile;

    fn host() -> FormatProfile {
        format_profile(LocaleId::CurrentExcelHost)
            .with_separators(".", " ")
            .expect("separators")
    }

    fn t(value: f64, code: &str) -> Rendered {
        text(&host(), DateSystem::System1900, value, code)
    }

    /// Excel 16.0.20625 (sweep280 numbers/TEXT-panic.txt): percent signs that scale a number past
    /// the binary64 range give #VALUE!; the digit writer never sees infinity.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percent_past_the_range_is_value_error() {
        for (value, code) in [
            (1e307, "0%"),
            (1e307, "0.00%"),
            (1e307, "#,##0%"),
            (1e306, "0%%"),
            (-1e307, "0%"),
            (-1e307, "0%;0%"),
            (f64::MAX, "0%"),
            (f64::MAX, "0,,%"),
            (f64::MAX, "0.0%;0;0"),
        ] {
            assert_eq!(t(value, code), Err(Failure::Value), "TEXT({value:e}, {code:?})");
        }
        assert_eq!(t(1e307, "0.0E+00%").as_deref(), Ok("1.0E+307%"));
    }

    /// Rows of the TEXT deep fuzz (lane fzb1, seed 1) and lane fxc2's code lab, Excel 16.0.20625
    /// en-ZA with "." and " " through Touchstone (2026-12-11/12): the space is the group token.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn space_group_token_rows_of_the_deep_fuzz() {
        let minus_half_cent = f64::from_bits(0xbf74_7ae1_47ae_147b);
        for (value, code, excel) in [
            // dc-pti8e: a space between two digits groups, one after the last digit scales.
            (1.0, "0 a,,XX2Z", "1a,,XX2Z"),
            (60.0, " 0 a1Z", " 60a1Z"),
            (-1.0, "4,3X24 5Z30", "-4,3X245Z31"),
            (1234.5678, "0 .", "1."),
            (1234.5678, "1 .", "11."),
            (1234.5678, ". .", "1.."),
            (0.5, "c5 .ZZ4", "c51.ZZ4"),
            (0.5, "4 .X5 13ac", "41.X513ac"),
            (-1.0, "13 a..Z", "-13a1..Z"),
            (0.0, "  ", " "),
            // dc-j6wz8: literals after the point are written once.
            (0.0, "-55.-2Z0 5", "-55.-2Z05"),
            (0.5, ",.30", ",.35"),
            (0.0, ".a0.", ".a0."),
            (-1.0, ",..0", "-,1..0"),
            // dc-8aior: a number section that shows no digit writes no sign for a value that rounds to 0.
            (minus_half_cent, "5154Zc", "5154Zc"),
            (minus_half_cent, "354_2", "354 "),
            (-1.25, "Z 1", "-Z 1"),
            (-1.25, "aa", "-aa"),
            // An empty section used for a negative writes the sign.
            (-1.25, "\"\"", "-"),
            (-1.25, ";@", "-"),
            (0.0, ";;@", ""),
            // Decimal places after the last nonzero digit write by their own placeholder.
            (0.0, ".#0", ".0"),
            (0.0, ".?0", ". 0"),
            (1.25, ".a#", "1.a3"),
            (0.0, ".a?", ".a "),
            (1234.5678, ".%#", "123456.%8"),
            // A lowercase e is the era year; a run of spaces in a date section is one space.
            (0.0, " e-", " 1900-"),
            (1234.5678, "e-Y", "1903-03"),
            (0.0, "  Y", " 00"),
            (0.0, "  ab", " a43"),
            // Fractional seconds follow a year token too.
            (1234.5678, "b.0", "46.9"),
            (0.004, "Y.0", "00.6"),
            (0.004, "e.0", "1900.6"),
            // After a calendar prefix with no date token the rest is literal.
            (1.25, "b1.", "."),
            (-1.25, "b1/", "-/"),
            (-86.43110155045109, "b2c.a", "-c.a"),
            // dc-15h9e: a point in a fraction is a literal; the numerator stands before it when no
            // placeholder does, and the denominator is then written as decimal places.
            (1.25, "./0", "5./4"),
            (1.25, "0a./0", "1a1./4"),
            (1.25, "1./0", "15./4"),
            (0.5, "./00", "1./20"),
            (0.5, "0/00", "1/02"),
            (1.25, ".1/0", "5.1/4"),
            (0.5, ".a0/0", "1.a0/2"),
            (1234.567, "./1a.", "1234567./1a000."),
            (0.5, "0/4a.", "1/4a."),
            (60.0, "0./4-5.", "300./4-5."),
            (12.5, "c55/2Zc1 5", "c55/25Zc15"),
            (0.0, "15 23.,3/2", "15230.,3/2"),
            (f64::from_bits(0xbf74_7ae1_47ae_1477), "1../2,.,", "-11../2,00.,"),
            (0.0, "-0/53-33.", "-0/53-33."),
            (-1.0, "Z0/5a_bc0.", "-Z1/5a c0."),
            // After any date token a point and zeros are fractional seconds; a month beside them
            // is a minute.
            (0.004, "Y,.0", "00,.6"),
            (0.004, "m.0", "5.6"),
            (0.004, "yyyy.0 mm", "1900.6 05"),
            (1234.5678, "d.0", "18.9"),
            // A separator run scales unless a digit follows it, or a literal with a digit or a
            // point after it.
            (1234567.891, "1 .0", "11234.6"),
            (1234567.891, "0 .a0", "1234567.a9"),
            (1234567.891, "0 ,0", "123456,8"),
            (1234567.891, ". .0", "1234..6"),
            (1234567.891, ".0 a", "1234.6a"),
            (1234567.891, ".0 a.", "1234567.9a."),
            (1234567.891, "1 .0 ", "11.2"),
            (f64::from_bits(0x4055_2588_28bc_86f0), "-4ca3 .5", "-4ca3.5"),
            (f64::from_bits(0x42dc_1221_8377_de40), "4X.21 X.", "4X123456789012345.21X."),
            // A later denominator field with a point adds the digits after it; after a point
            // before the `/`, each later place takes one spare denominator digit.
            (0.5, "0/4a.42", "3/4a.42"),
            (0.5, "0/4a4.4", "4/4a4.4"),
            (1234.567, "0/4a.04", "1234567/4000a.04"),
            (0.0, "51/1Z04X.42", "51/1Z04X.42"),
            (76.2766607595115, "a0/4c5.0", "a381/4c5.0"),
            // dc-adg2j: places after a later point write by runs; the digits after that point
            // weigh 10^-k after k placeholders.
            (0.5, "0/4a.?#", "1/4a. 0"),
            (0.5, "0/4a.0#", "1/4a.00"),
            (0.5, "0/4a.##", "1/4a."),
            (0.5, "0/4a.#1#", "1/4a.10"),
            (1234.567, "0/4a.019", "1235/4a.019"),
            (1234.567, "0/4a.1#9", "1235/4a.19"),
            (1234.567, "0/4a.01", "1234567/4000a.01"),
            (1.1228855501101014e-07, "a0/4c5.0", "a0/4c5.0"),
            (f64::from_bits(0x4037_66c0_8e55_ae4c), ",.5/X2-a0Z", ",198445491.5/X2-a4Z"),
            (f64::from_bits(0xbf74_7ae1_47ae_147b), "1 ./Zc1X0.0", "-11./Zc1X00.0"),
        ] {
            assert_eq!(t(value, code), Ok(excel.to_owned()), "TEXT({value}, {code:?})");
        }
        // dc-l9ro1: a code Excel rejects is #VALUE! for text and logical values too.
        for code in [
            "/4_YXZab-1", "1e2", "c/ac./c", "_", "0Y", "@;", "E-0", "0E-", "%E-", ".0/0", "0/0.", "./a.0", "0//0", "# ?/?",
            "2/-3 14_,", ". 0/0", "0 0/0",
        ] {
            assert_eq!(text_of_text("a", code, &host()), Err(Failure::Value), "TEXT(\"a\", {code:?})");
            assert_eq!(t(1.0, code), Err(Failure::Value), "TEXT(1, {code:?})");
        }
        assert_eq!(t(0.004, "Y.0000"), Err(Failure::Value));
        // A time that rounds past 9999-12-31 is #VALUE! (smart fuzz seed 20261241).
        let last_half_second = 2958465.999994213;
        assert_eq!(t(last_half_second, "[$-407]mmmm"), Err(Failure::Value));
        assert_eq!(t(last_half_second, "s"), Err(Failure::Value));
        assert_eq!(t(2958465.9999942, "mmmm"), Ok("December".to_owned()));
        assert_eq!(t(last_half_second, "[h]"), Ok("71003184".to_owned()));
        for (code, excel) in [
            ("\"@\"", "a"),
            (" *@", "a"),
            (" _@", "a"),
            ("@@", "aa"),
            (";@", "a"),
            ("; @", " a"),
            ("  @", " a"),
            ("*@@", "a"),
            ("@\\@", "a@"),
            ("b1@", "a"),
        ] {
            assert_eq!(text_of_text("a", code, &host()), Ok(excel.to_owned()), "TEXT(\"a\", {code:?})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn stored_cell_formats_keep_invariant_tokens_under_localized_formula_separators() {
        let value = crate::value::CalcValue::number(1234567.891);
        assert_eq!(
            cell_text(&host(), DateSystem::System1900, &value, "#,##0.00"),
            Ok("1 234 567.89".into())
        );
        assert_eq!(t(1234567.891, "#,##0"), Ok("1234,568".into()));
        let german = format_profile(LocaleId::DeDe)
            .with_separators(",", ".")
            .unwrap();
        assert_eq!(
            cell_text(&german, DateSystem::System1900, &value, "#,##0.00"),
            Ok("1.234.567,89".into())
        );
        assert_eq!(
            cell_text(
                &german,
                DateSystem::System1900,
                &crate::value::CalcValue::number(45234.567),
                "dd.mm.yyyy"
            ),
            Ok("04.11.2023".into())
        );
        assert_eq!(
            cell_text(
                &german,
                DateSystem::System1900,
                &crate::value::CalcValue::number(12.5),
                "\"v1.2,3 \"0.00"
            ),
            Ok("v1.2,3 12,50".into())
        );
    }

    /// Fraction codes as Excel 16.0.20430 showed them (`Range.Text` of a cell, en-US separators;
    /// apps/dna-onecalc/tests/fixtures/formats holds all 10,000 rows, replayed by that crate).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fractions_render_as_excel_did() {
        let profile = format_profile(LocaleId::EnUs);
        let cell = |value: f64, code: &str| {
            cell_text(
                &profile,
                DateSystem::System1900,
                &crate::value::CalcValue::number(value),
                code,
            )
        };
        let rows: &[(f64, &str, &str)] = &[
            // The fraction alone: improper, the last convergent within the denominator's digits.
            (1234.5678, "?/?", "8642/7"),
            (1234.5678, "??/??", "100000/81"),
            (0.99, "??/??", "98/99"),
            (0.9, "?/?", "8/9"),
            (0.1, "?/?", "0/1"),
            (0.7, "?/?", "2/3"),
            (-0.004, "?/?", "0/1"),
            (-0.004, "???/???", "-  1/250"),
            (0.5, "??/??", " 1/2 "),
            (0.285, "?/100", "29/100"),
            (1.005, "?/100", "101/100"),
            (1.5, "0/4", "6/4"),
            (0.0625, "00/00", "01/16"),
            (0.3333333, "?/8", "3/8"),
            (0.3333333, "?/?%", "100/3%"),
            // An integer part.
            (1234.5678, "# ?/?", "1234 4/7"),
            (1234.5678, "# ??/??", "1234 46/81"),
            (-1234.5, "# ??/??", "-1234  1/2 "),
            (0.5, "# ?/?", " 1/2"),
            (0.5, "# ??/??", "  1/2 "),
            (0.5, "# #/#", "1/2"),
            (0.5, "0 ?/?", "0 1/2"),
            (0.5, "? ?/?", "  1/2"),
            (2.999, "# ?/?", "3    "),
            (0.99, "# ?/?", "1    "),
            (0.99, "# ??/??", " 98/99"),
            (0.0, "# ?/?", "0    "),
            (0.0, "# #/#", "0"),
            (0.0, "# ??/16", "0      "),
            (0.0, "# 0/0", "0/1"),
            (1.0, "# 0/0", "1 0/1"),
            (0.0, "0 0/0", "0 0/1"),
            (0.000012345, "# ?????/?????", "     1/81004"),
            (-0.004, "# ?/?", "-0    "),
            (-2.75, "# ?/?", "-2 3/4"),
            (1234.5678, "# ?/2", "1234 1/2"),
            (-2.75, "# ?/2", "-3    "),
            (0.5, "# ?/4", " 2/4"),
            (0.999999, "# ?/100", "1      "),
            (2.675, "# ?/100", "2 68/100"),
            (1E+21, "# ?/?", "1000000000000000000000    "),
            (1234.5678, "#,##0 ?/?", "1,234 4/7"),
            (1E+21, "#,##0 ?/?", "1,000,000,000,000,000,000,000    "),
            (0.5, "0000 ?/?", "0000 1/2"),
            (2.999, "00 ?/?", "03    "),
            // Literal text, and the text between the integer part and the numerator.
            (1234.5678, "\"about \"# ?/?", "about 1234 4/7"),
            (-1234.5, "\"about \"# ?/?", "-about 1234 1/2"),
            (1.0, "# ?/?\"x\"", "1    x"),
            (0.5, "#-?/?", " 1/2"),
            (1.5, "#-?/?", "1-1/2"),
            (0.5, "0-?/?", "0-1/2"),
            (1.0, "# \"-\" ?/?", "1      "),
            (0.5, "# \"-\" ?/?", "   1/2"),
            (0.5, "# #?/?#", "1/2"),
            (0.0, "# #?/?#", "0    "),
            (0.5, "# ?0/?", "  1/2"),
            (0.0, "# ?0/?", "0  0/1"),
            (0.5, "$# ?/?", "$ 1/2"),
            (0.5, "# ?/?%", "50    %"),
            (-0.004, "# ?/?%", "- 2/5%"),
            // Sections.
            (-1234.5, "# ?/?;(# ?/?)", "(1234 1/2)"),
            (-0.004, "# ?/?;(# ?/?)", "(0    )"),
            (-0.5, "# ?/?;@", "- 1/2"),
            (0.0, "# ?/?;# ?/?;\"zero\"", "zero"),
            (-1234.5, "[<1]?/?;# ?/?", "-2469/2"),
        ];
        for (value, code, expected) in rows {
            assert_eq!(
                cell(*value, code),
                Ok((*expected).to_owned()),
                "{value} under {code}"
            );
        }
        // A cell Excel fills with `#`, which TEXT gives as #VALUE!.
        for (value, code) in [
            (2147483647.0, "?/?"),
            (1E+10, "??/??"),
            (1234.5678, "?/100"),
            (123456789.125, "?/8"),
            (32767.0, "?/64"),
        ] {
            assert_eq!(
                cell(value, code),
                Err(CellFormatError::Unshowable),
                "{value} under {code}"
            );
        }
        // Codes Excel refuses to store: TEXT gives #VALUE!.
        for code in ["0.0 ?/?", "# ?/? ?/?", "# ?/?E+0", "#,##0.00 ?/?"] {
            assert_eq!(cell(1.5, code), Err(CellFormatError::Unshowable), "{code}");
        }
    }

    /// Every row is Excel's TEXT, FIXED or DOLLAR on this machine (16.0.20430, en-ZA with `.` and
    /// a space), read ad hoc.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn text_renders_as_excel_did() {
        let ok = |s: &str| Ok(s.to_owned());
        let rows: &[(f64, &str, Rendered)] = &[
            (-1.0 / 3.0, "General", ok("-0.333333333")),
            (1.0 / 3.0, "General", ok("0.333333333")),
            (123456789012.0, "General", ok("1.23457E+11")),
            (-123456789012.0, "General", ok("-1.23457E+11")),
            (0.000000000123456, "General", ok("1.23456E-10")),
            (12345678901.0, "General", ok("12345678901")),
            (1234567890.5, "General", ok("1234567891")),
            (0.00001234, "General", ok("0.00001234")),
            (1E+100, "General", ok("1E+100")),
            (1234567.891, "General", ok("1234567.891")),
            (-0.001, "0.00", ok("0.00")),
            (0.5, "#.00", ok(".50")),
            (0.5, "#", ok("1")),
            (0.0, "#", ok("")),
            (1234.5, "0", ok("1235")),
            (2.5, "0", ok("3")),
            (-2.5, "0", ok("-3")),
            (1.005, "0.00", ok("1.01")),
            (1234567.891, "#,##0", ok("1234,568")),
            (1234567.891, "#,##0.0,", ok("1234,567.9,")),
            (1234567.891, "0,,", ok("1234568,,")),
            (1234.5, "#,##0.00", ok("1,234.50")),
            (0.256, "0%", ok("26%")),
            (0.256, "0.0%", ok("25.6%")),
            (-5.0, "0;(0)", ok("(5)")),
            (-5.0, "0;-0;zero", ok("-5")),
            (0.0, "0;-0;\\z\\e\\r\\o", ok("zero")),
            (0.0, "0;-0;\"zero\"", ok("zero")),
            (5.0, "\"R\"0.00", ok("R5.00")),
            (5.0, "$0.00", ok("$5.00")),
            (5.0, "R0.00", ok("R5.00")),
            (1234.5, "[$R-1C09]#,##0.00", ok("R1,234.50")),
            (1234.5, "0.00E+00", ok("1.23E+03")),
            (0.000123, "0.00E+00", ok("1.23E-04")),
            (123456.0, "##0.0E+0", ok("123.5E+3")),
            (5.0, "00000", ok("00005")),
            (5.25, "?.??", ok("5.25")),
            (5.25, "0.0?", ok("5.25")),
            (5.0, "[Red]0.00", ok("5.00")),
            (150.0, "[>100]\"big\";\"small\"", ok("big")),
            (45000.0, "yyyy-mm-dd", ok("2023-03-15")),
            (
                45000.0,
                "dddd, mmmm d, yyyy",
                ok("Wednesday, March 15, 2023"),
            ),
            (45000.75, "hh:mm AM/PM", ok("06:00 pm")),
            (45000.75, "h:mm:ss", ok("18:00:00")),
            (1.5, "[h]:mm", ok("36:00")),
            (45000.0, "ddd dd mmm yy", ok("Wed 15 Mar 23")),
            (45000.0, "m/d/yyyy", ok("3/15/2023")),
            (5.0, "", ok("")),
            (-5.0, "0.00;", ok("")),
            (5.0, "0.00;;;@", ok("5.00")),
            (1234.5, "#,##0.00 \"ZAR\"", ok(",1.23ZAR")),
            (0.5, "0.0 x", ok("0.0x")),
            (-1.0, "yyyy", Err(Failure::Value)),
            (12.345, "0.0_)", ok("12.3 ")),
            (5.0, "*-0", ok("5")),
        ];
        for (value, code, expected) in rows {
            assert_eq!(t(*value, code), *expected, "TEXT({value},{code:?})");
        }
        assert_eq!(text_of_text("x", "@!", &host()), Ok("x!".to_owned()));
        assert_eq!(text_of_text("abc", "0.00", &host()), Ok("abc".to_owned()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn qualified_overflow_cell_formats_and_colors_follow_excel_zero_section() {
        let profile = format_profile(LocaleId::EnUs);
        let pos = crate::value::CalcValue::excel_overflow_number(f64::from_bits(
            0x7ff1_ccf3_85eb_c8a0,
        ))
        .unwrap();
        let neg = crate::value::CalcValue::excel_overflow_number(f64::from_bits(
            0xfff0_0000_0000_000a,
        ))
        .unwrap();
        let cell = |value: &crate::value::CalcValue, code: &str| {
            cell_text(&profile, DateSystem::System1900, value, code)
        };
        assert_eq!(cell(&pos, "General"), Ok("2E+308".to_owned()));
        assert_eq!(cell(&neg, "General"), Ok("1.7977E+308".to_owned()));
        assert_eq!(cell(&pos, "0.00E+00"), Ok("0.00E+00".to_owned()));
        assert_eq!(
            cell(&neg, "[Red]General;[Blue]-General;[Green]0.00E+00;@"),
            Ok("0.00E+00".to_owned())
        );
        assert_eq!(
            cell_color("[Red]General;[Blue]-General;[Green]0.00E+00;@", &neg),
            Some(FormatColor::Green)
        );
        assert_eq!(cell(&pos, "#,##0.00"), Err(CellFormatError::Unshowable));
        assert_eq!(cell(&pos, "yyyy-mm-dd"), Err(CellFormatError::Unshowable));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fixed_and_dollar_render_as_excel_did() {
        let p = host();
        assert_eq!(fixed(Some(&p), 1234.567, 2, false).unwrap(), "1 234.57");
        assert_eq!(fixed(Some(&p), -1234.567, 2, false).unwrap(), "-1 234.57");
        assert_eq!(fixed(Some(&p), 1234.567, -2, false).unwrap(), "1 200");
        assert_eq!(fixed(Some(&p), 1234.567, 1, true).unwrap(), "1234.6");
        assert_eq!(fixed(Some(&p), 0.5, 0, false).unwrap(), "1");
        assert_eq!(fixed(Some(&p), 1.005, 2, false).unwrap(), "1.01");
        assert_eq!(
            fixed(Some(&p), 1E+20, 2, false).unwrap(),
            "100 000 000 000 000 000 000.00"
        );
        assert_eq!(dollar(&p, 1234.567, 2, false).unwrap(), "R1 234.57");
        assert_eq!(dollar(&p, -1234.567, 2, false).unwrap(), "-R1 234.57");
        assert_eq!(dollar(&p, 1234.567, -2, true).unwrap(), "R1 200");
        assert_eq!(dollar(&p, 0.5, 0, false).unwrap(), "R1");
        // Excel 20527 en-ZA bank rows bank2-scalar-DOLLAR-1117 and bank2-more-DOLLAR-0485:
        // places that truncate from below zero to 0 show a negative value rounding to 0 unsigned.
        assert_eq!(dollar(&p, -2.2e-83, 0, false).unwrap(), "-R0");
        assert_eq!(dollar(&p, -2.549e-11, 0, true).unwrap(), "R0");
        assert_eq!(dollar(&p, -5.0, -2, true).unwrap(), "R0");
    }

    /// Excel 20527 en-ZA bank rows (dc-7ofm): b is the Buddhist-era year, two digits; a, c
    /// and f are literals; a code that reads as exponent number text is #VALUE! at the TEXT
    /// call (catalogue), not here.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_b_run_writes_the_buddhist_year() {
        let za = format_profile(LocaleId::EnZa).with_separators(".", " ").unwrap();
        let t = |bits: u64, code: &str| text(&za, DateSystem::System1900, f64::from_bits(bits), code);
        assert_eq!(t(0x3f21e6629d179000, "abc def").unwrap(), "a43c 01900f");
        assert_eq!(t(0x40c1458000000000, "abc def").unwrap(), "a67c 171924f");
        assert_eq!(t(0x40c1458000000000, "bbbb").unwrap(), "2467");
        assert_eq!(t(0x40c1458000000000, "B2yyyy").unwrap(), "1342");
        // Excel 16.0.20625.20142 writes the full year with three b letters.
        assert_eq!(t(0x40c1458000000000, "bbb").unwrap(), "2467");
        let v = |value: f64, code: &str| text(&za, DateSystem::System1900, value, code);
        assert_eq!(v(2958465.99999, "b").unwrap(), "54");
        assert_eq!(v(2958465.99999, "bbbb").unwrap(), "10542");
        // Excel 20527 en-ZA answers (dc-7ofm locale cases).
        assert_eq!(v(-0.25, "[ss]").unwrap(), "-21600");
        assert_eq!(v(-1234.5678, "[h]").unwrap(), "-29629");
        assert_eq!(v(1e10, "[mm]").unwrap(), "14400000000000");
        assert!(matches!(v(-1.0, "[h]:mm:ss"), Err(Failure::Value)));
        assert!(matches!(v(0.25, "A/P h"), Err(Failure::Value)));
        assert_eq!(v(0.75, "h:mm A/P").unwrap(), "18:00 A/P");
        assert!(matches!(v(1.0, "0.000e+00"), Err(Failure::Value)));
        assert!(matches!(v(1.0, "0.0e0"), Err(Failure::Value)));
        assert_eq!(v(0.0, "#.##E+00").unwrap(), "0.E+00");
        assert_eq!(v(0.0, "?.??E+00").unwrap(), "0.  E+00");
        assert_eq!(v(0.0, "##.##E+00").unwrap(), "00.E+00");
        assert_eq!(v(0.9999999, "##0.0E+0").unwrap(), "1.0E+0");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_cell_value_names_the_section_it_is_shown_with() {
        use crate::value::{CalcValue, ExcelText};
        let n = |x: f64| CalcValue::number(x);
        let t = CalcValue::text(ExcelText::from_utf16_code_units("x".encode_utf16().collect()));
        let code = "#,##0;[Red]-#,##0;[Blue]0;[Green]@";
        assert_eq!(cell_section(code, &n(5.0)), Some(0));
        assert_eq!(cell_section(code, &n(-5.0)), Some(1));
        assert_eq!(cell_section(code, &n(0.0)), Some(2));
        assert_eq!(cell_section(code, &t), Some(3));
        assert_eq!(cell_section("0.00", &n(-1.0)), Some(0));
        assert_eq!(cell_section("0;-0", &n(-1.0)), Some(1));
        assert_eq!(cell_section("0.00", &t), None);
        assert_eq!(cell_section("@", &t), Some(0));
        // Conditions: the first section whose test holds, else the first without one.
        assert_eq!(cell_section("[>100]0;[<0]-0;0.0", &n(500.0)), Some(0));
        assert_eq!(cell_section("[>100]0;[<0]-0;0.0", &n(-3.0)), Some(1));
        assert_eq!(cell_section("[>100]0;[<0]-0;0.0", &n(3.0)), Some(2));
        // A text section in second place leaves one section for every number.
        assert_eq!(cell_section("# ?/?;@", &n(-0.5)), Some(0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_section_names_the_color_of_the_value_it_shows() {
        use crate::value::CalcValue;
        let code = "#,##0;[Red]-#,##0;[Blue]0;[Green]@";
        assert_eq!(cell_color(code, &CalcValue::number(5.0)), None);
        assert_eq!(
            cell_color(code, &CalcValue::number(-5.0)),
            Some(FormatColor::Red)
        );
        assert_eq!(
            cell_color(code, &CalcValue::number(0.0)),
            Some(FormatColor::Blue)
        );
        assert_eq!(
            cell_color(
                code,
                &CalcValue::text(crate::value::ExcelText::from_utf16_code_units(
                    "x".encode_utf16().collect()
                ))
            ),
            Some(FormatColor::Green)
        );
        assert_eq!(
            cell_color("[>100][Magenta]0;0", &CalcValue::number(500.0)),
            Some(FormatColor::Magenta)
        );
        assert_eq!(FormatColor::Red.rgb(), "#ff0000");
        assert_eq!(
            cell_color("0;[Color10]-0", &CalcValue::number(-5.0)),
            Some(FormatColor::Palette(10))
        );
        assert_eq!(FormatColor::Palette(10).rgb(), "#008000");
        assert_eq!(FormatColor::Palette(45).rgb(), "#ff9900");
        assert_eq!(FormatColor::Palette(53).rgb(), "#993300");
        assert_eq!(cell_color("[Color57]0", &CalcValue::number(1.0)), None);
    }

    /// Excel 16.0.20527.20196 (en-ZA, dc-iuwct.48: 56/56 frozen Touchstone predictions plus the
    /// six sx1/run2-number-text-context.json General rows): below 1e-4, General keeps fixed
    /// notation only when all trimmed significant digits fit within the 11-character unsigned
    /// width; otherwise it switches to scientific notation.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn general_small_number_switches_to_scientific_as_excel_does() {
        let p = host();
        let rows: &[(f64, &str)] = &[
            // sx1/run2-number-text-context.json replies[3].rows[24..29]
            (f64::from_bits(0x3ed6038e11b5d39e), "5.24852E-06"),
            (f64::from_bits(0x3ed6038e11b5d39f), "5.24852E-06"),
            (f64::from_bits(0x3ed6038e11b5d3a0), "5.24852E-06"),
            (f64::from_bits(0xbed6038e11b5d39e), "-5.24852E-06"),
            (f64::from_bits(0xbed6038e11b5d39f), "-5.24852E-06"),
            (f64::from_bits(0xbed6038e11b5d3a0), "-5.24852E-06"),
            // Boundary at 1e-4 and exact 11-char vs 12-char fixed thresholds
            (1e-4, "0.0001"),
            (0.000123456789012345, "0.000123457"),
            (9.9999e-5, "0.000099999"),
            (9.99995e-5, "9.99995E-05"),
            (9.99999e-5, "9.99999E-05"),
            (9.999995e-5, "1E-04"),
            (f64::from_bits(0x3f1a36e2eb1c4328), "1E-04"), // 9.999999999999994e-5 -> 15-digit 9.99999999999999e-5
            (f64::from_bits(0x3f1a36e2eb1c4329), "0.0001"), // 9.999999999999995e-5 -> 15-digit 1e-4
            (f64::from_bits(0x3f1a36e2eb1c432c), "0.0001"), // nextafter(1e-4, 0) -> 15-digit 1e-4
            (1.2345e-5, "0.000012345"),
            (1.23451e-5, "1.23451E-05"),
            (-1.2345e-5, "-0.000012345"),
            (-1.23451e-5, "-1.23451E-05"),
            (1.234e-6, "0.000001234"),
            (1.2341e-6, "1.2341E-06"),
            (1.23e-7, "0.000000123"),
            (1.231e-7, "1.231E-07"),
            (1.2e-8, "0.000000012"),
            (1.21e-8, "1.21E-08"),
            (1e-9, "0.000000001"),
            (1.1e-9, "1.1E-09"),
            (-1e-9, "-0.000000001"),
            (-1.1e-9, "-1.1E-09"),
            (1e-10, "1E-10"),
            (5e-10, "5E-10"),
        ];
        for &(value, expected) in rows {
            assert_eq!(general(&p, value), expected, "General({value:?})");
        }
    }

    /// dc-yf9sc L2: the section index a text is lit with is the one the text renderer used.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn divergence_l2_text_section_index_agrees_with_the_renderer() {
        let value = crate::value::CalcValue::text(crate::value::ExcelText::from_interop_assignment("x"));
        for (code, index, shown) in [
            ("@", Some(0), "x"),
            ("0;0;0;\"t:\"@", Some(3), "t:x"),
            ("0;0;0", None, "x"),
            // A last section with `@` is the text section (Excel 16.0.20625 en-ZA: TEXT("a", "; @")
            // is " a", TEXT("a", ";-@") is "-a").
            ("0;\"t: \"@", Some(1), "t: x"),
        ] {
            assert_eq!(cell_section(code, &value), index, "{code}");
            assert_eq!(
                cell_text(&host(), DateSystem::System1900, &value, code),
                Ok(shown.to_owned()),
                "{code}"
            );
        }
    }

    /// All three numeric columns of the ww36 display-precision enable readback.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn displayed_precision_rounds_the_ww36_format_matrix() {
        let matrix = std::str::from_utf8(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"), "/../../docs/research/ww36-2026-12-06/pad-matrix.tsv"
        )))
        .unwrap();
        let rows = |stage| {
            matrix.lines().filter_map(move |line| {
                let columns: Vec<_> = line.split('\t').collect();
                (columns[0] == stage).then_some(columns)
            })
        };
        let bits = |text| u64::from_str_radix(text, 16).unwrap();
        let mut compared = 0;
        for (before, after) in rows("s0-before").zip(rows("s1-after-enable")) {
            assert_eq!(before[1], after[1]);
            let format = before[2];
            let round = |value| {
                super::round_displayed_precision(value, format)
                    .unwrap_or_else(|| panic!("{} {format}: value {value:?}", before[1]))
            };
            let constant = round(f64::from_bits(bits(before[6])));
            let quotient = round(constant / 3.0);
            let dependent = round(quotient * 3.0);
            assert_eq!(
                [constant.to_bits(), quotient.to_bits(), dependent.to_bits()],
                [bits(after[6]), bits(after[8]), bits(after[10])],
                "row {} {format}", before[1],
            );
            compared += 1;
        }
        assert_eq!(compared, 112);
    }
}
