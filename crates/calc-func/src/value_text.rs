//! Reading text as a number the way Excel's VALUE does under a locale: number text with the
//! locale's group and decimal separators, its currency symbol, a sign, parentheses and a percent
//! sign; a whole number and a fraction (`1 1/2`); and dates and times (`2024/01/05`, `1 jan
//! 2020`, `12:30 pm`), which read as serial date numbers.
//!
//! Ported from OxFml's locale value parser (crates/oxfml_core/src/format/engine.rs and number.rs
//! at 15daac5) and widened to the grammar Excel 16.0.20430 gave on this machine (Windows locale
//! en-ZA: `.` decimal, space as the group separator, `R` currency, year-month-day short dates),
//! read ad hoc through COM for VALUE over about 160 texts and in the capture of the committed
//! oracle workbook dc_e00t. The rules below state what those reads showed:
//!
//! - Number text: ASCII spaces around it and between its parts; at most one sign (`+`, `-`, or
//!   parentheses around the whole), one currency symbol before the digits (before or after the
//!   sign), one `%` before or after (also after closing parentheses); digits with the group
//!   separator, each group after the first at least three digits long (space or comma grouping starts
//!   after a nonzero digit); one decimal point; an
//!   exponent `E` with an optional sign. More
//!   than 15 significant digits are cut to 15 (`12345678901234567` reads as 1.23456789012345E+16).
//! - A whole number, a space and a fraction `n/d` (`1 3/2` is 2.5); a zero denominator is #VALUE!.
//! - Dates: three numbers in the locale's short-date order separated by `/` or `-` (a two-digit
//!   year below 30 is 20xx, else 19xx); two numbers read first as month and day, then as day and
//!   month, then as year and month (day 1); a month name (full, three letters, or `sept`) with a
//!   day and a year (`1 jan 2020`, `1-jan-2020`, `1jan5`, `1 january, 2020`), with a day alone,
//!   or with a number that is a day of that month when it can be and a year otherwise (`jan 20`,
//!   `jan 2020`, `jan 32`). A date without a year is in the year of the calculation's clock.
//! - Times: `h:m`, `h:m:s` or `h:m:s.f` (hours below 10000, a trailing `:` allowed).
//!   A three- or four-digit field must be at least 100. An unmarked time admits one extended field, with
//!   ordinary values in the other fields. An hour alone takes an AM/PM marker; the marker (`a`, `p`,
//!   `am`, `pm`, any case) follows a space and needs an hour from 0 to 12. A time may come
//!   before or after a date.
//!
//! Text this grammar does not read is #VALUE!, including unrecognized letters and symbols
//! (2016–17 Winter, with an en dash, is #VALUE! in dc_e00t's capture). Text holding a
//! digit of an unmeasured script or an unmeasured space beyond ASCII, text read under a profile whose separators or
//! currency lie beyond ASCII, a date without a year when the call has no clock, and number text
//! in another locale's date order (which no read measured) are refused as not modelled.
//! Fn8 measures a single euro currency token at either end of the amount in the
//! dot/space/Rand en-ZA/host profile. Rand stays prefix-only. Currency combined with a
//! percent is rejected by VALUE; NUMBERVALUE removes trailing percents before its host read.
//! Thin space joins the retained negative whitespace controls in that measured profile.
//! Fn4 accepts Arabic-Indic, extended Arabic-Indic, Devanagari and Thai decimal digits in
//! the measured ASCII en-ZA/host profiles, also mixed with ASCII digits. Fullwidth digits are
//! rejected there; unmeasured profiles retain a refusal for these scripts. The same digits work in
//! times and mixed fractions. In the measured en-ZA/host profiles, three-component
//! numeric dates require one/two-digit month and day tokens; a longer token is not a padded day.
//! The retained w111 and dc-3k5n numeric-text readings reject NBSP, typographic spaces, paragraph
//! separator, narrow NBSP and ideographic space outside a profile's numeric grammar. A valid
//! number using such a profile separator remains refused as those forms are unmeasured.

use crate::locale::{DateComponentOrder, DateSystem, FormatProfile, LocaleId};
use crate::ported::date_kernels::{OFFSET_1904, days_in_month, ymd_1900};

/// Maximum text length in the measured scalar numeric readers.
/// Fn8 VALUE/NUMBERVALUE and fn11 DELTA/EXP/PMT measure the same boundary.
pub(crate) const MAX_READER_TEXT: usize = 255;

/// What text reads as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Reading {
    /// Number text, a fraction or a percentage.
    Number(f64),
    /// A date, a time or both: the serial date number they make.
    DateTime(f64),
}

/// Why text gives no reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unread {
    /// The grammar does not read it: #VALUE!.
    Rejected,
    /// What Excel reads it as is not modelled.
    NotModelled,
}

/// The context text is read in.
pub(crate) struct ReadContext<'a> {
    pub(crate) profile: &'a FormatProfile,
    pub(crate) date_system: DateSystem,
    /// The calculation's clock, as a 1900-system serial, for dates without a year.
    pub(crate) now: Option<f64>,
}

impl Reading {
    pub(crate) fn value(self) -> f64 {
        match self {
            Reading::Number(n) | Reading::DateTime(n) => n,
        }
    }
}

/// The numeric-text host grammar measured by the fn8 scalar questions: en-ZA with "." and a
/// space, and the same host when Application reports U+00A0 for the space or its separators are
/// set to "." and "," (use_system_separators off; dc-rw9wi, Touchstone, Excel 16.0.20625.20142).
pub(crate) fn measured_host_reader(profile: &FormatProfile) -> bool {
    matches!(profile.id, LocaleId::EnZa | LocaleId::CurrentExcelHost)
        && profile.decimal_separator == "."
        && matches!(profile.thousands_separator, " " | "\u{a0}" | ",")
        && profile.currency_symbol == "R"
}

/// Spaces with retained negative numeric-text controls. A configured positive
/// separator remains subject to the existing not-modelled treatment below.
pub(crate) fn measured_space(ch: char, profile: &FormatProfile) -> bool {
    matches!(ch, '\u{00a0}' | '\u{2003}' | '\u{202f}' | '\u{3000}')
        // Excel 20625 en-ZA (dc-3k5n): none of the spaces from en
        // quad through hair space, or the paragraph separator, can
        // replace an ASCII space in an amount, date or time.
        || (matches!(ch, '\u{2000}'..='\u{200a}' | '\u{2029}') && measured_host_reader(profile))
}

/// The separators of Excel 20527 under en-ZA on the measuring machine: "." decimal, with
/// U+00A0 as Application.ThousandsSeparator reports it or U+0020 as International and the
/// attested en-ZA profile (migration/evidence/dc-7ofm-touchstone-en-za.json) give it.
pub(crate) fn measured_dot_space_separators(decimal: &str, group: &str) -> bool {
    decimal == "." && matches!(group, "\u{00a0}" | " ")
}

/// A numeric-only comma followed by a three-digit number of at least 100 is neither a
/// valid number under the recorded dot/NBSP separators nor a month, day, or Excel year.
/// Excel 20527 controls cover several such forms; other punctuation stays undecided.
pub(crate) fn rejected_comma_number(units: &[u16], decimal: &str, group: &str) -> bool {
    if !measured_dot_space_separators(decimal, group) {
        return false;
    }
    let Some(comma) = units.iter().position(|&u| u == u16::from(b',')) else {
        return false;
    };
    comma > 0
        && units.len() == comma + 4
        && (u16::from(b'1')..=u16::from(b'9')).contains(&units[comma + 1])
        && units[..comma].iter().chain(&units[comma + 1..]).all(|&u| (u16::from(b'0')..=u16::from(b'9')).contains(&u))
}

/// Comparison syntax followed by a plain ASCII number is not numeric text.
/// Excel 20527 controls cover these operators with the recorded dot/NBSP separators.
pub(crate) fn rejected_comparison_number(units: &[u16], decimal: &str, group: &str) -> bool {
    if !measured_dot_space_separators(decimal, group) {
        return false;
    }
    let mut chars = units
        .iter()
        .copied()
        .skip_while(|&u| u == u16::from(b' '))
        .peekable();
    if !matches!(chars.next(), Some(0x3c | 0x3d | 0x3e)) {
        return false;
    }
    if matches!(chars.peek(), Some(0x3c | 0x3d | 0x3e)) {
        chars.next();
    }
    let mut digit = false;
    for u in chars {
        if (u16::from(b'0')..=u16::from(b'9')).contains(&u) {
            digit = true;
        } else if !matches!(u, 0x20 | 0x2b | 0x2d | 0x2e | 0x45 | 0x65) {
            return false;
        }
    }
    digit
}

fn grouped_digits(text: &str) -> bool {
    text.contains([' ', ','])
        && text.bytes().all(|b| b.is_ascii_digit() || matches!(b, b' ' | b',' | b'.'))
}

/// Application can report NBSP when International gives ASCII space
/// (dc-hoh2p). Without a locale, only decide an ASCII amount if using
/// the space as a group mark and leaving it ungrouped agree.
fn unambiguous_space_number(text: &str) -> Result<f64, Unread> {
    let plain = number(text, ".", "", None);
    if plain != number(text, ".", " ", None) {
        return Err(Unread::NotModelled);
    }
    plain?.ok_or(Unread::Rejected)
}

/// W111 (dc-bnbht). Read the forms of a numeric argument that need no
/// currency, calendar or unknown separator. This includes a complex
/// coefficient. Keep time distinct so coerced_text can check leading blanks.
pub(crate) fn read_without_profile(units: &[u16], separators: Option<(&str, &str)>) -> Result<Reading, Unread> {
    if !matches!(separators, None | Some((".", "," | " " | "\u{a0}"))) {
        return Err(Unread::NotModelled);
    }
    if separators.is_some_and(|(point, group)| {
        rejected_comma_number(units, point, group) || rejected_comparison_number(units, point, group)
    }) {
        return Err(Unread::Rejected);
    }
    let raw = String::from_utf16(units).map_err(|_| Unread::NotModelled)?;
    let text = raw.trim_matches(' ');
    // A group mark can separate digits, never precede or follow the
    // entire amount. Only ordinary spaces are padding.
    let padding = ['\t', '\r', '\n', '\u{a0}'];
    if text.starts_with(padding) || text.ends_with(padding) {
        return Err(Unread::Rejected);
    }
    if let Ok(time) = numeric_time(text) {
        return Ok(Reading::DateTime(time));
    }
    // W111 (dc-h1ssj). A space or comma between digits cannot be a
    // numeric date separator. Use the supplied grouping rule. With a
    // comma group after only zeros, rejection depends on the locale.
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text).trim_start_matches(' ');
    if let Some((".", group)) = separators
        && grouped_digits(unsigned)
        && !(group == "," && unsigned.trim_start_matches('0').starts_with(','))
    {
        if group == "\u{a0}" {
            return unambiguous_space_number(text).map(Reading::Number);
        }
        return number(text, ".", group, None)?.map(Reading::Number).ok_or(Unread::Rejected);
    }
    // A space inside the digits can group them. A point also needs
    // a known decimal separator. Leave signs and scaling to number.
    if text.contains(['%', '(', ')'])
        && text.bytes().all(|b| b.is_ascii_digit() || matches!(b, b' ' | b'%' | b'(' | b')' | b'+' | b'-')
            || (b == b'.' && separators.is_some()))
        && !text.trim_matches([' ', '%', '(', ')', '+', '-']).contains(' ')
    {
        return number(text, ".", "", None)?.map(Reading::Number).ok_or(Unread::Rejected);
    }
    Err(Unread::NotModelled)
}

