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
//! - Dates: three numbers in the locale's short-date order separated by `/` or `-`, year first
//!   under every order when the first has more than two digits (a two-digit year below 30 is
//!   20xx, else 19xx); two numbers read first as month and day in the order the short date gives
//!   them, then the other way round, then as month and year in the short date's order (day 1),
//!   the orders other than year-month-day not measured; a month name (full, three letters, or `sept`) with a
//!   day and a year (`1 jan 2020`, `1-jan-2020`, `1jan5`, `1 january, 2020`), with a day alone,
//!   or with a number that is a day of that month when it can be and a year otherwise (`jan 20`,
//!   `jan 2020`, `jan 32`), and under a month-day-year short date a month name, a day and a year
//!   (`jan 5, 2024`). A date without a year is in the year of the calculation's clock.
//! - Times: `h:m`, `h:m:s` or `h:m:s.f` (hours below 10000, a trailing `:` allowed).
//!   A three- or four-digit field must be at least 100. An unmarked time admits one extended field, with
//!   ordinary values in the other fields. An hour alone takes an AM/PM marker; the marker (`a`, `p`,
//!   `am`, `pm`, any case) follows a space and needs an hour from 0 to 12. A time may come
//!   before or after a date.
//!
//! Text this grammar does not read is #VALUE!, including unrecognized letters and symbols
//! (2016–17 Winter, with an en dash, is #VALUE! in dc_e00t's capture). Text holding a
//! digit of an unmeasured script or an unmeasured space beyond ASCII, text read under a profile whose separators or
//! currency lie beyond ASCII, and a date without a year when the call has no clock are refused
//! as not modelled.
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

use calc_value::SameBits as _;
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

/// The number format Excel gives a General cell for a typed text, by how the text reads.
///
/// Recorded from Excel 16.0.20625: docs/research/ww35-2026-12-05/typed-entry.tsv and
/// docs/research/entry-formats-2026-12-22/literals.tsv, 228 texts, with the same formats on every route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryFormat {
    /// The cell stays General.
    General,
    /// The cell takes this format, spelled as in a workbook file.
    Code(&'static str),
    /// The region's currency format with red negatives, with two decimals or none.
    Currency {
        /// Whether the typed amount has digits after its decimal point.
        decimals: bool,
    },
    /// The region's currency format with two decimals and negatives that are not red: a VBA Currency gives it.
    PlainCurrency,
    /// The text has a digit of another script, whose format is not modelled.
    Unmeasured,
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
    /// The host's locale profile: its currency, its short-date order and the forms measured under
    /// it. `None` when the call knows only the host's separators: the reader then takes no
    /// currency, and text whose reading needs the host's culture is not modelled (a date, a
    /// letter, which may be a month name, an AM/PM marker or a currency, an ASCII symbol the
    /// grammar has no place for, any character beyond ASCII). Number text and times read alike
    /// under every culture the grammar holds.
    pub(crate) profile: Option<&'a FormatProfile>,
    /// The host's decimal and group separators, as it works with them.
    pub(crate) decimal: &'a str,
    pub(crate) group: &'a str,
    pub(crate) date_system: DateSystem,
    /// The calculation's clock, as a 1900-system serial, for dates without a year.
    pub(crate) now: Option<f64>,
    /// A date before a number, as DATEVALUE and TIMEVALUE read: under de-CH, whose point is the decimal
    /// separator and the date separator, VALUE("1.5") is 1.5 and DATEVALUE("1.5") the first of May.
    pub(crate) dates_first: bool,
}

impl<'a> ReadContext<'a> {
    /// Reading under the host's locale profile.
    pub(crate) fn new(profile: &'a FormatProfile, date_system: DateSystem, now: Option<f64>) -> Self {
        ReadContext {
            profile: Some(profile),
            decimal: profile.decimal_separator,
            group: profile.thousands_separator,
            date_system,
            now,
            dates_first: false,
        }
    }

    /// The separator of a second's fraction: the decimal one, or none where dates take it (de-CH reads
    /// neither "22:30:15.5" nor "22:30:15,5").
    fn fraction_mark(&self) -> &str {
        if self.decimal == "." && self.date_mark() == Some('.') { "" } else { self.decimal }
    }

    /// The point where the short date has it: "1.2.2020" is a date only there.
    fn date_mark(&self) -> Option<char> {
        self.profile.filter(|profile| profile.date_separator == ".").map(|_| '.')
    }

    /// Reading where only the host's separators are known, as its settings name them; `None` for
    /// a separator no profile holds.
    pub(crate) fn separators(
        decimal: &str,
        group: &str,
        date_system: DateSystem,
        now: Option<f64>,
    ) -> Option<ReadContext<'static>> {
        Some(ReadContext {
            profile: None,
            decimal: crate::locale::working_separator(decimal)?,
            group: crate::locale::working_separator(group)?,
            date_system,
            now,
            dates_first: false,
        })
    }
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

/// `text` with the digits of those sets as ASCII digits, as Excel reads the rows and columns of a reference in a text
/// (engine cases ms-refspell-dig*).
pub fn with_ascii_digits(text: &str) -> std::borrow::Cow<'_, str> {
    if text.is_ascii() {
        return text.into();
    }
    text.chars().map(|c| decimal_digit(c).unwrap_or(c)).collect::<String>().into()
}

/// Whether Excel's automatic percent entry completes `typed` in a percent cell: it starts with a digit, or a sign and
/// a digit, and does not end in a percent sign. Full-width digits count, though the entry is then a text
/// (docs/research/formula-bar-2026-12-23/typed-percent.tsv and typed-percent-editor.tsv, dc-r6b20).
pub fn takes_percent_sign(typed: &str) -> bool {
    let digit = |c: char| c.is_ascii_digit() || ('\u{ff10}'..='\u{ff19}').contains(&c) || decimal_digit(c).is_some();
    typed.strip_prefix(['+', '-']).unwrap_or(typed).starts_with(digit) && !typed.ends_with('%')
}

