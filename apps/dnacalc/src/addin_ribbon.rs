//! Page projection of the controls in a loaded workbook RibbonX part.
use calc_host_vba::{RibbonDocument, RibbonElement, RibbonKind};
use dna_calc_protocol::{AddinRibbonControl, AddinRibbonGroup, AddinRibbonKind, AddinRibbonTab};

pub(crate) fn tabs(addin: &str, document: &RibbonDocument) -> Vec<AddinRibbonTab> {
    let root = &document.root;
    root.children_of(RibbonKind::Ribbon)
        .flat_map(|ribbon| ribbon.children_of(RibbonKind::Tabs))
        .flat_map(|tabs| tabs.children_of(RibbonKind::Tab))
        .filter(|tab| shown(tab))
        .filter_map(|tab| {
            let id = tab.id()?;
            let built_in = tab.attribute("idMso");
            let groups: Vec<_> = tab
                .children_of(RibbonKind::Group)
                .filter(|group| shown(group))
                .map(|group| AddinRibbonGroup {
                    addin: addin.to_owned(),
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
                groups,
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
            RibbonKind::Button => AddinRibbonKind::Button,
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
            label: label(element),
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
