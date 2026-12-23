//! Month and weekday names by locale, ported from OxFml (crates/oxfml_core/src/format/locale_tables.rs at 15daac5).

use crate::locale::{FormatProfile, LocaleId};

/// Excel 16.0.20625.20142 month names after `mmm` under `B2[$-0c....]`.
pub(super) const ARABIC_FRENCH_B2_MONTHS: [&str; 12] = [
    "جانفييه", "فيفرييه", "مارس", "أفريل", "مي", "جوان", "جوييه", "أوت", "سبتمبر", "اكتوبر", "نوفمبر", "ديسمبر",
];

/// Excel 16.0.20625.20142 names for packed Saka calendar ID 10.
pub(super) fn saka_month_name(index: usize, devanagari: bool) -> &'static str {
    const LATIN: [&str; 12] = [
        "Chaitra", "Vaisakha", "Jyaistha", "Asadha", "Sravana", "Bhadra", "Asvina",
        "Karthika", "Agrahayana", "Pausa", "Magha", "Phalguna",
    ];
    const DEVANAGARI: [&str; 12] = [
        "चैत्र", "वैशाख", "ज्येष्ट", "आषाढ़", "श्रावण", "भाद्र", "आश्वीन", "क़ार्तीक", "अग्रहायन", "पौसा", "माघ", "फल्गुण",
    ];
    if devanagari { DEVANAGARI[index] } else { LATIN[index] }
}

pub(super) fn saka_weekday_name(index: usize, short: bool, devanagari: bool) -> &'static str {
    const LATIN: [&str; 7] = ["Ravivara", "Somavara", "Mangalvara", "Budhavara", "Guruvara", "Sukravara", "Sanivara"];
    const LATIN_SHORT: [&str; 7] = ["Ravi", "Som", "Mangal", "Budh", "Guru", "Sukra", "Sani"];
    const DEVANAGARI: [&str; 7] = ["रविवार", "सोमवार", "मंगलवार", "बुधवार", "गुरुवार", "शुक्रवार", "शनिवार"];
    if devanagari { DEVANAGARI[index] } else if short { LATIN_SHORT[index] } else { LATIN[index] }
}

