//! Workbook RibbonX. Select the package relationship before reading the part.
//! Both the workbook host and the COM add-in host read the grammar `calc-xml` holds.

use crate::{Package, TargetMode};
use calc_xml::{RibbonDocument, RibbonKind};

pub(crate) const REL_2006: &str =
    "http://schemas.microsoft.com/office/2006/relationships/ui/extensibility";
pub(crate) const REL_2007: &str =
    "http://schemas.microsoft.com/office/2007/relationships/ui/extensibility";
pub(crate) const REL_QUICK_ACCESS: &str =
    "http://schemas.microsoft.com/office/2006/relationships/ui/userCustomization";

/// Read RibbonX and saved Quick Access Toolbar controls from internal package relationships.
/// The Office 2010 part takes precedence over the Office 2007 part for the main ribbon.
pub(crate) fn of_package(package: &Package) -> Result<Option<RibbonDocument>, String> {
    let Some(relationships) = package.relationships_of(None) else {
        return Ok(None);
    };
    let read = |kinds: &[&str], saved_toolbar| {
        kinds.iter().find_map(|kind| {
            relationships
                .items()
                .iter()
                .find(|rel| rel.kind == *kind && rel.mode == TargetMode::Internal)
                .and_then(|rel| rel.resolved.as_deref())
        }).map(|target| {
            let part = package.read_xml(target).map_err(|why| why.to_string())?;
            if saved_toolbar { RibbonDocument::parse_saved_toolbar(&part) } else { RibbonDocument::parse(&part) }
        }).transpose()
    };
    let ribbon = read(&[REL_2007, REL_2006], false)?;
    let quick_access = read(&[REL_QUICK_ACCESS], true).map(|customization| {
        customization.map(|mut document| {
            document.root.children.retain_mut(|element| {
                element.children.retain(|child| child.kind == RibbonKind::QuickAccessToolbar);
                element.kind == RibbonKind::Ribbon && !element.children.is_empty()
            });
            document
        })
    });
    let Some(mut ribbon) = ribbon else {
        return quick_access;
    };
    // A separate toolbar part may add a band of controls. Keep the primary
    // ribbon and its onLoad callback even if that optional part is malformed.
    if let Ok(Some(mut customization)) = quick_access {
        ribbon.root.children.append(&mut customization.root.children);
    }
    Ok(Some(ribbon))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_xml::RibbonElement;
    use crate::{MemorySource, OpenPolicy, SourceRibbon, open, source_vba_package_with_ribbon};
    use std::sync::Arc;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reads_saved_quick_access_buttons_in_order() {
        let xml = br#"<customUI xmlns="http://schemas.microsoft.com/office/2006/01/customui">
<ribbon><qat><documentControls>
<button id="first" label="First" onAction="FirstAction"/>
<separator id="divider"/>
<button id="second" label="Second" onAction="SecondAction" visible="false"/>
</documentControls></qat></ribbon>
</customUI>"#;
        let primary = br#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" onLoad="Initialize"><ribbon><tabs/></ribbon></customUI>"#;
        let source = source_vba_package_with_ribbon(
            &[],
            SourceRibbon {
                office_2010: Some(primary),
                saved_toolbar: Some(xml),
                ..SourceRibbon::default()
            },
        ).unwrap();
        let book = open(Arc::new(MemorySource::new(source)), &OpenPolicy::default()).unwrap();
        let document = of_package(book.package()).unwrap().unwrap();
        assert_eq!(document.root.attribute("onLoad"), Some("Initialize"));
        let ribbon = &document.root.children[1];
        let toolbar = &ribbon.children[0];
        let controls = &toolbar.children[0].children;
        assert_eq!(
            controls.iter().map(RibbonElement::id).collect::<Vec<_>>(),
            [Some("first"), Some("divider"), Some("second")],
        );
        assert_eq!(controls[0].attribute("onAction"), Some("FirstAction"));
        assert_eq!(controls[2].attribute("visible"), Some("false"));
    }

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
                    ..SourceRibbon::default()
                },
            )
            .unwrap();
            let book = open(Arc::new(MemorySource::new(source)), &OpenPolicy::default()).unwrap();
            let RibbonDocument { root } = of_package(book.package())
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
