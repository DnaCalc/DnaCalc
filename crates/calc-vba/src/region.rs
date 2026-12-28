//! The region macros write and read dates and numbers in: the workbook's, as its worksheet functions have it.
//!
//! On Windows CalcVBA asks the system when the workbook has the person's own region, because the system also knows what they
//! changed in the Region dialog. For another region, and on other systems, where it knows the United States and South Africa
//! alone, the region comes from calc-func's profiles. What those leave
//! out (`FormatProfile::system_long_date` and `system_time`, where Excel has not been asked) is written in the usual order
//! of a European date, with 24 hours.

use calc_func::locale::{DateComponentOrder, FormatProfile, LocaleId};
use calcvba_runtime::regional::{DateOrder, RegionalSettings, with_shared_settings};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

thread_local! {
    /// The region of the workbooks on this thread. It is the program's, as Windows' region is Excel's.
    static CHOSEN: Cell<Option<FormatProfile>> = const { Cell::new(None) };
    /// The region whose settings are in force: a macro runs inside another's call.
    static IN_FORCE: Cell<Option<LocaleId>> = const { Cell::new(None) };
    static BUILT: RefCell<Option<(FormatProfile, Rc<RegionalSettings>)>> = const { RefCell::new(None) };
}

/// Gives the macros of this thread the region of the workbook they come with.
pub fn set_region(profile: Option<FormatProfile>) {
    CHOSEN.set(profile.filter(|profile| !is_the_systems(profile.id)));
}

/// Whether this is the region of the person's Windows, which then tells more than the profile. A region that calc-func does
/// not have is the United States' in the programs.
fn is_the_systems(region: LocaleId) -> bool {
    cfg!(windows)
        && calcvba_runtime::regional::effective_lcid(0).is_some_and(|system| {
            let known = u16::try_from(system).ok().and_then(LocaleId::from_excel_lcid);
            known.unwrap_or(LocaleId::EnUs) == region
        })
}

/// Runs macro code in the region chosen.
pub(crate) fn in_region<T>(call: impl FnOnce() -> T) -> T {
    let Some(profile) = CHOSEN.get().filter(|profile| IN_FORCE.get() != Some(profile.id)) else { return call() };
    let settings = BUILT.with_borrow_mut(|built| match built {
        Some((of, settings)) if *of == profile => Rc::clone(settings),
        _ => Rc::clone(&built.insert((profile, Rc::new(settings(&profile)))).1),
    });
    struct Restore(Option<LocaleId>);
    impl Drop for Restore {
        fn drop(&mut self) {
            IN_FORCE.set(self.0);
        }
    }
    let _restore = Restore(IN_FORCE.replace(Some(profile.id)));
    with_shared_settings(settings, call)
}

fn settings(profile: &FormatProfile) -> RegionalSettings {
    match profile.id {
        LocaleId::EnUs => return RegionalSettings::en_us(),
        LocaleId::EnZa => return RegionalSettings::en_za(),
        _ => {}
    }
    let long_time = profile.system_time.map_or_else(|| "HH:mm:ss".to_owned(), pattern);
    let [am, pm] = profile.day_halves().map(str::to_owned);
    RegionalSettings {
        date_order: match profile.short_date_order {
            DateComponentOrder::Mdy => DateOrder::MonthDayYear,
            DateComponentOrder::Dmy => DateOrder::DayMonthYear,
            DateComponentOrder::Ymd => DateOrder::YearMonthDay,
        },
        short_date: profile.short_date_pattern.into(),
        long_date: profile.system_long_date.map_or_else(|| "dddd, d MMMM yyyy".to_owned(), pattern),
        medium_time: if long_time.contains('H') { "hh:mm tt" } else { "h:mm tt" }.into(),
        long_time,
        am,
        pm,
        months: profile.month_names(false),
        abbreviated_months: profile.month_names(true),
        weekdays: profile.weekday_names(false),
        abbreviated_weekdays: profile.weekday_names(true),
        decimal_separator: profile.decimal_separator.into(),
        group_separator: profile.thousands_separator.into(),
        currency_symbol: profile.currency_symbol.into(),
        two_digit_year_max: profile.two_digit_year_pivot.map_or(2049, i64::from),
        // Only Thailand has none, and calc-func has no profile of it.
        points_in_times: true,
    }
}

/// A format code of the system's dates and times as Windows writes the pattern.
fn pattern(code: &str) -> String {
    let twelve = code.contains("AM/PM");
    let code = code.replace("AM/PM", "tt").replace('\\', "").replace('"', "'");
    if code.contains(':') {
        if twelve { code } else { code.replace('h', "H") }
    } else {
        code.replace('m', "M")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_region_the_worksheet_functions_know_has_settings_for_macros() {
        for tag in ["de-DE", "en-GB", "fr-FR", "ja-JP", "tr-TR", "pl-PL", "hu-HU"] {
            let profile = FormatProfile::for_culture(tag).expect(tag);
            let own = settings(&profile);
            assert!(own.months.iter().chain(&own.abbreviated_weekdays).all(|name| !name.is_empty()), "{tag}");
        }
        let germany = settings(&FormatProfile::for_culture("de-DE").unwrap());
        assert_eq!((germany.months[2].as_str(), germany.weekdays[0].as_str()), ("März", "Sonntag"));
        assert_eq!((germany.long_date.as_str(), germany.long_time.as_str()), ("dddd, d. MMMM yyyy", "HH:mm:ss"));
        let japan = settings(&FormatProfile::for_culture("ja-JP").unwrap());
        assert_eq!((japan.long_date.as_str(), japan.long_time.as_str()), ("yyyy'年'M'月'd'日'", "H:mm:ss"));
    }
}