/// Excel 20625 (dc-08pjx). In "1 120/7" the 120 joins the integer
/// with space grouping, but is a numerator with comma grouping.
/// Leave a possible date ("1 /7", "1/7") for the calendar reader.
pub(crate) fn coefficient_without_profile(text: &str, separators: Option<(&str, &str)>) -> Result<f64, Unread> {
    let spaced = text.starts_with(' ');
    // A standalone AM/PM time uses no date order, clock or numeric
    // separators. A point after the marker belongs to the seconds
    // field (dc-sp0wb).
    if matches!(separators, None | Some((".", "," | " " | "\u{a0}")))
        && text.is_ascii()
        && text.contains(' ')
        && (text.contains(':') || text.bytes().any(|b| b.is_ascii_alphabetic()))
        && let Ok(mut fields) = tokens(text.trim_start_matches(' '))
    {
        let body = fields.strip_suffix(&[Token::Sep(' ')]).unwrap_or(&fields);
        if marked_time_only(body) {
            return if spaced { Err(Unread::Rejected) } else { standalone_time(body) };
        }
        // Keep a trailing blank for after_time: a comma requires it.
        // One number after a complete time cannot form a date. In
        // "5 a5/2" both 5 and 2 remain, so leave it to the calendar.
        if let Some(time) = time_at(body, 0)
            && time.date_head.is_none()
            && marked_time_only(&body[..time.taken])
            && matches!(after_time(&fields[time.taken..]), None | Some([Token::Number(..)]))
        {
            return Err(Unread::Rejected);
        }
        // Excel 20625 (dc-f1j36). In "5 a0/5" and "0/5 12:00" the
        // time leaves the same invalid pair as in "0/5".
        let end = body.len();
        if !spaced && text.contains('/')
            && let Ok((date, Some(_))) = split_time(&mut fields[..end])
            && impossible_slash_date(date)
        {
            return Err(Unread::Rejected);
        }
    }
    if !possible_coefficient(text, separators) {
        return Err(Unread::Rejected);
    }
    let text = text.trim_matches(' ');
    // Inspect the digits inside a percent form, but pass the complete
    // text to number so it scales both parts of a mixed fraction.
    let percent = text.strip_suffix('%').or_else(|| text.strip_prefix('%'));
    let amount = percent.map_or(text, |s| s.trim_matches(' '));
    // Only a mixed fraction can put a space between two runs of
    // digits before a slash. Ignore spaces beside the slash here,
    // but let fraction_fields check adjacency on the original text.
    let mixed = amount.split_once('/').is_some_and(|(left, right)| {
        let right = if slash_is_numeric(separators) { right } else { right.trim_start_matches(' ') };
        left.trim_end_matches(' ').contains(' ')
            && left.bytes().all(|b| b.is_ascii_digit() || b == b' ')
            && right.bytes().all(|b| b.is_ascii_digit())
    });
    let grouped = grouped_digits(text);
    if let Some((".", group @ ("," | " "))) = separators && mixed {
        return number(text, ".", group, None)?.ok_or(Unread::Rejected);
    }
    // The shared reader left a zero leading group undecided. The
    // measured IM* grammar rejects it (dc-08pjx).
    if grouped && separators == Some((".", ",")) {
        return Err(Unread::Rejected);
    }
    // The whole part of a mixed fraction can itself be grouped (dc-x4asm).
    // Accept "1,234 5/7" only when the number reader confirms it. A failed
    // group after leading zeros can depend on the locale.
    if separators == Some((".", ",")) && amount.contains(',') && amount.contains('/') {
        return number(text, ".", ",", None)?.ok_or(Unread::NotModelled);
    }
    if text.is_ascii() && rejected_slash_date(text, separators) {
        return Err(Unread::Rejected);
    }
    // Excel 20625 (dc-f77we). Two different marks between three
    // digit runs can only be a group mark followed by a decimal mark.
    // Check that reading without assuming it was the caller's choice.
    // A leading group of zeros before a comma depends on the locale.
    if separators.is_none() && grouped && text.contains(' ') {
        let mut marks = text.match_indices([' ', '.', ',']);
        if let (Some((i, group)), Some((j, point)), None) = (marks.next(), marks.next(), marks.next())
            && i > 0 && i + 1 < j && j + 1 < text.len()
            && group != point && group != ","
            && number(text, point, group, None)?.is_none()
        {
            return Err(Unread::Rejected);
        }
    }
    // Both readings of a space must agree (dc-yxf6e). For example,
    // "1 3/2" is always 2.5, but "1 100/2" depends on grouping.
    // When a space precedes a point, the space would have to group
    // digits ("0 035.4" fails). The reverse order can be valid:
    // "1.234 5" can have a group point and a decimal space (dc-sp0wb).
    let spaced = grouped && !text.contains(',') && text.split_once(' ').is_some_and(|(first, _)| !first.contains('.'));
    if (separators.is_none() && (mixed || spaced)) || (separators == Some((".", "\u{a0}")) && mixed) {
        return unambiguous_space_number(text);
    }
    // Even without a measured separator pair, reject a fraction
    // whose fields are invalid with grouping disabled.
    if mixed && fraction_fields(amount, false).is_none() {
        return Err(Unread::Rejected);
    }
    Err(Unread::NotModelled)
}

/// Only a custom separator can make a slash part of a decimal number.
fn slash_is_numeric(separators: Option<(&str, &str)>) -> bool {
    separators.is_some_and(|(point, group)| point.contains('/') || group.contains('/'))
}

/// Excel 20625 (dc-b14sk). Every numeric date needs a month. With
/// three fields, a different field must supply the day. Zero can be
/// a short year in a triple. In a pair, Excel rejects a zero field
/// in either position before short-year expansion (dc-26qob, dc-lx645).
fn impossible_slash_date(date: &[Token]) -> bool {
    use Token::{Number, Sep};
    let month = |n: &i64| (1..=12).contains(n);
    match date {
        [Number(a, _), Sep('/'), Number(b, _)] => *a == 0 || *b == 0 || (!month(a) && !month(b)),
        [Number(a, _), Sep('/'), Number(b, _), Sep('/'), Number(c, _)] => {
            let fields = [*a, *b, *c];
            !fields.iter().any(month) || fields.into_iter().filter(|n| (1..=31).contains(n)).count() < 2
        }
        _ => false,
    }
}

fn rejected_slash_date(text: &str, separators: Option<(&str, &str)>) -> bool {
    let Some((left, right)) = text.split_once('/') else {
        return false;
    };
    if slash_is_numeric(separators) {
        return false;
    }
    let date = tokens(text);
    if date.as_deref().is_ok_and(impossible_slash_date) {
        return true;
    }
    if let Ok([Token::Number(a, wa), Token::Sep('/'), Token::Number(b, wb)]) = date.as_deref() {
        // Excel 20625 (dc-fld4r). Above 31 the only possible role is a year,
        // in either order. Only the measured settings rule out padded days
        // and months (dc-08pjx).
        let measured = matches!(separators, Some((".", "," | " ")));
        return [(*a, *wa), (*b, *wb)].into_iter().any(|(n, width)| {
            (n > 31 || (measured && width > 2))
                && !year_field(n, width).is_ok_and(|year| (1900..=9999).contains(&year))
        });
    }
    // The complex reader has consumed the separating sign. A second
    // sign rules out a date (dc-eh6xz), as does a field too long for
    // tokens. Check for two bare digit runs to exclude mixed numbers.
    let unsigned = left.strip_prefix(['+', '-']);
    (unsigned.is_some() || matches!(date, Err(Unread::Rejected)))
        && date_number(unsigned.unwrap_or(left).trim_matches(' ')).is_some()
        && date_number(right.trim_start_matches(' ')).is_some()
}

/// Could the coefficient still be an amount, date or time after
/// failing the complex decimal grammar (dc-8ujx4)?
fn possible_coefficient(text: &str, separators: Option<(&str, &str)>) -> bool {
    if !text.bytes().any(|b| b.is_ascii_digit())
        || text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'.' | b'+' | b'-' | b'e' | b'E'))
    {
        return false;
    }
    let text = text.trim_matches(' ');
    // Excel 20625 (dc-cmdlz). A label such as "X3" must satisfy
    // the number grammar even when it looks like a cell address. Keep
    // punctuated references and custom numeric separators undecided.
    if let Some(i) = text.find(|c: char| c.is_ascii_alphabetic()) {
        let alphanumeric = text.bytes().all(|b| b.is_ascii_alphanumeric());
        if alphanumeric {
            if separators.is_some_and(|(point, group)| {
                [point, group].into_iter().any(|s| !s.is_empty() && text.contains(s))
            }) {
                return true;
            }
        } else if text.bytes().all(|b| b.is_ascii_alphanumeric() || b"$:![]".contains(&b)) {
            return true;
        }
        if crate::number_words::cannot_be_number(&text.encode_utf16().collect::<Vec<_>>()) {
            // The measured vocabulary is en-ZA. Leave an amount with
            // another supported currency prefix (such as kr) undecided.
            // In an alphanumeric amount only the exponent marker can
            // follow the currency as a letter ("R1E2" versus "R1C1").
            let amount = text.trim_start_matches([' ', '(', '+', '-', '%']);
            return crate::locale::ALL_LOCALE_IDS.iter().any(|&id| {
                let symbol = crate::locale::format_profile(id).currency_symbol;
                amount.strip_prefix(symbol).is_some_and(|rest| {
                    !alphanumeric || rest.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'e' | b'E'))
                })
            });
        }
        // Digits, commas and blanks before an AM/PM marker leave only
        // the standalone hour form. Check its field width and separator.
        if meridiem(&text[i..]).is_some()
            && text[..i].bytes().all(|b| b.is_ascii_digit() || matches!(b, b',' | b' '))
        {
            return tokens(text).is_ok_and(|ts| standalone_time(&ts).is_ok());
        }
    }
    true
}

/// Excel 20625 en-ZA (dc-3k5n). Of the non-ASCII numeric characters
/// tested between two ASCII digits, these 17 decimal sets and the nine
/// Ethiopic units below read as digits. Fullwidth digits do not.
fn decimal_digit(c: char) -> Option<char> {
    const ZEROS: [u32; 17] = [
        0x0660, 0x06f0, 0x0966, 0x09e6, 0x0a66, 0x0ae6, 0x0b66, 0x0be6, 0x0c66,
        0x0ce6, 0x0d66, 0x0e50, 0x0ed0, 0x0f20, 0x1040, 0x17e0, 0x1810,
    ];
    let code = u32::from(c);
    let zero = ZEROS.into_iter().find(|&z| (z..z + 10).contains(&code))?;
    char::from_digit(code - zero, 10)
}

fn ethiopic_unit(c: char) -> bool {
    ('፩'..='፱').contains(&c)
}

/// Reads `text` (UTF-16 code units).
pub(crate) fn read(units: &[u16], context: &ReadContext<'_>) -> Result<Reading, Unread> {
    let mut text = String::with_capacity(units.len());
    let ascii_profile = [
        context.profile.decimal_separator,
        context.profile.thousands_separator,
        context.profile.currency_symbol,
    ]
    .iter()
    .all(|s| s.is_ascii());
    let measured_digits = ascii_profile
        && matches!(
            context.profile.id,
            LocaleId::EnZa | LocaleId::CurrentExcelHost
        );
    let mut beyond = false;
    let mut has_measured_space = false;
    let mut has_ethiopic = false;
    for decoded in char::decode_utf16(units.iter().copied()) {
        match decoded {
            Ok(c) if c.is_ascii() => text.push(c),
            Ok('€') if measured_host_reader(context.profile) => text.push('€'),
            Ok(c) if measured_space(c, context.profile) => {
                text.push(c);
                has_measured_space = true;
            }
            Ok(c) if measured_digits && ethiopic_unit(c) => {
                has_ethiopic = true;
                text.push(c);
            }
            Ok(c) if measured_digits && c.is_numeric() => {
                text.push(decimal_digit(c).ok_or(Unread::Rejected)?);
            }
            // Excel 16.0.20625 (lane fxo4, Touchstone 2026-12-12): these spaces are in no number,
            // date or time form ("12" & c & "34" and c & "12" are #VALUE!).
            Ok('\u{0085}' | '\u{1680}' | '\u{2028}' | '\u{205f}') if measured_digits => beyond = true,
            // A digit of another script, a space other than ASCII's, or a profile whose
            // separators or currency lie beyond ASCII: what Excel reads is not modelled.
            Ok(c) if c.is_numeric() || c.is_whitespace() || !ascii_profile => {
                return Err(Unread::NotModelled);
            }
            // Any other character beyond ASCII is in no number, date or time form.
            Ok(_) => beyond = true,
            Err(_) => return Err(Unread::NotModelled),
        }
    }
    if beyond {
        return Err(Unread::Rejected);
    }
    let trailing_blank = text.ends_with(' ');
    let text = text.trim_matches(' ');
    if text.is_empty() {
        return Err(Unread::Rejected);
    }
    // Ethiopic units have their digit values in the mantissa only. Keep
    // them intact in an exponent or fraction field (both reject them)
    // and for the date reader, which uses a different offset.
    let normalized;
    let numeric = if has_ethiopic {
        let end = text
            .split_once('/')
            .and_then(|(left, _)| left.rfind(' '))
            .or_else(|| text.find(['e', 'E']))
            .unwrap_or(text.len());
        normalized = text[..end].chars().map(|c| {
            if ethiopic_unit(c) {
                char::from_digit(c as u32 - 0x1368, 10).unwrap()
            } else {
                c
            }
        }).chain(text[end..].chars()).collect::<String>();
        &normalized
    } else {
        text
    };
    let profile = context.profile;
    if let Some(n) = number(numeric, profile.decimal_separator, profile.thousands_separator, Some(profile))? {
        if has_measured_space {
            return Err(Unread::NotModelled);
        }
        return Ok(Reading::Number(n));
    }
    // Only ASCII spaces belong to the measured fraction/date/time grammar. The numeric
    // parser above can consume a configured separator; none of these spaces is trimming.
    if has_measured_space {
        return Err(Unread::Rejected);
    }
    date_time(text, context, trailing_blank).map(Reading::DateTime)
}

