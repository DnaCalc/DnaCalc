//! Contextual tabs: the tabs a ribbon shows only while a kind of thing is selected, such as a chart or a table.
//! A profile names them in `contextual_sets`, each set with `when: "target:<kind>"`. The window says which
//! kinds are selected now; what the tab strip shows and which tab stays open is decided here, apart from any
//! drawing.

use super::{RibbonProfile, Section};
use calc_skin::ViewToolbar;

/// The tabs of one set, as a ribbon draws them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextTabs {
    pub set: String,
    /// The name over the set's tabs.
    pub label: String,
    /// The kind of selection that brings the tabs up. `None` while nothing does: the set never shows.
    pub target: Option<String>,
    pub tabs: Vec<ViewToolbar>,
}

/// The kind a set's `when` names: `target:chart` gives `chart`. Anything else brings no tab up.
pub fn target(when: &str) -> Option<&str> {
    let kind = when.trim().strip_prefix("target:")?;
    (!kind.is_empty() && kind.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')).then_some(kind)
}

impl RibbonProfile {
    /// The contextual sets with the tabs that have something to show, in the profile's order.
    pub fn contextual(&self) -> Vec<ContextTabs> {
        let resolved = self.resolve();
        self.contextual_sets.iter().filter_map(|set| {
            let tabs: Vec<ViewToolbar> = resolved.controls.iter()
                .filter(|control| control.parent.is_none() && !control.hidden && !control.uncaptioned
                    && matches!(&control.section, Section::Contextual(key) if *key == set.key))
                .filter_map(|tab| {
                    let items = resolved.tab_items(&tab.key);
                    (!items.is_empty()).then(|| ViewToolbar {
                        id: tab.key.clone(), label: tab.label.clone(), keytip: tab.path.clone(), command: None, items,
                    })
                })
                .collect();
            (!tabs.is_empty()).then(|| ContextTabs {
                set: set.key.clone(),
                label: set.label.clone(),
                target: set.when.as_deref().and_then(target).map(str::to_owned),
                tabs,
            })
        }).collect()
    }
}

/// One tab of the strip: its id, and the set it belongs to when it is contextual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StripTab {
    pub id: String,
    pub set: Option<String>,
}

/// The tabs that show their items, in order: the ribbon's own, then those of every set whose kind is selected.
/// A tab that runs a command (File) is not one of them.
pub fn strip(tabs: &[ViewToolbar], sets: &[ContextTabs], selected: &[String]) -> Vec<StripTab> {
    let own = tabs.iter().filter(|tab| tab.command.is_none()).map(|tab| StripTab { id: tab.id.clone(), set: None });
    let brought = sets.iter()
        .filter(|set| set.target.as_ref().is_some_and(|kind| selected.contains(kind)))
        .flat_map(|set| set.tabs.iter().map(|tab| StripTab { id: tab.id.clone(), set: Some(set.set.clone()) }));
    own.chain(brought).collect()
}