/// Whether the region writes `c`, beyond ASCII, in an amount or a month's name.
fn in_region(c: char, profile: &FormatProfile, context: &ReadContext<'_>) -> bool {
    !c.is_whitespace() && [profile.currency_symbol, context.decimal, context.group].iter().any(|mark| mark.contains(c))
        || c.is_alphabetic() && months(profile).iter().any(|name| name.to_lowercase().contains(lower(c)))
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn months(profile: &FormatProfile) -> &'static [&'static str] {
    crate::format::region_months(profile.id)
}

fn ethiopic_unit(c: char) -> bool {
    ('፩'..='፱').contains(&c)
}

/// What Excel's readers of numbers, dates, complex numbers and references read of a text: all
/// before its first U+0000 (Excel 16.0.20625, text12c.txt: VALUE of "1", U+0000, "5" is 1).
pub(crate) fn until_nul(units: &[u16]) -> &[u16] {
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    &units[..end]
}

/// Reads `text` (UTF-16 code units).
pub(crate) fn read(units: &[u16], context: &ReadContext<'_>) -> Result<Reading, Unread> {
    read_text(units, context, false).map(|(reading, _)| reading)
}

/// Reads `text` as a cell entry: its value, and the number format Excel gives a General cell for it.
pub(crate) fn read_entry(units: &[u16], context: &ReadContext<'_>) -> Result<(f64, EntryFormat), Unread> {
    // " 1/2" is text, as a leading blank is a field of its own.
    let (reading, format) = read_text(units, context, units.first() == Some(&u16::from(b' ')))?;
    // A digit of another script brings a format of its own (Arabic digits give [$-2000401]0).
    // The letters of a month's name and the region's own currency symbol bring none ("3 février", "£5").
    let plain = |c: char| {
        c.is_ascii() || c == '€' || c.is_alphabetic() || context.profile.is_some_and(|profile| profile.currency_symbol.contains(c))
    };
    let format = if char::decode_utf16(units.iter().copied()).all(|c| c.is_ok_and(plain)) { format } else { EntryFormat::Unmeasured };
    Ok((reading.value(), format))
}

/// Reads text as an operator or a number argument does: as [`read`], except that a leading blank is the first field
/// of a date or a time.
pub(crate) fn read_argument(units: &[u16], context: &ReadContext<'_>) -> Result<Reading, Unread> {
    read_text(units, context, units.first() == Some(&u16::from(b' '))).map(|(reading, _)| reading)
}

/// `2018年12月31日` as `2018/12/31`: the long date of the regions of Japan and China. A public workbook saved in Japan holds
/// 43465 for `DATEVALUE("2018年12月31日")` (2026-12-24). A date in this writing without its year or its day, or counted in
/// the years of an emperor (`令和6年1月1日`), is not modelled. `None` for any other text.
fn east_asian_date(units: &[u16]) -> Option<Result<Vec<u16>, Unread>> {
    let text = String::from_utf16(units).ok()?;
    let mut rest = text.trim_matches(' ');
    let mut era = false;
    for name in ["明治", "大正", "昭和", "平成", "令和"] {
        if let Some(year) = rest.strip_prefix(name) {
            (rest, era) = (year, true);
        }
    }
    let mut parts = ["", "", ""];
    for (part, mark) in parts.iter_mut().zip(['年', '月', '日']) {
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0 && let Some(after) = rest[digits..].strip_prefix(mark) {
            (*part, rest) = (&rest[..digits], after);
        }
    }
    let [year, month, day] = parts;
    if !rest.is_empty() || month.is_empty() || (year.is_empty() && day.is_empty()) {
        return None;
    }
    if era || year.is_empty() || day.is_empty() {
        return Some(Err(Unread::NotModelled));
    }
    Some(Ok(format!("{year}/{month}/{day}").encode_utf16().collect()))
}

