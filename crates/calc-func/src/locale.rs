//! Locale profiles and the date serial systems, ported from OxFunc
//! (crates/oxfunc_core/src/locale_format.rs at 6fca3518): the profile of each locale OxFunc names
//! (decimal and thousands separators, currency, the short date order and pattern), and the
//! conversion between a serial date number and a year, month and day in the 1900 and 1904 date
//! systems. Worksheet functions such as TEXT and VALUE use these profiles.
//!
//! A call reaches a profile and a date system through its services
//! ([`crate::EvalServices::with_environment`]); without one, a kernel that needs it is refused
//! as not modelled.
//!
//! "en-ZA" in this crate's measurements names the Windows region of the Excel that answered, not
//! South Africa's own separators, a decimal comma and a no-break space. That Excel had year-month-day
//! dates and the currency `R`, but a decimal point: with a no-break space between thousands in the
//! records up to November 2026, and with a comma in those from December, when Excel's "Use system
//! separators" was off. A record that depends on them states its own. Only the import answers
//! (`import.rs`) were taken with South Africa's own.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Supported locale identities for parsing and formatting worksheet values.
pub enum LocaleId {
    /// English (United States).
    EnUs,
    /// English (United Kingdom).
    EnGb,
    /// English (Ireland).
    EnIe,
    /// English (Australia).
    EnAu,
    /// English (New Zealand).
    EnNz,
    /// English (South Africa).
    EnZa,
    /// English (India).
    EnIn,
    /// English (Canada).
    EnCa,
    /// English (Philippines).
    EnPh,
    /// German (Germany).
    DeDe,
    /// German (Switzerland).
    DeCh,
    /// Turkish (Türkiye).
    TrTr,
    /// Russian (Russia).
    RuRu,
    /// Finnish (Finland).
    FiFi,
    /// Estonian (Estonia).
    EtEe,
    /// Latvian (Latvia).
    LvLv,
    /// Lithuanian (Lithuania).
    LtLt,
    /// Slovak (Slovakia).
    SkSk,
    /// Czech (Czechia).
    CsCz,
    /// Norwegian Bokmål (Norway).
    NbNo,
    /// Norwegian Nynorsk (Norway).
    NnNo,
    /// French (France).
    FrFr,
    /// Spanish (Spain).
    EsEs,
    /// Portuguese (Portugal).
    PtPt,
    /// Italian (Italy).
    ItIt,
    /// Dutch (Netherlands).
    NlNl,
    /// Polish (Poland).
    PlPl,
    /// Portuguese (Brazil).
    PtBr,
    /// Japanese (Japan).
    JaJp,
    /// Korean (South Korea).
    KoKr,
    /// Chinese (China).
    ZhCn,
    /// Hungarian (Hungary).
    HuHu,
    /// Swedish (Sweden).
    SvSe,
    /// Danish (Denmark).
    DaDk,
    /// Spanish (Mexico).
    EsMx,
    /// Spanish (Colombia).
    EsCo,
    /// Spanish (Chile).
    EsCl,
    /// Spanish (Argentina).
    EsAr,
    /// Chinese (Taiwan).
    ZhTw,
    /// Romanian (Romania).
    RoRo,
    /// Greek (Greece).
    ElGr,
    /// Croatian (Croatia).
    HrHr,
    /// Slovenian (Slovenia).
    SlSi,
    /// Ukrainian (Ukraine).
    UkUa,
    /// Bulgarian (Bulgaria).
    BgBg,
    /// Host-regional-settings placeholder. This is not a stable locale identity;
    /// callers that need reproducible locale-keyed behavior should use an
    /// explicit locale identifier.
    CurrentExcelHost,
}

