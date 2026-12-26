//! The RibbonX grammar of a workbook's and of a COM add-in's ribbon.

use crate::{XmlEvent, XmlPart, XmlReader};

const RIBBON_2006: &str = "http://schemas.microsoft.com/office/2006/01/customui";
const RIBBON_2009: &str = "http://schemas.microsoft.com/office/2009/07/customui";

/// The supported elements of the two Office RibbonX grammars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonKind {
    /// Root of the RibbonX part.
    CustomUi,
    /// Main ribbon.
    Ribbon,
    /// The Quick Access Toolbar.
    QuickAccessToolbar,
    /// Controls available across documents.
    SharedControls,
    /// Controls saved for the workbook.
    DocumentControls,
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
    /// The control that an element named `name` is.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "ribbon" => Self::Ribbon,
            "qat" => Self::QuickAccessToolbar,
            "sharedControls" => Self::SharedControls,
            "documentControls" => Self::DocumentControls,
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
            Ribbon => matches!(child, Tabs | ContextualTabs | Menu | QuickAccessToolbar),
            QuickAccessToolbar => matches!(child, DocumentControls | SharedControls),
            DocumentControls | SharedControls => matches!(child, Button | Separator),
            Tabs | TabSet => child == Tab,
            Tab => matches!(child, Group | Box),
            ContextualTabs => child == TabSet,
            Backstage => matches!(child, Tab | Button),
            ContextMenus => child == ContextMenu,
            SplitButton => matches!(child, Button | ToggleButton | Menu),
            ComboBox => child == Item,
            DropDown => matches!(child, Item | Button),
            Group | Box | Menu | DynamicMenu | ContextMenu => matches!(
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
    saved_toolbar: bool,
    /// Children in the order they appear in the XML.
    pub children: Vec<RibbonElement>,
}

impl RibbonElement {
    /// Create a presentation item returned by an indexed RibbonX callback.
    pub fn item(id: String, label: String) -> Self {
        Self {
            kind: RibbonKind::Item,
            attributes: vec![("id".into(), id), ("label".into(), label)],
            saved_toolbar: false,
            children: Vec::new(),
        }
    }

    /// Read the `menu` that a dynamic menu's `getContent` callback gave.
    pub fn parse_menu(xml: &str) -> Result<Self, String> {
        let part = XmlPart::from_bytes("menu", xml.as_bytes().to_vec());
        let mut reader = part.reader();
        let root = match reader.next_event().map_err(|why| why.to_string())? {
            Some(XmlEvent::Start(root)) if root.name.local == "menu" => root,
            _ => return Err("expected a menu".into()),
        };
        let namespace = match root.name.namespace.as_deref() {
            Some(ns @ (RIBBON_2006 | RIBBON_2009)) => ns,
            _ => return Err("expected a menu in an Office ribbon namespace".into()),
        };
        let children = read_children(&mut reader, namespace, RibbonKind::Menu, false)?;
        Ok(Self { kind: RibbonKind::Menu, attributes: attributes(root.attributes), saved_toolbar: false, children })
    }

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

    /// Whether the button comes from the workbook's saved toolbar customization.
    pub fn is_saved_toolbar_button(&self) -> bool {
        self.saved_toolbar && self.kind == RibbonKind::Button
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
    /// Read the ribbon from a bounded XML part or the XML a COM add-in supplied.
    pub fn parse(part: &XmlPart) -> Result<Self, String> {
        Self::parse_part(part, false)
    }

    /// Read the controls Excel saved for the workbook's Quick Access Toolbar.
    pub fn parse_saved_toolbar(part: &XmlPart) -> Result<Self, String> {
        Self::parse_part(part, true)
    }

    fn parse_part(part: &XmlPart, saved_toolbar: bool) -> Result<Self, String> {
        let mut reader = part.reader();
        let Some(XmlEvent::Start(root)) = reader.next_event().map_err(|why| why.to_string())?
        else {
            return Err("expected a customUI document".into());
        };
        let namespace = match root.name.namespace.as_deref() {
            Some(ns @ (RIBBON_2006 | RIBBON_2009)) if root.name.local == "customUI" => ns,
            _ => return Err("expected a customUI document in an Office ribbon namespace".into()),
        };
        let children = read_children(&mut reader, namespace, RibbonKind::CustomUi, saved_toolbar)?;
        reader.next_event().map_err(|why| why.to_string())?;
        Ok(Self {
            root: RibbonElement {
                kind: RibbonKind::CustomUi,
                attributes: attributes(root.attributes),
                saved_toolbar,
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

/// What a page shows in place of a control that it has no drawing of. Its attributes and callbacks are the same.
fn shown_as(name: &str) -> Option<RibbonKind> {
    Some(match name {
        "gallery" => RibbonKind::DropDown,
        // A label has no onAction, and a button without one does nothing.
        "labelControl" => RibbonKind::Button,
        "buttonGroup" | "dialogBoxLauncher" => RibbonKind::Box,
        _ => return None,
    })
}

fn read_children(
    reader: &mut XmlReader<'_>,
    namespace: &str,
    parent: RibbonKind,
    saved_toolbar: bool,
) -> Result<Vec<RibbonElement>, String> {
    let mut children = Vec::new();
    loop {
        match reader.next_event().map_err(|why| why.to_string())? {
            Some(XmlEvent::Start(element)) => {
                let kind = RibbonKind::parse(&element.name.local).or_else(|| shown_as(&element.name.local));
                if let Some(kind) = kind
                    && element.name.namespace.as_deref() == Some(namespace)
                    && parent.accepts(kind)
                {
                    children.push(RibbonElement {
                        kind,
                        attributes: attributes(element.attributes),
                        saved_toolbar,
                        children: read_children(reader, namespace, kind, saved_toolbar)?,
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