fn read_text(
    units: &[u16],
    context: &ReadContext<'_>,
    blank: bool,
) -> Result<(Reading, EntryFormat), Unread> {
    let units = until_nul(units);
    let culture = context.profile;
    if culture.is_some_and(|profile| matches!(profile.id, LocaleId::JaJp | LocaleId::ZhCn | LocaleId::ZhTw))
        && let Some(date) = east_asian_date(units)
    {
        let (reading, _) = read_text(&date?, context, blank)?;
        return Ok((reading, EntryFormat::Unmeasured));
    }
    let mut text = String::with_capacity(units.len());
    let measured_digits = culture.is_some_and(|profile| matches!(profile.id, LocaleId::EnZa | LocaleId::CurrentExcelHost));
    let mut beyond = false;
    let mut unread = false;
    let mut has_measured_space = false;
    let mut has_ethiopic = false;
    for decoded in char::decode_utf16(units.iter().copied()) {
        match decoded {
            Ok(c) if c.is_ascii() => text.push(c),
            // Beyond ASCII lie the culture's currency, its digits and its spaces.
            Ok(_) if culture.is_none() => return Err(Unread::NotModelled),
            // Excel 16.0.20625 under nine regions (2026-12-23, dc-3fixw): "€5" and "5 €" are 5 in each,
            // another region's symbol is in no number, and a month has its name in the region's language.
            Ok(c) if c == '€' || culture.is_some_and(|profile| in_region(c, profile, context)) => text.push(c),
            Ok(c) if culture.is_some_and(|profile| measured_space(c, profile)) => {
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
            // The digits of the measured scripts read as digits in the other regions too ("١٢٣" is 123 in six of
            // them, Excel 16.0.20729).
            Ok(c) if decimal_digit(c).is_some() => text.extend(decimal_digit(c)),
            // A digit of another script or a space other than ASCII's: what Excel reads is not modelled, but beside a
            // character that no number holds ("１.農業者") the text is no number.
            Ok(c) if c.is_numeric() || c.is_whitespace() => unread = true,
            // Any other character beyond ASCII is in no number, date or time form, and nor is a
            // lone surrogate (Excel 16.0.20625, cfr2 02-reading-text-as-numbers: VALUE, DATEVALUE
            // and TIMEVALUE of either half of U+1F600 alone are #VALUE!).
            Ok(_) | Err(_) => beyond = true,
        }
    }
    if beyond {
        return Err(Unread::Rejected);
    }
    if unread {
        return Err(Unread::NotModelled);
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
    if context.dates_first
        && context.date_mark().is_some()
        && let Ok((serial, format)) = date_time(text, context, blank, trailing_blank)
    {
        return Ok((Reading::DateTime(serial), format));
    }
    if let Some((n, format)) = number(numeric, context)? {
        if has_measured_space {
            return Err(Unread::NotModelled);
        }
        return Ok((Reading::Number(n), format));
    }
    // Only ASCII spaces belong to the measured fraction/date/time grammar. The numeric
    // parser above can consume a configured separator; none of these spaces is trimming.
    if has_measured_space {
        return Err(Unread::Rejected);
    }
    // What is not number text and holds a letter or a symbol the grammar has no place for may
    // be a month name, an AM/PM marker or a currency, which the culture gives.
    if culture.is_none()
        && text.chars().any(|c| {
            c.is_ascii_alphabetic()
                || !(c.is_ascii_digit()
                    || " +-()%/:.,".contains(c)
                    || context.decimal.contains(c)
                    || context.group.contains(c))
        })
    {
        return Err(Unread::NotModelled);
    }
    date_time(text, context, blank, trailing_blank)
        .map(|(serial, format)| (Reading::DateTime(serial), format))
}

// --- numbers ------------------------------------------------------------------------------------

/// Number text, `None` when the text is not in the number form (it may be a date or a fraction).
fn number(text: &str, context: &ReadContext<'_>) -> Result<Option<(f64, EntryFormat)>, Unread> {
    let bytes = text.as_bytes();
    let currency = context.profile.map_or("", |profile| profile.currency_symbol).as_bytes();
    // en-ZA (dc-agp44). Application reports NBSP for the system group
    // mark. Numeric input uses International's ASCII space, including
    // when splitting a mixed fraction. An NBSP in the text stays invalid.
    let thousands = match context.group {
        "\u{a0}" => " ",
        separator => separator,
    };
    let euro = "€".as_bytes();
    let currency_length = |at: usize| {
        if !currency.is_empty() && bytes[at..].starts_with(currency) {
            currency.len()
        } else if context.profile.is_some() && bytes[at..].starts_with(euro) {
            euro.len()
        } else {
            0
        }
    };
    let group = thousands.as_bytes();
    let point = context.decimal.as_bytes();
    let mut at = 0;
    let (mut signed, mut negative, mut paren, mut has_currency, mut percent) =
        (false, false, false, false, false);
    let mut foreign = false;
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
                foreign = !bytes[at..].starts_with(currency);
                at += currency_length(at);
            }
            _ => break,
        }
    }
    // A mixed fraction has the same signs, currency and percent markers
    // as a decimal. Scan its whole part with the usual grouping rules.
    let mixed = fraction(&text[at..], thousands == " ");
    let whole_end = mixed.map_or(bytes.len(), |(whole, ..)| at + whole.len());
    // The mantissa: digits with group separators, then a decimal point and digits.
    let mut digits = String::new();
    let mut fraction_digits = 0i64;
    let mut any = false;
    let mut group_run: Option<usize> = None;
    // India's groups before the last hold two digits: "12,34,567".
    let inner_group = if context.profile.is_some_and(FormatProfile::groups_in_pairs) { 2 } else { 3 };
    let mut pointed = false;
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
                // Excel 20625 en-ZA (dc-3k5n): leading zeros alone cannot start a group: "0,123" fails,
                // "01,000" is 1000. In "0 123/2" the fraction reader already ended the whole part.
                // "0.908" is no number in de-DE and tr-TR either (Excel 16.0.20729).
                if group_run.is_none() && digits.bytes().all(|d| d == b'0') {
                    return Ok(None);
                }
                if group_run.is_some_and(|run| run < inner_group) {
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
    if let Some((_, suffix, ..)) = mixed {
        if at != whole_end {
            return Ok(None);
        }
        at = text.len() - suffix.len();
    } else if bytes[at..].starts_with(point) {
        at += point.len();
        pointed = true;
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
    let mut scientific = false;
    if mixed.is_none() && matches!(bytes.get(at), Some(b'e' | b'E')) {
        scientific = true;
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
        if !*has_currency && context.profile.is_some() && bytes[*at..].starts_with(euro) {
            *has_currency = true;
            *at += euro.len();
            skip(at);
            return currency != euro;
        }
        false
    };
    skip(&mut at);
    foreign |= take_euro(&mut at, &mut has_currency);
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
    foreign |= take_euro(&mut at, &mut has_currency);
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
    if has_currency && percent && context.profile.is_some_and(measured_host_reader) {
        return Err(Unread::Rejected);
    }
    let scale = exponent - fraction_digits - if percent { 2 } else { 0 };
    let mut value = decimal(&digits, scale).ok_or(Unread::Rejected)?;
    if let Some((_, _, q, _)) = mixed {
        // The fraction is the quotient of its two fields, then divided by 100 for a percent, and
        // added to the whole part through the x87; scaling the sum ("12 7/32 %") or dividing by 100
        // times the denominator gives other doubles (Excel 16.0.20625, 2026-12-18, sweep280 text/r9
        // pct1.txt, kept as functions-text-percent-division: 60 texts "0 n/d%" whose n/(100 d) is
        // another double, all (n/d)/100). Dividing by 100 gives one double in binary64 and through
        // the x87 (1/25 puts no quotient on a midpoint).
        let part = if percent { q / 100.0 } else { q };
        value = crate::ported::excel_numeric::excel_x87_add(value, part);
    }
    // An exponent decides before a percent, a percent before a fraction, and so on ("1e2%", "1 1/2%", "$1 1/2").
    // A point asks for decimals also with no digit after it ("5.%", "$5.", "1,234.").
    let format = if scientific {
        EntryFormat::Code("0.00E+00")
    } else if percent {
        EntryFormat::Code(if pointed || mixed.is_some() { "0.00%" } else { "0%" })
    } else if let Some((_, _, _, denominator)) = mixed {
        EntryFormat::Code(if denominator == 1 { "# ?/?" } else { "# ??/??" })
    } else if has_currency && !foreign {
        EntryFormat::Currency { decimals: pointed }
    } else if group_run.is_some() {
        // "€5" and "€1,234" stay General where the region has another currency.
        if foreign { EntryFormat::General } else { EntryFormat::Code(if pointed { "#,##0.00" } else { "#,##0" }) }
    } else {
        EntryFormat::General
    };
    Ok(Some((if negative && value != 0.0 { -value } else { value }, format)))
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
/// denominator, the quotient and the denominator's digits (Excel 20625 en-ZA, dc-3k5n).
fn fraction(text: &str, space_grouping: bool) -> Option<(&str, &str, f64, usize)> {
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
    Some((whole, suffix, crate::ported::excel_numeric::excel_x87_div(n, d), denominator.len()))
}

// --- dates and times ----------------------------------------------------------------------------
//
// Excel's reader of dates and times as one program (Excel 16.0.20527, en-ZA). It gives Excel's answer on
// every text of up to five of the characters `15/:., a` and on every one of the 475,000 asked so far, of
// which 88,000 were asked after it was complete (dc-3k5n).
//
// 1. Text is at most nine fields (a run of digits, a month name or an AM/PM marker) with one
//    separator after each.
// 2. The separators alone give the pattern: which fields are the clock and which the date.
// 3. Each place of the pattern is then filled from the fields. A leading blank, which only argument
//    coercion keeps, is a field of the pattern but holds no value, so every value comes one place
//    late and the place after the last field holds -10000. " 3 jan 12:00"+0 has the pattern day month
//    year hour:minute over 3, jan, 12, 00 and a missing field: 3 January 2012 less 10000 minutes.

/// Dates and times have at most nine fields.
const DATE_FIELDS: usize = 9;

/// The separator of two fields that touch ("1jan").
const TOUCHING: char = '\0';

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// The leading blank of an argument.
    Blank,
    Number,
    Month,
    /// AM or PM.
    Marker,
    /// A place after the last field.
    Missing,
}

#[derive(Clone, Copy, Debug)]
struct Field {
    kind: Kind,
    /// A number's value. A month is minus its ordinal, AM minus 22 and PM minus 21, each in 32 unsigned bits, which
    /// is what a clock place given one of them counts. Digits accumulate in binary64, which a long fraction shows.
    value: f64,
    /// Its digits, which a year, a day or a clock place limits. After a point Excel goes by the value instead.
    width: usize,
    /// The digits as written: the scale of a fraction.
    places: usize,
    /// The separator after it: `/`, `-`, `:`, `.`, `,`, a blank, or [`TOUCHING`].
    after: char,
}

const AM: f64 = 4_294_967_274.0;
const PM: f64 = 4_294_967_275.0;
const MISSING: Field = Field { kind: Kind::Missing, value: -10_000.0, width: 0, places: 0, after: TOUCHING };

impl Field {
    /// Whether a clock place or a field after the date and time takes it: one or two digits, or up to four from 100.
    fn fits(&self) -> bool {
        self.width <= 2 || (self.width <= 4 && self.value >= 100.0)
    }
}

// Excel 20625 subtracts ASCII zero from Ethiopic units here, so ፩ contributes 4921.
fn date_digit(c: char) -> bool {
    c.is_ascii_digit() || ethiopic_unit(c)
}

/// The fields of `text`, which has no blanks at its ends. `blank` puts an empty field first.
fn fields(text: &str, context: &ReadContext<'_>, blank: bool, trailing_blank: bool) -> Result<Vec<Field>, Unread> {
    let mut out = Vec::new();
    if blank {
        out.push(Field { kind: Kind::Blank, after: ' ', ..MISSING });
    }
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let run = |keep: fn(char) -> bool| rest.split_at(rest.len() - rest.trim_start_matches(keep).len());
        if date_digit(first) {
            let (digits, tail) = run(date_digit);
            let places = digits.chars().count();
            let value = digits.chars().fold(0.0, |value, c| value * 10.0 + f64::from(c as u32 - '0' as u32));
            let width = if !out.last().is_some_and(|f: &Field| f.after == '.') {
                places
            } else if value < 100.0 {
                2
            } else {
                4
            };
            if width > 9 {
                return Err(Unread::Rejected);
            }
            out.push(Field { kind: Kind::Number, value, width, places, after: TOUCHING });
            rest = tail;
        } else if first.is_alphabetic() {
            let (letters, tail) = run(char::is_alphabetic);
            let (kind, value) = match letters.chars().map(lower).collect::<String>().as_str() {
                "a" | "am" => (Kind::Marker, AM),
                "p" | "pm" => (Kind::Marker, PM),
                name => (Kind::Month, 4_294_967_296.0 - month_named(name, context).ok_or(Unread::Rejected)? as f64),
            };
            out.push(Field { kind, value, width: 2, places: 2, after: TOUCHING });
            rest = tail;
        } else {
            // Blanks beside a separator are absorbed, except that a comma needs one after it. A point
            // separates only before a digit or at the end.
            let (gap, tail) = run(|c| matches!(c, ' ' | '/' | '-' | ':' | '.' | ','));
            let after = match gap.trim_matches(' ') {
                "" if !gap.is_empty() => ' ',
                "/" => '/',
                "-" => '-',
                ":" => ':',
                "." if context.date_mark().is_some() && !tail.is_empty() => '/',
                mark if mark == context.fraction_mark()
                    && (mark == "." && tail.is_empty() || tail.starts_with(date_digit))
                    && !(mark == "," && gap.ends_with(' ')) => '.',
                "," if gap.ends_with(' ') || (tail.is_empty() && trailing_blank) => ',',
                _ => return Err(Unread::Rejected),
            };
            out.last_mut().ok_or(Unread::Rejected)?.after = after;
            rest = tail;
        }
    }
    let months = out.iter().filter(|f| f.kind == Kind::Month).count();
    if out.len() > DATE_FIELDS || months > 1 {
        return Err(Unread::Rejected);
    }
    Ok(out)
}