#[derive(Clone, Copy)]
struct LocaleNames {
    months_short: [&'static str; 12],
    months_long: [&'static str; 12],
    weekdays_short: [&'static str; 7],
    weekdays_long: [&'static str; 7],
}

/// Which list of names a tagged format reads (in the order of format/tagged_names.rs).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    MonthsLong = 0,
    MonthsShort = 1,
    WeekdaysLong = 2,
    WeekdaysShort = 3,
}

pub(super) struct HijriNames {
    pub(super) months: [&'static str; 12],
    pub(super) weekdays: [&'static str; 7],
}

// Excel 16.0.20625.20142. B2 uses Arabic abbreviations for months even
// when a following locale tag supplies a different list of long names.
pub(super) const HIJRI_ARABIC: HijriNames = HijriNames {
    months: [
        "محرم", "صفر", "ربيع\u{a0}الأول", "ربيع\u{a0}الثاني", "جمادى\u{a0}الأولى", "جمادى\u{a0}الثانية",
        "رجب", "شعبان", "رمضان", "شوال", "ذو\u{a0}القعدة", "ذو\u{a0}الحجة",
    ],
    weekdays: ["الأحد", "الإثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت"],
};

pub(super) fn packed_hijri_name(lcid: Option<u16>, field: Field, index: usize, um_al_qura: bool) -> &'static str {
    use super::tagged_hijri_names::{BY_LCID, FALLBACK, LISTS, UM_AL_QURA_BY_LCID};
    let lcid = lcid.unwrap_or(0);
    if um_al_qura && let Ok(position) = UM_AL_QURA_BY_LCID.binary_search_by_key(&lcid, |&(id, _)| id) {
        let lists = UM_AL_QURA_BY_LCID[position].1;
        return LISTS[usize::from(lists[field as usize])][index];
    }
    let lists = BY_LCID
        .binary_search_by_key(&lcid, |&(id, _)| id)
        .map_or(FALLBACK, |position| BY_LCID[position].1);
    LISTS[usize::from(lists[field as usize])][index]
}

/// The lists packed calendar `calendar` writes under a tag's LCID (format/tagged_calendar_names.rs). An
/// LCID the system knows writes the calendar's names (most often its common lists); an LCID it does not
/// know writes what LCID 0 writes, the host's. The table holds every LCID known to the Excel asked:
/// each LCID up to 0x7FFF whose language is 0 to 0xFF, and 240 above, was asked under calendar 8
/// (sweep280 text/r11 nm, and text/r13 va1 and va2 the 15,023 nm left: 15,011 wrote LCID 0's names;
/// the 12 that did not, and en-ZA, en-NZ, en-SG, en-TT, are in the table from text/r13 cal1 and
/// cal2), and 31 under 8, 0E and 16 (text/r13 un1).
/// The default-locale numbers: 0x0400 and 0x0C00 write the user locale's names (en-ZA where asked),
/// 0x0800 the system locale's (en-US); 0x1000 and 0x1400 write LCID 0's.
fn packed_calendar_lists(calendar: u8, lcid: Option<u32>) -> [u16; 4] {
    use super::tagged_calendar_names::{CALENDARS, KNOWN};
    let lcid = lcid.and_then(|lcid| u16::try_from(lcid).ok()).filter(|lcid| KNOWN.binary_search(lcid).is_ok()).unwrap_or(0);
    let (_, common, others) = CALENDARS.iter().find(|&&(id, _, _)| id == calendar).expect("a packed calendar with its own names");
    others.binary_search_by_key(&lcid, |&(id, _)| id).map_or(*common, |at| others[at].1)
}

/// A month name of a packed calendar with its own names, or its first letter (`letter`, mmmmm).
///
/// Where Excel writes the host's names, they are those of the month's number, a later month being
/// December, or (LCID 0's lists) nothing for month 13. Excel's answer past the month list is not a
/// calendar value; refused (not modelled).
///
/// Excel's own lists name a month past their end (lunisolar month 14) as their last month (m14:
/// 十二月, 섣달). The Hebrew lists hold the 13 months of a leap year and then Adar: a common year has
/// no Adar I, and its later months are the leap year's; a Hebrew year has the months of the year it
/// repeats, and from some years Excel writes #VALUE! for them (format/calendars.rs). The Hebrew
/// lists have no one-letter form: mmmmm writes the whole name there, the first letter elsewhere
/// (text/r13 hl1: J, O under the host's names, Tishrei, אדר א under the lists).
pub(super) fn packed_calendar_month(
    profile: &FormatProfile,
    calendar: u8,
    lcid: Option<u32>,
    field: Field,
    letter: bool,
    year: i64,
    month: i64,
) -> Result<String, super::Failure> {
    use super::Failure::{NotModelled, Value};
    use super::calendars::{hebrew_leap_year, hebrew_month_named, hebrew_source_year};
    use super::tagged_calendar_names::{HOST, HOST_WITHOUT_THIRTEENTH, LISTS};
    let hebrew = calendar == 8;
    let first_letter = |name: String| if letter { name.chars().take(1).collect() } else { name };
    let host = |month| first_letter(month_name(profile, month, field == Field::MonthsShort, true, None));
    match packed_calendar_lists(calendar, lcid)[field as usize] {
        HOST => Ok(host(month.min(12))),
        HOST_WITHOUT_THIRTEENTH => match month {
            ..=12 => Ok(host(month)),
            13 if !letter => Ok(String::new()),
            _ => Err(NotModelled),
        },
        _ if hebrew && !hebrew_month_named(year, lcid.is_some_and(|lcid| lcid & 0x3ff == 0x0d)) => Err(Value),
        list => {
            let names = LISTS[usize::from(list)];
            let index = if hebrew && !hebrew_leap_year(hebrew_source_year(year)) && month >= 6 {
                if month == 6 { 13 } else { month as usize }
            } else {
                month as usize - 1
            };
            let name = names[index.min(names.len() - 1)].to_owned();
            Ok(if hebrew { name } else { first_letter(name) })
        }
    }
}

/// A weekday name (Sunday first) of a packed calendar with its own names.
pub(super) fn packed_calendar_weekday(profile: &FormatProfile, calendar: u8, lcid: Option<u32>, field: Field, weekday: usize) -> String {
    use super::tagged_calendar_names::{HOST, HOST_WITHOUT_THIRTEENTH, LISTS};
    match packed_calendar_lists(calendar, lcid)[field as usize] {
        HOST | HOST_WITHOUT_THIRTEENTH => weekday_name(profile, weekday, field == Field::WeekdaysShort, true, None),
        list => LISTS[usize::from(list)][weekday].to_owned(),
    }
}

/// Where a name-only locale's names stand among the keys of the tagged names: past every LCID.
const OWN_KEY: u32 = 0x1_0000;

/// The key of the names a locale tag that is a name writes (`[$-de]`, `[$-zh-Hans]`, any case): the
/// LCID whose lists it writes, or its own row when they are no LCID's; `None` when it is no name
/// Excel writes names for (format/tagged_names.rs, BY_TAG and OWN).
pub(crate) fn named_locale(tag: &str) -> Option<u32> {
    use super::tagged_names::{BY_TAG, OWN};
    BY_TAG
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(tag))
        .map(|&(_, lcid)| u32::from(lcid))
        .or_else(|| {
            let at = OWN.iter().position(|(name, _, _)| name.eq_ignore_ascii_case(tag))?;
            Some(OWN_KEY + at as u32)
        })
}

/// The lists and designators of a names key, or `None` when the host's are written (a locale
/// Excel does not name).
fn tagged_entry(key: Option<u32>) -> Option<(&'static [u16; 4], &'static [&'static str; 2])> {
    use super::tagged_names::{BY_LCID, OWN};
    let key = key?;
    if let Some(at) = key.checked_sub(OWN_KEY) {
        let (_, lists, designators) = OWN.get(at as usize)?;
        return Some((lists, designators));
    }
    let at = BY_LCID.binary_search_by_key(&key, |&(lcid, _, _)| u32::from(lcid)).ok()?;
    Some((&BY_LCID[at].1, &BY_LCID[at].2))
}

/// The names Excel writes under a locale tag with this key (format/tagged_names.rs), or `None` when
/// it writes the host's.
fn tagged_names(key: Option<u32>, field: Field) -> Option<&'static [&'static str]> {
    let (lists, _) = tagged_entry(key)?;
    Some(super::tagged_names::LISTS[usize::from(lists[field as usize])])
}

/// The AM or PM designator Excel writes under a locale tag with this key, or `None` when it writes
/// the host's.
pub(crate) fn tagged_designator(key: Option<u32>, am: bool) -> Option<&'static str> {
    let (_, designators) = tagged_entry(key)?;
    Some(designators[usize::from(!am)])
}

pub(crate) fn month_name(
    profile: &FormatProfile,
    month: i64,
    abbreviated: bool,
    tagged: bool,
    lcid: Option<u32>,
) -> String {
    let Ok(index) = usize::try_from(month - 1) else {
        return String::new();
    };
    let field = if abbreviated { Field::MonthsShort } else { Field::MonthsLong };
    if let Some(names) = tagged_names(lcid, field).or_else(|| host_tagged_names(profile, tagged, field)) {
        return names.get(index).copied().unwrap_or("").to_owned();
    }
    let names = locale_names(profile.id);
    let name = if abbreviated {
        names.months_short.get(index).copied().unwrap_or("")
    } else {
        names.months_long.get(index).copied().unwrap_or("")
    };
    name.to_owned()
}

/// Whether a names key writes the same names as another (format/tagged_names.rs): a packed calendar with
/// names of its own language writes them where the tag's names are that language's (r16 c3, c5).
pub(super) fn same_names(key: Option<u32>, other: u32) -> bool {
    tagged_entry(key).zip(tagged_entry(Some(other))).is_some_and(|((lists, _), (others, _))| lists == others)
}

/// Whether a tag's era fields (e, g) write the Japanese era: under a names key of the Japanese language
/// that Excel names, 0x0011, 0x0411 and 0xF811 ([$-F411] and [$-FC11] read 0x0411's), and not under
/// 0x0811, 0x0C11, 0x7C11 or 0x1011, whose names are the host's, nor under the Asian pseudo-locale with
/// Japanese names (0x05FE): r16 era1, e1 (every tag Excel lists).
pub(crate) fn writes_japanese_era(key: Option<u32>) -> bool {
    key.is_some_and(|key| key & 0x3ff == 0x11) && tagged_entry(key).is_some()
}

/// The languages whose tags of the sublanguages 0x3D to 0x3F write their long months from Windows even
/// without a calendar: Russian, Ukrainian, Belarusian, Lithuanian, Tatar, Odia, Kannada and Uyghur. Under
/// [$-F419], [$-F819] and [$-FC19] March is март, Марта and марта, as under [$-1F419], [$-1F819] and
/// [$-1FC19]; every other language writes its own list there, unchanged (Excel 16.0.20625, 2026-12-20,
/// sweep280 text/r16 w1 to w5: the twelve long months of each sublanguage of 140 languages, plain and under
/// the localized Gregorian calendar).
const PLAIN_FROM_WINDOWS: [u16; 8] = [0x19, 0x22, 0x23, 0x27, 0x44, 0x48, 0x4b, 0x80];

/// The languages whose long months the sublanguages 0x3D and 0x3E leave as they are under the localized
/// Gregorian calendar: Arabic, Thai, Persian, Pashto and Dari, and Divehi under 0x3D only ([$-1F465]
/// ޖަނަވަރީ, [$-1F865] ݶަނަވަރީ). The Middle East French names change under them too ([$-9F801] Mars; r16
/// w1 to w5, c9).
const KEPT_UNDER_3D: [u16; 6] = [0x01, 0x1e, 0x29, 0x63, 0x8c, 0x65];
const KEPT_UNDER_3E: [u16; 5] = [0x01, 0x1e, 0x29, 0x63, 0x8c];

/// The long month name (January first) a locale number of the sublanguage 0x3D, 0x3E or 0x3F (`[$-F4xx]`,
/// `[$-F8xx]`, `[$-FCxx]`) writes where Excel reads it from Windows: under the localized Gregorian calendar,
/// and without a calendar or after B1 (`plain`) in the languages of [`PLAIN_FROM_WINDOWS`] (r16 hb1:
/// "B1[$-F422]mmmm" Ѣравень, "B1[$-FC19]mmmm" мая). 0x3D writes the names key's
/// own list with its first UTF-16 unit plus 0x20 ([$-1F407] märz, [$-1F411] S月), 0x3E Windows' list
/// (format/windows_months.rs, else the key's own) with its first unit less 0x20 ([$-1F807] -ärz, [$-1F815]
/// Marca, [$-1F804] ䷩月), 0x3F Windows' list as it is ([$-1FC15] marca). `None` for another sublanguage, a
/// key without its own names (the host's are written unchanged: [$-1F87B] March) or a plain tag of another
/// language (r16 gm1, gm2, w1 to w5, gc1: 703 tags of twelve months, and the field in nine contexts).
pub(super) fn windows_long_month(sublanguage: Option<u16>, key: Option<u32>, month: i64, plain: bool) -> Option<Result<String, super::Failure>> {
    use super::windows_months::{BY_KEY, LISTS, PLAIN_BY_KEY};
    let sublanguage = sublanguage.filter(|sublanguage| (0x3d..=0x3f).contains(sublanguage))?;
    let (lists, _) = tagged_entry(key)?;
    let key = u16::try_from(key?).ok()?;
    let language = key & 0x3ff;
    if plain && !PLAIN_FROM_WINDOWS.contains(&language) {
        return None;
    }
    let index = usize::try_from(month - 1).ok()?;
    let own = super::tagged_names::LISTS[usize::from(lists[Field::MonthsLong as usize])];
    let windows = |table: &[(u16, u16)]| table.binary_search_by_key(&key, |&(key, _)| key).ok().map(|at| &LISTS[usize::from(table[at].1)][..]);
    let windows = plain.then(|| windows(&PLAIN_BY_KEY)).flatten().or_else(|| windows(&BY_KEY)).unwrap_or(own);
    let (names, change) = match sublanguage {
        0x3d => (own, if KEPT_UNDER_3D.contains(&language) { 0 } else { 0x20 }),
        0x3e => (windows, if KEPT_UNDER_3E.contains(&language) { 0 } else { -0x20 }),
        _ => (windows, 0),
    };
    Some(names.get(index).map_or(Ok(String::new()), |name| first_unit_changed(name, change)))
}

/// The Middle East French long month name under a locale number's sublanguage: plus 0x20 on its first UTF-16
/// unit under 0x3D and less 0x20 under 0x3E, whatever the language, as Excel names it or not ([$-9F502] and
/// [$-9F7FF] write U+008D ars, [$-9F87B] and [$-9FB00] Mars, [$-9FC07] mars; r16 sh1, c9).
pub(super) fn french_long_month(name: &str, sublanguage: Option<u16>) -> Result<String, super::Failure> {
    first_unit_changed(name, match sublanguage {
        Some(0x3d) => 0x20,
        Some(0x3e) => -0x20,
        _ => 0,
    })
}

/// A name with `change` added to its first UTF-16 unit, whatever the character becomes (M less 0x20 is the
/// hyphen, 5 the control character U+0015, [ plus 0x20 the brace). A first unit that would become a
/// surrogate or leave the BMP, or a first character past it, is not modelled: no name asked has one.
fn first_unit_changed(name: &str, change: i32) -> Result<String, super::Failure> {
    let mut chars = name.chars();
    let Some(first) = chars.next().filter(|_| change != 0) else {
        return Ok(name.to_owned());
    };
    let unit = u32::from(first);
    let changed = (unit <= 0xffff)
        .then(|| unit.checked_add_signed(change))
        .flatten()
        .filter(|&unit| unit <= 0xffff)
        .and_then(char::from_u32)
        .ok_or(super::Failure::NotModelled)?;
    Ok(std::iter::once(changed).chain(chars).collect())
}

/// The names a locale tag writes when Excel writes no names for its locale: the host's, as Excel's
/// own lists for the host's locale give them (format/tagged_names.rs), not the host's ordinary
/// names. Fn1 and fn3 measured it under German, Japanese and Russian hosts: Mrz for March (not
/// Mär), 1 to 12 for mmm (not 1月) and Январь, янв (not январь, янв.), each the table's list for
/// 0x0407, 0x0411 and 0x0419; under en-ZA the table's lists are the host's.
fn host_tagged_names(profile: &FormatProfile, tagged: bool, field: Field) -> Option<&'static [&'static str]> {
    tagged.then(|| tagged_names(profile.id.excel_lcid().map(u32::from), field)).flatten()
}

pub(crate) fn weekday_name(
    profile: &FormatProfile,
    index: usize,
    abbreviated: bool,
    tagged: bool,
    lcid: Option<u32>,
) -> String {
    let field = if abbreviated { Field::WeekdaysShort } else { Field::WeekdaysLong };
    if let Some(names) = tagged_names(lcid, field).or_else(|| host_tagged_names(profile, tagged, field)) {
        return names.get(index).copied().unwrap_or("").to_owned();
    }
    let names = locale_names(profile.id);
    let name = if abbreviated {
        names.weekdays_short.get(index).copied().unwrap_or("")
    } else {
        names.weekdays_long.get(index).copied().unwrap_or("")
    };
    name.to_owned()
}

/// The region's month names, as a typed date has them.
pub(crate) fn region_months(id: LocaleId) -> &'static [&'static str; 12] {
    &locale_names(id).months_long
}