// --- numbers ------------------------------------------------------------------------------------

/// Number text, `None` when the text is not in the number form. Only
/// a full profile supplies currency symbols.
fn number(text: &str, point: &str, thousands: &str, profile: Option<&FormatProfile>) -> Result<Option<f64>, Unread> {
    let bytes = text.as_bytes();
    let currency = profile.map_or("", |p| p.currency_symbol).as_bytes();
    let host = profile.is_some_and(measured_host_reader);
    // en-ZA (dc-agp44). Application reports NBSP for the system group
    // mark. Numeric input uses International's ASCII space, including
    // when splitting a mixed fraction. An NBSP in the text stays invalid.
    let thousands = if host && thousands == "\u{a0}" { " " } else { thousands };
    let euro = "€".as_bytes();
    let currency_length = |at: usize| {
        if !currency.is_empty() && bytes[at..].starts_with(currency) {
            currency.len()
        } else if host && bytes[at..].starts_with(euro) {
            euro.len()
        } else {
            0
        }
    };
    let group = thousands.as_bytes();
    let point = point.as_bytes();
    let mut at = 0;
    let (mut signed, mut negative, mut paren, mut has_currency, mut percent) =
        (false, false, false, false, false);
    let skip = |at: &mut usize| {
        while bytes.get(*at) == Some(&b' ') {
            *at += 1;
        }
    };
    loop {
        skip(&mut at);
        match bytes.get(at) {
            Some(b'+' | b'-') if !signed && !paren => {
                signed = true;
                negative = bytes[at] == b'-';
                at += 1;
            }
            Some(b'(') if !signed && !paren => {
                paren = true;
                at += 1;
            }
            Some(b'%') if !percent => {
                percent = true;
                at += 1;
            }
            _ if !has_currency && currency_length(at) > 0 => {
                has_currency = true;
                at += currency_length(at);
            }
            _ => break,
        }
    }
    // A mixed fraction has the same signs, currency and percent markers
    // as a decimal. Scan its whole part with the usual grouping rules.
    let mixed = fraction_fields(&text[at..], thousands == " ")
        .map(|(whole, suffix, n, d)| (whole, suffix, crate::ported::excel_numeric::excel_x87_div(n, d)));
    let whole_end = mixed.map_or(bytes.len(), |(whole, _, _)| at + whole.len());
    // The mantissa: digits with group separators, then a decimal point and digits.
    let mut digits = String::new();
    let mut fraction_digits = 0i64;
    let mut any = false;
    let mut group_run: Option<usize> = None;
    while at < whole_end {
        match bytes.get(at) {
            Some(d) if d.is_ascii_digit() => {
                digits.push(char::from(*d));
                any = true;
                if let Some(run) = group_run.as_mut() {
                    *run += 1;
                }
                at += 1;
            }
            _ if any
                && !group.is_empty()
                && bytes[at..].starts_with(group)
                && bytes.get(at + group.len()).is_some_and(u8::is_ascii_digit) =>
            {
                // Excel 20625 en-ZA (dc-3k5n): leading zeros alone cannot
                // start a group with either measured ASCII separator.
                // "0,123" fails, "01,000" is 1000. In "0 123/2" the
                // fraction reader already ended the whole part.
                if (group == b" " || (group == b"," && (host || profile.is_none())))
                    && group_run.is_none()
                    && digits.bytes().all(|d| d == b'0')
                {
                    return Ok(None);
                }
                if group_run.is_some_and(|run| run < 3) {
                    return Ok(None);
                }
                group_run = Some(0);
                at += group.len();
            }
            _ => break,
        }
    }
    if group_run.is_some_and(|run| run < 3) {
        return Ok(None);
    }
    if let Some((_, suffix, _)) = mixed {
        if at != whole_end {
            return Ok(None);
        }
        at = text.len() - suffix.len();
    } else if bytes[at..].starts_with(point) {
        at += point.len();
        while let Some(d) = bytes.get(at).filter(|d| d.is_ascii_digit()) {
            digits.push(char::from(*d));
            fraction_digits += 1;
            any = true;
            at += 1;
        }
    }
    if !any {
        return Ok(None);
    }
    let mut exponent = 0i64;
    if mixed.is_none() && matches!(bytes.get(at), Some(b'e' | b'E')) {
        let mut cursor = at + 1;
        let exp_negative = match bytes.get(cursor) {
            Some(b'-') => {
                cursor += 1;
                true
            }
            Some(b'+') => {
                cursor += 1;
                false
            }
            _ => false,
        };
        let start = cursor;
        while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
            exponent = (exponent * 10 + i64::from(bytes[cursor] - b'0')).min(1_000_000);
            cursor += 1;
        }
        if cursor == start {
            return Ok(None);
        }
        if exp_negative {
            exponent = -exponent;
        }
        at = cursor;
    }
    // Euro may also follow the amount, inside or outside parentheses;
    // the configured Rand remains prefix-only (fn8 paired currency controls).
    let take_euro = |at: &mut usize, has_currency: &mut bool| {
        if !*has_currency && host && bytes[*at..].starts_with(euro) {
            *has_currency = true;
            *at += euro.len();
            skip(at);
        }
    };
    skip(&mut at);
    take_euro(&mut at, &mut has_currency);
    if bytes.get(at) == Some(&b'%') && !percent {
        percent = true;
        at += 1;
        skip(&mut at);
    }
    if paren {
        if bytes.get(at) != Some(&b')') {
            return Ok(None);
        }
        at += 1;
        negative = true;
        skip(&mut at);
    }
    take_euro(&mut at, &mut has_currency);
    // W111 numeric-text-core-heldout: the percent may follow the complete parenthesized
    // amount, with ASCII spaces between. The same flag rejects a second percent.
    if bytes.get(at) == Some(&b'%') && !percent {
        percent = true;
        at += 1;
        skip(&mut at);
    }
    if at != bytes.len() {
        return Ok(None);
    }
    if has_currency && percent && host {
        return Err(Unread::Rejected);
    }
    let scale = exponent - fraction_digits - if percent { 2 } else { 0 };
    let mut value = decimal(&digits, scale).ok_or(Unread::Rejected)?;
    if let Some((_, _, q)) = mixed {
        // Scale the fraction separately. "12 7/32 %" differs by a bit
        // from scaling the sum. The addition also rounds through x87.
        let part = if percent { q / 100.0 } else { q };
        value = crate::ported::excel_numeric::excel_x87_add(value, part);
    }
    Ok(Some(if negative && value != 0.0 { -value } else { value }))
}

/// Excel's reading of `digits` (ASCII decimal digits) times 10^scale, its significant digits
/// cut to 15; `None` when the value's decimal point lies outside -308..=308, as Excel's number
/// text reading rejects it.
pub(crate) fn decimal(digits: &str, scale: i64) -> Option<f64> {
    let trimmed = digits.trim_start_matches('0');
    // Excel 20625 (dc-3k5n) checks the decimal position even for zero.
    // With no significant digits it is the exponent less the fractional
    // places and any percent adjustment, also in "(0.0e310)" and "R0e309".
    let position = scale.checked_add(trimmed.len() as i64)?;
    if !(-308..=308).contains(&position) {
        return None;
    }
    if trimmed.is_empty() {
        return Some(0.0);
    }
    let kept = &trimmed[..trimmed.len().min(15)];
    let dropped = (trimmed.len() - kept.len()) as i64;
    // Excel scales the (at most 15) kept digits in the x87 registers with its table of powers of
    // ten, one hexadecimal digit of the exponent at a time, each product at precision 64, and
    // stores once; a single correctly rounded conversion differs near midpoints (Excel 20527: 15
    // digits at 10^-15; Excel 16.0.20625.20206, lane fxo4 2026-12-12: VALUE of 4,247 texts at
    // scales -330 to 300, all as here, among them VALUE("4022800.8089836") = 4022800.8089835998
    // and VALUE("2.5876317516494E-172") one unit above the nearest, dc-f58jt).
    let coefficient: u64 = kept.parse().ok()?;
    let scale = scale + dropped;
    let n = crate::ported::excel_numeric::excel_x87_decimal_scale(coefficient as f64, scale as i32);
    Some(if n.is_subnormal() { 0.0 } else { n })
}

/// Split a mixed number into the whole part, the suffix after the
/// denominator and both fraction fields (Excel 20625 en-ZA, dc-3k5n).
fn fraction_fields(text: &str, space_grouping: bool) -> Option<(&str, &str, f64, f64)> {
    let (left, right) = text.split_once('/')?;
    let (whole, numerator) = left.rsplit_once(' ')?;
    if !whole.ends_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    // With space grouping, three or more digits after a nonzero whole
    // part belong to that integer. "1 123/2" fails but "0 123/2" is 61.5.
    if space_grouping {
        let first = whole.split(' ').next()?;
        if first.bytes().all(|b| b == b'0') {
            if first != whole {
                return None;
            }
        } else if numerator.len() >= 3 {
            return None;
        }
    }
    let len = right.bytes().take_while(u8::is_ascii_digit).count();
    let (denominator, suffix) = right.split_at(len);
    // Each field occupies at most five decimal places, including leading
    // zeros, and ends at i16::MAX even with a zero whole part.
    let field = |s: &str| {
        if s.len() > 5 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<i16>().ok().map(f64::from)
    };
    let n = field(numerator)?;
    let d = field(denominator)?;
    if d == 0.0 {
        return None;
    }
    Some((whole, suffix, n, d))
}

// --- dates and times ----------------------------------------------------------------------------

// Excel 20625 (dc-3k5n) reads the digits after a point twice in
// "1:02.123:4". They supply 123 whole seconds as well as 123 ms.
// Only the millisecond reading stops at nine digits. Whole seconds
// accumulate in binary64, rounding after each multiply and addition.
fn whole_seconds(digits: &str) -> f64 {
    digits.chars().fold(0.0, |value, c| value * 10.0 + (c as u32 - '0' as u32) as f64)
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    /// A run of date or time digits: its value and its length.
    Number(i64, usize),
    /// A fractional point and its digits: nine-digit prefix, full width and whole seconds.
    Fraction(i64, usize, f64),
    /// A run of ASCII letters, lower-cased.
    Word(String),
    /// A separator: `/`, `-`, `:`, `.`, `,` or a run of spaces (as `' '`).
    Sep(char),
}

// In both ordinary and shifted dates the field width counts digits,
// even when a digit occupies several UTF-8 bytes. Excel 20625 subtracts
// ASCII zero from Ethiopic units here, so ፩ contributes 4921.
fn date_digit(c: char) -> bool {
    c.is_ascii_digit() || ethiopic_unit(c)
}

// Keep the first nine digits for millisecond rounding (dc-sw4x8).
// The caller checks the full width for every other field.
fn date_number(digits: &str) -> Option<(i64, usize)> {
    let mut value = 0;
    let mut width = 0;
    for c in digits.chars() {
        if !date_digit(c) {
            return None;
        }
        width += 1;
        if width <= 9 {
            value = value * 10 + (c as i64 - '0' as i64);
        }
    }
    (width != 0).then_some((value, width))
}

fn tokens(text: &str) -> Result<Vec<Token>, Unread> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let b = bytes[at];
        if text[at..].starts_with(date_digit) {
            let start = at;
            // Blanks on either side of a fractional point are absorbed
            // (Excel 20625, dc-3k5n). A bare trailing point stays a separator.
            if out.ends_with(&[Token::Sep('.'), Token::Sep(' ')]) {
                out.pop();
            }
            let fraction = out.last() == Some(&Token::Sep('.'));
            if fraction {
                out.pop();
                if out.last() == Some(&Token::Sep(' ')) {
                    out.pop();
                }
            }
            at = text.len() - text[start..].trim_start_matches(date_digit).len();
            let digits = &text[start..at];
            let (value, len) = date_number(digits).ok_or(Unread::Rejected)?;
            out.push(if fraction {
                Token::Fraction(value, len, whole_seconds(digits))
            } else if len > 9 {
                return Err(Unread::Rejected);
            } else {
                Token::Number(value, len)
            });
        } else if b.is_ascii_alphabetic() {
            let start = at;
            while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
                at += 1;
            }
            out.push(Token::Word(text[start..at].to_ascii_lowercase()));
        } else if b == b' ' {
            while at < bytes.len() && bytes[at] == b' ' {
                at += 1;
            }
            out.push(Token::Sep(' '));
        } else if matches!(b, b'/' | b'-' | b':' | b'.' | b',') {
            out.push(Token::Sep(char::from(b)));
            at += 1;
        } else {
            return Err(Unread::Rejected);
        }
    }
    // Excel 16.0.20625 (dc-j9k.693): spaces beside `/`, `-` or `:` are absorbed (`5 /4`, `5 - jan`,
    // `5 : 30`); a comma keeps its spaces.
    let joins = |t: Option<&Token>| matches!(t, Some(Token::Sep('/' | '-' | ':')));
    let kept: Vec<Token> = out
        .iter()
        .enumerate()
        .filter(|(i, t)| {
            !(matches!(t, Token::Sep(' '))
                && (joins(i.checked_sub(1).and_then(|j| out.get(j))) || joins(out.get(i + 1))))
        })
        .map(|(_, t)| t.clone())
        .collect();
    Ok(kept)
}