/// The pattern of a clock: its separators (`"::."` is h:m:s.f), how many fields it takes, and whether an AM/PM
/// marker ends it.
struct Clock {
    joins: String,
    count: usize,
    marked: bool,
}

/// The clock whose first field is `fields[0]`, if there is one.
fn clock_at(fields: &[Field]) -> Option<Clock> {
    let mut clock = Clock { joins: String::new(), count: 1, marked: false };
    let first = fields.first()?;
    if first.kind == Kind::Marker || (first.kind == Kind::Blank && first.after != ':') {
        return None;
    }
    for pair in fields.windows(2) {
        let (gap, next) = (pair[0].after, &pair[1]);
        let more = clock.count + 1 < fields.len();
        match (gap, next.kind) {
            // A marker that the clock goes on after is a field like another ("5 a:30" is hours, 2^32 - 22 minutes and
            // seconds; "5:00 a.5" hours, minutes and that many seconds).
            (' ', Kind::Marker)
                if more && matches!((clock.joins.as_str(), next.after), ("", ':' | '.') | (":", '.')) =>
            {
                clock.joins.push(':');
            }
            (' ', Kind::Marker) => {
                clock.count += 1;
                clock.marked = true;
                return Some(clock);
            }
            (':', kind) if kind != Kind::Marker => clock.joins.push(':'),
            ('.', Kind::Number) if !clock.joins.contains('.') => clock.joins.push('.'),
            _ => break,
        }
        clock.count += 1;
    }
    let lone_hour = fields.len() == 1 && first.after == ':';
    (lone_hour || !clock.joins.is_empty()).then_some(clock)
}