fn locale_names(id: LocaleId) -> &'static LocaleNames {
    match id {
        LocaleId::EnUs => &EN_US,
        LocaleId::EnGb => &EN_GB,
        LocaleId::EnIe => &EN_IE,
        LocaleId::EnAu => &EN_AU,
        LocaleId::EnNz => &EN_NZ,
        LocaleId::EnZa => &EN_ZA,
        LocaleId::EnIn => &EN_IN,
        LocaleId::EnCa => &EN_CA,
        LocaleId::EnPh => &EN_PH,
        LocaleId::DeDe => &DE_DE,
        LocaleId::RuRu => &RU_RU,
        LocaleId::FiFi => &FI_FI,
        LocaleId::EtEe => &ET_EE,
        LocaleId::LvLv => &LV_LV,
        LocaleId::LtLt => &LT_LT,
        LocaleId::SkSk => &SK_SK,
        LocaleId::CsCz => &CS_CZ,
        LocaleId::NbNo => &NB_NO,
        LocaleId::NnNo => &NN_NO,
        LocaleId::FrFr => &FR_FR,
        LocaleId::EsEs => &ES_ES,
        LocaleId::PtPt => &PT_PT,
        LocaleId::ItIt => &IT_IT,
        LocaleId::NlNl => &NL_NL,
        LocaleId::PlPl => &PL_PL,
        LocaleId::PtBr => &PT_BR,
        LocaleId::JaJp => &JA_JP,
        LocaleId::KoKr => &KO_KR,
        LocaleId::ZhCn => &ZH_CN,
        LocaleId::HuHu => &HU_HU,
        LocaleId::CurrentExcelHost => &EN_US,
    }
}

