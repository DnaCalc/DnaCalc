//! Workbook RibbonX. Select the package relationship before reading the part.
//! Both the workbook host and the COM add-in host use the same XML grammar.

use crate::{Package, TargetMode, XmlEvent, XmlPart, XmlReader};

const RIBBON_2006: &str = "http://schemas.microsoft.com/office/2006/01/customui";
const RIBBON_2009: &str = "http://schemas.microsoft.com/office/2009/07/customui";
pub(crate) const REL_2006: &str =
    "http://schemas.microsoft.com/office/2006/relationships/ui/extensibility";
pub(crate) const REL_2007: &str =
    "http://schemas.microsoft.com/office/2007/relationships/ui/extensibility";

/// The supported elements of the two Office RibbonX grammars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonKind {
    /// Root of the RibbonX part.
    CustomUi,
    /// Main ribbon.
    Ribbon,
    /// The main tab collection.
    Tabs,
    /// A named tab.
    Tab,
    /// A collection of controls shown together.
    Group,
    /// A push button.
    Button,
    /// A button with a pressed state.
    ToggleButton,
    /// A checkbox.
    CheckBox,
    /// A menu with inline children.
    Menu,
    /// A menu whose content is supplied by a callback.
    DynamicMenu,
    /// A button with an attached menu.
    SplitButton,
    /// A list with an editable text field.
    ComboBox,
    /// A selection list.
    DropDown,
    /// An editable text field.
    EditBox,
    /// A choice in a list.
    Item,
    /// A divider between controls.
    Separator,
    /// A layout container.
    Box,
    /// The File view's extension area.
    Backstage,
    /// The context menu collection.
    ContextMenus,
    /// A single context menu.
    ContextMenu,
    /// The contextual tab-set collection.
    ContextualTabs,
    /// A set of tabs shown in a context.
    TabSet,
}

impl RibbonKind {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "ribbon" => Self::Ribbon,
            "tabs" => Self::Tabs,
            "tab" => Self::Tab,
            "group" => Self::Group,
            "button" => Self::Button,
            "toggleButton" => Self::ToggleButton,
            "checkBox" => Self::CheckBox,
            "menu" | "officeMenu" => Self::Menu,
            "dynamicMenu" => Self::DynamicMenu,
            "splitButton" => Self::SplitButton,
            "comboBox" => Self::ComboBox,
            "dropDown" => Self::DropDown,
            "editBox" => Self::EditBox,
            "item" => Self::Item,
            "separator" | "menuSeparator" => Self::Separator,
            "box" | "layoutContainer" => Self::Box,
            "backstage" => Self::Backstage,
            "contextMenus" => Self::ContextMenus,
            "contextMenu" => Self::ContextMenu,
            "contextualTabs" => Self::ContextualTabs,
            "tabSet" => Self::TabSet,
            _ => return None,
        })
    }

    fn accepts(self, child: Self) -> bool {
        use RibbonKind::*;
        match self {
            CustomUi => matches!(child, Ribbon | Backstage | ContextMenus),
            Ribbon => matches!(child, Tabs | ContextualTabs | Menu),
            Tabs | TabSet => child == Tab,
            Tab => matches!(child, Group | Box),
            ContextualTabs => child == TabSet,
            Backstage => matches!(child, Tab | Button),
            ContextMenus => child == ContextMenu,
            SplitButton => matches!(child, Button | ToggleButton | Menu),
            ComboBox => child == Item,
            DropDown => matches!(child, Item | Button),
            Group | Box | Menu | ContextMenu => matches!(
                child,
                Button
                    | ToggleButton
                    | CheckBox
                    | Menu
                    | DynamicMenu
                    | SplitButton
                    | ComboBox
                    | DropDown
                    | EditBox
                    | Separator
                    | Box
            ),
            _ => false,
        }
    }
}

/// A RibbonX element with its unqualified attributes and ordered child controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RibbonElement {
    /// The role of the element.
    pub kind: RibbonKind,
    attributes: Vec<(String, String)>,
    /// Children in the order they appear in the XML.
    pub children: Vec<RibbonElement>,
}

impl RibbonElement {
    /// A property or a callback name as declared on this element.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Set a presentation property on a copy of the parsed element.
    pub fn set_attribute(&mut self, name: &str, value: String) {
        if let Some((_, current)) = self.attributes.iter_mut().find(|(key, _)| key == name) {
            *current = value;
        } else {
            self.attributes.push((name.to_owned(), value));
        }
    }

    /// The control's custom, qualified or built-in identifier.
    pub fn id(&self) -> Option<&str> {
        ["id", "idQ", "idMso"]
            .into_iter()
            .find_map(|name| self.attribute(name))
    }

    /// Whether this tab set belongs to Excel's structured-table selection.
    pub fn is_table_tab_set(&self) -> bool {
        self.kind == RibbonKind::TabSet && self.attribute("idMso") == Some("TabSetTableToolsExcel")
    }

    /// Child elements of one kind in document order.
    pub fn children_of(&self, kind: RibbonKind) -> impl Iterator<Item = &RibbonElement> {
        self.children.iter().filter(move |child| child.kind == kind)
    }
}

/// A parsed workbook or add-in RibbonX document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RibbonDocument {
    /// The `customUI` element, including the onLoad attribute when supplied.
    pub root: RibbonElement,
}