impl Clock {
    /// The format of a cell a time is typed into, by its place values and whether a date stands beside it.
    fn entry_format(&self, values: &[Field], dated: bool) -> EntryFormat {
        use EntryFormat::*;
        let place = |k: usize| if k <= self.joins.len() { values[k].value } else { 0.0 };
        let fraction = self.joins.contains('.') && values[self.joins.len()].kind != Kind::Missing;
        let (hours, minutes, seconds) = (place(0), place(1), place(2));
        match (fraction, minutes >= 60.0 || seconds >= 60.0) {
            (true, _) => Code("mm:ss.0"),
            // "0:90" and "1:30:60".
            (false, true) => General,
            // "2020-01-03 25:00" shows its serial.
            (false, false) if dated => if hours >= 24.0 { General } else { Code("m/d/yyyy h:mm") },
            (false, false) if hours >= 24.0 => Code("[h]:mm:ss"),
            (false, false) => match (self.joins.starts_with("::"), self.marked) {
                (true, true) => Code("h:mm:ss AM/PM"),
                (true, false) => Code("h:mm:ss"),
                (false, true) => Code("h:mm AM/PM"),
                (false, false) => Code("h:mm"),
            },
        }
    }

    /// The fraction of a day that the clock's places make of `values`. `places` scales a fraction: the digits after
    /// the last point in the text.
    fn days(&self, values: &[Field], places: usize) -> Option<f64> {
        let v = |k: usize| values[k].value;
        let numbers = self.joins.len() + 1;
        let marker = self.marked.then(|| v(numbers)).filter(|v| [AM, PM].contains(v));
        // What is not a marker in the marker's place is the next part of the clock.
        let closed = marker.is_some() || !self.marked;
        let (mut h, m, s) = match (self.joins.as_str(), closed) {
            ("", true) => (v(0), 0.0, 0.0),
            ("", false) | (":", true) => (v(0), v(1), 0.0),
            // Two fields and a fraction are minutes and seconds.
            (":.", true) => (0.0, v(0), v(1)),
            // In h:m.s:x the digits after the point are the seconds and their fraction, and x counts for nothing.
            (":" | ":.", false) | ("::" | "::." | ":.:", true) => (v(0), v(1), v(2)),
            _ => return None,
        };
        let fraction = match self.joins.find('.') {
            Some(at) if values[at + 1].kind != Kind::Missing => milliseconds(v(at + 1), places)?,
            _ => 0.0,
        };
        // One place may be out of its range, none beside a marker.
        let over = usize::from(h >= 24.0) + usize::from(m >= 60.0) + usize::from(s >= 60.0);
        if let Some(marker) = marker {
            if h > 12.0 || over > 0 {
                return None;
            }
            h = h % 12.0 + if marker == PM { 12.0 } else { 0.0 };
        }
        (over <= 1).then(|| ((h * 3600.0 + m * 60.0) + (s + fraction)) / 86_400.0)
    }
}

/// A seconds fraction rounded half up to milliseconds, in seconds. Excel 20625 saturates to an unsigned word, then
/// reads the low signed short.
fn milliseconds(digits: f64, places: usize) -> Option<f64> {
    let divisor = 10_f64.whole_power(places.saturating_sub(3) as i32);
    let field = (digits / divisor).round() as u32 as i16;
    (field >= 0).then(|| f64::from(field) / 10_i64.pow(places.min(3) as u32) as f64)
}

/// The fields of a text, with those that are its date and the days of its clock.
struct Parts {
    fields: Vec<Field>,
    date: std::ops::Range<usize>,
    clock: Option<f64>,
    /// The format the clock asks for, beside the date or alone.
    clock_format: EntryFormat,
}

impl Parts {
    /// Place `index` of the pattern and the ones after it.
    fn values(fields: &[Field], index: usize) -> Vec<Field> {
        let blank = usize::from(fields[0].kind == Kind::Blank);
        fields.iter().copied().skip(blank + index).chain([MISSING; 5]).collect()
    }
}

