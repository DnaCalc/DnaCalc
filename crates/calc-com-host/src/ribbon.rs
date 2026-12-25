//! The custom workbook ribbon controls the desktop shell can display.
use calc_xml::{RibbonDocument, RibbonElement, RibbonKind, XmlPart};

pub(crate) struct Ribbon {
    pub on_load: Option<String>,
    pub buttons: Vec<Button>,
}

pub(crate) struct Button {
    pub id: String,
    pub tag: String,
    pub tab: Place,
    pub group: Place,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
    pub on_action: Option<String>,
    pub get_label: Option<String>,
    pub get_enabled: Option<String>,
    pub get_visible: Option<String>,
}

/// The tab or group of a button. Ribbons made with Visual Studio's designer say its label only through callbacks.
#[derive(Clone)]
pub(crate) struct Place {
    pub id: String,
    pub tag: String,
    pub label: String,
    pub visible: bool,
    pub get_label: Option<String>,
    pub get_visible: Option<String>,
}

impl Place {
    fn new(node: &RibbonElement) -> Self {
        let standard = if node.attribute("idMso") == Some("TabAddIns") { "Add-ins" } else { "" };
        Self {
            id: node.attribute("id").unwrap_or_default().into(),
            tag: node.attribute("tag").unwrap_or_default().into(),
            label: node.attribute("label").unwrap_or(standard).into(),
            visible: enabled(node, "visible"),
            get_label: attribute(node, "getLabel"),
            get_visible: attribute(node, "getVisible"),
        }
    }
}

/// The display state of a button on a COM add-in's custom workbook ribbon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RibbonButton {
    pub token: u64,
    pub tab: String,
    pub group: String,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
}

impl Ribbon {
    pub(crate) fn parse(xml: &str) -> Result<Self, String> {
        let part = XmlPart::from_bytes("COM ribbon", xml.as_bytes().to_vec());
        let document = RibbonDocument::parse(&part)?;
        let root = &document.root;
        let mut buttons = Vec::new();
        for ribbon in root.children_of(RibbonKind::Ribbon) {
            for tabs in ribbon.children_of(RibbonKind::Tabs) {
                for tab in tabs.children_of(RibbonKind::Tab) {
                    for group in tab.children_of(RibbonKind::Group) {
                        for node in group.children_of(RibbonKind::Button) {
                            let Some(id) = node.attribute("id") else {
                                continue;
                            };
                            buttons.push(Button {
                                id: id.into(),
                                tag: node.attribute("tag").unwrap_or_default().into(),
                                tab: Place::new(tab),
                                group: Place::new(group),
                                label: node.attribute("label").unwrap_or(id).into(),
                                enabled: enabled(node, "enabled"),
                                visible: enabled(node, "visible"),
                                on_action: attribute(node, "onAction"),
                                get_label: attribute(node, "getLabel"),
                                get_enabled: attribute(node, "getEnabled"),
                                get_visible: attribute(node, "getVisible"),
                            });
                        }
                    }
                }
            }
        }
        Ok(Self {
            on_load: attribute(root, "onLoad"),
            buttons,
        })
    }
}

fn attribute(node: &RibbonElement, name: &str) -> Option<String> {
    node.attribute(name)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn enabled(node: &RibbonElement, name: &str) -> bool {
    !matches!(node.attribute(name), Some("false" | "0"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: the desktop COM ribbon uses these customUI bindings.
    #[test]
    fn binds_only_custom_buttons_in_workbook_tabs() {
        let xml = r#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" onLoad="Load"><ribbon><tabs>
            <tab id="t" label="Reports"><group id="g" label="Budget">
            <button id="run" label="Calculate &amp; check" onAction="Run" getEnabled="CanRun" visible="0"/>
            <button idMso="FileSave"/>
            </group></tab>
            </tabs></ribbon><backstage><button id="not-a-ribbon-button"/></backstage></customUI>"#;
        let ribbon = Ribbon::parse(xml).unwrap();
        assert_eq!(ribbon.on_load.as_deref(), Some("Load"));
        assert_eq!(ribbon.buttons.len(), 1);
        let button = &ribbon.buttons[0];
        assert_eq!(button.id, "run");
        assert_eq!(button.tab.label, "Reports");
        assert_eq!(button.group.label, "Budget");
        assert_eq!(button.label, "Calculate & check");
        assert_eq!(button.on_action.as_deref(), Some("Run"));
        assert_eq!(button.get_enabled.as_deref(), Some("CanRun"));
        assert!(!button.visible);
    }
}
