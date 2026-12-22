//! How the groups of a ribbon tab give way when the window is too narrow for all of them.
//!
//! A group is drawn in full, in a reduced form, or as one button with its name that opens the whole group
//! below it. A tab has an order of steps: each names a group and the form it takes next. Steps are taken in
//! that order, one at a time, until the groups fit. This says which steps are taken; the window measures the
//! widths and draws the forms.
//!
//! The order for Home, Insert, Formulas and Data is Excel's, measured (`data/excel-365.scaling.json`). The
//! forms are this ribbon's nearest to what Excel does at each step, and the widths are this ribbon's own, so
//! the window widths at which a step is taken are not Excel's. A tab without a measured order turns its
//! groups into buttons from the last.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{ControlKind, RibbonProfile};

/// The form in which a group is one button.
pub const BUTTON: &str = "button";

/// One step of a tab: a group, by the key of its place, and the form it takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub group: String,
    /// `button`, or the names of the reductions with a space between (`stack`, `bare`, `slim`).
    pub form: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Measured {
    #[allow(dead_code)]
    source: String,
    /// By the tab's `idMso`: the group's `idMso` and its form.
    tabs: BTreeMap<String, Vec<(String, String)>>,
}

/// The measured steps of a profile's tabs, by the key of each tab's place. A tab or group the profile does
/// not place is left out.
pub fn steps(profile: &RibbonProfile) -> BTreeMap<String, Vec<Step>> {
    let measured: Measured = serde_json::from_slice(include_bytes!("../../data/excel-365.scaling.json")).expect("the measured steps parse");
    let resolved = profile.resolve();
    let mut steps = BTreeMap::new();
    for tab in resolved.controls.iter().filter(|control| control.kind == ControlKind::Tab && control.parent.is_none()) {
        let Some(order) = measured.tabs.get(&tab.def) else { continue };
        let groups: BTreeMap<&str, &str> = resolved.controls.iter()
            .filter(|control| control.kind == ControlKind::Group && control.parent.as_deref() == Some(tab.key.as_str()))
            .map(|group| (group.def.as_str(), group.key.as_str()))
            .collect();
        let order: Vec<Step> = order.iter()
            .filter_map(|(group, form)| Some(Step { group: (*groups.get(group.as_str())?).to_owned(), form: form.clone() }))
            .collect();
        if !order.is_empty() {
            steps.insert(tab.key.clone(), order);
        }
    }
    steps
}

/// The steps of one drawn tab, by group position: for each group the forms it takes after the full one, and
/// the order in which the groups take them (a group's position, once for each of its forms).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub forms: Vec<Vec<String>>,
    pub order: Vec<usize>,
}

impl Plan {
    /// `groups` are the keys of the drawn groups in their order. Without steps, each group becomes one
    /// button, the last first. A step for a group that is not drawn is left out.
    pub fn of(groups: &[String], steps: Option<&[Step]>) -> Self {
        let mut plan = Plan { forms: vec![Vec::new(); groups.len()], order: Vec::new() };
        match steps {
            Some(steps) => {
                for step in steps {
                    if let Some(at) = groups.iter().position(|group| *group == step.group) {
                        plan.forms[at].push(step.form.clone());
                        plan.order.push(at);
                    }
                }
            }
            None => {
                for at in (0..groups.len()).rev() {
                    plan.forms[at].push(BUTTON.to_owned());
                    plan.order.push(at);
                }
            }
        }
        plan
    }

    /// The form of a group at a level: level 0 is the full form, which has no name.
    pub fn form(&self, group: usize, level: usize) -> &str {
        level.checked_sub(1).and_then(|at| self.forms.get(group)?.get(at)).map_or("", String::as_str)
    }

    /// Whether a group at a level is one button.
    pub fn is_button(&self, group: usize, level: usize) -> bool {
        self.form(group, level) == BUTTON
    }

    /// The level of each group so that the tab is no wider than `room`: steps are taken in order while the
    /// groups together are too wide. `width` gives a group's width at a level. A group that would be no
    /// narrower as a button stays as it is, since folding it would gain nothing; a reduced form is taken as
    /// it comes, as Excel takes one that is wider. When every step is taken and the tab is still too wide,
    /// that is the answer.
    pub fn levels(&self, room: f64, width: &mut dyn FnMut(usize, usize) -> f64) -> Vec<usize> {
        let mut levels = vec![0; self.forms.len()];
        let mut widths: Vec<f64> = (0..self.forms.len()).map(|group| width(group, 0)).collect();
        for group in self.order.iter().copied() {
            if widths.iter().sum::<f64>() <= room + SLACK {
                break;
            }
            let next = levels[group] + 1;
            let wide = width(group, next);
            if self.is_button(group, next) && wide >= widths[group] {
                continue;
            }
            levels[group] = next;
            widths[group] = wide;
        }
        levels
    }
}

