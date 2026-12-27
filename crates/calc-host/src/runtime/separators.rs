//! `Application.UseSystemSeparators`, `DecimalSeparator` and `ThousandsSeparator`: the separators that a macro gives the
//! application in place of the region's.
//!
//! Every workbook calculates, reads entries and shows numbers with them. Macro code itself (`CStr`, `Format`) keeps the
//! region's, as in Excel, where those functions ask Windows.
use crate::automation::HostRuntime;
use crate::{FormatProfile, SessionCommand, SkinIntent};

#[derive(Default)]
pub(crate) struct Separators {
    /// The region of the application, with the separators of the person's system.
    region: Option<FormatProfile>,
    /// The macro's own, whether they are in use or not.
    own: Option<(String, String)>,
    /// `UseSystemSeparators` is False.
    in_use: bool,
}

fn american() -> FormatProfile {
    calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs)
}

impl Separators {
    fn system(&self) -> (String, String) {
        let region = self.region.unwrap_or_else(american);
        (region.decimal_separator.to_owned(), region.thousands_separator.to_owned())
    }

    /// What `DecimalSeparator` and `ThousandsSeparator` answer: the macro's own, also while the system's are in use.
    fn named(&self) -> (String, String) {
        self.own.clone().unwrap_or_else(|| self.system())
    }

    /// The region that workbooks have.
    fn active(&self) -> Option<FormatProfile> {
        let region = self.region.unwrap_or_else(american);
        match self.own.as_ref().filter(|_| self.in_use) {
            Some((decimal, thousands)) => region.with_separators(decimal, thousands),
            None => Some(region),
        }
    }
}

/// What a macro changes.
pub(crate) enum SeparatorChange {
    System(bool),
    Decimal(String),
    Thousands(String),
}

impl HostRuntime {
    /// Whether the system's separators are in use, and the decimal and the thousands separator.
    pub(crate) fn separators(&self) -> (bool, String, String) {
        let held = self.app.separators.borrow();
        let (decimal, thousands) = held.named();
        (!held.in_use, decimal, thousands)
    }

    /// The region that macro code has: `region`, a workbook's, without the separators that a macro gave the application.
    pub fn region_of_code(&self, region: Option<FormatProfile>) -> Option<FormatProfile> {
        let held = self.app.separators.borrow();
        if held.in_use && region.is_some() && held.active() == region { held.region } else { region }
    }

    /// The region `region`, which a workbook or the program comes with, as the application's workbooks have it.
    pub(super) fn region_in_use(&self, region: Option<FormatProfile>) -> Option<FormatProfile> {
        let mut held = self.app.separators.borrow_mut();
        if region.is_none() || (held.in_use && held.active() == region) {
            return region;
        }
        held.region = region;
        held.active()
    }

    /// Changes the separators. An empty text changes nothing, and of a longer one the first character counts. The answer is the region for the workbook `own`, which the caller gives it; the others have
    /// it.
    pub(crate) fn change_separators(&self, own: u64, change: SeparatorChange) -> Option<FormatProfile> {
        let region = {
            let mut held = self.app.separators.borrow_mut();
            let first = |text: &str| text.chars().next().map(String::from);
            let (mut names, was) = (held.own.clone().unwrap_or_else(|| held.system()), (held.own.clone(), held.in_use));
            match change {
                SeparatorChange::System(on) => held.in_use = !on,
                SeparatorChange::Decimal(text) => names.0 = first(&text).unwrap_or(names.0),
                SeparatorChange::Thousands(text) => names.1 = first(&text).unwrap_or(names.1),
            }
            held.own = Some(names);
            let Some(region) = held.active() else {
                (held.own, held.in_use) = was;
                return None;
            };
            region
        };
        self.app.regional.borrow_mut().locale = Some(region);
        self.calculate_beside(own, &SkinIntent::SetRegion(region), None);
        Some(region)
    }

    /// Gives a workbook that is opened the application's separators.
    pub(super) fn settle_region(&self, session: &std::cell::RefCell<crate::HostSession>) {
        let Some(region) = session.borrow().host().options().locale else { return };
        if let Some(active) = self.region_in_use(Some(region)).filter(|active| *active != region)
            && let Ok(mut session) = session.try_borrow_mut()
        {
            session.execute(SessionCommand::SetRegion(active));
        }
    }
}
