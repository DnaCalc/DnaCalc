//! Page projection of the controls in a loaded workbook RibbonX part.
use calc_host_vba::{RibbonDocument, RibbonElement, RibbonKind};
use dna_calc_protocol::{
    AddinFileCommand,
    AddinRibbonContext, AddinRibbonControl, AddinRibbonGroup, AddinRibbonKind, AddinRibbonSource, AddinRibbonTab,
    AddinWorksheetMenu, WorksheetMenuTarget,
};

pub(crate) fn tabs(addin: &str, document: &RibbonDocument) -> Vec<AddinRibbonTab> {
    let root = &document.root;
    let ribbons = || root.children_of(RibbonKind::Ribbon);
    let normal = ribbons().flat_map(|ribbon| ribbon.children_of(RibbonKind::Tabs))
        .flat_map(|tabs| tabs.children_of(RibbonKind::Tab))
        .map(|tab| (tab, None));
    let contextual = ribbons().flat_map(|ribbon| ribbon.children_of(RibbonKind::ContextualTabs))
        .flat_map(|tabs| tabs.children_of(RibbonKind::TabSet))
        .filter(|set| set.is_table_tab_set() && shown(set))
        .flat_map(|set| set.children_of(RibbonKind::Tab))
        .map(|tab| (tab, Some(AddinRibbonContext::Table)));
    normal.chain(contextual)
        .filter(|(tab, _)| shown(tab))
        .filter_map(|(tab, context)| {
            let id = tab.id()?;
            let built_in = tab.attribute("idMso");
            let groups: Vec<_> = tab
                .children_of(RibbonKind::Group)
                .filter(|group| shown(group))
                .map(|group| AddinRibbonGroup {
                    source: AddinRibbonSource::Workbook {
                        path: addin.to_owned(),
                    },
                    label: label(group),
                    controls: controls(group),
                })
                .filter(|group| !group.controls.is_empty())
                .collect();
            (!groups.is_empty()).then(|| AddinRibbonTab {
                addin: if built_in.is_some() {
                    String::new()
                } else {
                    addin.to_owned()
                },
                id: id.to_owned(),
                label: built_in
                    .and_then(built_in_label)
                    .map_or_else(|| label(tab), str::to_owned),
                context,
                groups,
            })
        })
        .collect()
}

pub(crate) fn quick_access(addin: &str, document: &RibbonDocument) -> Vec<AddinRibbonGroup> {
    let source = AddinRibbonSource::Workbook { path: addin.to_owned() };
    document.root.children_of(RibbonKind::Ribbon)
        .filter(|ribbon| shown(ribbon))
        .flat_map(|ribbon| ribbon.children_of(RibbonKind::QuickAccessToolbar))
        .filter(|toolbar| shown(toolbar))
        .flat_map(|toolbar| toolbar.children.iter())
        .filter(|group| shown(group))
        .filter_map(|group| {
            let controls = controls(group);
            (!controls.is_empty()).then(|| AddinRibbonGroup {
                source: source.clone(),
                label: String::new(),
                controls,
            })
        })
        .collect()
}

pub(crate) fn file_commands(addin: &str, document: &RibbonDocument) -> Vec<AddinFileCommand> {
    document.root.children_of(RibbonKind::Backstage)
        .filter(|backstage| shown(backstage))
        .flat_map(|backstage| backstage.children_of(RibbonKind::Button))
        .filter(|button| shown(button))
        .filter_map(|button| {
            let id = button.id()?;
            Some(AddinFileCommand {
                path: addin.to_owned(),
                id: id.to_owned(),
                label: label(button),
                enabled: button.attribute("onAction").is_some()
                    && !matches!(button.attribute("enabled"), Some("false" | "0")),
                definitive: matches!(button.attribute("isDefinitive"), Some("true" | "1")),
            })
        })
        .collect()
}

pub(crate) fn worksheet_menus(addin: &str, document: &RibbonDocument) -> Vec<AddinWorksheetMenu> {
    document.root.children_of(RibbonKind::ContextMenus)
        .flat_map(|menus| menus.children_of(RibbonKind::ContextMenu))
        .filter(|menu| shown(menu))
        .filter_map(|menu| {
            let target = match menu.attribute("idMso")? {
                "ContextMenuCell" => WorksheetMenuTarget::Cell,
                "ContextMenuColumn" => WorksheetMenuTarget::Column,
                "ContextMenuListRange" => WorksheetMenuTarget::ListRange,
                _ => return None,
            };
            let controls = controls(menu);
            (!controls.is_empty()).then(|| AddinWorksheetMenu {
                target,
                group: AddinRibbonGroup {
                    source: AddinRibbonSource::Workbook { path: addin.to_owned() },
                    label: String::new(),
                    controls,
                },
            })
        })
        .collect()
}