/// Half a pixel: widths are measured in fractions, and a tab that fits by that much fits.
const SLACK: f64 = 0.5;

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__without_measured_steps_groups_become_buttons_from_the_last_until_the_tab_fits() {
        let plan = Plan::of(&keys(&["a", "b", "c", "d"]), None);
        assert_eq!(plan.order, [3, 2, 1, 0]);
        let full = [100.0, 300.0, 200.0, 250.0];
        let mut width = |group: usize, level: usize| if level == 0 { full[group] } else { 60.0 };
        assert_eq!(plan.levels(850.0, &mut width), [0, 0, 0, 0]);
        assert_eq!(plan.levels(850.4, &mut width), [0, 0, 0, 0]);
        // 850 wide in full. One pixel short: the last group gives 190.
        assert_eq!(plan.levels(849.0, &mut width), [0, 0, 0, 1]);
        assert_eq!(plan.levels(660.0, &mut width), [0, 0, 0, 1]);
        assert_eq!(plan.levels(659.0, &mut width), [0, 0, 1, 1]);
        // The first in full and three buttons are 280 wide.
        assert_eq!(plan.levels(280.0, &mut width), [0, 1, 1, 1]);
        assert_eq!(plan.levels(279.0, &mut width), [1, 1, 1, 1]);
        // Narrower than four buttons: all four, and no more can be done.
        assert_eq!(plan.levels(100.0, &mut width), [1, 1, 1, 1]);
        // Wider again: nothing is remembered.
        assert_eq!(plan.levels(900.0, &mut width), [0, 0, 0, 0]);
        assert!(plan.is_button(3, 1) && !plan.is_button(3, 0));
        // A group narrower in full than as a button stays, and the one before it gives way instead.
        let mut width = |group: usize, level: usize| match (group, level) {
            (3, 0) => 50.0,
            (_, 0) => full[group],
            _ => 60.0,
        };
        assert_eq!(plan.levels(600.0, &mut width), [0, 0, 1, 0]);
        assert_eq!(Plan::of(&[], None).levels(10.0, &mut |_, _| 0.0), Vec::<usize>::new());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__measured_steps_are_taken_in_their_order_one_form_at_a_time() {
        let step = |group: &str, form: &str| Step { group: group.to_owned(), form: form.to_owned() };
        // The second group reduces twice before the first becomes a button; the third never changes; a step
        // names a group that is not drawn.
        let steps = [step("b", "bare"), step("a", "stack"), step("gone", "button"), step("b", "bare slim"), step("b", BUTTON), step("a", BUTTON)];
        let plan = Plan::of(&keys(&["a", "b", "c"]), Some(&steps));
        assert_eq!(plan.forms, [vec!["stack".to_owned(), BUTTON.to_owned()], vec!["bare".to_owned(), "bare slim".to_owned(), BUTTON.to_owned()], vec![]]);
        assert_eq!(plan.order, [1, 0, 1, 1, 0]);
        assert_eq!((plan.form(1, 0), plan.form(1, 2), plan.form(1, 3), plan.form(2, 1)), ("", "bare slim", BUTTON, ""));
        // Widths: a 200, 120, 50; b 300, 260, 200, 60; c 100.
        let table = [vec![200.0, 120.0, 50.0], vec![300.0, 260.0, 200.0, 60.0], vec![100.0]];
        let mut width = |group: usize, level: usize| table[group][level];
        assert_eq!(plan.levels(600.0, &mut width), [0, 0, 0]);
        assert_eq!(plan.levels(599.0, &mut width), [0, 1, 0]);
        assert_eq!(plan.levels(560.0, &mut width), [0, 1, 0]);
        assert_eq!(plan.levels(559.0, &mut width), [1, 1, 0]);
        assert_eq!(plan.levels(480.0, &mut width), [1, 1, 0]);
        assert_eq!(plan.levels(479.0, &mut width), [1, 2, 0]);
        assert_eq!(plan.levels(419.0, &mut width), [1, 3, 0]);
        assert_eq!(plan.levels(279.0, &mut width), [2, 3, 0]);
        // Every step taken: 210 wide, and the third group stays whatever the room.
        assert_eq!(plan.levels(50.0, &mut width), [2, 3, 0]);
        // A reduced form that is wider is still taken, as Excel's Symbols is.
        let wider = [vec![200.0, 210.0, 50.0], vec![300.0, 260.0, 200.0, 60.0], vec![100.0]];
        assert_eq!(plan.levels(559.0, &mut |group, level| wider[group][level]), [1, 2, 0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__the_built_in_profile_has_excels_order_for_home() {
        let profile = RibbonProfile::excel();
        let steps = steps(profile);
        let resolved = profile.resolve();
        let key = |def: &str| resolved.controls.iter().find(|control| control.def == def && control.section == crate::ribbon::Section::Tabs).unwrap().key.clone();
        let home = &steps[&key("TabHome")];
        let said: Vec<(&str, &str)> = home.iter().map(|step| (step.group.as_str(), step.form.as_str())).collect();
        let (clipboard, editing, cells, alignment, styles, number, font) =
            (key("GroupClipboard"), key("GroupEditingExcel"), key("GroupCells"), key("GroupAlignmentExcel"), key("GroupStyles"), key("GroupNumber"), key("GroupFont"));
        assert_eq!(said, [
            (clipboard.as_str(), "bare"), (editing.as_str(), "bare"), (cells.as_str(), "stack"), (alignment.as_str(), "bare"), (styles.as_str(), "stack"),
            (number.as_str(), "slim"), (editing.as_str(), "bare stack"), (alignment.as_str(), "bare slim"), (font.as_str(), "slim"),
            (editing.as_str(), BUTTON), (cells.as_str(), BUTTON), (number.as_str(), BUTTON), (alignment.as_str(), BUTTON), (font.as_str(), BUTTON), (clipboard.as_str(), BUTTON),
        ]);
        // Styles never becomes one button.
        assert!(!home.iter().any(|step| step.group == styles && step.form == BUTTON));
        // The four measured tabs are placed by this profile.
        for tab in ["TabInsert", "TabFormulas", "TabData"] {
            assert!(steps.contains_key(&key(tab)), "{tab}");
        }
        assert_eq!(steps.len(), 4);
    }
}