impl LocaleId {
    /// Return the stable language tag or host-profile identifier.
    pub const fn stable_name(self) -> &'static str {
        match self {
            LocaleId::EnUs => "en-US",
            LocaleId::EnGb => "en-GB",
            LocaleId::EnIe => "en-IE",
            LocaleId::EnAu => "en-AU",
            LocaleId::EnNz => "en-NZ",
            LocaleId::EnZa => "en-ZA",
            LocaleId::EnIn => "en-IN",
            LocaleId::EnCa => "en-CA",
            LocaleId::EnPh => "en-PH",
            LocaleId::DeDe => "de-DE",
            LocaleId::DeCh => "de-CH",
            LocaleId::TrTr => "tr-TR",
            LocaleId::RuRu => "ru-RU",
            LocaleId::FiFi => "fi-FI",
            LocaleId::EtEe => "et-EE",
            LocaleId::LvLv => "lv-LV",
            LocaleId::LtLt => "lt-LT",
            LocaleId::SkSk => "sk-SK",
            LocaleId::CsCz => "cs-CZ",
            LocaleId::NbNo => "nb-NO",
            LocaleId::NnNo => "nn-NO",
            LocaleId::FrFr => "fr-FR",
            LocaleId::EsEs => "es-ES",
            LocaleId::PtPt => "pt-PT",
            LocaleId::ItIt => "it-IT",
            LocaleId::NlNl => "nl-NL",
            LocaleId::PlPl => "pl-PL",
            LocaleId::PtBr => "pt-BR",
            LocaleId::JaJp => "ja-JP",
            LocaleId::KoKr => "ko-KR",
            LocaleId::ZhCn => "zh-CN",
            LocaleId::HuHu => "hu-HU",
            LocaleId::SvSe => "sv-SE",
            LocaleId::DaDk => "da-DK",
            LocaleId::EsMx => "es-MX",
            LocaleId::EsCo => "es-CO",
            LocaleId::EsCl => "es-CL",
            LocaleId::EsAr => "es-AR",
            LocaleId::ZhTw => "zh-TW",
            LocaleId::RoRo => "ro-RO",
            LocaleId::ElGr => "el-GR",
            LocaleId::HrHr => "hr-HR",
            LocaleId::SlSi => "sl-SI",
            LocaleId::UkUa => "uk-UA",
            LocaleId::BgBg => "bg-BG",
            LocaleId::CurrentExcelHost => "current-excel-host",
        }
    }

    /// Resolve a language tag using the supported language and region mappings.
    pub fn from_bcp47_language_tag(tag: &str) -> Option<Self> {
        let normalized = tag.trim().replace('_', "-").to_ascii_lowercase();
        let mut parts = normalized.split('-').filter(|part| !part.is_empty());
        let language = parts.next()?;
        let region = parts.next().unwrap_or("");

        match (language, region) {
            ("en", "") | ("en", "us") => Some(LocaleId::EnUs),
            ("en", "gb") => Some(LocaleId::EnGb),
            ("en", "ie") => Some(LocaleId::EnIe),
            ("en", "au") => Some(LocaleId::EnAu),
            ("en", "nz") => Some(LocaleId::EnNz),
            ("en", "za") => Some(LocaleId::EnZa),
            ("en", "in") => Some(LocaleId::EnIn),
            ("en", "ca") => Some(LocaleId::EnCa),
            ("en", "ph") => Some(LocaleId::EnPh),
            ("de", "ch") => Some(LocaleId::DeCh),
            ("tr", _) => Some(LocaleId::TrTr),
            ("de", _) => Some(LocaleId::DeDe),
            ("ru", _) => Some(LocaleId::RuRu),
            ("fi", _) => Some(LocaleId::FiFi),
            ("et", _) => Some(LocaleId::EtEe),
            ("lv", _) => Some(LocaleId::LvLv),
            ("lt", _) => Some(LocaleId::LtLt),
            ("sk", _) => Some(LocaleId::SkSk),
            ("cs", _) => Some(LocaleId::CsCz),
            ("nb", _) => Some(LocaleId::NbNo),
            ("nn", _) => Some(LocaleId::NnNo),
            ("fr", _) => Some(LocaleId::FrFr),
            ("es", "mx" | "us" | "419") => Some(LocaleId::EsMx),
            ("es", "co") => Some(LocaleId::EsCo),
            ("es", "cl") => Some(LocaleId::EsCl),
            ("es", "ar") => Some(LocaleId::EsAr),
            ("es", _) => Some(LocaleId::EsEs),
            ("pt", "") | ("pt", "pt") => Some(LocaleId::PtPt),
            ("pt", "br") => Some(LocaleId::PtBr),
            ("it", _) => Some(LocaleId::ItIt),
            ("nl", _) => Some(LocaleId::NlNl),
            ("pl", _) => Some(LocaleId::PlPl),
            ("zh", "tw" | "hant") => Some(LocaleId::ZhTw),
            ("zh", _) => Some(LocaleId::ZhCn),
            ("ja", _) => Some(LocaleId::JaJp),
            ("ko", _) => Some(LocaleId::KoKr),
            ("hu", _) => Some(LocaleId::HuHu),
            ("sv", _) => Some(LocaleId::SvSe),
            ("da", _) => Some(LocaleId::DaDk),
            ("ro", _) => Some(LocaleId::RoRo),
            ("el", _) => Some(LocaleId::ElGr),
            ("hr", _) => Some(LocaleId::HrHr),
            ("sl", _) => Some(LocaleId::SlSi),
            ("uk", _) => Some(LocaleId::UkUa),
            ("bg", _) => Some(LocaleId::BgBg),
            _ => None,
        }
    }

    /// The Excel locale identifier of the profile's locale (the first of those
    /// [`Self::from_excel_lcid`] maps to it); `None` for the current Excel host.
    pub const fn excel_lcid(self) -> Option<u16> {
        Some(match self {
            LocaleId::EnUs => 0x0409,
            LocaleId::EnGb => 0x0809,
            LocaleId::EnIe => 0x1809,
            LocaleId::EnAu => 0x0C09,
            LocaleId::EnNz => 0x1409,
            LocaleId::EnZa => 0x1C09,
            LocaleId::EnIn => 0x4009,
            LocaleId::EnCa => 0x1009,
            LocaleId::EnPh => 0x3409,
            LocaleId::DeDe => 0x0407,
            LocaleId::DeCh => 0x0807,
            LocaleId::TrTr => 0x041F,
            LocaleId::RuRu => 0x0419,
            LocaleId::FiFi => 0x040B,
            LocaleId::EtEe => 0x0425,
            LocaleId::LvLv => 0x0426,
            LocaleId::LtLt => 0x0427,
            LocaleId::SkSk => 0x041B,
            LocaleId::CsCz => 0x0405,
            LocaleId::NbNo => 0x0414,
            LocaleId::NnNo => 0x0814,
            LocaleId::FrFr => 0x040C,
            LocaleId::EsEs => 0x040A,
            LocaleId::PtPt => 0x0816,
            LocaleId::ItIt => 0x0410,
            LocaleId::NlNl => 0x0413,
            LocaleId::PlPl => 0x0415,
            LocaleId::PtBr => 0x0416,
            LocaleId::JaJp => 0x0411,
            LocaleId::KoKr => 0x0412,
            LocaleId::ZhCn => 0x0804,
            LocaleId::HuHu => 0x040E,
            LocaleId::SvSe => 0x041D,
            LocaleId::DaDk => 0x0406,
            LocaleId::EsMx => 0x080A,
            LocaleId::EsCo => 0x240A,
            LocaleId::EsCl => 0x340A,
            LocaleId::EsAr => 0x2C0A,
            LocaleId::ZhTw => 0x0404,
            LocaleId::RoRo => 0x0418,
            LocaleId::ElGr => 0x0408,
            LocaleId::HrHr => 0x041A,
            LocaleId::SlSi => 0x0424,
            LocaleId::UkUa => 0x0422,
            LocaleId::BgBg => 0x0402,
            LocaleId::CurrentExcelHost => return None,
        })
    }

    /// Map a supported Excel locale identifier to its profile identity.
    pub const fn from_excel_lcid(lcid: u16) -> Option<Self> {
        match lcid {
            0x0409 => Some(LocaleId::EnUs),
            0x0809 => Some(LocaleId::EnGb),
            0x1809 => Some(LocaleId::EnIe),
            0x0C09 => Some(LocaleId::EnAu),
            0x1409 => Some(LocaleId::EnNz),
            0x1C09 => Some(LocaleId::EnZa),
            0x4009 => Some(LocaleId::EnIn),
            0x1009 => Some(LocaleId::EnCa),
            0x3409 => Some(LocaleId::EnPh),
            0x0407 | 0x0C07 => Some(LocaleId::DeDe),
            0x0807 => Some(LocaleId::DeCh),
            0x041F => Some(LocaleId::TrTr),
            0x0419 => Some(LocaleId::RuRu),
            0x040B => Some(LocaleId::FiFi),
            0x0425 => Some(LocaleId::EtEe),
            0x0426 => Some(LocaleId::LvLv),
            0x0427 => Some(LocaleId::LtLt),
            0x041B => Some(LocaleId::SkSk),
            0x0405 => Some(LocaleId::CsCz),
            0x0414 => Some(LocaleId::NbNo),
            0x0814 => Some(LocaleId::NnNo),
            0x040C | 0x080C | 0x0C0C | 0x100C => Some(LocaleId::FrFr),
            0x040A | 0x0C0A => Some(LocaleId::EsEs),
            0x0816 => Some(LocaleId::PtPt),
            0x0410 => Some(LocaleId::ItIt),
            0x0413 | 0x0813 => Some(LocaleId::NlNl),
            0x0415 => Some(LocaleId::PlPl),
            0x0416 => Some(LocaleId::PtBr),
            0x0411 => Some(LocaleId::JaJp),
            0x0412 => Some(LocaleId::KoKr),
            0x0804 | 0x1004 | 0x0C04 => Some(LocaleId::ZhCn),
            0x040E => Some(LocaleId::HuHu),
            0x041D => Some(LocaleId::SvSe),
            0x0406 => Some(LocaleId::DaDk),
            0x080A => Some(LocaleId::EsMx),
            0x240A => Some(LocaleId::EsCo),
            0x340A => Some(LocaleId::EsCl),
            0x2C0A => Some(LocaleId::EsAr),
            0x0404 => Some(LocaleId::ZhTw),
            0x0418 => Some(LocaleId::RoRo),
            0x0408 => Some(LocaleId::ElGr),
            0x041A => Some(LocaleId::HrHr),
            0x0424 => Some(LocaleId::SlSi),
            0x0422 => Some(LocaleId::UkUa),
            0x0402 => Some(LocaleId::BgBg),
            _ => None,
        }
    }
}

