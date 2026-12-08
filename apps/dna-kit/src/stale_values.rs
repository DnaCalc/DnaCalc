//! Format Stale Values (dc-1oo1j): Excel's application setting under Formulas > Calculation
//! Options, on unless turned off. While it is on, Excel draws a stale value (one whose formula
//! has not been calculated since what it reads changed) with a strikethrough in Manual and
//! Partial calculation; F9 or a completed calculation clears it, and turning the setting off
//! only stops the drawing (https://support.microsoft.com/en-us/excel/stale-value-formatting).
//!
//! One setting for the page, as Excel has one for the application: the Formula Explorer's
//! Calculation Options menu changes it and the Classic grid reads it. It is kept in this
//! browser's storage, as the Explorer's calculation mode is.

use calc_skin::query::CalcMode;
use leptos::prelude::*;

/// The storage key; the value is `off` while the setting is off, and absent otherwise.
pub const KEY: &str = "dnacalc.format-stale-values";

thread_local! {
    // Reference counted rather than owned by a component, so it outlives the view that first
    // reads it (the docked Explorer and the grid mount and unmount on their own).
    static FORMAT_STALE_VALUES: ArcRwSignal<bool> = ArcRwSignal::new(stored());
}

fn stored() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        storage().and_then(|storage| storage.get_item(KEY).ok().flatten()).as_deref() != Some("off")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Whether Format Stale Values is on, read reactively.
pub fn format_stale_values() -> bool {
    FORMAT_STALE_VALUES.with(|setting| setting.get())
}

/// Turns Format Stale Values on or off, and remembers it in this browser.
pub fn set_format_stale_values(on: bool) {
    FORMAT_STALE_VALUES.with(|setting| setting.set(on));
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let _ = if on { storage.remove_item(KEY) } else { storage.set_item(KEY, "off") };
    }
}

/// Whether a workbook in this calculation mode draws its stale cells struck through: Excel does
/// in Manual and in Partial (Automatic Except for Data Tables) calculation, while the setting is
/// on. Automatic calculation brings a stale cell up to date itself and draws none.
pub fn strikes_stale_cells(mode: CalcMode, format_stale_values: bool) -> bool {
    format_stale_values && matches!(mode, CalcMode::Manual | CalcMode::AutomaticExceptTables)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test;

    /// dc-1oo1j: Format Stale Values is on unless turned off, and turning it off is seen by the
    /// next read.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn dc_1oo1j_format_stale_values_is_on_until_turned_off() {
        set_format_stale_values(true);
        assert!(format_stale_values());
        set_format_stale_values(false);
        assert!(!format_stale_values());
        set_format_stale_values(true);
        assert!(format_stale_values());
    }

    /// dc-1oo1j: Excel strikes stale cells through in Manual and Partial calculation only, and
    /// only while Format Stale Values is on.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn dc_1oo1j_stale_cells_are_struck_in_manual_and_partial_calculation() {
        assert!(strikes_stale_cells(CalcMode::Manual, true));
        assert!(strikes_stale_cells(CalcMode::AutomaticExceptTables, true));
        assert!(!strikes_stale_cells(CalcMode::Automatic, true));
        for mode in [CalcMode::Automatic, CalcMode::AutomaticExceptTables, CalcMode::Manual] {
            assert!(!strikes_stale_cells(mode, false), "{mode:?} with the setting off");
        }
    }
}