fn built_in_label(id: &str) -> Option<&'static str> {
    Some(match id {
        "TabHome" => "Home",
        "TabInsert" => "Insert",
        "TabPageLayoutExcel" => "Page Layout",
        "TabFormulas" => "Formulas",
        "TabData" => "Data",
        "TabReview" => "Review",
        "TabView" => "View",
        "TabDeveloper" => "Developer",
        "TabAddIns" => "Add-ins",
        _ => return None,
    })
}

fn label(element: &RibbonElement) -> String {
    element
        .attribute("label")
        .or_else(|| element.attribute("screentip"))
        .or_else(|| element.id())
        .unwrap_or_default()
        .into()
}

fn shown(element: &RibbonElement) -> bool {
    !matches!(element.attribute("visible"), Some("false" | "0"))
}

fn controls(parent: &RibbonElement) -> Vec<AddinRibbonControl> {
    let enabled = !matches!(parent.attribute("enabled"), Some("false" | "0"));
    let mut list = Vec::new();
    for element in parent.children.iter().filter(|child| shown(child)) {
        let kind = match element.kind {
            RibbonKind::Button => match (element.attribute("idMso"), element.attribute("onAction")) {
                (Some("SortAscendingExcel"), None) => AddinRibbonKind::TableSort { descending: false },
                (Some("SortDescendingExcel"), None) => AddinRibbonKind::TableSort { descending: true },
                _ => AddinRibbonKind::Button,
            },
            RibbonKind::ToggleButton if element.attribute("idMso") == Some("Filter") => {
                AddinRibbonKind::TableFilter
            }
            RibbonKind::ToggleButton | RibbonKind::CheckBox => AddinRibbonKind::Toggle,
            RibbonKind::Menu => AddinRibbonKind::Menu,
            RibbonKind::ComboBox => AddinRibbonKind::Combo,
            RibbonKind::DropDown => AddinRibbonKind::DropDown,
            RibbonKind::EditBox => AddinRibbonKind::Text,
            RibbonKind::Separator => AddinRibbonKind::Separator,
            RibbonKind::Box | RibbonKind::SplitButton => {
                list.extend(controls(element).into_iter().map(|mut child| {
                    child.enabled &= enabled;
                    child
                }));
                continue;
            }
            _ => continue,
        };
        let id = element.id().unwrap_or_default().to_owned();
        if id.is_empty() && kind != AddinRibbonKind::Separator {
            continue;
        }
        let items = element.children_of(RibbonKind::Item).map(label).collect();
        list.push(AddinRibbonControl {
            id,
            kind,
            enabled: enabled
                && !matches!(element.attribute("enabled"), Some("false" | "0"))
                && match kind {
                    AddinRibbonKind::Button
                    | AddinRibbonKind::Toggle
                    | AddinRibbonKind::DropDown => element.attribute("onAction").is_some(),
                    AddinRibbonKind::Combo | AddinRibbonKind::Text => {
                        element.attribute("onChange").is_some()
                    }
                    _ => true,
                },
            label: match (kind, element.attribute("label")) {
                (AddinRibbonKind::TableSort { descending: false }, None) => "Sort ascending".into(),
                (AddinRibbonKind::TableSort { descending: true }, None) => "Sort descending".into(),
                _ => label(element),
            },
            screentip: element
                .attribute("screentip")
                .unwrap_or_default()
                .to_owned(),
            items,
            children: controls(element),
            pressed: element
                .attribute("pressed")
                .map(|value| matches!(value, "true" | "1")),
            selected: element
                .attribute("selectedItemIndex")
                .and_then(|value| value.parse().ok()),
            text: element.attribute("text").map(str::to_owned),
        });
    }
    list
}

/// Put legacy menu and toolbar items in the same Add-ins tab as RibbonX contributions.
pub(crate) fn command_bars(runtime: &calc_host::automation::HostRuntime) -> Option<AddinRibbonTab> {
    let groups: Vec<_> = runtime
        .command_bar_menus()
        .into_iter()
        .map(|menu| AddinRibbonGroup {
            source: AddinRibbonSource::CommandBars,
            label: menu.name,
            controls: command_bar_controls(menu.items),
        })
        .collect();
    (!groups.is_empty()).then(|| AddinRibbonTab {
        addin: String::new(),
        id: "TabAddIns".into(),
        label: "Add-ins".into(),
        context: None,
        groups,
    })
}

pub(crate) fn command_bar_popup(
    popup: calc_host::automation::CommandBarPopupMenu,
) -> dna_calc_protocol::CommandBarPopup {
    dna_calc_protocol::CommandBarPopup {
        token: popup.token,
        at: popup.at,
        label: popup.menu.name,
        controls: command_bar_controls(popup.menu.items),
    }
}