/// Built-in locale identities with canonical profiles.
pub const CANONICAL_LOCALE_IDS: [LocaleId; 45] = [
    LocaleId::EnUs,
    LocaleId::EnGb,
    LocaleId::EnIe,
    LocaleId::EnAu,
    LocaleId::EnNz,
    LocaleId::EnZa,
    LocaleId::EnIn,
    LocaleId::EnCa,
    LocaleId::EnPh,
    LocaleId::DeDe,
    LocaleId::DeCh,
    LocaleId::TrTr,
    LocaleId::RuRu,
    LocaleId::FiFi,
    LocaleId::EtEe,
    LocaleId::LvLv,
    LocaleId::LtLt,
    LocaleId::SkSk,
    LocaleId::CsCz,
    LocaleId::NbNo,
    LocaleId::NnNo,
    LocaleId::FrFr,
    LocaleId::EsEs,
    LocaleId::PtPt,
    LocaleId::ItIt,
    LocaleId::NlNl,
    LocaleId::PlPl,
    LocaleId::PtBr,
    LocaleId::JaJp,
    LocaleId::KoKr,
    LocaleId::ZhCn,
    LocaleId::HuHu,
    LocaleId::SvSe,
    LocaleId::DaDk,
    LocaleId::EsMx,
    LocaleId::EsCo,
    LocaleId::EsCl,
    LocaleId::EsAr,
    LocaleId::ZhTw,
    LocaleId::RoRo,
    LocaleId::ElGr,
    LocaleId::HrHr,
    LocaleId::SlSi,
    LocaleId::UkUa,
    LocaleId::BgBg,
];