/// The tab that is open. `chosen` is the tab the person chose last, and `lasting` the last one they chose that
/// is not contextual. When the selection that brought the chosen tab up goes, the ribbon is back on `lasting`,
/// and with neither it opens on `opening`. Selecting a chart does not move the person off their tab.
pub fn open_tab(strip: &[StripTab], chosen: Option<&str>, lasting: Option<&str>, opening: &str) -> String {
    let there = |id: &&str| strip.iter().any(|tab| tab.id == **id);
    chosen.filter(|id| there(&id)).or(lasting.filter(|id| there(&id))).unwrap_or(opening).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ribbon::{ContextualSet, Placement};

    fn tab(id: &str, command: Option<&str>) -> ViewToolbar {
        ViewToolbar { id: id.into(), label: id.into(), keytip: None, command: command.map(str::to_owned), items: Vec::new() }
    }

    fn set(key: &str, target: Option<&str>, tabs: &[&str]) -> ContextTabs {
        ContextTabs { set: key.into(), label: key.into(), target: target.map(str::to_owned), tabs: tabs.iter().map(|id| tab(id, None)).collect() }
    }

    fn ids(strip: &[StripTab]) -> Vec<String> {
        strip.iter().map(|tab| match &tab.set {
            Some(set) => format!("{}@{set}", tab.id),
            None => tab.id.clone(),
        }).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_sei2d__a_sets_tabs_show_while_its_kind_is_selected_and_the_person_keeps_their_tab() {
        let tabs = [tab("file", Some("file.page")), tab("home", None), tab("insert", None)];
        let sets = [set("chart", Some("chart"), &["chart-design", "chart-format"]), set("table", Some("table"), &["table-design"]),
            set("ink", None, &["ink-tools"])];
        let none = strip(&tabs, &sets, &[]);
        assert_eq!(ids(&none), ["home", "insert"]);
        let chart = strip(&tabs, &sets, &["chart".into()]);
        assert_eq!(ids(&chart), ["home", "insert", "chart-design@chart", "chart-format@chart"]);
        let both = strip(&tabs, &sets, &["table".into(), "chart".into()]);
        assert_eq!(ids(&both), ["home", "insert", "chart-design@chart", "chart-format@chart", "table-design@table"]);

        // Selecting the chart leaves the person on Insert; choosing Chart Design shows it.
        assert_eq!(open_tab(&chart, Some("insert"), Some("insert"), "home"), "insert");
        assert_eq!(open_tab(&chart, Some("chart-design"), Some("insert"), "home"), "chart-design");
        // The chart is deselected: back on the tab they were on before, not on the first tab.
        assert_eq!(open_tab(&none, Some("chart-design"), Some("insert"), "home"), "insert");
        // The chart is selected again: the tab they chose for it is open again.
        assert_eq!(open_tab(&chart, Some("chart-design"), Some("insert"), "home"), "chart-design");
        // Nothing chosen yet, or a tab that no longer exists.
        assert_eq!(open_tab(&none, None, None, "home"), "home");
        assert_eq!(open_tab(&none, Some("gone"), Some("gone-too"), "home"), "home");
        // File runs a command and is never the open tab.
        assert_eq!(open_tab(&none, Some("file"), None, "home"), "home");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_sei2d__a_profiles_sets_become_tabs_with_the_groups_of_their_places() {
        assert_eq!((target("target:chart"), target(" target:pivot-table "), target("target:"), target("view:classic"), target("target:Chart")),
            (Some("chart"), Some("pivot-table"), None, None, None));
        // The built-in profile, with a set made of places it already has: the Font group under a tab of its own.
        let mut profile = RibbonProfile::excel().clone();
        let home = profile.tabs.iter().find(|tab| tab.children.iter().any(|group| !group.children.is_empty())).unwrap().clone();
        let group = home.children.iter().find(|group| !group.children.is_empty()).unwrap().clone();
        let rekey = |place: &Placement, prefix: &str| {
            fn walk(place: &Placement, prefix: &str) -> Placement {
                let mut copy = place.clone();
                copy.key = format!("{prefix}{}", place.key);
                copy.keytip = None;
                copy.children = place.children.iter().map(|child| walk(child, prefix)).collect();
                copy
            }
            walk(place, prefix)
        };
        let mut design = rekey(&home, "ctx-");
        design.children = vec![rekey(&group, "ctx-")];
        profile.contextual_sets = vec![
            ContextualSet { key: "chart-tools".into(), label: "Chart Tools".into(), when: Some("target:chart".into()), tabs: vec![design.clone()] },
            ContextualSet { key: "later".into(), label: "Later".into(), when: None, tabs: vec![rekey(&design, "later-")] },
            ContextualSet { key: "empty".into(), label: "Empty".into(), when: Some("target:table".into()), tabs: Vec::new() },
        ];
        let sets = profile.contextual();
        assert_eq!(sets.iter().map(|set| (set.set.as_str(), set.target.as_deref(), set.tabs.len())).collect::<Vec<_>>(),
            [("chart-tools", Some("chart"), 1), ("later", None, 1)]);
        let tab = &sets[0].tabs[0];
        assert_eq!(tab.id, design.key);
        assert!(tab.items.iter().any(|item| item.command.is_some()), "the group's commands are in the tab");
        // The ordinary tabs are as they were.
        assert_eq!(profile.snapshot().tabs, RibbonProfile::excel().snapshot().tabs);
    }
}
