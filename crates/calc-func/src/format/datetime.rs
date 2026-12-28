//! Date and time number formats, ported from OxFml (crates/oxfml_core/src/format/datetime.rs at
//! 15daac5): the tokens y, m, d, h, s, AM/PM and the elapsed [h], [m] and [s], with m read as
//! minutes beside an hour or a second. AM/PM in either case writes the locale's designators
//! (Excel on this machine, Windows locale en-ZA, wrote `pm` for `hh:mm AM/PM`).

use crate::locale::{
    DateSystem as WorkbookDateSystem, FormatProfile, LocaleId, ymd_from_excel_serial,
};

use super::names::{
    ARABIC_FRENCH_B2_MONTHS, Field, HIJRI_ARABIC, month_name, packed_hijri_name, weekday_name,
    saka_month_name, saka_weekday_name,
};
use super::NumberingStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DateTimeTokenKind {
    Year,
    Month,
    /// A month in a region that writes the minute with another letter (region_codes.rs): never a minute.
    MonthAlone,
    Minute,
    Day,
    Hour,
    Second,
    ElapsedHour,
    ElapsedMinute,
    ElapsedSecond,
    /// The decimal places after a seconds token (`ss.00`), `width` of them.
    SubSecond,
    AmPmUpper,
    AmPmLower,
    Era,
    EraYear,
    /// Two digits for b and bb, the full year for a longer run.
    BuddhistYear,
    InvalidCalendar,
    /// An uppercase E without an exponent sign is invalid in the measured host grammar.
    UpperExponent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DateTimePart {
    Literal(String),
    Token {
        kind: DateTimeTokenKind,
        width: usize,
        position: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DateTimeFormat {
    DateTime,
    NamedDateTime,
    InvalidDateTime,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Calendar {
    Gregorian,
    PackedGregorian { tag: SolarTag, names: GregorianNames },
    Hijri,
    PackedHijri { um_al_qura: bool, preceded_by_b2: bool },
    JapaneseEra(SolarTag),
    Taiwan(SolarTag),
    KoreanDangi(SolarTag),
    ThaiBuddhist(SolarTag),
    Saka(SolarTag),
    /// A packed calendar with its own dates and names (format/calendars.rs): 8, 14, 15, 17 to 20, 22.
    Own(u8),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct SolarTag {
    pub(super) position: usize,
    pub(super) preceded_by_b2: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GregorianNames {
    Localized,
    English,
    French,
    LevantineArabic,
    Arabic,
    ArabicFrench,
    Host,
}

impl GregorianNames {
    fn skips_fictitious_day(self) -> bool {
        matches!(self, Self::French | Self::LevantineArabic | Self::Arabic | Self::ArabicFrench)
    }
}

impl Calendar {
    pub(super) fn is_hijri(self) -> bool {
        matches!(self, Self::Hijri | Self::PackedHijri { .. })
    }

    pub(super) fn has_b2_bounds(self) -> bool {
        match self {
            Self::PackedGregorian { tag, names } => tag.preceded_by_b2 || names.skips_fictitious_day(),
            Self::Saka(_) => true,
            // Calendar 20 writes Gregorian dates, 1900-01-00 and 1900-02-29 included (sweep280 text/r11
            // fresh1: TEXT(60,"[$-140412]yyyy-mm-dd") is 1900-02-29).
            Self::Own(id) => id != 20,
            Self::JapaneseEra(tag) | Self::Taiwan(tag) | Self::KoreanDangi(tag) | Self::ThaiBuddhist(tag) => {
                tag.preceded_by_b2
            }
            _ => self.is_hijri(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum B2NameSelection {
    FirstField,
    NumericField,
    Weekday,
    Month,
}

pub(crate) fn calendar_prefix(section: &str) -> (Option<Calendar>, &str) {
    let Some(prefix @ [b'b' | b'B', digit @ (b'1' | b'2')]) = section.as_bytes().get(..2) else {
        return (None, section);
    };
    let mut body = &section[2..];
    while body.as_bytes().get(..2).is_some_and(|candidate| candidate.eq_ignore_ascii_case(prefix)) {
        body = &body[2..];
    }
    let calendar = if *digit == b'1' { Calendar::Gregorian } else { Calendar::Hijri };
    (Some(calendar), body)
}

struct DateTimeParts {
    parts: Vec<DateTimePart>,
    has_placeholder: bool,
    has_literal_digit: bool,
}

pub(crate) fn has_invalid_exponent(section: &str) -> bool {
    section.contains('E')
        && tokenize_datetime_format(section, None, '.', None)
            .parts
            .iter()
            .any(|part| {
                matches!(
                    part,
                    DateTimePart::Token {
                        kind: DateTimeTokenKind::UpperExponent,
                        ..
                    }
                )
            })
}

fn elapsed_unit(kind: DateTimeTokenKind) -> Option<DateTimeTokenKind> {
    use DateTimeTokenKind::*;
    match kind {
        ElapsedHour => Some(Hour),
        ElapsedMinute => Some(Minute),
        ElapsedSecond => Some(Second),
        _ => None,
    }
}

/// Excel validates all sections, including inactive ones. A bracket must
/// precede any clock field of the same or a larger unit. An AM/PM marker
/// cannot follow it. A month before the bracket remains a calendar field.
fn invalid_elapsed(parts: &[DateTimePart]) -> bool {
    use DateTimeTokenKind::*;
    let Some((at, unit)) = parts.iter().enumerate().find_map(|(i, part)| {
        elapsed_unit(token_kind(part)?).map(|unit| (i, unit))
    }) else {
        return false;
    };
    let mut before = parts[..at].to_vec();
    classify_minute_tokens(&mut before);
    before.iter().filter_map(token_kind).any(|kind| match kind {
        Hour => true,
        Minute => unit != Hour,
        Second => unit == Second,
        _ => false,
    }) || parts[at + 1..].iter().filter_map(token_kind)
        .any(|kind| matches!(kind, AmPmUpper | AmPmLower))
}

/// The bracket makes the largest clock unit elapsed throughout the
/// section. For example, [ss]:ss writes total seconds twice and [ss]:hh
/// writes ordinary seconds followed by elapsed hours. A short m following
/// the bracket is a minute until consumed, and an hour starts it again.
fn clock_fields(parts: Vec<DateTimePart>) -> Vec<DateTimePart> {
    let mut parts = clock_letters(parts);
    for part in &mut parts {
        if let DateTimePart::Token { kind, .. } = part
            && *kind == DateTimeTokenKind::MonthAlone
        {
            *kind = DateTimeTokenKind::Month;
        }
    }
    parts
}

fn clock_letters(mut parts: Vec<DateTimePart>) -> Vec<DateTimePart> {
    use DateTimeTokenKind::*;
    let Some(at) = parts.iter().position(|part| token_kind(part).and_then(elapsed_unit).is_some()) else {
        classify_minute_tokens(&mut parts);
        return parts;
    };
    let (before, after) = parts.split_at_mut(at);
    classify_minute_tokens(before);
    let mut minute = true;
    for part in after {
        if let DateTimePart::Token { kind, width, .. } = part {
            *kind = elapsed_unit(*kind).unwrap_or(*kind);
            match *kind {
                Hour => minute = true,
                Month if minute && *width <= 2 => {
                    *kind = Minute;
                    minute = false;
                }
                Minute => minute = false,
                _ => {}
            }
        }
    }
    let (unit, elapsed) = if parts.iter().any(|part| token_kind(part) == Some(Hour)) {
        (Hour, ElapsedHour)
    } else if parts.iter().any(|part| token_kind(part) == Some(Minute)) {
        (Minute, ElapsedMinute)
    } else {
        (Second, ElapsedSecond)
    };
    for (index, part) in parts.iter_mut().enumerate() {
        if let DateTimePart::Token { kind, width, .. } = part
            && *kind == unit
        {
            *kind = elapsed;
            if *width > 2 && index != at {
                *width = 2;
            }
        }
    }
    parts
}

pub(crate) fn classify_datetime_format(section: &str, decimal: char) -> DateTimeFormat {
    let (calendar, body) = calendar_prefix(section);
    let parsed = tokenize_datetime_format(body, None, decimal, None);
    if invalid_elapsed(&parsed.parts) || parsed.parts.iter().any(|part| matches!(
        part, DateTimePart::Token { kind: DateTimeTokenKind::InvalidCalendar, .. }
    )) {
        return DateTimeFormat::InvalidDateTime;
    }
    if (parsed.has_placeholder || parsed.has_literal_digit)
        && (calendar.is_some() || parsed.parts.iter().any(|part| {
            matches!(part, DateTimePart::Token { kind, .. }
                if !matches!(kind, DateTimeTokenKind::AmPmUpper | DateTimeTokenKind::AmPmLower))
        }))
    {
        return DateTimeFormat::InvalidDateTime;
    }
    let has_date_name = parsed.parts.iter().any(|part| {
        matches!(
            part,
            DateTimePart::Token {
                kind: DateTimeTokenKind::Day | DateTimeTokenKind::Month | DateTimeTokenKind::MonthAlone,
                width: 3..,
                ..
            }
        )
    });
    if has_date_name {
        return DateTimeFormat::NamedDateTime;
    }
    if !parsed.has_placeholder
        && parsed
            .parts
            .iter()
            .any(|part| matches!(part, DateTimePart::Token { .. }))
    {
        DateTimeFormat::DateTime
    } else {
        DateTimeFormat::Other
    }
}

/// Whether a date or time section shows a date, and whether it shows a time of day.
pub(crate) fn shown_parts(section: &str) -> (bool, bool) {
    use DateTimeTokenKind as Kind;
    let (_, body) = calendar_prefix(section);
    let (mut date, mut time) = (false, false);
    for part in clock_fields(tokenize_datetime_format(body, None, '.', None).parts) {
        let DateTimePart::Token { kind, .. } = part else { continue };
        match kind {
            Kind::Hour | Kind::Minute | Kind::Second | Kind::ElapsedHour | Kind::ElapsedMinute | Kind::ElapsedSecond
            | Kind::SubSecond | Kind::AmPmUpper | Kind::AmPmLower => time = true,
            _ => date = true,
        }
    }
    (date, time)
}

pub(super) fn render_with_datetime_tokens(
    profile: &FormatProfile,
    date_system: WorkbookDateSystem,
    value: f64,
    section: &str,
    name_locale: Option<LocaleId>,
    name_lcid: Option<u32>,
    sublanguage: Option<u16>,
    untagged_locale: bool,
    calendar: Option<Calendar>,
    numbering: Option<NumberingStyle>,
    untagged: bool,
) -> super::Rendered {
    use super::Failure::{NotModelled, Value};
    use super::append_decimal_digits;
    if !value.is_finite() {
        return Err(Value);
    }
    let decimal_digits = numbering.map(|style| style.digits);

    let packed_japanese = matches!(calendar, Some(Calendar::JapaneseEra(_)));
    let packed_taiwan = matches!(calendar, Some(Calendar::Taiwan(_)));
    let packed_korean = matches!(calendar, Some(Calendar::KoreanDangi(_)));
    let packed_thai = matches!(calendar, Some(Calendar::ThaiBuddhist(_)));
    let packed_saka = matches!(calendar, Some(Calendar::Saka(_)));
    let packed_hijri = matches!(calendar, Some(Calendar::PackedHijri { .. }));
    let packed_hijri_b2 = matches!(calendar, Some(Calendar::PackedHijri { preceded_by_b2: true, .. }));
    let um_al_qura = matches!(calendar, Some(Calendar::PackedHijri { um_al_qura: true, .. }));
    let packed_gregorian = match calendar {
        Some(Calendar::PackedGregorian { names, .. }) => Some(names),
        _ => None,
    };
    let localized_gregorian = packed_gregorian == Some(GregorianNames::Localized);
    let (year_offset, buddhist_offset, solar_tag) = match calendar {
        Some(Calendar::PackedGregorian { tag, .. } | Calendar::JapaneseEra(tag) | Calendar::Taiwan(tag) | Calendar::Saka(tag)) => {
            (0, 0, Some(tag))
        }
        Some(Calendar::KoreanDangi(tag)) => (2333, 0, Some(tag)),
        Some(Calendar::ThaiBuddhist(tag)) => (543, 543, Some(tag)),
        _ => (0, 0, None),
    };
    let preceded_by_b2 = solar_tag.is_some_and(|tag| tag.preceded_by_b2);
    let gregorian_b2 = packed_gregorian.is_some() && preceded_by_b2;
    let taiwan_b2 = packed_taiwan && preceded_by_b2;
    let saka_b2 = packed_saka && preceded_by_b2;
    let base_year_offset = if preceded_by_b2 { year_offset } else { 0 };
    let decimal = profile.format_code_decimal_token.chars().next().unwrap_or('.');
    let is_thai = |position: usize| section.chars().nth(position).is_some_and(|c| super::thai_letters::field(c).is_some());
    // The elapsed fields have the digits of the letter in the bracket.
    let bracket = section.contains("[\u{e0a}");
    let parts = clock_fields(
        tokenize_datetime_format(section, Some(profile), decimal, solar_tag.map(|tag| tag.position)).parts,
    );
    if !parts
        .iter()
        .any(|part| matches!(part, DateTimePart::Token { .. }))
    {
        return Err(NotModelled);
    }

    // Literals and repetitions of the elapsed unit need no calendar.
    // Other fields require a representable date even in a negative section.
    let needs_date = parts.iter().filter_map(token_kind).any(|kind| elapsed_unit(kind).is_none());
    // Counted from 1904, a negative time shows with its sign.
    if needs_date && value < 0.0 && date_system != WorkbookDateSystem::System1904 {
        return Err(Value);
    }
    let value = value.abs();
    let has_date_tokens = parts.iter().any(|part| {
        matches!(
            part,
            DateTimePart::Token {
                kind: DateTimeTokenKind::Year
                    | DateTimeTokenKind::Month
                    | DateTimeTokenKind::MonthAlone
                    | DateTimeTokenKind::Day
                    | DateTimeTokenKind::Era
                    | DateTimeTokenKind::EraYear
                    | DateTimeTokenKind::BuddhistYear
                    | DateTimeTokenKind::UpperExponent,
                ..
            }
        )
    });
    // An hour writes twelve hours when an AM/PM follows it before the next hour, or when it is the
    // last hour of a section that has one; any other hour writes twenty-four (Excel 16.0.20625,
    // 2026-12-18, sweep280 text/r9 hours1.txt, kept as functions-text-hour-and-am-pm: "h h AM/PM"
    // writes 21 9 pm, "AM/PM h h" pm 21 9, "h AM/PM h" 9 pm 9, "h s h AM/PM" 21 0 9 pm).
    let mut twelve = vec![false; parts.len()];
    let mut open_hour = None;
    for (at, part) in parts.iter().enumerate() {
        match token_kind(part) {
            Some(DateTimeTokenKind::Hour) => open_hour = Some(at),
            Some(DateTimeTokenKind::AmPmUpper | DateTimeTokenKind::AmPmLower) => {
                if let Some(hour) = open_hour.take() {
                    twelve[hour] = true;
                }
                twelve[at] = true;
            }
            _ => {}
        }
    }
    let has_ampm = twelve.iter().any(|&marked| marked);
    if let Some(hour) = open_hour.filter(|_| has_ampm) {
        twelve[hour] = true;
    }
    // The time is rounded to the places of the longest sub-second token, when the section has one (Excel
    // 16.0.20430, dc-uar: TEXT(9000.79348,"mm:ss.00") is 02:36.67), and a shorter one writes the first of
    // those places (Excel 16.0.20729, 2026-12-25: TEXT(0.123456789,"ss.000 ss.00 ss.0") is 46.667 46.66 46.6).
    let places = parts
        .iter()
        .filter_map(|part| match part {
            DateTimePart::Token {
                kind: DateTimeTokenKind::SubSecond,
                width,
                ..
            } => Some(*width),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    // At most three places (Excel 16.0.20625: TEXT(0.004, "Y.0000") is #VALUE!).
    if places > 3 {
        return Err(Value);
    }
    let time = TimeParts::from_serial(value, places as u32);
    let serial = time.elapsed_seconds.div_euclid(86_400);
    let serial_1900 = serial + if date_system == WorkbookDateSystem::System1904 {
        crate::ported::date_kernels::OFFSET_1904 as i64
    } else {
        0
    };
    let hijri = calendar.is_some_and(Calendar::is_hijri);
    // With B2 before ID 04 the first supported date is 1912-01-01.
    let minimum_serial = if taiwan_b2 { 4_384 } else { 0 };
    let b2_valid_date = (minimum_serial..=2_958_465).contains(&serial_1900)
        && (serial_1900 != 60 || localized_gregorian)
        && !(gregorian_b2 && packed_gregorian == Some(GregorianNames::Host));
    let hijri_ordinal = if hijri && b2_valid_date {
        // The Hijri conversion begins at Gregorian 1900-01-01 on either serial zero or one.
        Some(693_595 + serial_1900.max(1) - i64::from(serial_1900 > 60))
    } else {
        None
    };
    // A time that rounds past the end of 9999-12-31 is #VALUE! for every field but an elapsed
    // one (Excel 16.0.20625: TEXT(2958465.999994213, "mmmm") and "s" are #VALUE!, "[h]" writes
    // 71003184; "hh:mm:ss.0" rounds to tenths and holds until 2958465.99999999).
    if needs_date && (serial_1900 > 2_958_465 || (calendar.is_some_and(Calendar::has_b2_bounds) && !b2_valid_date)) {
        return Err(Value);
    }
    // The date is the day the rounded time falls in: a time that rounds up to midnight shows the
    // next day (Excel 16.0.20430, dc-uar: TEXT(0.99999999,"yyyy-mm-dd hh:mm:ss.00") is
    // 1900-01-01 00:00:00.00).
    let own = match calendar {
        Some(Calendar::Own(id)) => Some(id),
        _ => None,
    };
    let date = if let Some(id) = own {
        own_date(id, serial, serial_1900, date_system)
    } else if hijri {
        hijri_ordinal.map(|ordinal| {
            if um_al_qura && let Some(date) = super::um_al_qura::date(serial_1900) {
                return date;
            }
            hijri_date(ordinal)
        })
    } else if has_date_tokens {
        let day = if serial_1900 == 0 && (preceded_by_b2 || packed_saka
            || packed_gregorian.is_some_and(GregorianNames::skips_fictitious_day))
        {
            1
        } else {
            serial
        };
        ymd_from_excel_serial(date_system, day as f64)
            .map(|date| if packed_saka { saka_date(date) } else { date })
    } else {
        None
    };
    // TEXT follows the same serial calendar as WEEKDAY, including fictitious
    // 1900-02-29. Use the day after the existing time rounding, not Gregorian y/m/d.
    let weekday_index = date.and_then(|_| {
        if let Some(ordinal) = hijri_ordinal.filter(|_| !packed_hijri) {
            Some((ordinal % 7) as usize)
        } else {
            crate::ported::date_kernels::weekday(serial_1900 as f64, None)
                .ok()
                .map(|day| day as usize - 1)
        }
    });
    // A locale tag selects names, while separators and other formatting fields remain those
    // of the workbook profile. Fn1 measured German, French, Japanese and Russian names.
    let names_profile = FormatProfile {
        id: if packed_gregorian == Some(GregorianNames::Host) || packed_saka {
            profile.id
        } else {
            name_locale.unwrap_or(profile.id)
        },
        ..*profile
    };

    // The Hijri name tables are keyed by LCID; a name-only locale has none.
    let hijri_lcid = name_lcid.and_then(|key| u16::try_from(key).ok());
    let japanese_names = super::names::same_names(name_lcid, 0x0411);
    let korean_names = super::names::same_names(name_lcid, 0x0412);
    // Without a tag the Japanese region itself has eras: workbooks saved there hold 5 for
    // TEXT(date,"e") in 2023 and 明治33年1月0日 for TEXT(0,"ggge年m月d日").
    let japanese_era_tag = super::names::writes_japanese_era(name_lcid)
        || (name_lcid.is_none() && profile.id == LocaleId::JaJp);
    let calendar_lcid = packed_designator_lcid(name_lcid);
    let gregorian_lcid = if name_lcid == Some(0x0400) {
        Some(0x0409)
    } else {
        calendar_lcid
    };
    let gregorian_lcid = gregorian_lcid.filter(|&lcid| localized_gregorian
        && super::names::tagged_designator(Some(lcid), true).is_some());
    let gregorian_b2_arabic = gregorian_b2 && localized_gregorian && gregorian_lcid.is_none();
    let calendar_locale_has_names = name_lcid == Some(0x0400)
        || (super::names::tagged_designator(calendar_lcid, true).is_some()
            && !name_lcid.is_some_and(|lcid| UNNAMED_IN_TAIWAN_AND_SAKA.contains(&lcid)));
    let taiwan_names = packed_taiwan && calendar_locale_has_names;
    let saka_names = packed_saka && calendar_locale_has_names;
    let saka_devanagari = packed_saka && name_lcid.is_some_and(saka_uses_devanagari);
    let date_name_lcid = if packed_japanese {
        Some(if japanese_names { 0x0411 } else { 0x0409 })
    } else if packed_taiwan {
        Some(if taiwan_names { 0x0404 } else { 0x0409 })
    } else if packed_korean {
        // The Korean calendar writes Korean names under a tag with Korean names, English under every other
        // (0x0012, 0x0412 and 0xF812 of the 579 tags Excel lists: r16 c5); the Thai calendar Thai names
        // under every tag (r16 c7).
        Some(if korean_names { 0x0412 } else { 0x0409 })
    } else if packed_thai {
        Some(0x041e)
    } else if let Some(names) = packed_gregorian {
        match names {
            // The default locale and unknown tags read the host's Gregorian names.
            GregorianNames::Localized => gregorian_lcid.filter(|_| name_lcid != Some(0x0400)),
            GregorianNames::English => Some(0x0409),
            GregorianNames::French => Some(0x040c),
            GregorianNames::LevantineArabic => Some(0x0801),
            GregorianNames::Arabic | GregorianNames::ArabicFrench => Some(0x0401),
            GregorianNames::Host => None,
        }
    } else if packed_saka {
        None
    } else {
        name_lcid
    };
    let month_name_lcid = if packed_japanese && preceded_by_b2 {
        Some(0x0409)
    } else if taiwan_b2 {
        Some(0x0404)
    } else {
        date_name_lcid
    };
    let era = |(year, month, day)| {
        let first = japanese_era(year, month, day);
        if packed_japanese && preceded_by_b2 {
            // A preceding B2 feeds the first era year through the calendar again.
            let (year, latin, short, long) = japanese_era(first.0, month, day);
            (i64::from(year as u32), latin, short, long)
        } else {
            first
        }
    };
    // B2 with a locale tag writes the long month names and the weekday names of the packed Hijri
    // tag of that locale ([$-6xxxx]), the generated table's lists, with the date's own weekday; mmm
    // keeps the Arabic list (Excel 16.0.20625, 2026-12-19, sweep280 text/r10 hijri1.txt and
    // hijri2.txt: B2[$-40C], B2[$-410], B2[$-421], B2[$-419], B2[$-804], B2[$-41F], B2[$-401],
    // B2[$-429], B2[$-C01], B2[$-816], B2[$-425], B2[$-C0A], B2[$-477], B2[$-40E], B2[$-4009],
    // B2[$-1401] and B2[$-7C04] write mmmm, dddd and ddd as [$-6xxxx] does, B2[$-40C]mmmm "Chaaban").
    let b2_tag = (hijri && !packed_hijri).then_some(hijri_lcid).flatten();
    let mut b2_name_selection = B2NameSelection::FirstField;
    let mut era_field_seen = false;
    let mut rendered = String::new();
    let mut elapsed_value = value;
    let mut elapsed = time;
    let mut split = needs_date && parts.iter().filter_map(token_kind).any(|kind| elapsed_unit(kind).is_some());
    for (part_at, part) in parts.into_iter().enumerate() {
        match part {
            DateTimePart::Literal(text) => {
                rendered.push_str(&render_datetime_literal(profile, &text))
            }
            DateTimePart::Token { kind, width, position } => {
                // Once a regular date or time field has split the serial,
                // a later elapsed field scales the last untruncated clock
                // component as a new serial, including the half-tick bias.
                if split && elapsed_unit(kind).is_none() {
                    elapsed_value = time.last_component;
                    elapsed = TimeParts::from_serial(elapsed_value, places as u32);
                    split = false;
                }
                era_field_seen |= kind == DateTimeTokenKind::Era;
                let thai = if elapsed_unit(kind).is_some() { bracket } else { is_thai(position) };
                if thai && numbering.is_some_and(NumberingStyle::uses_positional_units) && !untagged {
                    // Excel writes the digits of some of these fields twice.
                    return Err(NotModelled);
                }
                let numbering = if thai && untagged { super::thai_letters::digits() } else { numbering };
                let decimal_digits = numbering.map(|style| style.digits);
                // A tag without a language has no short weekdays for them.
                let no_language = thai && !untagged && calendar.is_none() && name_lcid.is_none_or(|lcid| lcid == 0);
                let width = if no_language && kind == DateTimeTokenKind::Day && width == 3 { 4 } else { width };
                if thai && kind == DateTimeTokenKind::Hour && twelve[part_at] {
                    continue;
                }
                if thai && untagged && width >= 3 && matches!(kind, DateTimeTokenKind::Month | DateTimeTokenKind::Day) {
                    let lcid = Some(super::thai_letters::THAI);
                    let name = if kind == DateTimeTokenKind::Month {
                        month_name(profile, date.ok_or(NotModelled)?.1, width == 3, lcid)
                    } else {
                        let weekday = crate::ported::date_kernels::weekday(serial_1900 as f64, None).map_err(|_| Value)?;
                        weekday_name(profile, weekday as usize - 1, width == 3, lcid)
                    };
                    rendered.push_str(&name);
                    continue;
                }
                if hijri && !packed_hijri && b2_name_selection == B2NameSelection::FirstField
                    && !(matches!(kind, DateTimeTokenKind::Month | DateTimeTokenKind::Day) && width >= 3)
                {
                    b2_name_selection = B2NameSelection::NumericField;
                }
                let fragment = match kind {
                    DateTimeTokenKind::Year => {
                        let date = date.ok_or(NotModelled)?;
                        if packed_japanese {
                            let (year, _, _, _) = era(date);
                            NumberingStyle::append_calendar_integer(numbering, &mut rendered, &format!("{year:02}"));
                            continue;
                        }
                        let (year, _, _) = date;
                        if packed_taiwan {
                            let year = if taiwan_b2 { taiwan_era_year(year - 1911) } else { year.to_string() };
                            append_decimal_digits(&mut rendered, &year, decimal_digits);
                            continue;
                        }
                        if era_field_seen && japanese_era_tag && solar_tag.is_some() {
                            append_decimal_digits(&mut rendered, &(year + base_year_offset).to_string(), decimal_digits);
                            continue;
                        }
                        // B2 applies one shift to the date. A y field then applies the
                        // packed calendar's shift only after the tag.
                        let calendar_year = year + base_year_offset
                            + if solar_tag.is_some_and(|tag| position >= tag.position) {
                                year_offset
                            } else {
                                0
                            };
                        if width <= 2 {
                            let year = if numbering.is_some_and(NumberingStyle::calendar_uses_units) {
                                year
                            } else {
                                calendar_year
                            };
                            format!("{:02}", year.rem_euclid(100))
                        } else {
                            format!("{calendar_year:04}")
                        }
                    }
                    DateTimeTokenKind::Month | DateTimeTokenKind::MonthAlone => {
                        let (year, month, _) = date.ok_or(NotModelled)?;
                        if let Some(id) = own
                            && width >= 3
                        {
                            let field = if width == 3 { Field::MonthsShort } else { Field::MonthsLong };
                            let letter = width == 5;
                            rendered.push_str(&super::names::packed_calendar_month(profile, id, name_lcid, field, letter, year, month)?);
                            continue;
                        }
                        if (packed_japanese && preceded_by_b2 && width >= 3)
                            || ((taiwan_b2 || gregorian_b2 || saka_b2) && width == 3)
                        {
                            b2_name_selection = B2NameSelection::Month;
                        }
                        if (saka_names || saka_b2) && width >= 3 {
                            let devanagari = saka_devanagari
                                || (saka_b2 && (!saka_names || b2_name_selection == B2NameSelection::Month));
                            let name = saka_month_name((month - 1) as usize, devanagari);
                            if width == 5 {
                                rendered.extend(name.chars().take(1));
                            } else {
                                rendered.push_str(name);
                            }
                            continue;
                        }
                        if hijri && width >= 3 {
                            let index = (month - 1) as usize;
                            let name = if packed_hijri {
                                // With a leading B2, mmm switches subsequent
                                // month and weekday fields to the Arabic lists.
                                if packed_hijri_b2 && width == 3 {
                                    b2_name_selection = B2NameSelection::Month;
                                }
                                if b2_name_selection == B2NameSelection::Month {
                                    HIJRI_ARABIC.months[index]
                                } else {
                                    let field = if width == 3 { Field::MonthsShort } else { Field::MonthsLong };
                                    packed_hijri_name(hijri_lcid, field, index, um_al_qura)
                                }
                            } else if width == 3 {
                                b2_name_selection = B2NameSelection::Month;
                                HIJRI_ARABIC.months[index]
                            } else if b2_tag.is_some() {
                                packed_hijri_name(b2_tag, Field::MonthsLong, index, false)
                            } else if b2_name_selection == B2NameSelection::Weekday {
                                rendered.push_str(HIJRI_ARABIC.weekdays[weekday_index.ok_or(NotModelled)?]);
                                continue;
                            } else {
                                b2_name_selection = B2NameSelection::Month;
                                HIJRI_ARABIC.months[index]
                            };
                            if width == 5 {
                                rendered.extend(name.chars().take(1));
                            } else {
                                rendered.push_str(name);
                            }
                            continue;
                        }
                        if gregorian_b2 && packed_gregorian == Some(GregorianNames::ArabicFrench)
                            && b2_name_selection == B2NameSelection::Month && width >= 3
                        {
                            let name = ARABIC_FRENCH_B2_MONTHS[(month - 1) as usize];
                            if width == 5 {
                                rendered.extend(name.chars().take(1));
                            } else {
                                rendered.push_str(name);
                            }
                            continue;
                        }
                        let month_name_lcid = if gregorian_b2 && localized_gregorian
                            && (gregorian_b2_arabic || b2_name_selection == B2NameSelection::Month)
                        {
                            Some(0x0401)
                        } else {
                            month_name_lcid
                        };
                        // A long name Excel reads from Windows changes with the tag's sublanguage, under the
                        // localized Gregorian calendar in its own names and without a calendar in some
                        // languages; the Middle East French names change with it under every number.
                        let long_name = || {
                            let plain = matches!(calendar, None | Some(Calendar::Gregorian));
                            let windows = (localized_gregorian && month_name_lcid == date_name_lcid) || plain;
                            let from_windows = windows
                                .then(|| super::names::windows_long_month(sublanguage, month_name_lcid, month, plain))
                                .flatten();
                            from_windows.unwrap_or_else(|| {
                                let name = month_name(&names_profile, month, false, month_name_lcid);
                                if packed_gregorian == Some(GregorianNames::French) {
                                    super::names::french_long_month(&name, sublanguage)
                                } else {
                                    Ok(name)
                                }
                            })
                        };
                        match width {
                            1 => month.to_string(),
                            2 => format!("{month:02}"),
                            3 => month_name(&names_profile, month, true, month_name_lcid),
                            // mmmmm is the month name's first letter (measured, Excel 16.0 build
                            // 20527, dc-0f1k formats oracle).
                            5 => long_name()?.chars().next().map(String::from).unwrap_or_default(),
                            _ => long_name()?,
                        }
                    }
                    DateTimeTokenKind::Minute => {
                        if width <= 1 {
                            time.minute.to_string()
                        } else {
                            format!("{:02}", time.minute)
                        }
                    }
                    DateTimeTokenKind::Day => {
                        let (_, month, day) = date.ok_or(NotModelled)?;
                        if let Some(id) = own
                            && width >= 3
                        {
                            let field = if width == 3 { Field::WeekdaysShort } else { Field::WeekdaysLong };
                            let weekday = weekday_index.ok_or(NotModelled)?;
                            rendered.push_str(&super::names::packed_calendar_weekday(profile, id, name_lcid, field, weekday));
                            continue;
                        }
                        if hijri && width >= 3 {
                            if b2_name_selection == B2NameSelection::Month {
                                rendered.push_str(HIJRI_ARABIC.weekdays[(month - 1).min(6) as usize]);
                            } else if packed_hijri {
                                let field = if width == 3 { Field::WeekdaysShort } else { Field::WeekdaysLong };
                                let weekday = weekday_index.ok_or(NotModelled)?;
                                rendered.push_str(packed_hijri_name(hijri_lcid, field, weekday, um_al_qura));
                            } else {
                                let use_serial_weekday = b2_tag.is_some()
                                    || b2_name_selection == B2NameSelection::NumericField;
                                let weekday = if use_serial_weekday {
                                    crate::ported::date_kernels::weekday(serial_1900 as f64, None)
                                        .map_err(|_| Value)? as usize - 1
                                } else {
                                    weekday_index.ok_or(NotModelled)?
                                };
                                if b2_tag.is_some() {
                                    let field = if width == 3 { Field::WeekdaysShort } else { Field::WeekdaysLong };
                                    rendered.push_str(packed_hijri_name(b2_tag, field, weekday, false));
                                } else {
                                    if b2_name_selection == B2NameSelection::FirstField {
                                        b2_name_selection = B2NameSelection::Weekday;
                                    }
                                    rendered.push_str(HIJRI_ARABIC.weekdays[weekday]);
                                }
                            }
                            continue;
                        }
                        if (packed_japanese && preceded_by_b2 || taiwan_b2) && width >= 3 {
                            let after_month = b2_name_selection == B2NameSelection::Month;
                            let arabic_fallback = if taiwan_b2 {
                                !taiwan_names
                            } else {
                                !japanese_names && name_lcid != Some(0x007f)
                                    && super::names::tagged_designator(name_lcid, true).is_none()
                            };
                            let weekday = if after_month && !arabic_fallback {
                                (month - 1).min(6) as usize
                            } else if arabic_fallback && serial_1900 == 0 {
                                0
                            } else {
                                weekday_index.ok_or(NotModelled)?
                            };
                            let lcid = if after_month && packed_japanese { Some(0x0409) } else { date_name_lcid };
                            if arabic_fallback {
                                rendered.push_str(HIJRI_ARABIC.weekdays[weekday]);
                            } else {
                                rendered.push_str(&weekday_name(&names_profile, weekday, width == 3, lcid));
                            }
                            continue;
                        }
                        if packed_saka && width >= 3 && (saka_names || saka_b2) {
                            let weekday = weekday_index.ok_or(NotModelled)?;
                            if !saka_names {
                                let weekday = actual_gregorian_weekday(serial_1900, weekday).ok_or(Value)?;
                                rendered.push_str(HIJRI_ARABIC.weekdays[weekday]);
                            } else if saka_b2 && b2_name_selection == B2NameSelection::Month {
                                rendered.push_str(saka_weekday_name((month - 1).min(6) as usize, width == 3, true));
                            } else {
                                rendered.push_str(saka_weekday_name(weekday, width == 3, saka_devanagari));
                            }
                            continue;
                        }
                        if gregorian_b2 && width >= 3 {
                            let mut weekday = weekday_index.ok_or(NotModelled)?;
                            let mut lcid = date_name_lcid;
                            if gregorian_b2_arabic {
                                // The Arabic fallback uses the actual Gregorian weekday.
                                weekday = actual_gregorian_weekday(serial_1900, weekday).ok_or(Value)?;
                                lcid = Some(0x0401);
                            } else if b2_name_selection == B2NameSelection::Month {
                                weekday = (month - 1).min(6) as usize;
                                if localized_gregorian {
                                    lcid = Some(0x0401);
                                }
                            }
                            rendered.push_str(&weekday_name(&names_profile, weekday, width == 3, lcid));
                            continue;
                        }
                        match width {
                            1 => day.to_string(),
                            2 => format!("{day:02}"),
                            3 => weekday_name(
                                &names_profile,
                                weekday_index.ok_or(NotModelled)?,
                                true,
                                date_name_lcid,
                            ),
                            _ => weekday_name(
                                &names_profile,
                                weekday_index.ok_or(NotModelled)?,
                                false,
                                date_name_lcid,
                            ),
                        }
                    }
                    DateTimeTokenKind::Hour => {
                        let hour = if twelve[part_at] {
                            let hour = time.hour % 12;
                            if hour == 0 { 12 } else { hour }
                        } else {
                            time.hour
                        };
                        if width <= 1 {
                            hour.to_string()
                        } else {
                            format!("{hour:02}")
                        }
                    }
                    DateTimeTokenKind::Second => {
                        if width <= 1 {
                            time.second.to_string()
                        } else {
                            format!("{:02}", time.second)
                        }
                    }
                    DateTimeTokenKind::ElapsedHour => {
                        format_elapsed(elapsed_value, elapsed.elapsed_hours, width, 24.0)?
                    }
                    DateTimeTokenKind::ElapsedMinute => {
                        format_elapsed(elapsed_value, elapsed.elapsed_minutes, width, 1_440.0)?
                    }
                    DateTimeTokenKind::ElapsedSecond => {
                        format_elapsed(elapsed_value, elapsed.elapsed_seconds, width, 86_400.0)?
                    }
                    DateTimeTokenKind::SubSecond => {
                        let shown = time.subsecond / 10_i64.pow((places - width) as u32);
                        format!("{}{shown:0width$}", profile.decimal_separator)
                    }
                    DateTimeTokenKind::AmPmUpper | DateTimeTokenKind::AmPmLower => {
                        let am = time.hour < 12;
                        let lcid = if packed_japanese && japanese_names {
                            Some(0x0411)
                        } else if packed_taiwan || packed_gregorian.is_some() || packed_saka || own.is_some() {
                            calendar_lcid
                        } else {
                            name_lcid
                        };
                        super::names::tagged_designator(lcid, am)
                            .unwrap_or_else(|| super::designator(profile, am))
                            .to_string()
                    }
                    DateTimeTokenKind::BuddhistYear => {
                        let (year, month, day) = date.ok_or(NotModelled)?;
                        if untagged_locale && !super::measured_calendar_locale(profile) {
                            return Err(NotModelled);
                        }
                        let before_tag = solar_tag.is_some_and(|tag| position < tag.position);
                        let year = if taiwan_b2 {
                            let era_year = year - 1911 + if before_tag { 543 } else { 0 };
                            if width > 2 {
                                append_decimal_digits(&mut rendered, &taiwan_era_year(era_year), decimal_digits);
                                continue;
                            }
                            // Repeated Excel calls return differing short b fields for
                            // the same format and era year when it has fewer than four digits.
                            if era_year < 1000 {
                                return Err(NotModelled);
                            }
                            era_year
                        } else if packed_japanese && preceded_by_b2 {
                            // The b field uses the first era conversion under B2. With
                            // fewer than four digits, the wide field shows its first digit.
                            let year_for_b = japanese_era(year, month, day).0 + if before_tag { 543 } else { 0 };
                            if width > 2 && year_for_b < 1000 {
                                let first = year_for_b.to_string().chars().next().ok_or(NotModelled)?;
                                append_decimal_digits(&mut rendered, &format!("0{first}"), decimal_digits);
                                continue;
                            }
                            if year_for_b >= 1000 { year_for_b } else { year }
                        } else if untagged_locale && !(thai && !untagged) {
                            year + 543
                        } else {
                            let field_offset = if before_tag
                                && (packed_japanese || packed_taiwan || packed_gregorian.is_some() || packed_saka
                                    || matches!(calendar, Some(Calendar::KoreanDangi(_))))
                            {
                                543
                            } else {
                                buddhist_offset
                            };
                            year + base_year_offset + field_offset
                        };
                        if width <= 2 {
                            // Two digits are the third and fourth of the year's digits
                            // (Excel 20527 en-ZA: year 9999 is 10542 under bbbb, 54 under b).
                            year.to_string().get(2..4).ok_or(NotModelled)?.to_owned()
                        } else {
                            year.to_string()
                        }
                    }
                    DateTimeTokenKind::InvalidCalendar => return Err(Value),
                    DateTimeTokenKind::Era
                    | DateTimeTokenKind::EraYear
                    | DateTimeTokenKind::UpperExponent => {
                        if hijri && kind == DateTimeTokenKind::Era {
                            continue;
                        }
                        let date = date.ok_or(NotModelled)?;
                        // Fn5 zero section and fn8 width/era-boundary controls:
                        // an untagged e is Gregorian; g contributes no era name.
                        if !packed_japanese
                            && (hijri || own.is_some() || solar_tag.is_some()
                                || (!japanese_era_tag && super::measured_calendar_locale(profile)))
                        {
                            match kind {
                                DateTimeTokenKind::EraYear => {
                                    let year = if taiwan_b2 {
                                        taiwan_era_year(date.0 - 1911)
                                    } else {
                                        (date.0 + base_year_offset).to_string()
                                    };
                                    append_decimal_digits(&mut rendered, &year, decimal_digits);
                                    continue;
                                }
                                DateTimeTokenKind::Era => continue,
                                _ => return Err(Value),
                            }
                        }
                        // Excel 20527 readings cover g/gg/ggg and e/ee on both
                        // sides of the era transitions in Excel's date range.
                        if packed_japanese && kind == DateTimeTokenKind::UpperExponent {
                            return Err(Value);
                        }
                        if !packed_japanese && !japanese_era_tag {
                            return Err(NotModelled);
                        }
                        let (year, latin, short, long) = era(date);
                        match (kind, width) {
                            (DateTimeTokenKind::Era, 1) => latin.to_owned(),
                            (DateTimeTokenKind::Era, 2) => short.to_owned(),
                            (DateTimeTokenKind::Era, 3) => long.to_owned(),
                            (DateTimeTokenKind::Era, _) if packed_japanese => long.to_owned(),
                            (DateTimeTokenKind::EraYear | DateTimeTokenKind::UpperExponent, 1) => {
                                year.to_string()
                            }
                            (DateTimeTokenKind::EraYear | DateTimeTokenKind::UpperExponent, 2) => {
                                format!("{year:02}")
                            }
                            (DateTimeTokenKind::EraYear, _) if packed_japanese => format!("{year:02}"),
                            _ => return Err(NotModelled),
                        }
                    }
                };
                let named_date_field = matches!(kind, DateTimeTokenKind::Month | DateTimeTokenKind::Day) && width >= 3;
                let named_field = named_date_field
                    || matches!(kind, DateTimeTokenKind::Era | DateTimeTokenKind::AmPmUpper | DateTimeTokenKind::AmPmLower);
                if named_field {
                    rendered.push_str(&fragment);
                } else if let Some(style) = numbering
                    && matches!(kind, DateTimeTokenKind::ElapsedHour | DateTimeTokenKind::ElapsedMinute | DateTimeTokenKind::ElapsedSecond)
                {
                    if style.uses_positional_units() && fragment.len() > super::TEXT_OUTPUT_LIMIT {
                        return Err(NotModelled);
                    }
                    style.append_integer(&mut rendered, &fragment);
                } else if matches!(kind, DateTimeTokenKind::Minute | DateTimeTokenKind::Hour | DateTimeTokenKind::Second | DateTimeTokenKind::EraYear)
                    || (width <= 2 && matches!(kind, DateTimeTokenKind::Year | DateTimeTokenKind::Month | DateTimeTokenKind::Day))
                {
                    NumberingStyle::append_calendar_integer(numbering, &mut rendered, &fragment);
                } else {
                    append_decimal_digits(&mut rendered, &fragment, decimal_digits);
                }
            }
        }
    }

    Ok(rendered)
}

/// The year, month and day of a packed calendar with its own dates (format/calendars.rs). Serial 0
/// is the first day as in the Hijri calendars; the Korean month names (20) take Gregorian dates.
fn own_date(id: u8, serial: i64, serial_1900: i64, date_system: WorkbookDateSystem) -> Option<(i64, i64, i64)> {
    let fixed = 693_595 + serial_1900.max(1) - i64::from(serial_1900 > 60);
    match id {
        8 => Some(super::calendars::hebrew(fixed)),
        22 => Some(super::calendars::persian(fixed)),
        20 => ymd_from_excel_serial(date_system, serial as f64),
        _ => Some(super::calendars::lunisolar(fixed, matches!(id, 14 | 18 | 19))),
    }
}

fn actual_gregorian_weekday(serial: i64, weekday: usize) -> Option<usize> {
    match serial {
        0 => Some(1),
        1..=59 => Some((weekday + 1) % 7),
        60 => None,
        _ => Some(weekday),
    }
}

fn saka_date((mut year, month, day): (i64, i64, i64)) -> (i64, i64, i64) {
    use crate::ported::date_kernels::{days_in_month, is_leap};

    let ordinal = (1..month).map(|m| days_in_month(year, m)).sum::<i64>() + day - 1;
    // March 21 in a leap year and March 22 otherwise are both day 81.
    let mut days = ordinal - 80;
    if days < 0 {
        year -= 1;
        days += 365 + i64::from(is_leap(year));
    }
    let first_month = 30 + i64::from(is_leap(year));
    let (month, day) = if days < first_month {
        (1, days + 1)
    } else if days < first_month + 5 * 31 {
        let remaining = days - first_month;
        (2 + remaining / 31, remaining % 31 + 1)
    } else {
        let remaining = days - first_month - 5 * 31;
        (7 + remaining / 30, remaining % 30 + 1)
    };
    (year - 78, month, day)
}

/// The LCIDs whose Saka calendar ([$-10xxxx]) writes the Devanagari names; the others Excel names
/// write the Latin ones (Excel 16.0.20625, r14 saka1: every one of the 579 tags Excel lists, as
/// [$-10xxxx]mmmm; no language rule covers them: Nepali in India is Devanagari, in Nepal Latin, and
/// five of the ten French sublocales are Devanagari).
const SAKA_DEVANAGARI: [u32; 32] = [
    0x0039, 0x0061, 0x0062, 0x0401, 0x0439, 0x0462, 0x0801, 0x0861, 0x09FF, 0x0C01, 0x1001, 0x1401,
    0x1801, 0x180C, 0x1C01, 0x1C0C, 0x2001, 0x200C, 0x2401, 0x2801, 0x280C, 0x2C01, 0x3001, 0x3401,
    0x340C, 0x3801, 0x3C01, 0x4001, 0xF801, 0xF839, 0xF861, 0xF862,
];

fn saka_uses_devanagari(lcid: u32) -> bool {
    SAKA_DEVANAGARI.binary_search(&lcid).is_ok()
}

/// LCIDs Excel names under a plain tag whose Taiwan and Saka calendars write the host's names, as
/// for an LCID it does not name (Excel 16.0.20625, r14 tw1 and saka1: all 579 tags Excel lists;
/// under the localized Gregorian calendar, r14 gr1, these two write Norwegian and only 0x0CEB the
/// host's, [`packed_designator_lcid`]).
const UNNAMED_IN_TAIWAN_AND_SAKA: [u32; 2] = [0x0014, 0xF814];

/// The LCID whose names and designators a packed calendar writes: its own row of the names table,
/// but 0x0CEB, named under a plain tag, writes the host's under every packed calendar (r14 gr1, tw1
/// and saka1: May pm, May and February for [$-10CEB], [$-40CEB] and [$-100CEB]). A neutral LCID writes
/// its own lists too: [$-10004] is 5月|五月|週日|星期日 as [$-0004] is, not 0x0404's 五月 (r14 zh1).
fn packed_designator_lcid(lcid: Option<u32>) -> Option<u32> {
    lcid.filter(|&lcid| lcid != 0x0CEB)
}

fn taiwan_era_year(year: i64) -> String {
    let mut digits = year.to_string();
    if digits.len() < 4 {
        digits.truncate(1);
        digits.insert(0, '0');
    }
    digits
}

fn japanese_era(year: i64, month: i64, day: i64) -> (i64, &'static str, &'static str, &'static str) {
    let (base, latin, short, long) = if (year, month, day) >= (2019, 5, 1) {
        (2018, "R", "令", "令和")
    } else if (year, month, day) >= (1989, 1, 8) {
        (1988, "H", "平", "平成")
    } else if (year, month, day) >= (1926, 12, 25) {
        (1925, "S", "昭", "昭和")
    } else if (year, month, day) >= (1912, 7, 30) {
        (1911, "T", "大", "大正")
    } else {
        (1867, "M", "明", "明治")
    };
    (year - base, latin, short, long)
}

/// Excel's tabular Hijri calendar uses this leap-year placement in its 30-year cycle.
fn hijri_date(ordinal: i64) -> (i64, i64, i64) {
    let days = ordinal - 227_014;
    let year_start = |year| 354 * (year - 1) + (11 * year + 4) / 30;
    let estimate = (30 * days + 10_646) / 10_631;
    let year = if year_start(estimate) > days {
        estimate - 1
    } else if year_start(estimate + 1) <= days {
        estimate + 1
    } else {
        estimate
    };
    let day_of_year = days - year_start(year);
    let month = (day_of_year * 2 / 59 + 1).min(12);
    let month_start = (59 * (month - 1) + 1) / 2;
    (year, month, day_of_year - month_start + 1)
}

fn tokenize_datetime_format(
    section: &str,
    profile: Option<&FormatProfile>,
    decimal: char,
    split_at: Option<usize>,
) -> DateTimeParts {
    let chars: Vec<char> = section.chars().collect();
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut index = 0;
    let mut in_quotes = false;
    let mut quoted_literal = String::new();
    let mut quoted_escape = false;
    let mut has_placeholder = false;
    let mut has_literal_digit = false;
    let mut clock = false;

    while index < chars.len() {
        let ch = chars[index];
        if ch == '"' {
            if in_quotes {
                literal.push_str(if quoted_escape {
                    &quoted_literal
                } else {
                    profile.map_or(quoted_literal.as_str(), |p| {
                        super::currency_literal(p, &quoted_literal)
                    })
                });
                quoted_escape = false;
                quoted_literal.clear();
            }
            in_quotes = !in_quotes;
            index += 1;
            continue;
        }
        if ch == '\\' {
            if let Some(next) = chars.get(index + 1) {
                if in_quotes {
                    quoted_literal.push(*next);
                    quoted_escape = true;
                } else {
                    literal.push(*next);
                }
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        if in_quotes {
            quoted_literal.push(ch);
            index += 1;
            continue;
        }

        // A padding or fill control consumes its following character.
        if matches!(ch, '_' | '*') && index + 1 < chars.len() {
            if ch == '_' {
                literal.push(' ');
            }
            index += 2;
            continue;
        }

        // A packed solar tag separates the format tokens on either side of it.
        let end = split_at.filter(|&position| position > index).unwrap_or(chars.len());
        let token_chars = &chars[..end];
        if let Some((kind, width, consumed)) = elapsed_token_at(token_chars, index) {
            push_literal(&mut parts, &mut literal);
            parts.push(DateTimePart::Token { kind, width, position: index });
            index += consumed;
            continue;
        }

        // A `:` makes a time of what follows (Excel 16.0.20729: TEXT(1.5, ":.0") is ":.0").
        clock |= ch == ':';
        // After any date token a point and zeros are fractional seconds, literals between them
        // or not (Excel 16.0.20625 en-ZA: TEXT(1234.5678, "b.0") is 46.9, TEXT(0.004, "Y,.0") is
        // 00,.6, TEXT(0.004, "d.0") is 0.6).
        if (ch == '.' || ch == decimal)
            && token_chars.get(index + 1) == Some(&'0')
            && (clock || parts.iter().any(|part| matches!(part, DateTimePart::Token { .. })))
        {
            push_literal(&mut parts, &mut literal);
            let width = token_chars[index + 1..].iter().take_while(|c| **c == '0').count();
            parts.push(DateTimePart::Token {
                kind: DateTimeTokenKind::SubSecond,
                width,
                position: index,
            });
            index += 1 + width;
            continue;
        }

        let remaining: String = token_chars[index..].iter().take(5).collect();
        if remaining.eq_ignore_ascii_case("am/pm") {
            push_literal(&mut parts, &mut literal);
            let kind = if remaining == "am/pm" {
                DateTimeTokenKind::AmPmLower
            } else {
                DateTimeTokenKind::AmPmUpper
            };
            parts.push(DateTimePart::Token { kind, width: 5, position: index });
            index += 5;
            continue;
        }

        // aaa writes the short weekday name and aaaa (or longer) the long one, in one letter case
        // only; aa, a and mixed-case runs are literal (Excel 16.0.20527, dc-zsn.4, fn5 2026-11-16).
        if matches!(ch, 'a' | 'A') {
            let run = token_chars[index..].iter().take_while(|&&c| c == ch).count();
            if run >= 3 {
                push_literal(&mut parts, &mut literal);
                parts.push(DateTimePart::Token {
                    kind: DateTimeTokenKind::Day,
                    width: run.min(4),
                    position: index,
                });
                index += run;
                continue;
            }
        }

        let lower = ch.to_ascii_lowercase();
        let thai = super::thai_letters::field(ch);
        has_placeholder |= matches!(ch, '0' | '#' | '?');
        has_literal_digit |= matches!(ch, '1'..='9');
        let kind = match thai.unwrap_or(lower) {
            'y' => Some(DateTimeTokenKind::Year),
            'm' => Some(DateTimeTokenKind::Month),
            super::region_codes::MONTH => Some(DateTimeTokenKind::MonthAlone),
            super::region_codes::MINUTE => Some(DateTimeTokenKind::Minute),
            'd' => Some(DateTimeTokenKind::Day),
            'h' => Some(DateTimeTokenKind::Hour),
            's' => Some(DateTimeTokenKind::Second),
            'g' => Some(DateTimeTokenKind::Era),
            // `E+` and `E-` are an exponent; a lowercase `e` is the era year whatever follows
            // (Excel 16.0.20625 en-ZA: TEXT(0, " e-") is " 1900-").
            'e' if ch == 'E' && matches!(token_chars.get(index + 1), Some('+' | '-')) => None,
            'e' if ch == 'E' => Some(DateTimeTokenKind::UpperExponent),
            'e' => Some(DateTimeTokenKind::EraYear),
            'b' if ch != 'B' => Some(DateTimeTokenKind::BuddhistYear),
            'b' => Some(DateTimeTokenKind::InvalidCalendar),
            _ => None,
        };

        if let Some(kind) = kind {
            let width = token_chars[index..]
                .iter()
                .take_while(|candidate| candidate.to_ascii_lowercase() == lower)
                .count();
            // Mixed e/E runs are invalid in untagged host formats too.
            // Tagged Japanese rendering keeps its prior case-insensitive width.
            let kind = if lower == 'e'
                && token_chars[index..index + width].contains(&'E')
                && (width > 1 || !matches!(token_chars.get(index + width), Some('+' | '-')))
            {
                DateTimeTokenKind::UpperExponent
            } else {
                kind
            };
            push_literal(&mut parts, &mut literal);
            let shown = if thai.is_some() { width.min(4) } else { width };
            parts.push(DateTimePart::Token { kind, width: shown, position: index });
            index += width;
        } else {
            let atom = ch.to_string();
            literal.push_str(profile.map_or(atom.as_str(), |p| super::currency_literal(p, &atom)));
            index += 1;
        }
    }

    // Preserve the previous treatment of an unfinished quote.
    literal.push_str(&quoted_literal);
    push_literal(&mut parts, &mut literal);
    DateTimeParts { parts, has_placeholder, has_literal_digit }
}

fn elapsed_token_at(chars: &[char], index: usize) -> Option<(DateTimeTokenKind, usize, usize)> {
    if chars.get(index) != Some(&'[') {
        return None;
    }
    let close = chars[index + 1..].iter().position(|ch| *ch == ']')? + index + 1;
    let token: String = chars[index + 1..close].iter().collect();
    let lower = token.to_ascii_lowercase();
    if super::thai_letters::is_elapsed(&token) {
        return Some((DateTimeTokenKind::ElapsedHour, close - index - 1, close - index + 1));
    }
    if lower.is_empty() || !lower.chars().all(|ch| matches!(ch, 'h' | 'm' | 's')) {
        return None;
    }
    let first = lower.chars().next()?;
    if !lower.chars().all(|ch| ch == first) {
        return None;
    }
    let kind = match first {
        'h' => DateTimeTokenKind::ElapsedHour,
        'm' => DateTimeTokenKind::ElapsedMinute,
        's' => DateTimeTokenKind::ElapsedSecond,
        _ => return None,
    };
    Some((kind, lower.len(), close - index + 1))
}

/// Which `m` and `mm` are minutes, read left to right: an hour makes the next one a minute; a second
/// or a fraction of a second makes the one just before it a minute (the token before it, whatever
/// literals stand between) or, when the token before it is no `m`, the next one. Date tokens and
/// AM/PM leave that waiting, and three or more `m` are always the month, which takes nothing (Excel
/// 16.0.20625, 2026-12-18, sweep280 text/r9 mletter*.txt, kept as functions-text-minute-or-month:
/// "h d m" and "h AM/PM m" write minutes, "m h" and "m AM/PM" the month, "m d s" the month, "s d m"
/// minutes, "h m s m" and "hh:mm:ss m" a month last, "h mmm m" Dec and minutes, "h:mmm:ss" 21:Dec:00;
/// TEXT(0.004,"m.0") is 5.6 and "yyyy.0 mm" 1900.6 05).
fn classify_minute_tokens(parts: &mut [DateTimePart]) {
    use DateTimeTokenKind::*;
    let short_m = |part: &DateTimePart| matches!(part, DateTimePart::Token { kind: Month | Minute, width, .. } if *width <= 2);
    let mut waiting = false;
    let mut previous: Option<usize> = None;
    for at in 0..parts.len() {
        let DateTimePart::Token { kind, width, .. } = parts[at] else {
            continue;
        };
        match kind {
            Hour => waiting = true,
            Second | SubSecond => match previous.filter(|&before| short_m(&parts[before])) {
                Some(before) => {
                    if let DateTimePart::Token { kind, .. } = &mut parts[before] {
                        *kind = Minute;
                    }
                }
                None => waiting = true,
            },
            Month if width <= 2 && waiting => {
                if let DateTimePart::Token { kind, .. } = &mut parts[at] {
                    *kind = Minute;
                }
                waiting = false;
            }
            // A letter that is the minute alone is the one the hour waits for: in "h:\u{e19}:m" the m is the month.
            Minute => waiting = false,
            _ => {}
        }
        previous = Some(at);
    }
}

fn token_kind(part: &DateTimePart) -> Option<DateTimeTokenKind> {
    match part {
        DateTimePart::Token { kind, .. } => Some(*kind),
        DateTimePart::Literal(_) => None,
    }
}

fn push_literal(parts: &mut Vec<DateTimePart>, literal: &mut String) {
    if !literal.is_empty() {
        parts.push(DateTimePart::Literal(std::mem::take(literal)));
    }
}

fn render_datetime_literal(profile: &FormatProfile, text: &str) -> String {
    text.replace('/', profile.date_separator)
        .replace(':', profile.time_separator)
        .replace(super::region_codes::SLASH, "/")
}

fn format_elapsed(value: f64, magnitude: i64, width: usize, units_per_day: f64) -> super::Rendered {
    let scaled = value.abs() * units_per_day;
    let magnitude = if scaled >= 1e15 {
        // Large elapsed fields use the 15-digit number conversion.
        if !scaled.is_finite() {
            return Err(super::Failure::Value);
        }
        super::digits(scaled, 0).0
    } else {
        magnitude.unsigned_abs().to_string()
    };
    Ok(format!("{magnitude:0>width$}"))
}

#[derive(Debug, Clone, Copy)]
struct TimeParts {
    hour: i64,
    minute: i64,
    second: i64,
    elapsed_hours: i64,
    elapsed_minutes: i64,
    elapsed_seconds: i64,
    /// The `places` decimal places of the seconds.
    subsecond: i64,
    last_component: f64,
}

impl TimeParts {
    /// The time of day of a serial rounded to `places` decimal places of a second.
    fn from_serial(value: f64, places: u32) -> Self {
        let unit = 10i64.pow(places);
        let units_per_day = 86_400 * unit;
        // Add half a display unit in serial days before splitting the
        // date. Each successive time component is stored in binary64.
        let rounded = value + 0.5 / units_per_day as f64;
        let days = rounded.floor();
        let hours = (rounded - days) * 24.0;
        let minutes = hours.fract() * 60.0;
        let seconds = minutes.fract() * 60.0;
        let ticks = seconds.fract() * unit as f64;
        let whole_seconds = (hours as i64) * 3_600 + (minutes as i64) * 60 + seconds as i64;
        let time_units = whole_seconds * unit + ticks as i64;
        let total_units = (days as i64).saturating_mul(units_per_day).saturating_add(time_units);
        let total_seconds = total_units.div_euclid(unit);
        let seconds_in_day = total_seconds.rem_euclid(86_400);
        Self {
            hour: seconds_in_day / 3_600,
            minute: (seconds_in_day % 3_600) / 60,
            second: seconds_in_day % 60,
            elapsed_hours: total_seconds / 3_600,
            elapsed_minutes: total_seconds / 60,
            elapsed_seconds: total_seconds,
            subsecond: total_units.rem_euclid(unit),
            last_component: if places == 0 { seconds } else { ticks },
        }
    }
}