const EN_US: LocaleNames = LocaleNames {
    months_short: [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ],
    months_long: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    weekdays_short: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    weekdays_long: [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ],
};

const EN_GB: LocaleNames = LocaleNames {
    months_short: [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec",
    ],
    ..EN_US
};

const EN_IE: LocaleNames = LocaleNames { ..EN_GB };

const EN_AU: LocaleNames = LocaleNames {
    months_short: [
        "Jan", "Feb", "Mar", "Apr", "May", "June", "July", "Aug", "Sept", "Oct", "Nov", "Dec",
    ],
    ..EN_US
};

const EN_NZ: LocaleNames = LocaleNames { ..EN_GB };
const EN_ZA: LocaleNames = LocaleNames { ..EN_GB };
const EN_IN: LocaleNames = LocaleNames { ..EN_GB };

const EN_CA: LocaleNames = LocaleNames {
    months_short: EN_US.months_short,
    ..EN_US
};

const EN_PH: LocaleNames = LocaleNames { ..EN_US };

const DE_DE: LocaleNames = LocaleNames {
    months_short: [
        "Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez",
    ],
    months_long: [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ],
    weekdays_short: ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"],
    weekdays_long: [
        "Sonntag",
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
    ],
};

const RU_RU: LocaleNames = LocaleNames {
    months_short: [
        "янв.",
        "февр.",
        "март",
        "апр.",
        "май",
        "июнь",
        "июль",
        "авг.",
        "сент.",
        "окт.",
        "нояб.",
        "дек.",
    ],
    months_long: [
        "январь",
        "февраль",
        "март",
        "апрель",
        "май",
        "июнь",
        "июль",
        "август",
        "сентябрь",
        "октябрь",
        "ноябрь",
        "декабрь",
    ],
    weekdays_short: ["вс", "пн", "вт", "ср", "чт", "пт", "сб"],
    weekdays_long: [
        "воскресенье",
        "понедельник",
        "вторник",
        "среда",
        "четверг",
        "пятница",
        "суббота",
    ],
};