/// Separates the clock, at the start or after a blank, from the date before or after it.
fn parts(fields: Vec<Field>) -> Result<Parts, Unread> {
    let len = fields.len();
    let end = fields[len - 1].after;
    let found = std::iter::once(0)
        .chain((1..len).rev().filter(|&i| fields[i - 1].after == ' '))
        .find_map(|from| clock_at(&fields[from..]).map(|clock| (from, clock)));
    let Some((from, clock)) = found else {
        return if end == TOUCHING { Ok(Parts { fields, date: 0..len, clock: None, clock_format: EntryFormat::General }) } else { Err(Unread::Rejected) };
    };
    let mut stop = from + clock.count;
    if !fields[from..stop].iter().all(Field::fits) || !fields.iter().any(|f| f.kind == Kind::Number) {
        return Err(Unread::Rejected);
    }
    let mut places = (from + 1..len).filter(|&i| fields[i - 1].after == '.').map(|i| fields[i].places);
    let scale = places.next_back().unwrap_or(0);
    let second_point = places.next().is_some();
    let days = clock.days(&Parts::values(&fields, from), scale).ok_or(Unread::Rejected)?;
    let dated = from > 0 || stop < len;
    let clock_format = clock.entry_format(&Parts::values(&fields, from), dated);
    let fraction = clock.joins.contains('.');
    // A second point only sets the scale of the first one's digits. Its own digits are
    // then passed over, or start the date after the clock.
    let scaled = fraction && fields[stop - 1].after == '.' && fields[stop - 2].after != '.' && stop < len;
    if scaled && from > 0 {
        stop += 1;
    }
    let date_gap = |c: char| matches!(c, TOUCHING | ' ' | '/' | '-' | ',');
    let date = if stop == len {
        // One separator may close a clock, a point only where no fraction ends it.
        let closed = match end {
            '.' => len < 2 || fields[len - 2].after != '.',
            ':' => !(fraction && second_point),
            _ => true,
        };
        if !closed {
            return Err(Unread::Rejected);
        }
        0..from
    } else if from == 0 {
        if end != TOUCHING || !(scaled || date_gap(fields[stop - 1].after)) {
            return Err(Unread::Rejected);
        }
        stop..len
    } else {
        // Numbers after a date and a clock have to fit, and count for nothing.
        let last = len - 1;
        if !fields[stop - 1..last].iter().all(|f| date_gap(f.after))
            || !fields[stop..].iter().all(|f| f.kind == Kind::Number && f.fits())
            || matches!(end, ':' | '.')
        {
            return Err(Unread::Rejected);
        }
        0..from
    };
    Ok(Parts { fields, date, clock: Some(days), clock_format })
}

/// The month a word names in the region's language, and in English only where that is it: "1 March 2020" is
/// text under de-DE, fr-FR, tr-TR and ja-JP ("1 Mar" is the start of French mars).
fn month_named(word: &str, context: &ReadContext<'_>) -> Option<i64> {
    let names = months(context.profile?);
    // Any start of a name from its third letter (Excel 16.0.20625, dc-3bdic: "janu", "febru",
    // "septe", "decemb" read; "ju", "juni", "januaryy" do not).
    names
        .iter()
        .position(|name| word.chars().count() >= 3 && name.to_lowercase().starts_with(word))
        .map(|at| at as i64 + 1)
}

/// A year field: at most four digits, stored in 16 bits, and with two of them 1930 to 2029.
fn year_of(field: &Field) -> Result<i64, Unread> {
    if field.width > 4 {
        return Err(Unread::Rejected);
    }
    let year = i64::from(field.value as i32 as i16);
    Ok(match year {
        0..30 if field.width <= 2 => 2000 + year,
        30..100 if field.width <= 2 => 1900 + year,
        _ => year,
    })
}

fn valid_day(year: i64, month: i64, day: i64) -> bool {
    (1..=12).contains(&month)
        && day >= 1
        && (day <= days_in_month(year, month) || (year == 1900 && month == 2 && day == 29))
}