fn command_bar_controls(
    items: Vec<calc_host::automation::CommandBarMenuItem>,
) -> Vec<AddinRibbonControl> {
    let mut controls = Vec::new();
    for item in items {
        if item.separator_before {
            controls.push(AddinRibbonControl {
                id: String::new(),
                kind: AddinRibbonKind::Separator,
                label: String::new(),
                enabled: true,
                screentip: String::new(),
                items: Vec::new(),
                children: Vec::new(),
                pressed: None,
                selected: None,
                text: None,
            });
        }
        let kind = if item.children.is_some() {
            AddinRibbonKind::Menu
        } else {
            AddinRibbonKind::Button
        };
        controls.push(AddinRibbonControl {
            id: item.token.to_string(),
            kind,
            label: item.label,
            enabled: item.enabled,
            screentip: String::new(),
            items: Vec::new(),
            children: item.children.map(command_bar_controls).unwrap_or_default(),
            pressed: None,
            selected: None,
            text: None,
        });
    }
    controls
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_doc::model::value::IdAllocator;
    use calc_doc::{MemorySource, OpenPolicy, SourceRibbon, load, open, source_vba_package_with_ribbon};
    use std::sync::Arc;

    /// Native-only: uses the dnacalc add-in projection over authored RibbonX.
    #[test]
    fn built_in_table_controls_are_available_without_vba_callbacks() {
        let xml = br#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui">
<ribbon><contextualTabs><tabSet idMso="TabSetTableToolsExcel"><tab id="Witness">
<group id="Actions"><toggleButton idMso="Filter"/><toggleButton idMso="Bold"/>
<menu id="Sort"><button idMso="SortAscendingExcel"/><button idMso="SortDescendingExcel"/></menu></group>
</tab></tabSet></contextualTabs></ribbon>
</customUI>"#;
        let part = calc_doc::XmlPart::from_bytes("customUI/customUI.xml", xml.to_vec());
        let ribbon = RibbonDocument::parse(&part).unwrap();
        let tabs = tabs("Built-in controls witness.xlam", &ribbon);
        let controls = &tabs[0].groups[0].controls;
        assert_eq!(controls[0].id, "Filter");
        assert!(controls[0].enabled);
        assert_eq!(controls[1].id, "Bold");
        assert!(!controls[1].enabled);
        let sort = &controls[2].children;
        assert_eq!(sort.len(), 2);
        assert_eq!(sort[0].id, "SortAscendingExcel");
        assert_eq!(sort[0].kind, AddinRibbonKind::TableSort { descending: false });
        assert_eq!(sort[1].id, "SortDescendingExcel");
        assert_eq!(sort[1].kind, AddinRibbonKind::TableSort { descending: true });
        assert!(sort.iter().all(|button| button.enabled));
    }

    /// Native-only: uses the dnacalc add-in projection over an authored package.
    #[test]
    fn addin_compatibility_projects_table_context_for_both_ribbon_parts() {
        let xml = r#"<customUI xmlns="{namespace}"><ribbon>
            <tabs><tab id="Always"><group id="ordinary"><button id="open" onAction="Record"/></group></tab></tabs>
            <contextualTabs>
                <tabSet idMso="TabSetTableToolsExcel"><tab id="TableOnly"><group id="table">
                    <button id="mark" onAction="Record"/>
                </group></tab></tabSet>
                <tabSet idMso="TabSetChartTools"><tab id="ChartOnly"><group id="chart">
                    <button id="chartMark" onAction="Record"/>
                </group></tab></tabSet>
            </contextualTabs>
        </ribbon></customUI>"#;
        for (office_2010, namespace) in [
            (false, "http://schemas.microsoft.com/office/2006/01/customui"),
            (true, "http://schemas.microsoft.com/office/2009/07/customui"),
        ] {
            let xml = xml.replace("{namespace}", namespace);
            let source = source_vba_package_with_ribbon(&[], SourceRibbon {
                office_2007: (!office_2010).then_some(xml.as_bytes()),
                office_2010: office_2010.then_some(xml.as_bytes()),
                ..SourceRibbon::default()
            }).unwrap();
            let book = open(Arc::new(MemorySource::new(source)), &OpenPolicy::default()).unwrap();
            let loaded = load(&book, &mut IdAllocator::new()).unwrap();
            let ribbon = loaded.ribbon().unwrap().unwrap();
            let tabs = tabs("Context Witness.xlam", &ribbon);
            assert_eq!(tabs.iter().map(|tab| (tab.id.as_str(), tab.context)).collect::<Vec<_>>(), [
                ("Always", None),
                ("TableOnly", Some(AddinRibbonContext::Table)),
            ]);
            assert!(tabs[1].groups[0].controls[0].enabled);
        }
    }
}