const FI_FI: LocaleNames = LocaleNames {
    months_short: [
        "tammi", "helmi", "maalis", "huhti", "touko", "kesä", "heinä", "elo", "syys", "loka",
        "marras", "joulu",
    ],
    months_long: [
        "tammikuu",
        "helmikuu",
        "maaliskuu",
        "huhtikuu",
        "toukokuu",
        "kesäkuu",
        "heinäkuu",
        "elokuu",
        "syyskuu",
        "lokakuu",
        "marraskuu",
        "joulukuu",
    ],
    weekdays_short: ["su", "ma", "ti", "ke", "to", "pe", "la"],
    weekdays_long: [
        "sunnuntai",
        "maanantai",
        "tiistai",
        "keskiviikko",
        "torstai",
        "perjantai",
        "lauantai",
    ],
};

const ET_EE: LocaleNames = LocaleNames {
    months_short: [
        "jaanuar",
        "veebruar",
        "märts",
        "aprill",
        "mai",
        "juuni",
        "juuli",
        "august",
        "september",
        "oktoober",
        "november",
        "detsember",
    ],
    months_long: [
        "jaanuar",
        "veebruar",
        "märts",
        "aprill",
        "mai",
        "juuni",
        "juuli",
        "august",
        "september",
        "oktoober",
        "november",
        "detsember",
    ],
    weekdays_short: ["P", "E", "T", "K", "N", "R", "L"],
    weekdays_long: [
        "pühapäev",
        "esmaspäev",
        "teisipäev",
        "kolmapäev",
        "neljapäev",
        "reede",
        "laupäev",
    ],
};

