//! Which version of Excel a calculation answers as, and the changes between versions that functions
//! follow (dc-ztvv.26, docs/design/excel-versions.md).
//!
//! A function never compares versions itself: it declares
//! [`ContextFacility::ExcelVersion`](calc_catalogue::ContextFacility::ExcelVersion) and asks whether the
//! version [has a change](ExcelVersion::has). What is known about when a change came is in [`Change`]'s
//! list alone, so later knowledge corrects one line there and no function.

/// A version of Excel for Windows under the name Microsoft gives it, year and month: 2611. The default
/// is the newest that DNA Calc knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExcelVersion(u16);

/// Every version that can be chosen, oldest first, with its build: 20625 is the third part of
/// 16.0.20625. (Microsoft's update history for Microsoft 365 Apps, read 2026-12-24.)
const KNOWN: [(ExcelVersion, u32); 7] = [
    (ExcelVersion(2606), 20131),
    (ExcelVersion(2607), 20228),
    (ExcelVersion(2608), 20326),
    (ExcelVersion(2609), 20430),
    (ExcelVersion(2610), 20527),
    (ExcelVersion(2611), 20625),
    (ExcelVersion(2612), 20729),
];

impl ExcelVersion {
    /// The newest version DNA Calc knows, whose answers it gives unless another is chosen.
    pub const NEWEST: Self = KNOWN[KNOWN.len() - 1].0;

    /// Every version that can be chosen, oldest first.
    pub fn known() -> impl DoubleEndedIterator<Item = Self> + ExactSizeIterator {
        KNOWN.into_iter().map(|(version, _)| version)
    }

    /// The version of this name, 2611 for one, when it can be chosen.
    pub fn named(name: u32) -> Option<Self> {
        Self::known().find(|version| version.name() == name)
    }

    /// Year and month, 2611 for one.
    pub const fn name(self) -> u32 {
        self.0 as u32
    }

    /// The build that `Application.Build` gives.
    pub fn build(self) -> u32 {
        KNOWN.into_iter().find(|(version, _)| *version == self).map_or(0, |(_, build)| build)
    }

    /// Whether this version answers by the newer rule of `change`. A version between the last one seen
    /// with the older rule and the first seen with the newer takes the older.
    pub(crate) fn has(self, change: Change) -> bool {
        self.build() >= change.seen().newer
    }
}

impl Default for ExcelVersion {
    fn default() -> Self {
        Self::NEWEST
    }
}

impl std::fmt::Display for ExcelVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A change in what Excel answers, shown by the same formula under the same settings in both versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// DATE gives #NUM! for a year from 10000 on and for one below -32768. Before, a year from 10000 on
    /// counted as 10000, which a month below 1 brings back into the calendar, and a negative year kept
    /// its low 16 bits. (5,042 inputs, each asked in both: witness-differences.tsv.)
    DateYearRange,
    /// FIELDVALUE gives the error it is given as the value. Before, that was #FIELD! as any other value.
    /// (The same formula asked in both, and like ones in each: tests/excel_versions.rs.)
    FieldValueError,
}

/// The builds a change was seen between.
struct Seen {
    /// The last build seen with the older rule.
    #[cfg_attr(not(test), allow(dead_code))]
    older: u32,
    /// The first build seen with the newer rule.
    newer: u32,
}

impl Change {
    const fn seen(self) -> Seen {
        match self {
            Self::DateYearRange => Seen { older: 20430, newer: 20527 },
            Self::FieldValueError => Seen { older: 20625, newer: 20729 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_change_holds_from_the_first_version_seen_with_it() {
        assert_eq!(ExcelVersion::default(), ExcelVersion::NEWEST);
        assert!(KNOWN.is_sorted_by_key(|(version, build)| (version.0, *build)));
        assert_eq!(ExcelVersion::named(2611).map(ExcelVersion::build), Some(20625));
        assert_eq!(ExcelVersion::named(2600), None);
        for change in [Change::DateYearRange, Change::FieldValueError] {
            let seen = change.seen();
            assert!(seen.older < seen.newer);
            for version in ExcelVersion::known() {
                assert_eq!(version.has(change), version.build() > seen.older);
            }
            assert!(ExcelVersion::NEWEST.has(change));
        }
    }
}