/// A time can be followed by extra numeric fields. Excel 20625 (dc-3k5n)
/// accepts nine fields in all. Each of the year, fractional seconds and
/// AM/PM marker costs one more slot, independently of separator or width.
/// A leading blank in argument coercion shifts the fields by one.
const DATE_FIELDS: usize = 9;

/// A leading blank occupies the first field in argument coercion.
/// A colon starts a shifted time. A day and month name can follow
/// the blank directly or after another date separator.
pub(crate) fn spaced_date(
    text: &str,
    environment: &crate::locale::CalcEnvironment,
) -> Option<Result<f64, Unread>> {
    let normalized;
    let text = if !text.is_ascii() && environment.profile.as_ref().is_some_and(measured_host_reader) {
        normalized = text.chars().map(|c| decimal_digit(c).unwrap_or(c)).collect::<String>();
        &normalized
    } else {
        text
    };
    let body = text.trim_matches(' ');
    if body.contains(ethiopic_unit) && !environment.profile.as_ref().is_some_and(measured_host_reader) {
        return None;
    }
    if let Some(clock) = body.strip_prefix(':') {
        return Some(shifted_clock(clock.trim_start_matches(' '), text.ends_with(' '), environment));
    }
    if let Some(numeric) = body.strip_prefix(['-', '/'])
        && let Some(result) = spaced_numeric_date(numeric.trim_start_matches(' '), text.ends_with(' '), environment)
    {
        return Some(result);
    }
    let comma = body.starts_with(", ");
    let body = body
        .strip_prefix(", ")
        .or_else(|| body.strip_prefix(['-', '/']))
        .unwrap_or(body)
        .trim_start_matches(' ');
    // Excel 20625 (dc-3k5n). With the month first, a space and a
    // number complete the date. " Jan 16:12" shifts the remaining
    // fields just as " 16 Jan:12" does. " Jan 16 12:00" is invalid.
    if !comma
        && let Some((word, rest)) = body.split_once(' ')
        && month_named(&word.to_ascii_lowercase()).is_some()
    {
        let rest = rest.trim_start_matches(' ');
        let (field, time) = number_before_clock(rest)?;
        let context = ReadContext {
            profile: environment.profile.as_ref()?,
            date_system: environment.date_system,
            now: environment.now,
        };
        let prefix = &body[..body.len() - rest.len() + field.len()];
        return spaced_time(time, text.ends_with(' '), environment.date_system, 2, |_| {
            date_of(&tokens(prefix)?, &context)
        });
    }
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&digits) {
        return None;
    }
    let day = body[..digits].parse().ok()?;
    let rest = body[digits..].trim_start_matches(' ');
    let separated = rest.strip_prefix(", ").or_else(|| rest.strip_prefix(['-', '/']));
    if comma && separated.is_none() {
        return None;
    }
    let rest = separated.unwrap_or(rest).trim_start_matches(' ');
    let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    let month = month_named(&rest[..letters].to_ascii_lowercase())?;
    let tail = &rest[letters..];
    if tail.is_empty() {
        let context = ReadContext {
            profile: environment.profile.as_ref()?,
            date_system: environment.date_system,
            now: environment.now,
        };
        return Some(date_time(&body.replace(", ", " "), &context, false));
    }
    // Excel 20625 (dc-3k5n). A colon or AM/PM can follow a space-separated
    // day and month directly (" 7 Mar:11", but not " 7-Mar:11" or " 7-Mar pm").
    // A slash or dash after the month continues the date, so it
    // cannot introduce a shifted time even with surrounding blanks.
    if !tail.starts_with([' ', ':']) {
        return None;
    }
    let tail = tail.trim_start_matches(' ');
    if tail.starts_with(['/', '-'])
        || (!tail.starts_with(date_digit) && (separated.is_some() || !body[digits..].starts_with(' ')))
    {
        return None;
    }
    // An explicit year completes the date even if the colon has no
    // following hour (" 8-Mar 2001:") or a marker supplies it instead
    // (" 8-Mar 2001 pm:01"). It takes one of the nine fields.
    if let Some((year, time)) = number_before_clock(tail) {
        return spaced_time(time, text.ends_with(' '), environment.date_system, 3, |_| {
            let field = date_number(year).ok_or(Unread::Rejected)?;
            serial_1900(shifted_year(field, environment.now)?, month, day)
        });
    }
    spaced_time(tail, text.ends_with(' '), environment.date_system, 2, |field| {
        serial_1900(shifted_year(field, environment.now)?, month, day)
    })
}

/// A space before a colon is optional. A marker needs a separating space.
fn number_before_clock(text: &str) -> Option<(&str, &str)> {
    let tail = text.trim_start_matches(date_digit);
    let field = &text[..text.len() - tail.len()];
    let time = tail.trim_start_matches(' ');
    (!field.is_empty() && starts_clock(time, tail.starts_with(' '))).then_some((field, time))
}

fn starts_clock(time: &str, space_before: bool) -> bool {
    time.starts_with(':')
        || (space_before && time.split([' ', ':', '.', '-', '/', ',']).next().and_then(meridiem).is_some())
}

/// Excel 20625 en-ZA (dc-3k5n). After a blank and a slash or dash,
/// a space separates the last numeric date field. In " /2001/01 16:00"
/// the 16 is the day. In " -1 16:00" the two fields alone name the
/// date. In both, the colon starts the same clock as in " Jan 16:00".
fn spaced_numeric_date(
    body: &str,
    trailing_blank: bool,
    environment: &crate::locale::CalcEnvironment,
) -> Option<Result<f64, Unread>> {
    let profile = environment.profile.as_ref().filter(|p| measured_host_reader(p))?;
    let at = body.find(|c: char| !date_digit(c) && !matches!(c, ' ' | '/' | '-'))?;
    let (prefix, time) = body.split_at(at);
    if !starts_clock(time, prefix.ends_with(' ')) {
        return None;
    }
    let mut date = tokens(prefix.trim_end_matches(' ')).ok()?;
    let fields = match date.as_slice() {
        [Token::Number(..), Token::Sep(' '), Token::Number(..)] => 2,
        [Token::Number(..), Token::Sep('/' | '-'), Token::Number(..), Token::Sep(' '), Token::Number(..)] => 3,
        _ => return None,
    };
    // Only the final separator changes for the ordinary calendar reader.
    let last_separator = date.len() - 2;
    date[last_separator] = Token::Sep('/');
    let context = ReadContext { profile, date_system: environment.date_system, now: environment.now };
    spaced_time(time, trailing_blank, environment.date_system, fields, |_| date_of(&date, &context))
}

/// With the day first the clock can supply a year. A month followed
/// by a number already fixes the date before the clock begins.
fn spaced_time(
    tail: &str,
    trailing_blank: bool,
    system: DateSystem,
    date_fields: usize,
    date: impl FnOnce((i64, usize)) -> Result<i64, Unread>,
) -> Option<Result<f64, Unread>> {
    // As in tokens(), absorb spaces on either side of colons and
    // fractional points before deciding whether a field follows.
    let joined = tail.split(':').map(|s| s.trim_matches(' ')).collect::<Vec<_>>().join(":");
    let joined = joined.split('.').map(|s| s.trim_matches(' ')).collect::<Vec<_>>().join(".");
    let tail = joined.as_str();
    if tail.contains("::") {
        return Some(Err(Unread::Rejected));
    }
    // A comma can separate or close a field only on its own.
    // Check before replacing commas with spaces or dropping a final
    // comma, so neither "/ , 4" nor ":, " loses the second separator.
    if tail.rsplit(',').skip(1).any(|s| s.trim_end_matches(' ').ends_with(['-', '/', ':', '.'])) {
        return Some(Err(Unread::Rejected));
    }
    let tail = if trailing_blank {
        tail.strip_suffix(',').unwrap_or(tail).trim_end_matches(' ')
    } else {
        tail
    };
    // Excel 20625 (dc-3k5n). A comma followed by a space separates
    // extra numeric fields just as a space does. It cannot introduce
    // another time or a marker (" 7 Jun:12, 3" vs " 7 Jun:12, pm").
    let normalized;
    let tail = if tail.contains(',') {
        for field in tail.split(',').skip(1) {
            if !field.starts_with(' ') || !field.trim_start_matches(' ').starts_with(date_digit)
                || !field.chars().all(|c| date_digit(c) || matches!(c, ' ' | '-' | '/'))
            {
                return Some(Err(Unread::Rejected));
            }
        }
        normalized = tail.replace(',', " ");
        normalized.as_str()
    } else {
        tail
    };
    let mut time = tail;
    if let Some(short) = tail.strip_suffix(['-', '/', ':', '.']) {
        time = short.trim_end_matches(' ');
        // A point can close the seconds field if that field has no
        // point yet, even if an earlier field already has one.
        let follows = time.rsplit_once(' ').is_some_and(|(first, last)| {
            (first.contains(':') || first.split_whitespace().any(|s| meridiem(s).is_some()))
                && !last.is_empty() && last.chars().all(date_digit)
        });
        if time.ends_with(['-', '/', ':', '.'])
            || (tail.ends_with('.') && time.split(':').next_back().is_some_and(|s| s.contains('.')))
            || (tail.ends_with(':') && time.matches('.').count() > 1)
            || (follows && tail.ends_with(['.', ':']))
        {
            return Some(Err(Unread::Rejected));
        }
    }
    if tail != ":"
        && !time.contains(':')
        && !time.split([' ', '-', '/', '.']).any(|word| meridiem(word).is_some())
    {
        return None;
    }
    if system != DateSystem::System1900 {
        return Some(Err(Unread::NotModelled));
    }
    Some(shifted_spaced_date(time, date_fields, date))
}

fn meridiem(part: &str) -> Option<i64> {
    match part.to_ascii_lowercase().as_str() {
        "a" | "am" => Some((1i64 << 32) - 22),
        "p" | "pm" => Some((1i64 << 32) - 21),
        _ => None,
    }
}

fn before_clock_separator(tokens: &[Token]) -> Option<(&[Token], char)> {
    match tokens {
        [head @ .., Token::Sep(' '), Token::Sep(','), Token::Sep(' ')]
        | [head @ .., Token::Sep(','), Token::Sep(' ')] => Some((head, ',')),
        [head @ .., Token::Sep(c @ (' ' | '-' | '/'))] => Some((head, *c)),
        _ => None,
    }
}

// Excel 20625 en-ZA (dc-3k5n). A comma in the first separator
// requires punctuation in the second, even when a leading blank
// shifts the fields (" :3 5, 4-Aug" reads, " :3 5, 4 Aug" fails).
fn named_date_separators(separators: &[Option<char>]) -> bool {
    separators.first() != Some(&Some(','))
        || matches!(separators, [_, Some('/' | '-' | ',')])
}

/// Excel 20625 (dc-3k5n). After a leading blank and colon, the
/// number before a day and month is still part of the clock. It
/// fills the next field, so " :3 7 4 Aug" means 4 August at 03:07.
/// Without the date, the missing field holds -10000 instead.
fn shifted_clock(
    clock: &str,
    trailing_blank: bool,
    environment: &crate::locale::CalcEnvironment,
) -> Result<f64, Unread> {
    let tokens = tokens(clock)?;
    if let [prefix @ .., Token::Word(word)] = tokens.as_slice()
        && let Some(month) = month_named(word)
    {
        let (prefix, month_sep) = before_clock_separator(prefix)
            .map_or((prefix, None), |(head, sep)| (head, Some(sep)));
        if let [head @ .., Token::Number(day, 1..=2)] = prefix
            && let Some((time, day_sep)) = before_clock_separator(head)
            && named_date_separators(&[Some(day_sep), month_sep])
        {
            // A second point sets the scale of the seconds before
            // it. Otherwise a separate number follows the clock.
            let Some((follow, head)) = time.split_last() else { return Err(Unread::Rejected) };
            let fields = match follow {
                Token::Fraction(..) if matches!(head, [_, Token::Fraction(..), Token::Sep(':'), Token::Number(..)]) => head,
                Token::Number(n, width) if time_field(*n, *width) => before_clock_separator(head).ok_or(Unread::Rejected)?.0,
                _ => return Err(Unread::Rejected),
            };
            // Only one month name is allowed in the entire expression.
            if fields.iter().any(|t| matches!(t, Token::Word(w) if month_named(w).is_some())) {
                return Err(Unread::Rejected);
            }
            let time = shifted_clock_fields(fields, Some(follow))?;
            if environment.date_system != DateSystem::System1900 {
                return Err(Unread::NotModelled);
            }
            let date = serial_1900(clock_year(environment.now)?, month, *day)?;
            return Ok(crate::ported::excel_numeric::excel_x87_add(date as f64, time));
        }
    }
    // A final comma requires a following space. A point may close
    // a field only if that field does not already have a fraction.
    let fields = match tokens.as_slice() {
        [fields @ .., Token::Sep(':' | '/' | '-')] => fields,
        [fields @ .., Token::Sep(' '), Token::Sep('.')] | [fields @ .., Token::Sep('.')]
            if !matches!(fields.last(), Some(Token::Fraction(..))) => fields,
        [fields @ .., Token::Sep(' '), Token::Sep(',')] | [fields @ .., Token::Sep(',')]
            if trailing_blank => fields,
        fields => fields,
    };
    shifted_clock_fields(fields, None)
}

