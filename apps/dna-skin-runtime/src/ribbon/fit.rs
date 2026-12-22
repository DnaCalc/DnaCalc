//! Which groups of a ribbon tab are drawn as one button when the window is too narrow for all of them.
//!
//! A group is drawn in full, or as one button with its name that opens the whole group below it. This says
//! only which groups give way; the window measures the widths and draws both forms.
//!
//! The order in which Excel's groups give way at each width has not been measured. Until a profile states
//! one, the last group gives way first.

/// The measured widths of one group, in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupWidth {
    /// Drawn with all its controls.
    pub full: f64,
    /// Drawn as one button.
    pub button: f64,
}

/// Half a pixel: widths are measured in fractions, and a tab that fits by that much fits.
const SLACK: f64 = 0.5;

/// For each group, whether it is drawn as one button so that the tab is no wider than `room`.
///
/// `order` names the groups by position in the order they give way; a group it leaves out gives way after
/// those it names, the last such group first. A position past the end and a second mention are skipped.
/// A group that is no narrower as a button stays in full: folding it would gain nothing. When every group
/// that can give way has done so and the tab is still too wide, that is the answer; the window clips it.
pub fn folded(groups: &[GroupWidth], order: &[usize], room: f64) -> Vec<bool> {
    let mut folded = vec![false; groups.len()];
    let mut width: f64 = groups.iter().map(|group| group.full).sum();
    let mut turn: Vec<usize> = Vec::with_capacity(groups.len());
    for at in order.iter().copied().chain((0..groups.len()).rev()) {
        if at < groups.len() && !turn.contains(&at) {
            turn.push(at);
        }
    }
    for at in turn {
        if width <= room + SLACK {
            break;
        }
        let group = groups[at];
        if group.button < group.full {
            folded[at] = true;
            width -= group.full - group.button;
        }
    }
    folded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(full: &[f64]) -> Vec<GroupWidth> {
        full.iter().map(|full| GroupWidth { full: *full, button: 60.0 }).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__groups_give_way_from_the_last_until_the_tab_fits_and_come_back_when_it_is_wider() {
        let groups = widths(&[100.0, 300.0, 200.0, 250.0]);
        assert_eq!(folded(&groups, &[], 850.0), [false, false, false, false]);
        assert_eq!(folded(&groups, &[], 850.4), [false, false, false, false]);
        // 850 wide in full. One pixel short: the last group gives 190.
        assert_eq!(folded(&groups, &[], 849.0), [false, false, false, true]);
        assert_eq!(folded(&groups, &[], 660.0), [false, false, false, true]);
        assert_eq!(folded(&groups, &[], 659.0), [false, false, true, true]);
        // The first in full and three buttons are 280 wide.
        assert_eq!(folded(&groups, &[], 280.0), [false, true, true, true]);
        assert_eq!(folded(&groups, &[], 279.0), [true, true, true, true]);
        // Narrower than four buttons: all four, and no more can be done.
        assert_eq!(folded(&groups, &[], 100.0), [true, true, true, true]);
        // The same widths again, wider: nothing is remembered.
        assert_eq!(folded(&groups, &[], 900.0), [false, false, false, false]);
        assert_eq!(folded(&[], &[], 10.0), Vec::<bool>::new());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__a_stated_order_comes_first_and_a_group_no_narrower_as_a_button_stays() {
        let groups = widths(&[100.0, 300.0, 200.0, 250.0]);
        assert_eq!(folded(&groups, &[1], 849.0), [false, true, false, false]);
        // The second gives 240, then the unnamed groups from the last: 190 more makes 420 wide.
        assert_eq!(folded(&groups, &[1, 9, 1], 500.0), [false, true, false, true]);
        let mut small = groups.clone();
        small[3] = GroupWidth { full: 50.0, button: 60.0 };
        // 650 in full. The last is narrower in full than as a button, so the third gives way instead.
        assert_eq!(folded(&small, &[], 600.0), [false, false, true, false]);
    }
}