const LV_LV: LocaleNames = LocaleNames {
    months_short: [
        "janv.", "febr.", "marts", "apr.", "maijs", "jūn.", "jūl.", "aug.", "sept.", "okt.",
        "nov.", "dec.",
    ],
    months_long: [
        "janvāris",
        "februāris",
        "marts",
        "aprīlis",
        "maijs",
        "jūnijs",
        "jūlijs",
        "augusts",
        "septembris",
        "oktobris",
        "novembris",
        "decembris",
    ],
    weekdays_short: [
        "Svētd.", "Pirmd.", "Otrd.", "Trešd.", "Ceturtd.", "Piektd.", "Sestd.",
    ],
    weekdays_long: [
        "Svētdiena",
        "Pirmdiena",
        "Otrdiena",
        "Trešdiena",
        "Ceturtdiena",
        "Piektdiena",
        "Sestdiena",
    ],
};

const LT_LT: LocaleNames = LocaleNames {
    months_short: [
        "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12",
    ],
    months_long: [
        "sausis",
        "vasaris",
        "kovas",
        "balandis",
        "gegužė",
        "birželis",
        "liepa",
        "rugpjūtis",
        "rugsėjis",
        "spalis",
        "lapkritis",
        "gruodis",
    ],
    weekdays_short: ["sk", "pr", "an", "tr", "kt", "pn", "št"],
    weekdays_long: [
        "sekmadienis",
        "pirmadienis",
        "antradienis",
        "trečiadienis",
        "ketvirtadienis",
        "penktadienis",
        "šeštadienis",
    ],
};