fn shifted_clock_fields(fields: &[Token], follow: Option<&Token>) -> Result<f64, Unread> {
    let field = |token: &Token| match token {
        Token::Number(n, len) if time_field(*n, *len) => Ok(*n),
        Token::Word(word) => time_month(word).ok_or(Unread::Rejected),
        _ => Err(Unread::Rejected),
    };
    // With a further colon the fraction supplies whole minutes.
    // The following number supplies both seconds and the digits at
    // the fraction's scale (" :2.5:04" is 2:05:04.4, Excel 20625).
    if let [h, Token::Fraction(_, places, minutes), Token::Sep(':'), Token::Number(s, sl)] = fields {
        let scale = match follow {
            Some(Token::Fraction(_, width, _)) => *width,
            _ => *places,
        };
        if !time_field(*s, *sl) {
            return Err(Unread::Rejected);
        }
        return shifted_colon_time(field(h)?, *minutes, *s, scale);
    }
    let follow = follow.map(field).transpose()?;
    let (fields, seconds, fraction) = match fields {
        [fields @ .., Token::Fraction(_, places, seconds)] => {
            let fraction = milliseconds(follow.unwrap_or(0), *places).ok_or(Unread::Rejected)?;
            (fields, Some(*seconds), fraction)
        }
        _ => (fields, None, 0.0),
    };
    let next = follow.unwrap_or(-10_000);
    let (hours, minutes, seconds) = match fields {
        [n] if seconds.is_some() || matches!(n, Token::Number(..)) => match seconds {
            Some(s) => (0, field(n)?, s),
            None => (field(n)?, next, 0.0),
        },
        [h, Token::Sep(':'), m] => (field(h)?, field(m)?, seconds.unwrap_or(next as f64)),
        [Token::Number(h, len), Token::Sep(' '), Token::Word(marker)] if time_field(*h, *len) => {
            (*h, meridiem(marker).ok_or(Unread::Rejected)?, seconds.unwrap_or(next as f64))
        }
        _ => return Err(Unread::Rejected),
    };
    check_time_fields(hours, minutes as f64, seconds)?;
    Ok(((hours * 3600 + minutes * 60) as f64 + (seconds + fraction)) / 86_400.0)
}

/// Excel 20625 (dc-3k5n). In a shifted clock with a colon after the
/// point, the digits between them are whole minutes. The seconds field
/// also supplies the fraction, at the scale of the last decimal point.
fn shifted_colon_time(hours: i64, minutes: f64, seconds: i64, places: usize) -> Result<f64, Unread> {
    check_time_fields(hours, minutes, seconds as f64)?;
    let seconds = seconds as f64 + milliseconds(seconds, places).ok_or(Unread::Rejected)?;
    Ok((((hours * 60) as f64 + minutes) * 60.0 + seconds) / 86_400.0)
}

/// One time field may exceed its ordinary range. An AM/PM marker
/// already uses that allowance (Excel 20625, dc-3k5n).
fn check_time_fields(hours: i64, minutes: f64, seconds: f64) -> Result<(), Unread> {
    if [hours >= 24, minutes >= 60.0, seconds >= 60.0].into_iter().filter(|&over| over).count() > 1 {
        return Err(Unread::Rejected);
    }
    Ok(())
}

/// What coercion makes of a day and a month name after a leading space followed by a time or an
/// AM/PM marker in a number argument. Excel 16.0.20625 through Touchstone (dc-rypq7, lane
/// fxc1, 2026-12-11; 53 of 53 rows of these shapes bit-exact). The fields after the month go one
/// place earlier than a time puts them, into the year, hours, minutes and seconds of the date: the
/// first number is the year (" 3 jan 12:00" is in 2012, " 3 jan 30:00" in 1930),
/// the next ones hours and minutes; an AM/PM marker takes the next
/// field as minus 22 (am) or minus 21 (pm, p) in 32 unsigned bits (as a month name in a time's
/// minutes, [`time_at`]), and the field after the last one given holds -10000 (" 3 jan 12:00" is
/// 3 Jan 2012 less 10000 minutes, " 3 jan 12:00:30" 3 Jan 2012 0:30 less 10000 seconds). Without a
/// year the date is in this year. With a marker in the minutes the hours must be below 24
/// (" 16 Apr 1:23 pm" reads, " 16 Apr 1:24 pm" is #VALUE!).
fn shifted_spaced_date(
    tail: &str,
    date_fields: usize,
    date: impl FnOnce((i64, usize)) -> Result<i64, Unread>,
) -> Result<f64, Unread> {
    // Excel 20625 (dc-3k5n). A slash or dash can separate an extra
    // number, with spaces on either side. Check before splitting so
    // "/ /4" and "/ pm" cannot turn into "4" and "pm".
    if tail.split(['-', '/']).skip(1).any(|s| !s.trim_start_matches(' ').starts_with(date_digit)) {
        return Err(Unread::Rejected);
    }
    let parts: Vec<&str> = tail.split([' ', '-', '/']).filter(|part| !part.is_empty()).collect();
    let numbers = |part: &str| -> Option<Vec<(i64, usize)>> {
        part.split(':')
            .enumerate()
            .map(|(index, field)| {
                if index == 0 && field.is_empty() {
                    return Some((0, 0)); // No year before the first colon.
                }
                date_number(field)
            })
            .collect()
    };
    let mut parts = parts.as_slice();
    let fields = parts.iter().flat_map(|p| p.split([':', '.'])).filter(|s| !s.is_empty()).count();
    // Count the leading blank and the date. A three-number date
    // leaves one fewer field for the clock than a day and month.
    if 1 + date_fields + fields > DATE_FIELDS {
        return Err(Unread::Rejected);
    }
    // Only the first extra field contributes, but every field must fit.
    let following = |after: &[&str]| -> Result<Option<i64>, Unread> {
        let Some((first, rest)) = after.split_first() else { return Ok(None) };
        for field in rest {
            extra_time_field(field)?;
        }
        extra_time_field(first).map(Some)
    };
    // A marker immediately before the point is a time field too.
    // In ":2 pm.4" the space separates the hour from the marker.
    if let Some((&first, rest)) = parts.split_first() {
        let (hour, time, after) = match rest {
            [marker, after @ ..] if marker.split_once('.').and_then(|(m, _)| meridiem(m)).is_some() => {
                let hour = first.strip_prefix(':').ok_or(Unread::Rejected)?;
                (Some(extra_time_field(hour)?), *marker, after)
            }
            _ => (None, first, rest),
        };
        if time.contains('.') {
            return shifted_fraction(hour, time, following(after)?, date);
        }
    }
    // Excel 20625 (dc-3k5n). A marker before the colon fills the
    // hour slot. "pm:14" leaves seconds empty.
    if let Some((first, after)) = parts.split_first()
        && let Some((marker, rest)) = first.split_once(':')
        && let Some(hours) = meridiem(marker)
    {
        let minutes = extra_time_field(rest)?;
        let seconds = following(after)?.unwrap_or(-10_000) as f64;
        check_time_fields(hours, minutes as f64, seconds)?;
        return Ok(shifted_serial(date((0, 0))?, hours, minutes, seconds));
    }
    // A time part holding anything but digits, colons and dots is #VALUE!
    // (" 3 jan 12:00pm", " 3 jan 12:00;5", " 3 jan 12:00,5", " 3 jan 12:00 5x").
    if parts.iter().any(|part| {
        meridiem(part).is_none() && part.chars().any(|c| !(date_digit(c) || ":.".contains(c)))
    }) {
        return Err(Unread::Rejected);
    }
    // The time and a number after it (dc-3bdic, Excel
    // 16.0.20625 through Touchstone, lane fxo3, 2026-12-12): the number takes the next place and
    // ends the time, so no place holds -10000 (" 3 jan 12:00 5" is 3 Jan 2012 0:05,
    // " 3 jan 12:00:30 5" 3 Jan 2012 0:30:05); after a fraction it is that many of the fraction's
    // last digit's units (" 3 jan 12:00.5 7" is 5.7 seconds past midnight, " 3 jan 12:00.25 5"
    // 25.05). Further fields still have to be valid time fields.
    let mut after_marker = None;
    if let Some(at) = parts.iter().position(|p| meridiem(p).is_some()) {
        after_marker = following(&parts[at + 1..])?;
        parts = &parts[..=at];
    }
    let marked = parts.last().is_some_and(|part| meridiem(part).is_some());
    // With an AM/PM marker a fraction or a number after the time is #VALUE! (" 3 jan 12:00.5 pm",
    // " 3 jan 12:00 .5 pm", " 3 jan 12:00 5 pm").
    if marked && (parts.len() > 2 || parts.iter().any(|part| part.contains('.'))) {
        return Err(Unread::Rejected);
    }
    if !marked && let Some((&time, after)) = parts.split_first() {
        if let Some(number) = following(after)? {
            if !time.contains(':') {
                return Err(Unread::Rejected);
            }
            let fields = numbers(time).ok_or(Unread::Rejected)?;
            if fields.iter().skip(1).any(|&(n, len)| !time_field(n, len)) {
                return Err(Unread::Rejected);
            }
            let (hours, minutes, seconds) = match fields.as_slice() {
                [_, (hours, _)] => (*hours, number, 0),
                [_, (hours, _), (minutes, _)] => (*hours, *minutes, number),
                _ => return Err(Unread::Rejected),
            };
            check_time_fields(hours, minutes as f64, seconds as f64)?;
            let date = date(fields[0])?;
            return Ok(shifted_serial(date, hours, minutes, seconds as f64));
        }
    }
    let (fields, marked) = match parts {
        // A bare colon leaves even the hour empty, so it holds -10000.
        [] if tail.is_empty() => (Vec::new(), None),
        [only] => match meridiem(only) {
            Some(value) => (Vec::new(), Some(value)),
            None => (numbers(only).filter(|f| f.len() >= 2).ok_or(Unread::NotModelled)?, None),
        },
        [first, last] => {
            // A year before a time is #VALUE! (" 3 jan 2012 12:00").
            let value = match meridiem(last) {
                Some(value) => value,
                None if numbers(first).is_some_and(|f| f.len() == 1) && numbers(last).is_some() => {
                    return Err(Unread::Rejected);
                }
                None => return Err(Unread::NotModelled),
            };
            let time = first;
            let fields = numbers(time).filter(|f| f.len() <= 2).ok_or(Unread::Rejected)?;
            (fields, Some(value))
        }
        _ => return Err(Unread::NotModelled),
    };
    // The leading blank shifts the year into the first field. The
    // remaining fields follow the usual time rules, including a
    // single extended hour or minute (Excel 20625, dc-3k5n).
    if fields.len() > 3 || fields.iter().skip(1).any(|&(n, len)| !time_field(n, len)) {
        return Err(Unread::Rejected);
    }
    let date = date(fields.first().copied().unwrap_or((0, 0)))?;
    let mut slots: Vec<i64> = fields.iter().skip(1).map(|&(value, _)| value).collect();
    slots.extend(marked);
    if let Some(value) = after_marker {
        slots.push(value);
        slots.resize(3, 0);
    }
    if slots.len() < 3 {
        slots.push(-10_000);
    }
    slots.resize(3, 0);
    check_time_fields(slots[0], slots[1] as f64, slots[2] as f64)?;
    Ok(shifted_serial(date, slots[0], slots[1], slots[2] as f64))
}

// As for a fractional clock, Excel stores the time before adding
// the day. " Sep 1900:" subtracts 10000 hours from a small serial,
// exposing the rounding of that division (Excel 20625, dc-3k5n).
fn shifted_serial(date: i64, hours: i64, minutes: i64, seconds: f64) -> f64 {
    let time = ((hours * 3_600 + minutes * 60) as f64 + seconds) / 86_400.0;
    crate::ported::excel_numeric::excel_x87_add(date as f64, time)
}