/// Every locale identity, including the current Excel host.
pub const ALL_LOCALE_IDS: [LocaleId; 46] = [
    LocaleId::EnUs,
    LocaleId::EnGb,
    LocaleId::EnIe,
    LocaleId::EnAu,
    LocaleId::EnNz,
    LocaleId::EnZa,
    LocaleId::EnIn,
    LocaleId::EnCa,
    LocaleId::EnPh,
    LocaleId::DeDe,
    LocaleId::DeCh,
    LocaleId::TrTr,
    LocaleId::RuRu,
    LocaleId::FiFi,
    LocaleId::EtEe,
    LocaleId::LvLv,
    LocaleId::LtLt,
    LocaleId::SkSk,
    LocaleId::CsCz,
    LocaleId::NbNo,
    LocaleId::NnNo,
    LocaleId::FrFr,
    LocaleId::EsEs,
    LocaleId::PtPt,
    LocaleId::ItIt,
    LocaleId::NlNl,
    LocaleId::PlPl,
    LocaleId::PtBr,
    LocaleId::JaJp,
    LocaleId::KoKr,
    LocaleId::ZhCn,
    LocaleId::HuHu,
    LocaleId::SvSe,
    LocaleId::DaDk,
    LocaleId::EsMx,
    LocaleId::EsCo,
    LocaleId::EsCl,
    LocaleId::EsAr,
    LocaleId::ZhTw,
    LocaleId::RoRo,
    LocaleId::ElGr,
    LocaleId::HrHr,
    LocaleId::SlSi,
    LocaleId::UkUa,
    LocaleId::BgBg,
    LocaleId::CurrentExcelHost,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Workbook calendar used to interpret date serials.
pub enum DateSystem {
    /// Excel's 1900 date system, including its fictitious leap day.
    System1900,
    /// Excel's 1904 date system with 1904-01-01 as day zero.
    System1904,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Order of calendar components in numeric dates.
pub enum DateComponentOrder {
    /// Month, day, then year.
    Mdy,
    /// Day, month, then year.
    Dmy,
    /// Year, month, then day.
    Ymd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Position of the currency symbol relative to the amount.
pub enum CurrencyPlacement {
    /// Place the symbol before the amount.
    Before,
    /// Place the symbol after the amount.
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Whitespace between the currency symbol and the amount.
pub enum CurrencySpacing {
    /// Use no intervening whitespace.
    None,
    /// Use a regular space.
    Space,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Presentation of a negative currency amount: where Windows' negative currency format
/// (`LOCALE_INEGCURR`) puts the minus sign, relative to the symbol and the amount.
pub enum CurrencyNegativePattern {
    /// A minus sign first, before the symbol and the amount ("-$1.1", "-1,1 €").
    LeadingMinus,
    /// A minus sign last, after the symbol and the amount ("$1.1-", "1,1 €-").
    TrailingMinus,
    /// The symbol and the amount enclosed in parentheses ("($1.1)", "(1,1 €)").
    Parentheses,
    /// The minus sign on the amount itself, so a leading symbol stays first ("€ -1,1",
    /// "$-1.1"); with a trailing symbol the amount leads, as with [`Self::LeadingMinus`].
    MinusOnAmount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// How format code tokens are interpreted.
pub enum FormatCodeTokenPolicy {
    /// Use Excel's invariant decimal and grouping tokens.
    InvariantExcel,
    /// Use the locale's format code tokens.
    LocalizedExcel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Locale settings used to parse and display worksheet values.
pub struct FormatProfile {
    /// Identity of the locale supplying these settings.
    pub id: LocaleId,
    /// Decimal separator used in values.
    pub decimal_separator: &'static str,
    /// Digit grouping separator used in values.
    pub thousands_separator: &'static str,
    /// Separator used between list items.
    pub list_separator: &'static str,
    /// Symbol used to display currency.
    pub currency_symbol: &'static str,
    /// Separator used between date components.
    pub date_separator: &'static str,
    /// Separator used between time components.
    pub time_separator: &'static str,
    /// Default number of decimal places for currency amounts.
    pub currency_decimals: i32,
    /// Component order for numeric short dates.
    pub short_date_order: DateComponentOrder,
    /// Pattern used to display short dates.
    pub short_date_pattern: &'static str,
    /// The format code a number format's system long date tag (`[$-F800]`, `[$-x-sysdate]`)
    /// writes with, when measured for the locale.
    pub system_long_date: Option<&'static str>,
    /// The format code a number format's system time tag (`[$-F400]`, `[$-x-systime]`) writes
    /// with, when measured for the locale.
    pub system_time: Option<&'static str>,
    /// Cutoff year for expanding two-digit years, if specified.
    pub two_digit_year_pivot: Option<u16>,
    /// Position of the currency symbol.
    pub currency_placement: CurrencyPlacement,
    /// Whitespace between the amount and currency symbol.
    pub currency_spacing: CurrencySpacing,
    /// Presentation rule for negative currency amounts.
    pub currency_negative_pattern: CurrencyNegativePattern,
    /// Decimal token recognized in a format code.
    pub format_code_decimal_token: &'static str,
    /// Grouping token recognized in a format code.
    pub format_code_group_token: &'static str,
    /// Policy selecting invariant or localized format syntax.
    pub format_code_token_policy: FormatCodeTokenPolicy,
}

impl FormatProfile {
    /// The names of the months in this region, January first, as a date shows them.
    pub fn month_names(&self, abbreviated: bool) -> [String; 12] {
        std::array::from_fn(|month| crate::format::month_name(self, month as i64 + 1, abbreviated, None))
    }

    /// The names of the days of the week in this region, Sunday first, as a date shows them.
    pub fn weekday_names(&self, abbreviated: bool) -> [String; 7] {
        std::array::from_fn(|day| crate::format::weekday_name(self, day, abbreviated, None))
    }

    /// What this region's language writes for AM and PM.
    pub fn day_halves(&self) -> [&'static str; 2] {
        let key = self.id.excel_lcid().map(u32::from);
        [true, false].map(|am| crate::format::tagged_designator(key, am).unwrap_or(if am { "AM" } else { "PM" }))
    }

    /// Whether digits before the last three are grouped in pairs: 12,34,567 under en-IN.
    pub fn groups_in_pairs(&self) -> bool {
        self.id == LocaleId::EnIn
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Reason worksheet input text cannot be parsed.
pub enum ParseFailure {
    /// Input text outside the supported syntax.
    UnsupportedText(String),
    /// Input text whose interpretation requires unsupported profile behavior.
    UnsupportedByProfile(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Reason a value cannot be formatted.
pub enum FormatFailure {
    /// Format code outside the supported syntax.
    UnsupportedCode(String),
    /// Date serial outside the supported calendar range.
    InvalidDateSerial,
}
const fn short_date_order(id: LocaleId) -> DateComponentOrder {
    match id {
        LocaleId::EnUs | LocaleId::EnPh => DateComponentOrder::Mdy,
        LocaleId::EnZa
        | LocaleId::EnCa
        | LocaleId::LtLt
        | LocaleId::JaJp
        | LocaleId::KoKr
        | LocaleId::ZhCn
        | LocaleId::ZhTw
        | LocaleId::HuHu
        | LocaleId::SvSe
        | LocaleId::CurrentExcelHost => DateComponentOrder::Ymd,
        _ => DateComponentOrder::Dmy,
    }
}

const fn short_date_pattern(id: LocaleId) -> &'static str {
    match id {
        LocaleId::EnUs | LocaleId::EnPh => "M/d/yyyy",
        LocaleId::EnGb | LocaleId::EnIe | LocaleId::EnIn => "dd/MM/yyyy",
        LocaleId::EnAu | LocaleId::EsAr | LocaleId::ElGr => "d/M/yyyy",
        LocaleId::EnNz | LocaleId::EsCo => "d/MM/yyyy",
        LocaleId::EnZa => "yyyy/MM/dd",
        LocaleId::EnCa | LocaleId::LtLt | LocaleId::SvSe => "yyyy-MM-dd",
        LocaleId::DeDe
        | LocaleId::DeCh
        | LocaleId::RuRu
        | LocaleId::EtEe
        | LocaleId::LvLv
        | LocaleId::CsCz
        | LocaleId::NbNo
        | LocaleId::NnNo
        | LocaleId::RoRo
        | LocaleId::UkUa => "dd.MM.yyyy",
        LocaleId::HrHr => "dd.MM.yyyy.",
        LocaleId::SlSi => "d. MM. yyyy",
        LocaleId::FiFi => "d.M.yyyy",
        LocaleId::TrTr | LocaleId::BgBg => "d.MM.yyyy",
        LocaleId::PlPl => "d.MM.yyyy",
        LocaleId::SkSk => "d. M. yyyy",
        LocaleId::EsEs | LocaleId::FrFr | LocaleId::PtPt | LocaleId::ItIt | LocaleId::PtBr | LocaleId::EsMx => "dd/MM/yyyy",
        LocaleId::NlNl | LocaleId::DaDk | LocaleId::EsCl => "dd-MM-yyyy",
        LocaleId::JaJp => "yyyy/MM/dd",
        LocaleId::KoKr => "yyyy. M. d.",
        LocaleId::ZhCn | LocaleId::ZhTw => "yyyy/M/d",
        LocaleId::HuHu => "yyyy. MM. dd.",
        LocaleId::CurrentExcelHost => "yyyy/MM/dd",
    }
}

/// The system long date as a format code: measured under en-ZA, the regional settings Excel runs
/// with here (Excel 16.0.20625, 2026-12-17, sweep280 text/r5 systags.txt: TEXT(45000.75,"[$-F800]")
/// is "15 March 2023", TEXT(5,"[$-x-sysdate]dddd") "5 January 1900"), and under eight more regions
/// (docs/research/locale-regions-2026-12-23), Germany's by Switzerland's, as its own answer was #VALUE! for
/// the code asked. Another locale's is not measured.
const fn system_long_date(id: LocaleId) -> Option<&'static str> {
    match id {
        LocaleId::EnZa | LocaleId::CurrentExcelHost => Some("d mmmm yyyy"),
        LocaleId::EnUs => Some("dddd, mmmm d, yyyy"),
        LocaleId::EnGb | LocaleId::EnIn => Some("dd mmmm yyyy"),
        LocaleId::DeDe | LocaleId::DeCh => Some("dddd\\, d. mmmm yyyy"),
        LocaleId::TrTr => Some("d mmmm yyyy dddd"),
        LocaleId::JaJp => Some("yyyy\"年\"m\"月\"d\"日\""),
        _ => None,
    }
}

/// The system time as a format code, measured as [`system_long_date`] is
/// (TEXT(45000.75,"[$-F400]h:mm") is "18:00:00", TEXT(0.25,"[$-x-systime]") "06:00:00"). Denmark's, Sweden's, Poland's, Spain's, Hungary's
/// and Czechia's are what CStr writes in a macro there (Excel 16.0.20729, dc-jiaqa).
const fn system_time(id: LocaleId) -> Option<&'static str> {
    match id {
        LocaleId::EnZa
        | LocaleId::CurrentExcelHost
        | LocaleId::EnGb
        | LocaleId::EnIn
        | LocaleId::DeDe
        | LocaleId::DeCh
        | LocaleId::FrFr
        | LocaleId::TrTr
        | LocaleId::DaDk
        | LocaleId::SvSe
        | LocaleId::PlPl => Some("hh:mm:ss"),
        LocaleId::JaJp | LocaleId::EsEs | LocaleId::HuHu | LocaleId::CsCz => Some("h:mm:ss"),
        LocaleId::EnUs => Some("h:mm:ss AM/PM"),
        _ => None,
    }
}

const fn currency_placement(id: LocaleId) -> CurrencyPlacement {
    match id {
        LocaleId::DeDe
        | LocaleId::RuRu
        | LocaleId::FiFi
        | LocaleId::EtEe
        | LocaleId::LvLv
        | LocaleId::LtLt
        | LocaleId::SkSk
        | LocaleId::CsCz
        | LocaleId::NnNo
        | LocaleId::FrFr
        | LocaleId::EsEs
        | LocaleId::PtPt
        | LocaleId::ItIt
        | LocaleId::PlPl
        | LocaleId::SvSe
        | LocaleId::DaDk
        | LocaleId::RoRo
        | LocaleId::ElGr
        | LocaleId::HrHr
        | LocaleId::SlSi
        | LocaleId::UkUa
        | LocaleId::BgBg
        | LocaleId::HuHu => CurrencyPlacement::After,
        _ => CurrencyPlacement::Before,
    }
}

const fn currency_spacing(id: LocaleId) -> CurrencySpacing {
    match id {
        LocaleId::DeDe
        | LocaleId::DeCh
        | LocaleId::EnIn
        | LocaleId::FrFr
        | LocaleId::RuRu
        | LocaleId::FiFi
        | LocaleId::EtEe
        | LocaleId::LvLv
        | LocaleId::LtLt
        | LocaleId::SkSk
        | LocaleId::CsCz
        | LocaleId::NbNo
        | LocaleId::NnNo
        | LocaleId::EsEs
        | LocaleId::PtPt
        | LocaleId::ItIt
        | LocaleId::NlNl
        | LocaleId::PlPl
        | LocaleId::PtBr
        | LocaleId::SvSe
        | LocaleId::DaDk
        | LocaleId::RoRo
        | LocaleId::ElGr
        | LocaleId::HrHr
        | LocaleId::SlSi
        | LocaleId::UkUa
        | LocaleId::BgBg
        | LocaleId::HuHu => CurrencySpacing::Space,
        _ => CurrencySpacing::None,
    }
}

/// The locale's Windows negative currency format, which DOLLAR writes with. Measured under nine regions
/// (docs/research/locale-regions-2026-12-23: "-R1 234.57", "($1,234.57)", "₹ -1,234.57", "CHF -1’234.57",
/// "-₺1.234,57"); the others follow the Windows defaults: a leading minus, and Dutch's minus on the amount after
/// the euro sign ("€ -1,1").
const fn currency_negative_pattern(id: LocaleId) -> CurrencyNegativePattern {
    match id {
        LocaleId::EnUs => CurrencyNegativePattern::Parentheses,
        LocaleId::NlNl | LocaleId::DeCh | LocaleId::EnIn => CurrencyNegativePattern::MinusOnAmount,
        _ => CurrencyNegativePattern::LeadingMinus,
    }
}

/// Return the built-in format settings for the locale identity. A thousands separator is the one Excel works
/// with ([`working_separator`]): a space where Windows names a no-break one, so VALUE reads what DOLLAR writes.
pub const fn format_profile(id: LocaleId) -> FormatProfile {
    match id {
        LocaleId::EnUs => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "$",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EnGb => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "\u{00A3}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EnIe => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "\u{20AC}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EnAu => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "$",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EnNz => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "$",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EnZa => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ",",
            currency_symbol: "R",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EnIn => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "\u{20B9}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EnCa => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "$",
            date_separator: "-",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EnPh => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "\u{20B1}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::DeDe => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::DeCh => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: "\u{2019}",
            list_separator: ";",
            currency_symbol: "CHF",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::TrTr => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "\u{20BA}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::RuRu => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20BD}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::FiFi => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: ".",
            time_separator: ".",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EtEe => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::LvLv => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::LtLt => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: "-",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::SkSk => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::CsCz => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "K\u{010D}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::NbNo | LocaleId::NnNo => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "kr",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::FrFr => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EsEs => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::PtPt => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::ItIt => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::NlNl => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: "-",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::PlPl => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "z\u{0142}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::PtBr => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "R$",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::JaJp => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "\u{00A5}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 0,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::KoKr => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "\u{20A9}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 0,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::ZhCn => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "\u{00A5}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::HuHu => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "Ft",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::SvSe => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "kr",
            date_separator: "-",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::DaDk => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "kr.",
            date_separator: "-",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EsMx => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "$",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EsCo => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "$",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EsCl => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "$",
            date_separator: "-",
            time_separator: ":",
            currency_decimals: 0,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::EsAr => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "$",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::ZhTw => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: ",",
            list_separator: ",",
            currency_symbol: "NT$",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::RoRo => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "RON",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::ElGr => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::HrHr => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::SlSi => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: ".",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::UkUa => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20B4}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::BgBg => FormatProfile {
            id,
            decimal_separator: ",",
            thousands_separator: " ",
            list_separator: ";",
            currency_symbol: "\u{20AC}",
            date_separator: ".",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
        LocaleId::CurrentExcelHost => FormatProfile {
            id,
            decimal_separator: ".",
            thousands_separator: " ",
            list_separator: ",",
            currency_symbol: "R",
            date_separator: "/",
            time_separator: ":",
            currency_decimals: 2,
            short_date_order: short_date_order(id),
            short_date_pattern: short_date_pattern(id),
            system_long_date: system_long_date(id),
            system_time: system_time(id),
            two_digit_year_pivot: None,
            currency_placement: currency_placement(id),
            currency_spacing: currency_spacing(id),
            currency_negative_pattern: currency_negative_pattern(id),
            format_code_decimal_token: ".",
            format_code_group_token: ",",
            format_code_token_policy: FormatCodeTokenPolicy::InvariantExcel,
        },
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    (year, m, d)
}

/// Convert calendar components to a serial in the selected Excel date system.
pub fn excel_serial_from_ymd(
    date_system: DateSystem,
    year: i64,
    month: i64,
    day: i64,
) -> Option<f64> {
    match date_system {
        DateSystem::System1900 => {
            // Excel 16.0.20625 (dc-j9k.526): the serial is the 1900 month start (with the
            // phantom 29 February counted from March) plus day - 1, so (1900, 3, 0) is 60.
            let base = days_from_civil(1899, 12, 31);
            let month_start = days_from_civil(year, month, 1) - base;
            let month_start = if month_start >= 60 { month_start + 1 } else { month_start };
            let serial = month_start + (day - 1);
            if serial < 0 {
                return None;
            }
            Some(serial as f64)
        }
        DateSystem::System1904 => {
            let base = days_from_civil(1904, 1, 1);
            let days = days_from_civil(year, month, 1) - base + (day - 1);
            Some(days as f64)
        }
    }
}

/// Decode the calendar date of a serial in the selected Excel date system.
pub fn ymd_from_excel_serial(date_system: DateSystem, serial: f64) -> Option<(i64, i64, i64)> {
    let whole = serial.trunc() as i64;
    match date_system {
        DateSystem::System1900 => {
            if whole == 0 {
                return Some((1900, 1, 0));
            }
            if whole == 60 {
                return Some((1900, 2, 29));
            }
            let adjusted = if whole >= 60 { whole - 1 } else { whole };
            let base = days_from_civil(1899, 12, 31);
            Some(civil_from_days(base + adjusted))
        }
        DateSystem::System1904 => {
            let base = days_from_civil(1904, 1, 1);
            Some(civil_from_days(base + whole))
        }
    }
}

impl FormatProfile {
    /// The profile of the culture named by a BCP 47 tag such as `en-ZA`, when OxFunc's table
    /// holds one.
    pub fn for_culture(tag: &str) -> Option<FormatProfile> {
        LocaleId::from_bcp47_language_tag(tag).map(format_profile)
    }

    /// This profile with the decimal and thousands separators a host's settings name (Windows
    /// lets a user change both), or `None` for one without a character. The first character counts, whatever it is.
    pub fn with_separators(self, decimal: &str, thousands: &str) -> Option<FormatProfile> {
        // A format code reads the separators the host uses (Excel on this machine, en-ZA with a
        // space as the group separator, read `#,##0` with `,` as a literal).
        let (decimal, thousands) = (any_separator(decimal)?, any_separator(thousands)?);
        Some(FormatProfile {
            decimal_separator: decimal,
            thousands_separator: thousands,
            format_code_decimal_token: decimal,
            format_code_group_token: thousands,
            format_code_token_policy: FormatCodeTokenPolicy::LocalizedExcel,
            // Between arguments Excel uses a semicolon where the comma is the decimal separator.
            list_separator: if decimal == "," { ";" } else { self.list_separator },
            ..self
        })
    }
}

/// [`working_separator`], or the first character of `text`: Excel separates numbers with a letter or a digit too, if told so.
fn any_separator(text: &str) -> Option<&'static str> {
    use std::sync::Mutex;
    static MADE: Mutex<std::collections::BTreeMap<char, &'static str>> = Mutex::new(std::collections::BTreeMap::new());
    let first = text.chars().next()?;
    working_separator(first.encode_utf8(&mut [0; 4])).or_else(|| {
        let mut made = MADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // One small text for each character that is ever used.
        Some(*made.entry(first).or_insert_with(|| Box::leak(first.to_string().into_boxed_str())))
    })
}

/// The separator Excel works with when a host's settings name `text`, or `None` for one outside
/// those a profile holds.
pub(crate) fn working_separator(text: &str) -> Option<&'static str> {
    Some(match text {
        "." => ".",
        "," => ",",
        " " => " ",
        // Excel works with an ordinary space when the settings name a no-break one, though
        // Application.International still reports the no-break space (Excel 16.0.20625,
        // en-ZA, sweep280 usd1 and usd2, 2026-12-17: FIXED and DOLLAR write U+0020,
        // `=TEXT(1234567.891,"# ##0")` is "1 234 568", a no-break space in the code is a
        // literal, and VALUE reads "1 234" but not its no-break form).
        "\u{00A0}" => " ",
        "\u{202F}" => "\u{202F}",
        "'" => "'",
        "\u{2019}" => "\u{2019}",
        _ => return None,
    })
}

/// What a calculation runs in besides its numeric mode: the workbook's date system, the host's
/// locale profile (its separators, currency and date order), and the moment of the
/// recalculation as a serial date number, which NOW, TODAY and a date read without a year use.
/// A part the caller leaves out refuses the calls that need it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalcEnvironment {
    /// Workbook calendar used to interpret date serials.
    pub date_system: DateSystem,
    /// Workbook CompatibilityVersion, independent of locale and numeric mode. Workbooks
    /// without the setting use 1. Unsupported explicit versions remain observable to functions.
    pub compatibility_version: u32,
    /// The version of Excel whose answers the functions give.
    pub excel_version: crate::ExcelVersion,
    /// Host locale settings, when supplied for this calculation.
    pub profile: Option<FormatProfile>,
    /// Clock value for this calculation as a 1900-system serial, whatever the workbook's date
    /// system: NOW, TODAY and the reading of a date without a year take it so.
    pub now: Option<f64>,
}

impl CalcEnvironment {
    /// A Version 1 workbook in `date_system`, with no locale profile and no clock.
    pub const fn dates(date_system: DateSystem) -> Self {
        CalcEnvironment {
            date_system,
            compatibility_version: 1,
            excel_version: crate::ExcelVersion::NEWEST,
            profile: None,
            now: None,
        }
    }
}
