//! The region of this computer's user: the regional settings a workbook opens with.
use calc_func::locale::{
    CANONICAL_LOCALE_IDS, CurrencyNegativePattern as Negative, CurrencyPlacement, CurrencySpacing, FormatProfile, format_profile,
};

/// What the computer reports of its user's region. A part it does not report keeps the region's own setting.
#[derive(Clone, Debug, Default)]
pub struct Region {
    /// The regional format's name, such as `en-ZA`.
    pub name: Option<String>,
    /// Decimal, thousands and list separators.
    pub separators: Option<[String; 3]>,
    /// The currency symbol, and Win32's numbers of the positive and the negative form.
    pub currency: Option<(String, u32, u32)>,
    pub short_date: Option<String>,
    pub time_leading_zero: bool,
}

impl Region {
    /// The region as it is set now: on Windows with what the user changed there, elsewhere the locale the program
    /// was started with (`LC_ALL`, `LC_NUMERIC` or `LANG`).
    #[cfg(windows)]
    pub fn of_this_computer() -> Self {
        use crate::international as windows;
        Self {
            name: windows::windows_region().ok(),
            separators: windows::windows_separators().ok(),
            currency: windows::windows_currency().ok(),
            short_date: windows::windows_short_date().ok(),
            time_leading_zero: windows::windows_time_leading_zero().unwrap_or_default(),
        }
    }

    /// The region as it is set now: on Windows with what the user changed there, elsewhere the locale the program
    /// was started with (`LC_ALL`, `LC_NUMERIC` or `LANG`).
    #[cfg(not(windows))]
    pub fn of_this_computer() -> Self {
        Self::of_locale(|name| std::env::var(name).ok())
    }

    /// The region that POSIX locale variables name: the first one that is set and not empty decides.
    #[cfg(not(windows))]
    fn of_locale(variable: impl Fn(&str) -> Option<String>) -> Self {
        let set = ["LC_ALL", "LC_NUMERIC", "LANG"].into_iter().find_map(|name| variable(name).filter(|value| !value.is_empty()));
        // `en_ZA.UTF-8` or `de_DE@euro`. `C` and `POSIX` name no region.
        let name = set.and_then(|value| value.split(['.', '@']).next().map(|name| name.replace('_', "-")));
        Self { name: name.filter(|name| !matches!(name.as_str(), "C" | "POSIX")), ..Self::default() }
    }

    /// The region's profile, or that of en-US for a region we have none for, with what the user changed.
    pub fn profile(&self) -> FormatProfile {
        let mut profile = self.name.as_deref().and_then(FormatProfile::for_culture)
            .or_else(|| FormatProfile::for_culture("en-US"))
            .expect("the en-US profile");
        if let Some([decimal, thousands, list]) = &self.separators {
            if let Some(own) = profile.with_separators(decimal, thousands)
                && (own.decimal_separator, own.thousands_separator) != (profile.decimal_separator, profile.thousands_separator)
            {
                profile = own;
            }
            // Between arguments Excel uses a semicolon where the comma is the decimal separator.
            profile.list_separator = if list == ";" || profile.decimal_separator == "," { ";" } else { "," };
        }
        if let Some((symbol, positive, negative)) = &self.currency {
            set_currency(&mut profile, symbol, *positive, *negative);
        }
        // Windows lets the user override the short date independently of
        // currency and numeric separators. Use a supported date pattern only.
        if let Some(pattern) = &self.short_date
            && let Some(date) = CANONICAL_LOCALE_IDS
                .into_iter()
                .map(format_profile)
                .find(|p| p.short_date_pattern == pattern)
        {
            profile.short_date_pattern = date.short_date_pattern;
            profile.short_date_order = date.short_date_order;
            profile.date_separator = date.date_separator;
        }
        profile
    }
}

/// Take the currency Windows reports: `positive` is LOCALE_ICURRENCY and `negative` LOCALE_INEGCURR.
fn set_currency(profile: &mut FormatProfile, symbol: &str, positive: u32, negative: u32) {
    if !symbol.is_empty() {
        profile.currency_symbol = kept(symbol);
    }
    let Some((placement, spacing)) = (match positive {
        0 => Some((CurrencyPlacement::Before, CurrencySpacing::None)),
        1 => Some((CurrencyPlacement::After, CurrencySpacing::None)),
        2 => Some((CurrencyPlacement::Before, CurrencySpacing::Space)),
        3 => Some((CurrencyPlacement::After, CurrencySpacing::Space)),
        _ => None,
    }) else {
        return;
    };
    (profile.currency_placement, profile.currency_spacing) = (placement, spacing);
    profile.currency_negative_pattern = match negative {
        0 | 4 | 14 | 15 => Negative::Parentheses,
        1 | 5 | 8 | 9 => Negative::LeadingMinus,
        2 | 12 => Negative::MinusOnAmount,
        3 | 7 | 10 | 11 => Negative::TrailingMinus,
        // `1.1-$` and `1.1- $`, which no profile has.
        _ => profile.currency_negative_pattern,
    };
}

/// `symbol` for the life of the program, stored once however often it is read.
fn kept(symbol: &str) -> &'static str {
    static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut held = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(same) = held.iter().find(|own| **own == symbol) {
        return same;
    }
    let own: &'static str = Box::leak(symbol.into());
    held.push(own);
    own
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    /// Native-only: the locale variables of a Linux or macOS session.
    #[test]
    fn dc_7qjbm_the_session_locale_names_the_region() {
        let of = |set: &[(&str, &str)]| {
            Region::of_locale(|name| set.iter().find(|(own, _)| *own == name).map(|(_, value)| (*value).to_owned())).profile()
        };
        for (set, culture) in [
            (&[("LANG", "en_ZA.UTF-8")][..], "en-ZA"),
            (&[("LANG", "de_DE@euro")], "de-DE"),
            (&[("LANG", "de_DE.UTF-8"), ("LC_NUMERIC", "en_GB.UTF-8")], "en-GB"),
            (&[("LANG", "de_DE.UTF-8"), ("LC_NUMERIC", "en_GB.UTF-8"), ("LC_ALL", "fr_FR.UTF-8")], "fr-FR"),
            (&[("LANG", "de_DE.UTF-8"), ("LC_ALL", "")], "de-DE"),
            (&[("LANG", "C.UTF-8")], "en-US"),
            (&[("LANG", "POSIX")], "en-US"),
            (&[("LANG", "tlh")], "en-US"),
            (&[], "en-US"),
        ] {
            assert_eq!(Some(of(set)), FormatProfile::for_culture(culture), "{set:?}");
        }
    }
}