fn extra_time_field(text: &str) -> Result<i64, Unread> {
    let (value, width) = date_number(text).ok_or(Unread::Rejected)?;
    time_field(value, width).then_some(value).ok_or(Unread::Rejected)
}

/// A [`shifted_spaced_date`] whose time ends in a fraction (dc-3bdic, Excel 16.0.20625 through
/// Touchstone, lane fxo3, 2026-12-12): the fraction's digits, read as a whole number, are the
/// seconds, and the fields before it move one place on, so " 3 jan 12:30.5" is 3 Jan 2012 0:30:05,
/// " 3 jan 12:00:30.25" 3 Jan 2012 0:30:25 and " 3 jan 12:00.123" 123 seconds past midnight,
/// without a field holding -10000 and without a range check on the serial. A `follow` number adds
/// that many units of the fraction's last digit. An empty first field is this year
/// (" 3 jan :00.5"). A colon after the point shifts the digits into minutes
/// (see [`shifted_colon_time`]). Another empty field, a first field of
/// more than four digits, an invalid time field, or an AM/PM marker after the fraction
/// are #VALUE!, and so are two fields beyond their range (hours from 24, minutes or seconds from
/// 60), as for a time ([`time_at`]).
fn shifted_fraction(
    preceding_hour: Option<i64>,
    time: &str,
    follow: Option<i64>,
    date: impl FnOnce((i64, usize)) -> Result<i64, Unread>,
) -> Result<f64, Unread> {
    let (clock, digits) = time.split_once('.').ok_or(Unread::NotModelled)?;
    let (digits, after_colon) = match digits.split_once(':') {
        Some((minutes, seconds)) => (minutes, Some(seconds)),
        None => (digits, None),
    };
    if digits.is_empty() || !digits.chars().all(date_digit) {
        return Err(Unread::Rejected);
    }
    // Excel 20625 (dc-3k5n). The last field before the point
    // supplies minutes in "pm.4" and hours in "pm.4:05".
    // The marker already uses the one permitted out-of-range field.
    let (year, hours, field) = if let Some(marker) = meridiem(clock) {
        ((0, 0), preceding_hour, marker)
    } else {
        let (first, rest) = clock.split_once(':').ok_or(Unread::Rejected)?;
        if let Some(marker) = meridiem(first) {
            ((0, 0), Some(marker), extra_time_field(rest)?)
        } else {
            let year = if first.is_empty() { (0, 0) } else { date_number(first).ok_or(Unread::Rejected)? };
            match rest.split_once(':') {
                Some((h, m)) => (year, Some(extra_time_field(h)?), extra_time_field(m)?),
                None => (year, None, extra_time_field(rest)?),
            }
        }
    };
    let time = if let Some(last) = after_colon {
        // " 16 Jan 01:02.30:4" is 16 Jan 2001 at 02:30:04.04.
        // A second point changes the scale only. Further fields have
        // already been checked and do not supply the fraction here.
        if hours.is_some() {
            return Err(Unread::Rejected);
        }
        let (seconds, places) = match last.split_once('.') {
            Some((s, f)) if !f.is_empty() && f.chars().all(date_digit) => (s, f.chars().count()),
            Some(_) => return Err(Unread::Rejected),
            None => (last, digits.chars().count()),
        };
        shifted_colon_time(field, whole_seconds(digits), extra_time_field(seconds)?, places)?
    } else {
        let (hours, minutes) = (hours.unwrap_or(0), field);
        let seconds = whole_seconds(digits);
        check_time_fields(hours, minutes as f64, seconds)?;
        let fraction = milliseconds(follow.unwrap_or(0), digits.chars().count()).ok_or(Unread::Rejected)?;
        let whole = (hours * 3_600 + minutes * 60) as f64 + (seconds + fraction);
        whole / 86_400.0
    };
    let date = date(year)?;
    // The time is a fraction of a day added to the date (12:00.4294967296 is 3 Jan 2012 plus
    // 4294967296 / 86400, one unit in the last place from (date * 86400 + seconds) / 86400).
    Ok(crate::ported::excel_numeric::excel_x87_add(date as f64, time))
}

/// Only an empty year uses the clock. As in an ordinary date, validate
/// the stored year, so even a three-digit field can read (00፩ is 4921).
fn shifted_year((year, len): (i64, usize), now: Option<f64>) -> Result<i64, Unread> {
    if len == 0 { clock_year(now) } else { year_field(year, len) }
}

fn month_named(word: &str) -> Option<i64> {
    const NAMES: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    // Any start of a name from its third letter (Excel 16.0.20625, dc-3bdic: "janu", "febru",
    // "septe", "decemb" read; "ju", "juni", "januaryy" do not).
    NAMES
        .iter()
        .position(|name| word.len() >= 3 && name.starts_with(word))
        .map(|at| at as i64 + 1)
}

/// A month in a time field reads as its negated ordinal in unsigned 32 bits.
fn time_month(word: &str) -> Option<i64> {
    month_named(word).map(|month| (1i64 << 32) - month)
}

/// A compact numeric time under the measured dot-decimal separators.
/// No profile is inferred for dates, month names or AM/PM markers.
pub(crate) fn numeric_time(text: &str) -> Result<f64, Unread> {
    if !text.contains(':') || !text.bytes().all(|b| b.is_ascii_digit() || matches!(b, b':' | b'.')) {
        return Err(Unread::NotModelled);
    }
    standalone_time(&tokens(text)?)
}

/// A final slash can close a time ("01 a.0/"). An interior slash or
/// dash, or a month name, can introduce a date ("5 a5/2", "5 a Jan 2").
fn marked_time_only(fields: &[Token]) -> bool {
    if !matches!(fields.first(), Some(Token::Number(..))) {
        return false;
    }
    let body = fields.strip_suffix(&[Token::Sep('/')]).unwrap_or(fields);
    let mut marked = false;
    for (i, token) in body.iter().enumerate() {
        match token {
            Token::Number(..) | Token::Fraction(..) | Token::Sep(' ' | ':' | '.') => {}
            Token::Word(word) if i > 0 && body[i - 1] == Token::Sep(' ') && meridiem(word).is_some() => {
                marked = true;
            }
            _ => return false,
        }
    }
    marked
}

fn standalone_time(tokens: &[Token]) -> Result<f64, Unread> {
    match time_at(tokens, 0) {
        Some(time) if time.taken == tokens.len() => Ok(time.days),
        _ => Err(Unread::Rejected),
    }
}

struct ParsedTime {
    days: f64,
    taken: usize,
    /// A second point can also introduce the first number of a following date.
    date_head: Option<Token>,
}

fn time_at(tokens: &[Token], from: usize) -> Option<ParsedTime> {
    let mut at = from;
    // Excel 20625 (dc-3k5n): "Jan:3" is 2^32 - 1 hours and 3 minutes.
    // With a decimal fraction these fields become minutes and seconds.
    let (mut hour, hour_len) = match &tokens[from..] {
        // Check the written width before a fraction can shift hours
        // into minutes (Excel 20625, dc-3k5n: 099:17 fails, 0100:17 reads).
        [Token::Number(n, len), ..] if time_field(*n, *len) => (*n, *len),
        [Token::Word(word), Token::Sep(':'), Token::Number(..), ..] if from == 0 => {
            (time_month(word)?, 2)
        }
        _ => return None,
    };
    at += 1;
    let mut minute = 0i64;
    let mut second = 0f64;
    let mut fraction = None;
    let mut colon = false;
    let mut extended = false;
    let mut named_field = matches!(tokens[from], Token::Word(_));
    // Excel 20625 (dc-rypq7, dc-3k5n) reads one month name
    // in a time, including seconds, as its negative ordinal in
    // unsigned 32 bits. A time with such a field stands alone.
    let mut field = |token: &Token| match token {
        Token::Number(n, len) if time_field(*n, *len) => Some((*n, *len)),
        Token::Word(word) if !named_field => {
            let value = time_month(word)?;
            named_field = true;
            Some((value, 2))
        }
        _ => None,
    };
    if tokens.get(at) == Some(&Token::Sep(':')) {
        colon = true;
        at += 1;
        // A colon may end the text. Otherwise the next field is
        // required: "9:05:, 2001/01/16" cannot skip the seconds.
        if let Some(token) = tokens.get(at) {
            let (m, len) = field(token)?;
            extended = len > 2;
            minute = m;
            at += 1;
            if tokens.get(at) == Some(&Token::Sep(':')) {
                at += 1;
                if let Some(token) = tokens.get(at) {
                    let (s, len) = field(token)?;
                    extended |= len > 2;
                    second = s as f64;
                    at += 1;
                    if let Some(Token::Fraction(f, len, whole)) = tokens.get(at) {
                        fraction = Some((*f, *len, *whole));
                        at += 1;
                    }
                }
            } else if let Some(Token::Fraction(f, len, whole)) = tokens.get(at) {
                at += 1;
                if let [Token::Sep(':'), last, ..] = &tokens[at..] {
                    // With another colon field the digits supply both whole
                    // and fractional seconds ("1:2.30:4" is 1:02:30.3). The
                    // last field must fit, including a month ("1:2.30:Jun"),
                    // even though its value is ignored.
                    field(last)?;
                    second = *whole;
                    at += 2;
                } else {
                    // Two fields with a fraction are minutes and seconds
                    // ("12:30.5" is 750.5 s, dc-5q9br).
                    second = minute as f64;
                    minute = hour;
                    hour = 0;
                    if tokens[at..] == [Token::Sep(':')] {
                        at += 1;
                    }
                }
                fraction = Some((*f, *len, *whole));
            }
        }
    }
    // Excel 16.0.20625 (dc-5q9br): outside the extended forms too, two fields beyond their
    // range are #VALUE! ("24:60", "0:60:60", "60:60.5"); one reads ("24:59", "23:99").
    if colon
        && !extended
        && [hour >= 24, minute >= 60, second >= 60.0].iter().filter(|&&over| over).count() >= 2
    {
        return None;
    }
    // Excel 20527, dc-4oy5: extended times overflow only one component.
    if extended
        && (hour_len > 2
            || hour >= 24
            || (at < tokens.len() && tokens[at - 1] == Token::Sep(':'))
            || (minute >= 60 && second >= 60.0))
    {
        return None;
    }
    // An AM/PM marker after a space.
    let mut marked = false;
    if tokens.get(at) == Some(&Token::Sep(' '))
        && let Some(Token::Word(word)) = tokens.get(at + 1)
        && matches!(word.as_str(), "a" | "am" | "p" | "pm")
    {
        // Excel 16.0.20625 (Touchstone 2026-12-12, dc-wz0tj): a marker followed by a seconds
        // fraction or by one more field stands for a field itself, minus 22 (am) or minus 21
        // (pm) in 32 unsigned bits, as in a spaced date ([`shifted_spaced_date`]): an hour and a
        // marker with a fraction are minutes and seconds ("5 a.343" is 5 minutes and 2^32 - 22
        // seconds, 0.343 more), an hour and minutes hours, minutes and the marker's seconds
        // ("5:00 a.343"), and an hour, the marker and a number hours, the marker's minutes and
        // seconds ("5 a:30"); the hour is not limited to 12 ("13 a.5").
        let value = meridiem(word)?;
        let plain_hour = at == from + 1;
        let hour_minutes = colon && at == from + 3 && !extended;
        at += 2;
        if fraction.is_none() && (plain_hour || hour_minutes)
            && let Some(Token::Fraction(f, len, whole)) = tokens.get(at)
        {
            // As with numeric minutes, a further colon field makes
            // the fraction supply whole seconds. The marker occupies
            // the one field allowed outside the ordinary range.
            at += 1;
            if let [Token::Sep(':'), last, ..] = &tokens[at..] {
                if !plain_hour {
                    return None;
                }
                field(last)?;
                minute = value;
                second = *whole;
                at += 2;
            } else {
                if plain_hour {
                    minute = hour;
                    hour = 0;
                }
                second = value as f64;
            }
            check_time_fields(hour, minute as f64, second).ok()?;
            fraction = Some((*f, *len, *whole));
        } else if plain_hour && let [Token::Sep(':'), Token::Number(s, len), ..] = &tokens[at..] {
            if !time_field(*s, *len) {
                return None;
            }
            minute = value;
            second = *s as f64;
            check_time_fields(hour, minute as f64, second).ok()?;
            at += 2;
            // The marker supplies minutes. Seconds can still have
            // their own fraction before the date (dc-3k5n).
            if let Some(Token::Fraction(f, len, whole)) = tokens.get(at) {
                fraction = Some((*f, *len, *whole));
                at += 1;
            }
        } else {
            // With a marker no field may overflow (dc-5q9br: "1:60 pm",
            // "1:30:60 pm" and "60:00.0 am" are #VALUE!).
            if extended || hour > 12 || minute >= 60 || second >= 60.0 {
                return None;
            }
            if hour == 12 {
                hour = 0;
            }
            if word.starts_with('p') {
                hour += 12;
            }
        }
        marked = true;
    }
    if !colon && !marked {
        return None;
    }
    // A point on a later field (including AM/PM)
    // sets the scale of the first fraction's full value. Thus
    // "2-Jan-2012 1:2.30:4.1" has 30 + 30/10 seconds (dc-3k5n).
    let mut second_point = false;
    let mut date_head = None;
    let separated_fraction = match (fraction, tokens.get(at)) {
        (Some((_, _, whole)), Some(Token::Fraction(_, places, next)))
            if !matches!(tokens[at - 1], Token::Fraction(..)) =>
        {
            second_point = true;
            if from == 0 {
                // Excel 20625 (dc-3k5n). In "4:27:16.125 am.0001/1/1"
                // all four places scale 125, but the date starts with 1.
                // The signed 32-bit value selects short or long year
                // before year_field stores it in 16 bits (67537 gives
                // 2001, while 65537 does not expand to 2001).
                let n = i64::from(*next as i32);
                date_head = Some(Token::Number(n, if n < 100 { 2 } else { 4 }));
            } else {
                at += 1;
            }
            scaled_milliseconds(whole, *places)?
        }
        (Some((digits, places, _)), _) => milliseconds(digits, places)?,
        (None, _) => 0.0,
    };
    // Excel 16.0.20625: one of `.`, `-`, `/` and `:` at the end, with blanks either side, closes
    // a time without a fraction ("12:30.", "1:2:3 .", "12:30 pm.", "12 am ." (dc-5q9br); "0 a  -",
    // "12:30-", "12:30 pm/", "12 am :", "12:30 - " (dc-12ieb, Touchstone 2026-12-12)); two of
    // them, another character ("12 am _", "12 am +") or a digit after ("12:30-1") are #VALUE!,
    // and a point cannot follow a fraction in the same field.
    let rest = &tokens[at..];
    let can_end_with_point = !matches!(tokens[at - 1], Token::Fraction(..));
    if matches!(rest, [Token::Sep('-' | '/')])
        || (!second_point && matches!(rest, [Token::Sep(':')]))
        || (can_end_with_point && matches!(rest, [Token::Sep('.')] | [Token::Sep(' '), Token::Sep('.')]))
    {
        at = tokens.len();
    } else if from > 0 && !rest.is_empty() {
        // After a date and time, Excel checks further numeric fields
        // but ignores their values (dc-sw4x8, dc-3k5n). A second time
        // or a field that would not fit in the text is invalid.
        if let Some(tail) = after_time(rest)
            && tokens.iter().filter(|t| !matches!(t, Token::Sep(_))).count() <= DATE_FIELDS
            && extra_fields(tail)
        {
            at = tokens.len();
        }
    }
    // A month in the clock rules out a date, but the ordinary
    // closing comma with optional preceding spaces still applies.
    if named_field && (from != 0 || !after_time(&tokens[at..])?.is_empty()) {
        return None;
    }
    let seconds = (hour * 3600 + minute * 60) as f64 + (second + separated_fraction);
    Some(ParsedTime { days: seconds / 86_400.0, taken: at - from, date_head })
}