const SK_SK: LocaleNames = LocaleNames {
    months_short: [
        "jan", "feb", "mar", "apr", "máj", "jún", "júl", "aug", "sep", "okt", "nov", "dec",
    ],
    months_long: [
        "január",
        "február",
        "marec",
        "apríl",
        "máj",
        "jún",
        "júl",
        "august",
        "september",
        "október",
        "november",
        "december",
    ],
    weekdays_short: ["ne", "po", "ut", "st", "št", "pi", "so"],
    weekdays_long: [
        "nedeľa", "pondelok", "utorok", "streda", "štvrtok", "piatok", "sobota",
    ],
};

const CS_CZ: LocaleNames = LocaleNames {
    months_short: [
        "led", "úno", "bře", "dub", "kvě", "čvn", "čvc", "srp", "zář", "říj", "lis", "pro",
    ],
    months_long: [
        "leden",
        "únor",
        "březen",
        "duben",
        "květen",
        "červen",
        "červenec",
        "srpen",
        "září",
        "říjen",
        "listopad",
        "prosinec",
    ],
    weekdays_short: ["ne", "po", "út", "st", "čt", "pá", "so"],
    weekdays_long: [
        "neděle",
        "pondělí",
        "úterý",
        "středa",
        "čtvrtek",
        "pátek",
        "sobota",
    ],
};

const NB_NO: LocaleNames = LocaleNames {
    months_short: [
        "jan", "feb", "mar", "apr", "mai", "jun", "jul", "aug", "sep", "okt", "nov", "des",
    ],
    months_long: [
        "januar",
        "februar",
        "mars",
        "april",
        "mai",
        "juni",
        "juli",
        "august",
        "september",
        "oktober",
        "november",
        "desember",
    ],
    weekdays_short: ["søn.", "man.", "tir.", "ons.", "tor.", "fre.", "lør."],
    weekdays_long: [
        "søndag", "mandag", "tirsdag", "onsdag", "torsdag", "fredag", "lørdag",
    ],
};

const NN_NO: LocaleNames = LocaleNames {
    months_short: NB_NO.months_short,
    months_long: NB_NO.months_long,
    weekdays_short: ["søn", "mån", "tys", "ons", "tor", "fre", "lau"],
    weekdays_long: [
        "søndag", "måndag", "tysdag", "onsdag", "torsdag", "fredag", "laurdag",
    ],
};

const FR_FR: LocaleNames = LocaleNames {
    months_short: [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ],
    months_long: [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ],
    weekdays_short: ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."],
    weekdays_long: [
        "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
    ],
};

const ES_ES: LocaleNames = LocaleNames {
    months_short: [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
    ],
    months_long: [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ],
    weekdays_short: ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"],
    weekdays_long: [
        "domingo",
        "lunes",
        "martes",
        "miércoles",
        "jueves",
        "viernes",
        "sábado",
    ],
};