impl RibbonDocument {
    /// Read RibbonX from an internal root relationship, preferring the Office 2010
    /// part when both versions are present.
    pub fn from_package(package: &Package) -> Result<Option<Self>, String> {
        let Some(relationships) = package.relationships_of(None) else {
            return Ok(None);
        };
        let Some(target) = [REL_2007, REL_2006].into_iter().find_map(|kind| {
            relationships
                .items()
                .iter()
                .find(|rel| rel.kind == kind && rel.mode == TargetMode::Internal)
                .and_then(|rel| rel.resolved.as_deref())
        }) else {
            return Ok(None);
        };
        let part = package.read_xml(target).map_err(|why| why.to_string())?;
        Self::parse(&part).map(Some)
    }

    /// Read the ribbon from a bounded XML part or the XML a COM add-in supplied.
    pub fn parse(part: &XmlPart) -> Result<Self, String> {
        let mut reader = part.reader();
        let Some(XmlEvent::Start(root)) = reader.next_event().map_err(|why| why.to_string())?
        else {
            return Err("expected a customUI document".into());
        };
        let namespace = match root.name.namespace.as_deref() {
            Some(ns @ (RIBBON_2006 | RIBBON_2009)) if root.name.local == "customUI" => ns,
            _ => return Err("expected a customUI document in an Office ribbon namespace".into()),
        };
        let children = read_children(&mut reader, namespace, RibbonKind::CustomUi)?;
        reader.next_event().map_err(|why| why.to_string())?;
        Ok(Self {
            root: RibbonElement {
                kind: RibbonKind::CustomUi,
                attributes: attributes(root.attributes),
                children,
            },
        })
    }
}

fn attributes(attributes: Vec<crate::XmlAttribute>) -> Vec<(String, String)> {
    attributes
        .into_iter()
        .filter(|attribute| attribute.name.namespace.is_none())
        .map(|attribute| (attribute.name.local.to_string(), attribute.value))
        .collect()
}

fn read_children(
    reader: &mut XmlReader<'_>,
    namespace: &str,
    parent: RibbonKind,
) -> Result<Vec<RibbonElement>, String> {
    let mut children = Vec::new();
    loop {
        match reader.next_event().map_err(|why| why.to_string())? {
            Some(XmlEvent::Start(element)) => {
                let kind = RibbonKind::parse(&element.name.local);
                if let Some(kind) = kind
                    && element.name.namespace.as_deref() == Some(namespace)
                    && parent.accepts(kind)
                {
                    children.push(RibbonElement {
                        kind,
                        attributes: attributes(element.attributes),
                        children: read_children(reader, namespace, kind)?,
                    });
                } else {
                    reader.skip_element().map_err(|why| why.to_string())?;
                }
            }
            Some(XmlEvent::End(_)) => return Ok(children),
            Some(XmlEvent::Text(_)) => {}
            None => return Err("RibbonX ends inside an element".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MemorySource, OpenPolicy, SourceRibbon, open, source_vba_package_with_ribbon};
    use std::sync::Arc;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reads_ribbon_versions_in_relationship_preference_and_control_order() {
        let old = br#"<customUI xmlns="http://schemas.microsoft.com/office/2006/01/customui" onLoad="Load2007"/>"#;
        let recent = br#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" onLoad="Load2010">
<ribbon><tabs><tab id="Witness" label="Ribbon Witness"><group id="Actions" label="Actions">
<button id="mark" getLabel="CountLabel" onAction="MarkCell"/>
<menu id="more" label="More"><button id="markMenu" tag="menu" onAction="MarkCell"/></menu>
<toggleButton id="toggle" label="Toggle" onAction="OnToggle"/>
<comboBox id="choice" label="Choice" onChange="ChooseText"><item id="one" label="One"/><item id="two" label="Two"/></comboBox>
</group></tab></tabs></ribbon></customUI>"#;
        for office_2010 in [None, Some(&recent[..])] {
            let source = source_vba_package_with_ribbon(
                &[],
                SourceRibbon {
                    office_2007: Some(old),
                    office_2010,
                },
            )
            .unwrap();
            let book = open(Arc::new(MemorySource::new(source)), &OpenPolicy::default()).unwrap();
            let RibbonDocument { root } = RibbonDocument::from_package(book.package())
                .unwrap()
                .unwrap();
            if office_2010.is_none() {
                assert_eq!(root.attribute("onLoad"), Some("Load2007"));
                continue;
            }
            assert_eq!(root.attribute("onLoad"), Some("Load2010"));
            let tab = &root.children[0].children[0].children[0];
            assert_eq!(tab.id(), Some("Witness"));
            let controls = &tab.children[0].children;
            assert_eq!(
                controls
                    .iter()
                    .map(|control| control.kind)
                    .collect::<Vec<_>>(),
                [
                    RibbonKind::Button,
                    RibbonKind::Menu,
                    RibbonKind::ToggleButton,
                    RibbonKind::ComboBox,
                ]
            );
            assert_eq!(controls[0].attribute("getLabel"), Some("CountLabel"));
            assert_eq!(controls[1].children[0].attribute("tag"), Some("menu"));
            assert_eq!(controls[3].children.len(), 2);
        }
    }
}