/// Excel 20625 (dc-3k5n). A complete time can precede a date or,
/// when a date was already read, extra fields. Letter and digit runs
/// are separate tokens even without punctuation ("3 pm2001-01-16",
/// "8:03Jan 2001", "2001-01-16 2 pm1").
fn after_time(rest: &[Token]) -> Option<&[Token]> {
    match rest {
        [] | [Token::Number(..) | Token::Word(_), ..] => Some(rest),
        [Token::Sep(','), Token::Sep(' '), tail @ ..]
        | [Token::Sep(' '), Token::Sep(','), Token::Sep(' '), tail @ ..]
        | [Token::Sep('-' | '/' | ' '), tail @ ..] => Some(tail),
        _ => None,
    }
}

fn extra_fields(mut tokens: &[Token]) -> bool {
    while !tokens.is_empty() {
        let [Token::Number(n, len), rest @ ..] = tokens else { return false };
        if !time_field(*n, *len) {
            return false;
        }
        // Every further field admits the same separators as the first,
        // including an optional space before a comma (dc-3k5n).
        let Some(tail) = after_time(rest) else { return false };
        tokens = tail;
    }
    true
}

/// A seconds fraction's digits rounded half up to milliseconds, in seconds.
fn milliseconds(digits: i64, len: usize) -> Option<f64> {
    scaled_milliseconds(digits as f64, len.min(9))
}

fn scaled_milliseconds(digits: f64, len: usize) -> Option<f64> {
    // Excel 20625 rounds excess places, saturates to an unsigned
    // word, then reads the low signed short before padding. A second
    // point exposes the stores at 2^15, 2^16 and 2^32 (dc-3k5n).
    let divisor = 10_f64.powi(len.saturating_sub(3) as i32);
    let field = (digits / divisor).round() as u32 as i16;
    (field >= 0).then(|| f64::from(field) / 10_i64.pow(len.min(3) as u32) as f64)
}

fn time_field(value: i64, digits: usize) -> bool {
    digits <= 2 || (digits <= 4 && value >= 100)
}

/// A year field as Excel reads it ([`full_year`]); more than four digits is no year, leading zeros
/// included (Excel 16.0.20625, Touchstone 2026-12-12, dc-12ieb: "03400-4", "03400/4", "09999-4"
/// and "03400-4 5:00" are #VALUE! where "3400-4" is April 3400).
fn year_field(year: i64, len: usize) -> Result<i64, Unread> {
    if len > 4 {
        Err(Unread::Rejected)
    } else {
        // The date fields, unlike whole hours, are stored in 16 bits.
        // ፪001 is 4922001, which stores as 6801 (dc-3k5n).
        Ok(full_year(i64::from(year as i16), len))
    }
}

/// A two-digit year as Excel reads it: below 30 in the 2000s, else in the 1900s.
fn full_year(year: i64, len: usize) -> i64 {
    if len <= 2 && (0..100).contains(&year) {
        if year < 30 { 2000 + year } else { 1900 + year }
    } else {
        year
    }
}

fn valid_day(year: i64, month: i64, day: i64) -> bool {
    (1..=12).contains(&month)
        && day >= 1
        && (day <= days_in_month(year, month) || (year == 1900 && month == 2 && day == 29))
}

/// The calculation's year, from its clock.
fn this_year(context: &ReadContext<'_>) -> Result<i64, Unread> {
    clock_year(context.now)
}

/// The year of the clock `now`; not modelled without a clock or outside the serial range.
fn clock_year(now: Option<f64>) -> Result<i64, Unread> {
    let now = now.ok_or(Unread::NotModelled)?;
    if !(0.0..2_958_466.0).contains(&now) {
        return Err(Unread::NotModelled);
    }
    Ok(ymd_1900(now.trunc() as i64).0)
}

/// The 1900 serial of a date, or #VALUE! outside 1900..=9999.
fn serial_1900(year: i64, month: i64, day: i64) -> Result<i64, Unread> {
    if !(1900..=9999).contains(&year) || !valid_day(year, month, day) {
        return Err(Unread::Rejected);
    }
    Ok(crate::ported::date_kernels::serial_unbounded_1900(
        year, month, day,
    ))
}

/// The date that `tokens` (without a time) name, as a 1900 serial.
fn date_of(tokens: &[Token], context: &ReadContext<'_>) -> Result<i64, Unread> {
    // The elements and the separators between them.
    let mut elements: Vec<&Token> = Vec::new();
    let mut separators: Vec<Option<char>> = Vec::new();
    let mut pending: Option<char> = None;
    let mut fields = tokens.iter().peekable();
    while let Some(token) = fields.next() {
        match token {
            Token::Fraction(..) => return Err(Unread::Rejected),
            Token::Sep(c) => {
                // In a date a comma must be followed by a space. A space
                // before it is optional ("2 Feb , 2001", but not "2 Feb,2001").
                if *c == ' ' && matches!(fields.peek(), Some(Token::Sep(','))) {
                    continue;
                }
                if elements.is_empty() || pending.is_some() {
                    return Err(Unread::Rejected);
                }
                if *c == ',' && fields.next() != Some(&Token::Sep(' ')) {
                    return Err(Unread::Rejected);
                }
                pending = Some(*c);
            }
            _ => {
                if !elements.is_empty() {
                    separators.push(pending.take());
                }
                elements.push(token);
            }
        }
    }
    if pending.is_some() || elements.is_empty() {
        return Err(Unread::Rejected);
    }
    let months: Vec<usize> = elements
        .iter()
        .enumerate()
        .filter(|(_, t)| matches!(t, Token::Word(_)))
        .map(|(i, _)| i)
        .collect();
    let number = |t: &Token| match t {
        Token::Number(n, len) => Some((*n, *len)),
        _ => None,
    };
    match months.as_slice() {
        [] => {
            // Numbers only, separated by / or -.
            if separators.iter().any(|s| !matches!(s, Some('/' | '-'))) {
                return Err(Unread::Rejected);
            }
            let nums: Vec<(i64, usize)> = elements.iter().filter_map(|t| number(t)).collect();
            match nums.as_slice() {
                [a, b, c] => {
                    let (y, m, d) = match context.profile.short_date_order {
                        DateComponentOrder::Ymd => (a, b, c),
                        DateComponentOrder::Mdy | DateComponentOrder::Dmy => {
                            return Err(Unread::NotModelled);
                        }
                    };
                    // Fn4 list-controls ql041..ql085: month/day tokens have one or two
                    // digits. A three/four-digit final token is not a day with leading zeros.
                    if matches!(
                        context.profile.id,
                        LocaleId::EnZa | LocaleId::CurrentExcelHost
                    ) && (m.1 > 2 || d.1 > 2)
                    {
                        return Err(Unread::Rejected);
                    }
                    serial_1900(year_field(y.0, y.1)?, m.0, d.0)
                }
                [a, b] => {
                    if context.profile.short_date_order != DateComponentOrder::Ymd {
                        return Err(Unread::NotModelled);
                    }
                    // Month and day, or day and month, of the clock's year (2024, a leap year,
                    // stands in to test them when there is no clock); else year and month.
                    let year = this_year(context);
                    let test_year = *year.as_ref().unwrap_or(&2024);
                    // As in three-number dates, a month or a day has one or two digits (Excel
                    // 16.0.20625, lane cbn1: "4110/003", "2020/003", "4110/012" and "1/003" are
                    // #VALUE! in VALUE and DATEVALUE and #NUM! in IMSEC and IMREAL, where "4110/03"
                    // and "4110/3" are 1 March 4110; IMSEC fuzz seed 20261221; lane fxo4: "33-010",
                    // "1-003", "1/010" #VALUE!, "1-03" and "2024-12" read).
                    let measured = matches!(context.profile.id, LocaleId::EnZa | LocaleId::CurrentExcelHost);
                    let short = |token: &(i64, usize)| !measured || token.1 <= 2;
                    if short(a) && short(b) && valid_day(test_year, a.0, b.0) {
                        serial_1900(year?, a.0, b.0)
                    } else if short(a) && short(b) && valid_day(test_year, b.0, a.0) {
                        serial_1900(year?, b.0, a.0)
                    } else if short(b) && (1..=12).contains(&b.0) && a.0 != 0 {
                        // Excel 20625 en-ZA (dc-3k5n) rejects a zero first field
                        // before expanding a two-digit year in a numeric pair.
                        // Both "0/5" and "00/5" fail, while "00/5/1" is in 2000.
                        serial_1900(year_field(a.0, a.1)?, b.0, 1)
                    } else {
                        Err(Unread::Rejected)
                    }
                }
                _ => Err(Unread::Rejected),
            }
        }
        [at] => {
            let Token::Word(word) = elements[*at] else {
                unreachable!()
            };
            let month = month_named(word).ok_or(Unread::Rejected)?;
            // Excel 20625 en-ZA: a comma after the day requires an explicit
            // year separator ("2, Feb/2001" and "2, Feb, 2001", not "2, Feb 2001").
            if !named_date_separators(&separators) {
                return Err(Unread::Rejected);
            }
            if separators.iter().any(|s| matches!(s, Some(':' | '.'))) {
                return Err(Unread::Rejected);
            }
            let nums: Vec<(i64, usize)> = elements.iter().filter_map(|t| number(t)).collect();
            match (*at, nums.as_slice()) {
                // A day of three or more digits is no day (Excel 16.0.20625, dc-sw4x8: " 003 jan
                // 12:00.5" is #VALUE!).
                (1, [d, ..]) if d.1 > 2 => Err(Unread::Rejected),
                // day month year
                (1, [d, y]) if elements.len() == 3 => serial_1900(year_field(y.0, y.1)?, month, d.0),
                // day month
                (1, [d]) if elements.len() == 2 => {
                    let year = this_year(context)?;
                    serial_1900(year, month, d.0)
                }
                // month day-or-year
                (0, [n]) if elements.len() == 2 => {
                    let year = this_year(context);
                    let test_year = *year.as_ref().unwrap_or(&2024);
                    if n.1 <= 2 && valid_day(test_year, month, n.0) {
                        serial_1900(year?, month, n.0)
                    } else {
                        serial_1900(year_field(n.0, n.1)?, month, 1)
                    }
                }
                _ => Err(Unread::Rejected),
            }
        }
        _ => Err(Unread::Rejected),
    }
}