const PT_PT: LocaleNames = LocaleNames {
    months_short: [
        "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
        "dez.",
    ],
    months_long: [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ],
    weekdays_short: [
        "domingo", "segunda", "terça", "quarta", "quinta", "sexta", "sábado",
    ],
    weekdays_long: [
        "domingo",
        "segunda-feira",
        "terça-feira",
        "quarta-feira",
        "quinta-feira",
        "sexta-feira",
        "sábado",
    ],
};

const IT_IT: LocaleNames = LocaleNames {
    months_short: [
        "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic",
    ],
    months_long: [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ],
    weekdays_short: ["dom", "lun", "mar", "mer", "gio", "ven", "sab"],
    weekdays_long: [
        "domenica",
        "lunedì",
        "martedì",
        "mercoledì",
        "giovedì",
        "venerdì",
        "sabato",
    ],
};

const NL_NL: LocaleNames = LocaleNames {
    months_short: [
        "jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec",
    ],
    months_long: [
        "januari",
        "februari",
        "maart",
        "april",
        "mei",
        "juni",
        "juli",
        "augustus",
        "september",
        "oktober",
        "november",
        "december",
    ],
    weekdays_short: ["zo", "ma", "di", "wo", "do", "vr", "za"],
    weekdays_long: [
        "zondag",
        "maandag",
        "dinsdag",
        "woensdag",
        "donderdag",
        "vrijdag",
        "zaterdag",
    ],
};

const PL_PL: LocaleNames = LocaleNames {
    months_short: [
        "sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru",
    ],
    months_long: [
        "styczeń",
        "luty",
        "marzec",
        "kwiecień",
        "maj",
        "czerwiec",
        "lipiec",
        "sierpień",
        "wrzesień",
        "październik",
        "listopad",
        "grudzień",
    ],
    weekdays_short: ["niedz.", "pon.", "wt.", "śr.", "czw.", "pt.", "sob."],
    weekdays_long: [
        "niedziela",
        "poniedziałek",
        "wtorek",
        "środa",
        "czwartek",
        "piątek",
        "sobota",
    ],
};

const PT_BR: LocaleNames = LocaleNames {
    months_short: PT_PT.months_short,
    months_long: PT_PT.months_long,
    weekdays_short: ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."],
    weekdays_long: PT_PT.weekdays_long,
};

const JA_JP: LocaleNames = LocaleNames {
    months_short: [
        "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
    ],
    months_long: [
        "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
    ],
    weekdays_short: ["日", "月", "火", "水", "木", "金", "土"],
    weekdays_long: [
        "日曜日",
        "月曜日",
        "火曜日",
        "水曜日",
        "木曜日",
        "金曜日",
        "土曜日",
    ],
};

const KO_KR: LocaleNames = LocaleNames {
    months_short: [
        "1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월",
    ],
    months_long: [
        "1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월",
    ],
    weekdays_short: ["일", "월", "화", "수", "목", "금", "토"],
    weekdays_long: [
        "일요일",
        "월요일",
        "화요일",
        "수요일",
        "목요일",
        "금요일",
        "토요일",
    ],
};

const ZH_CN: LocaleNames = LocaleNames {
    months_short: [
        "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月",
    ],
    months_long: [
        "一月",
        "二月",
        "三月",
        "四月",
        "五月",
        "六月",
        "七月",
        "八月",
        "九月",
        "十月",
        "十一月",
        "十二月",
    ],
    weekdays_short: ["周日", "周一", "周二", "周三", "周四", "周五", "周六"],
    weekdays_long: [
        "星期日",
        "星期一",
        "星期二",
        "星期三",
        "星期四",
        "星期五",
        "星期六",
    ],
};

const HU_HU: LocaleNames = LocaleNames {
    months_short: [
        "jan.", "febr.", "márc.", "ápr.", "máj.", "jún.", "júl.", "aug.", "szept.", "okt.", "nov.",
        "dec.",
    ],
    months_long: [
        "január",
        "február",
        "március",
        "április",
        "május",
        "június",
        "július",
        "augusztus",
        "szeptember",
        "október",
        "november",
        "december",
    ],
    weekdays_short: ["V", "H", "K", "Sze", "Cs", "P", "Szo"],
    weekdays_long: [
        "vasárnap",
        "hétfő",
        "kedd",
        "szerda",
        "csütörtök",
        "péntek",
        "szombat",
    ],
};