/// The year of the calculation's clock; not modelled without a clock or outside the serial range.
fn this_year(context: &ReadContext<'_>) -> Result<i64, Unread> {
    let now = context.now.ok_or(Unread::NotModelled)?;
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

/// The date of `parts`, as a 1900 serial.
fn date_of(parts: &Parts, context: &ReadContext<'_>) -> Result<(i64, EntryFormat), Unread> {
    let Parts { fields, date, .. } = parts;
    let gaps: Vec<char> = fields[date.start..date.end - 1].iter().map(|f| f.after).collect();
    let values = Parts::values(fields, date.start);
    let [a, b, c] = [values[0], values[1], values[2]];
    let named = fields.iter().any(|f| f.kind == Kind::Month);
    let comma = date.len() == 3 && gaps.contains(&',');
    let profile = context.profile.ok_or(Unread::NotModelled)?;
    if gaps.iter().any(|g| matches!(g, ':' | '.')) || (!named && gaps.iter().any(|g| !matches!(g, '/' | '-'))) {
        return Err(Unread::Rejected);
    }
    if !(2..=3).contains(&date.len()) {
        return Err(Unread::Rejected);
    }
    let three = date.len() == 3;
    // Three numbers, a day, a month's name and a year, a day and a month, a month and a year.
    let numeric = |serial| (serial, EntryFormat::Code("m/d/yyyy"));
    let full = |serial| (serial, EntryFormat::Code("d-mmm-yy"));
    let day_month = |serial| (serial, EntryFormat::Code("d-mmm"));
    let month_year = |serial| (serial, EntryFormat::Code("mmm-yy"));
    let year = this_year(context);
    // Numbers stand in the order of the locale's short date, except that a first number of more
    // than two digits can only be a year, which puts the year first under every order
    // ("2024/1/5"; under year, month, day the order is that anyway).
    let order = if a.width > 2 { DateComponentOrder::Ymd } else { profile.short_date_order };
    // A month or a day has at most two digits ("2024-002-01" is no date).
    let short = |field: &Field| field.width <= 2;
    if !named {
        if a.kind != Kind::Number || b.kind != Kind::Number || (three && c.kind != Kind::Number) {
            return Err(Unread::Rejected);
        }
        if three {
            let (y, m, d) = match order {
                DateComponentOrder::Ymd => (&a, &b, &c),
                DateComponentOrder::Mdy => (&c, &a, &b),
                DateComponentOrder::Dmy => (&c, &b, &a),
            };
            if !short(m) || !short(d) {
                return Err(Unread::Rejected);
            }
            return serial_1900(year_of(y)?, m.value as i64, d.value as i64).map(numeric);
        }
        // Two numbers: month and day of the clock's year in the order the short date gives them,
        // then the other way round (2024, a leap year, stands in to test them when there is no
        // clock); else month and year in the order the short date gives them, on the month's
        // first day.
        let test_year = *year.as_ref().unwrap_or(&2024);
        let (m, d) = if order == DateComponentOrder::Dmy { (&b, &a) } else { (&a, &b) };
        let fits = |m: &Field, d: &Field| {
            short(&a) && short(&b) && valid_day(test_year, m.value as i64, d.value as i64)
        };
        let (y, m_alone) = if order == DateComponentOrder::Ymd { (&a, &b) } else { (&b, &a) };
        // Where the year does not stand first, two numbers that are no day of the year are a month and a year:
        // "13/2" and "2020/1" are no dates in US English, and "1/0" is January 2000
        // (docs/research/entry-formats-2026-12-22, literals.tsv and existing2.tsv); under the regions with the day
        // first "2/13" is February 2013 and "31/4" and "2020/1" are none (docs/research/locale-regions-2026-12-23).
        let month_first = profile.short_date_order != DateComponentOrder::Ymd;
        return if fits(m, d) {
            serial_1900(year?, m.value as i64, d.value as i64).map(day_month)
        } else if month_first && !(short(&a) && (1..=12).contains(&(a.value as i64))) {
            Err(Unread::Rejected)
        } else if !month_first && fits(d, m) {
            serial_1900(year?, d.value as i64, m.value as i64).map(day_month)
        } else if short(m_alone)
            && (1..=12).contains(&(m_alone.value as i64))
            && (y.value as i64 != 0 || profile.short_date_order == DateComponentOrder::Mdy)
        {
            // "0/5" and "00/5" fail before the year expands, while "00/5/1" is in 2000. "08-00" is August
            // 2000 in US English alone (Excel 16.0.20729: es-CL, de-DE, tr-TR and fr-FR read no such date).
            serial_1900(year_of(y)?, m_alone.value as i64, 1).map(month_year)
        } else {
            Err(Unread::Rejected)
        };
    }
    // After a first comma the second separator is not a blank ("2, Feb/2001" and "2, Feb, 2001", not "2, Feb 2001").
    if gaps[0] == ',' && !matches!(gaps.get(1), Some('/' | '-' | ',')) {
        return Err(Unread::Rejected);
    }
    let ordinal = |field: &Field| (4_294_967_296.0 - field.value) as i64;
    let (day, month) = (a.value as i64, b.value as i64);
    if a.kind == Kind::Month {
        // Month, day and year where the short date puts the month first ("Jan 5, 2024" under
        // month, day, year).
        if three {
            if profile.short_date_order != DateComponentOrder::Mdy
                || b.kind != Kind::Number
                || !short(&b)
                || c.kind != Kind::Number
            {
                return Err(Unread::Rejected);
            }
            return serial_1900(year_of(&c)?, ordinal(&a), month).map(full);
        }
        // Month and day, else month and year.
        if b.kind != Kind::Number {
            return Err(Unread::Rejected);
        }
        // Where the day stands first "Mar 1" is March 2001.
        let test_year = *year.as_ref().unwrap_or(&2024);
        let day_first = profile.short_date_order == DateComponentOrder::Dmy;
        return if !day_first && b.width <= 2 && valid_day(test_year, ordinal(&a), month) {
            serial_1900(year?, ordinal(&a), month).map(day_month)
        } else {
            serial_1900(year_of(&b)?, ordinal(&a), 1).map(month_year)
        };
    }
    // Day, month and year. With a comma the month may be a number if a name is in the clock ("5, 5/31 1:5:Apr").
    let month = match b.kind {
        Kind::Month => ordinal(&b),
        Kind::Number if comma && b.width <= 2 => month,
        _ => return Err(Unread::Rejected),
    };
    if a.kind != Kind::Number || a.width > 2 {
        return Err(Unread::Rejected);
    }
    match c.kind {
        Kind::Number if three => serial_1900(year_of(&c)?, month, day).map(full),
        Kind::Missing => serial_1900(year?, month, day).map(day_month),
        _ if !three => serial_1900(year?, month, day).map(day_month),
        _ => Err(Unread::Rejected),
    }
}

/// The serial of `text`, which has no blanks at its ends. `blank`: it is an argument with a leading blank.
fn date_time(
    text: &str,
    context: &ReadContext<'_>,
    blank: bool,
    trailing_blank: bool,
) -> Result<(f64, EntryFormat), Unread> {
    let parts = parts(fields(text, context, blank, trailing_blank)?)?;
    if parts.date.is_empty() {
        return parts.clock.map(|days| (days, parts.clock_format)).ok_or(Unread::Rejected);
    }
    let (date, format) = date_of(&parts, context)?;
    let mut date = date as f64;
    if context.date_system == DateSystem::System1904 {
        if blank && parts.clock.is_some() {
            return Err(Unread::NotModelled);
        }
        date -= OFFSET_1904;
        if date < 0.0 {
            return Err(Unread::Rejected);
        }
    }
    // Excel 20625 (dc-3k5n) adds the stored day fraction at x87
    // precision, then stores the serial. The first rounding can put
    // the sum exactly halfway between two binary64 serials.
    Ok(match parts.clock {
        None => (date, format),
        Some(clock) => (crate::ported::excel_numeric::excel_x87_add(date, clock), parts.clock_format),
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
        let context = ReadContext::new(&profile, DateSystem::System1900, Some(46318.6));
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
        let context = ReadContext::new(&profile, DateSystem::System1900, None);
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

    /// Texts that public workbooks saved in Japan and Colombia read or count.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn text_is_read_as_the_region_writes_it() {
        for (id, text, expected) in [
            (LocaleId::JaJp, "2018年12月31日", Ok(43465.0)),
            (LocaleId::JaJp, "2018年13月31日", V),
            (LocaleId::JaJp, "令和6年1月1日", Err(Unread::NotModelled)),
            (LocaleId::JaJp, "12月31日", Err(Unread::NotModelled)),
            (LocaleId::EnUs, "2018年12月31日", V),
            (LocaleId::JaJp, "１.農業者個人", V),
            (LocaleId::JaJp, "１", Err(Unread::NotModelled)),
            (LocaleId::EsCo, " $          3.102.443,00", Ok(3_102_443.0)),
        ] {
            let profile = format_profile(id);
            let context = ReadContext::new(&profile, DateSystem::System1900, Some(46318.6));
            let read = read(&text.encode_utf16().collect::<Vec<_>>(), &context).map(Reading::value);
            assert_eq!(read, expected, "{id:?} {text}");
        }
    }

    /// Scope control: an unmeasured space does not become a calculated value from the rejection readings.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_unmeasured_space_keeps_its_refusal() {
        let profile = format_profile(LocaleId::EnZa);
        let context = ReadContext::new(&profile, DateSystem::System1900, None);
        for text in ["1\u{2009}234"] {
            assert_eq!(
                read(&text.encode_utf16().collect::<Vec<_>>(), &context),
                Err(Unread::NotModelled),
                "{text:?}"
            );
        }
    }

    /// Excel's answers under nine Windows regions (docs/research/locale-regions-2026-12-23).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn text_reads_in_the_region() {
        let read_in = |id: LocaleId, dates_first: bool, text: &str| {
            let profile = format_profile(id);
            let mut context = ReadContext::new(&profile, DateSystem::System1900, Some(46379.05));
            context.dates_first = dates_first;
            read(&text.encode_utf16().collect::<Vec<_>>(), &context).map(Reading::value).ok()
        };
        use LocaleId::*;
        for (id, text, value) in [
            // Months in the region's language only.
            (DeDe, "1. Mai 2020", Some(43952.0)),
            (DeDe, "1 March 2020", None),
            (EnGb, "1 March 2020", Some(43891.0)),
            (JaJp, "1 March 2020", None),
            // The day first: a day and a month, else a month and a year.
            (EnGb, "2/13", Some(41306.0)),
            (EnGb, "1/30", Some(10959.0)),
            (EnGb, "31/4", None),
            (EnGb, "2020/1", None),
            (EnGb, "Mar 1", Some(36951.0)),
            // The point is the date's in Germany and the comma a second's fraction.
            (DeDe, "1.2.2020", Some(43862.0)),
            (DeDe, "10.30", Some(11232.0)),
            // The euro in every region, another region's symbol in none.
            (EnUs, "€5", Some(5.0)),
            (JaJp, "5 €", Some(5.0)),
            (EnUs, "£5", None),
            (EnGb, "£5", Some(5.0)),
            (EnIn, "12,34,567", Some(1234567.0)),
            (EnUs, "12,34,567", None),
        ] {
            assert_eq!(read_in(id, false, text), value, "{id:?} {text}");
        }
        // Switzerland's point is the decimal separator to VALUE and the date's to DATEVALUE.
        let mut swiss = format_profile(DeDe);
        (swiss.decimal_separator, swiss.thousands_separator) = (".", "’");
        for (dates_first, value) in [(false, 10.3), (true, 11232.0)] {
            let mut context = ReadContext::new(&swiss, DateSystem::System1900, Some(46379.05));
            context.dates_first = dates_first;
            let units: Vec<u16> = "10.30".encode_utf16().collect();
            assert_eq!(read(&units, &context).map(Reading::value), Ok(value));
        }
    }

    /// Dates read in the order of the locale's short date (best effort: only year, month, day is
    /// measured, and two numbers in US English as Range.Formula reads them). Three numbers are month, day, year under en-US and day, month, year under
    /// en-GB, year first under both when the first has more than two digits; two numbers are
    /// month and day, or day and month, in the short date's order, then (not in US English)
    /// the other way round, then month and year; a month's name, a day and a year read under month, day, year.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dates_follow_the_short_date_order() {
        let read_in = |id: LocaleId, text: &str| {
            let profile = format_profile(id);
            let context = ReadContext::new(&profile, DateSystem::System1900, Some(46318.6));
            read(&text.encode_utf16().collect::<Vec<_>>(), &context).map(Reading::value)
        };
        for (text, us, gb) in [
            ("1/3/2020", Ok(43833.0), Ok(43891.0)),
            ("2020/1/3", Ok(43833.0), Ok(43833.0)),
            ("2020-01-03", Ok(43833.0), Ok(43833.0)),
            ("13/1/2020", V, Ok(43843.0)),
            ("1/13/2020", Ok(43843.0), V),
            ("1/3", Ok(46025.0), Ok(46082.0)),
            ("13/1", V, Ok(46035.0)),
            ("1/2020", Ok(43831.0), Ok(43831.0)),
            ("Jan 5, 2024", Ok(45296.0), V),
            ("5 Jan 2024", Ok(45296.0), Ok(45296.0)),
            ("1/3/2020 12:00", Ok(43833.5), Ok(43891.5)),
            ("1/003/2020", V, V),
        ] {
            assert_eq!(read_in(LocaleId::EnUs, text), us, "en-US {text:?}");
            assert_eq!(read_in(LocaleId::EnGb, text), gb, "en-GB {text:?}");
        }
        assert_eq!(read_in(LocaleId::EnUs, "12:00"), Ok(0.5));
        assert_eq!(read_in(LocaleId::EnUs, "1,234.5"), Ok(1234.5));
    }
}