/// Separate a time at the start or after a space from the date fields.
fn split_time(tokens: &mut [Token]) -> Result<(&[Token], Option<f64>), Unread> {
    if let Some(parsed) = time_at(tokens, 0) {
        if let Some(first) = parsed.date_head {
            tokens[parsed.taken] = first;
        }
        let date = after_time(&tokens[parsed.taken..]).ok_or(Unread::Rejected)?;
        return Ok((date, Some(parsed.days)));
    }
    for start in (1..tokens.len()).rev() {
        if tokens[start - 1] == Token::Sep(' ')
            && let Some(parsed) = time_at(tokens, start)
            && start + parsed.taken == tokens.len()
        {
            return Ok((&tokens[..start - 1], Some(parsed.days)));
        }
    }
    Ok((tokens, None))
}

fn date_time(text: &str, context: &ReadContext<'_>, trailing_blank: bool) -> Result<f64, Unread> {
    let mut tokens = tokens(text)?;
    if trailing_blank && tokens.last() == Some(&Token::Sep(',')) {
        tokens.push(Token::Sep(' '));
    }
    let (date_tokens, time) = split_time(&mut tokens)?;
    let date = if date_tokens.is_empty() {
        None
    } else {
        Some(date_of(date_tokens, context)?)
    };
    if date.is_none() && time.is_none() {
        return Err(Unread::Rejected);
    }
    let serial = match (date, context.date_system) {
        (None, _) => 0.0,
        (Some(serial), DateSystem::System1900) => serial as f64,
        (Some(serial), DateSystem::System1904) => {
            let serial = serial as f64 - OFFSET_1904;
            if serial < 0.0 {
                return Err(Unread::Rejected);
            }
            serial
        }
    };
    Ok(match time {
        // Excel 20625 (dc-3k5n) adds the stored day fraction at x87
        // precision, then stores the serial. The first rounding can put
        // the sum exactly halfway between two binary64 serials.
        Some(fraction) if date.is_some() => crate::ported::excel_numeric::excel_x87_add(serial, fraction),
        Some(fraction) => fraction,
        None => serial,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::{LocaleId, format_profile};

    /// Reads `text` under this machine's Excel settings (en-ZA with `.` and a space), on a clock
    /// in 2026 as the ad hoc reads were.
    fn host(text: &str) -> Result<f64, Unread> {
        let profile = format_profile(LocaleId::CurrentExcelHost);
        let context = ReadContext {
            profile: &profile,
            date_system: DateSystem::System1900,
            now: Some(46318.6),
        };
        read(&text.encode_utf16().collect::<Vec<_>>(), &context).map(Reading::value)
    }

    const V: Result<f64, Unread> = Err(Unread::Rejected);

    /// Excel 16.0.20625 through Touchstone (lane fxo4's replies and the dc-sw4x8 sheet probes,
    /// 2026-12-12): four Unicode spaces are in no number form; a two-number date's second number
    /// of three or more digits, and a day of three or more digits, are #VALUE!; a fraction's
    /// tenth and later digits, a number after hours and minutes after a date, and a point after
    /// a blank read.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn value_reader_rows_of_dc_sw4x8() {
        for text in [
            "12\u{85}34", "12\u{1680}34", "12\u{2028}34", "\u{205f}12", "33-010", "1-010", "2024-010", "33/010",
            "1-003", "33-0010", "1/010", "003 jan 12:00.5",
        ] {
            assert_eq!(host(text), V, "{text:?}");
        }
        for (text, bits) in [
            ("3 jan 12:00.1234567890", 0x40e6_7920_4447_4090_u64),
            ("3 jan 12:00.123456789012345", 0x40e6_7920_4447_4090),
            ("3 jan 12:00.9999999999", 0x40e6_7920_445c_8a0d),
            ("3 jan 12:00-5", 0x40e6_7930_0000_0000),
            ("3 jan 12:00 5", 0x40e6_7930_0000_0000),
            ("3 jan 12:00 .5", 0x40e6_7920_4450_6729),
            ("3 jan 12:00 . 5", 0x40e6_7920_4450_6729),
            ("3 jan 12:00:30 .5", 0x40e6_7930_02e4_5067),
            ("2024-12", 0x40e6_4760_0000_0000),
        ] {
            let value = f64::from_bits(bits);
            assert_eq!(host(text).map(f64::to_bits), Ok(value.to_bits()), "{text:?}");
        }
    }

    /// Every row is Excel's VALUE of the text on this machine (16.0.20430, en-ZA), read ad hoc.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn value_reads_as_excel_did() {
        let rows: &[(&str, Result<f64, Unread>)] = &[
            ("12", Ok(12.0)),
            ("-12", Ok(-12.0)),
            (" 12 ", Ok(12.0)),
            ("1 234.5", Ok(1234.5)),
            ("12 34", V),
            ("1,234", V),
            ("R12", Ok(12.0)),
            ("R 12", Ok(12.0)),
            ("-R12", Ok(-12.0)),
            ("R-12", Ok(-12.0)),
            ("(12)", Ok(-12.0)),
            ("(R12)", Ok(-12.0)),
            ("12%", Ok(0.12)),
            ("%12", Ok(0.12)),
            ("-12%", Ok(-0.12)),
            ("1.5E3", Ok(1500.0)),
            ("$12", V),
            ("12R", V),
            ("1 1/2", Ok(1.5)),
            ("-1 1/2", Ok(-1.5)),
            ("3/4", Ok(46085.0)),
            ("1/2", Ok(46024.0)),
            ("13/2", Ok(46066.0)),
            ("2024/01/05", Ok(45296.0)),
            ("2024-01-05", Ok(45296.0)),
            ("24/1/5", Ok(45296.0)),
            ("05/01/2024", V),
            ("2024/13/01", V),
            ("2024/02/30", V),
            ("2024/02/29", Ok(45351.0)),
            ("1900/02/29", Ok(60.0)),
            ("2024.01.05", V),
            ("12:30", Ok(0.52083333333333337)),
            ("12:30:15", Ok(0.5210069444444444)),
            ("12:30:15.5", Ok(0.52101273148148153)),
            ("25:00", Ok(1.0416666666666667)),
            ("12:60", Ok(0.54166666666666663)),
            ("1:2:3", Ok(0.043090277777777776)),
            ("12:30 pm", Ok(0.52083333333333337)),
            ("12 pm", Ok(0.5)),
            ("12pm", V),
            ("12:30PM", V),
            ("12:30 a", Ok(0.020833333333333332)),
            ("0:30 am", Ok(0.020833333333333332)),
            ("13:30 pm", V),
            ("2024/01/05 12:30", Ok(45296.520833333336)),
            ("12:30 2024/01/05", Ok(45296.520833333336)),
            ("1 jan 2020", Ok(43831.0)),
            ("1 jan", Ok(46023.0)),
            ("jan 2020", Ok(43831.0)),
            ("jan 20", Ok(46042.0)),
            ("jan-20", Ok(46042.0)),
            ("1-jan-2020", Ok(43831.0)),
            ("jan 1 2020", V),
            ("jan 1, 2020", V),
            ("1 january, 2020", Ok(43831.0)),
            ("2020 jan 1", V),
            ("1 jan 29", Ok(47119.0)),
            ("1 jan 30", Ok(10959.0)),
            ("Mon 1 jan 2020", V),
            ("1st jan 2020", V),
            ("2020/1", Ok(43831.0)),
            ("1/2020", V),
            ("2020/12", Ok(44166.0)),
            ("1/13", Ok(46035.0)),
            ("2/29", V),
            ("1:30:00 PM", Ok(0.5625)),
            ("TRUE", V),
            ("1e5", Ok(100000.0)),
            (".5", Ok(0.5)),
            ("5.", Ok(5.0)),
            ("1..5", V),
            ("-", V),
            ("1 000 000", Ok(1000000.0)),
            ("1 00", V),
            ("1 2345", Ok(12345.0)),
            ("R 1 234.50", Ok(1234.5)),
            ("- 12", Ok(-12.0)),
            ("12-", V),
            ("1 jan 2020 10:30", Ok(43831.4375)),
            ("2020-1-2 10:30", Ok(43832.4375)),
            ("2020-01-02T10:30", V),
            ("jan 32", Ok(11689.0)),
            ("feb 30", Ok(10990.0)),
            ("30/2", Ok(10990.0)),
            ("1/32", V),
            // Excel 16.0.20625 through Touchstone (lane cbn1, 2026-12-11): no one-digit year.
            ("0/5", V),
            ("2024/1/5 25:00", Ok(45297.041666666664)),
            ("12:30 pm 1 jan 2020", Ok(43831.520833333336)),
            ("1 3/2", Ok(2.5)),
            ("1 1/0", V),
            ("12:99", Ok(0.56875)),
            ("100:00", Ok(4.166666666666667)),
            ("12345:00", V),
            ("1899/12/31", V),
            ("2024 01 05", V),
            ("2024/01-05", Ok(45296.0)),
            ("1 jan, 2020", Ok(43831.0)),
            ("jan, 2020", V),
            ("1,jan 2020", V),
            ("Jan-2020", Ok(43831.0)),
            ("2020-jan-1", V),
            ("1-13", Ok(46035.0)),
            ("13-1", Ok(46035.0)),
            ("2020-1", Ok(43831.0)),
            ("12345678901234567", Ok(1.23456789012345E+16)),
            ("+R12", Ok(12.0)),
            ("R+12", Ok(12.0)),
            ("(-12)", V),
            ("(12%)", Ok(-0.12)),
            ("12 %", Ok(0.12)),
            ("1.5 E3", V),
            ("R", V),
            ("1 0000", Ok(10000.0)),
            ("1 234 56", V),
            ("0.5 12:00", V),
            ("12:30:15 pm", Ok(0.5210069444444444)),
            ("1 jan 10000", V),
            ("29 feb 2023", V),
            ("1 dec 99 23:59:59", Ok(36495.999988425923)),
            ("12:", Ok(0.5)),
            (":30", V),
            ("1:30:", Ok(0.0625)),
            ("10:30 a", Ok(0.4375)),
            ("10:30 p", Ok(0.9375)),
            ("1jan5", Ok(38353.0)),
            ("jan1", Ok(46023.0)),
            ("1 1/2 a", V),
            ("10:30 a.m.", V),
            ("1 a 2020", V),
        ];
        for (text, expected) in rows {
            assert_eq!(host(text), *expected, "VALUE({text:?})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_date_without_a_year_needs_a_clock() {
        let profile = format_profile(LocaleId::CurrentExcelHost);
        let context = ReadContext {
            profile: &profile,
            date_system: DateSystem::System1900,
            now: None,
        };
        let read_text = |text: &str| {
            read(&text.encode_utf16().collect::<Vec<_>>(), &context).map(Reading::value)
        };
        assert_eq!(read_text("1 jan"), Err(Unread::NotModelled));
        assert_eq!(read_text("1/2"), Err(Unread::NotModelled));
        // Forms that need no year are read without a clock.
        assert_eq!(read_text("jan 2020"), Ok(43831.0));
        assert_eq!(read_text("2016-17"), Err(Unread::Rejected));
        assert_eq!(read_text("2020/12"), Ok(44166.0));
        // Excel: "2016\u{2013}17 Winter"+0 is #VALUE! (dc_e00t's capture).
        assert_eq!(read_text("2016\u{2013}17 Winter"), Err(Unread::Rejected));
        assert_eq!(read_text("1\u{00A0}234"), Err(Unread::Rejected));
    }

    /// Scope control: neither an unmeasured space nor a potentially valid non-ASCII
    /// grouping separator becomes a calculated value from the rejection readings.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unmeasured_unicode_number_forms_keep_their_refusal() {
        let profile = format_profile(LocaleId::EnZa);
        let context = ReadContext {
            profile: &profile,
            date_system: DateSystem::System1900,
            now: None,
        };
        for text in ["1\u{00a0}234,5", "1\u{2009}234", "\u{0661}"] {
            assert_eq!(
                read(&text.encode_utf16().collect::<Vec<_>>(), &context),
                Err(Unread::NotModelled),
                "{text:?}"
            );
        }
    }
}
