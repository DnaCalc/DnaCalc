//! A person's ribbon settings file (`Excel.officeUI`, an exported `.exportedUI`) as a page sees it.
//!
//! The host reads the file and keeps it whole. The page gets what the file says about tabs, groups, controls
//! and the Quick Access Toolbar, each item with the path that names it in the kept file. To write, the page
//! sends edits by path and gets the file back with everything else as it was.
//!
//! This is data. A callback named in such a file is not run, and an edit cannot set one.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Which of Excel's two settings files the bytes are. The grammar is the same. An export begins with one
/// command element before the document element, which the settings file does not have, and the name of the
/// file written back differs. A file is read in either form whatever format is named; the format decides
/// the form that is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomizationFormat {
    /// `Excel.officeUI`, the file Excel keeps for a person.
    OfficeUi,
    /// A `.exportedUI` file, written by Excel's "Export all customizations".
    ExportedUi,
}

impl CustomizationFormat {
    /// The name a written file is given.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::OfficeUi => "Excel.officeUI",
            Self::ExportedUi => "Excel Customizations.exportedUI",
        }
    }
}

/// What a tab, group or control is named by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiName {
    /// One of Office's own controls, by its `idMso`.
    BuiltIn(String),
    /// The file's own.
    Custom(String),
    /// One in another namespace, shared by the files that name that namespace.
    Qualified { namespace: String, name: String },
}

/// Beside which item of the same parent an item asks to be put.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiAnchor {
    Before(UiName),
    After(UiName),
}

/// One element of the file that names a tab, a group, a control or a separator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiItem {
    /// Where it is in the kept file: the child positions from the document element. An edit names it by this.
    pub path: Vec<u32>,
    /// The element's name in the ribbon grammar: `tab`, `group`, `control`, `button`, `separator` and so on.
    pub element: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<UiName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<UiAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keytip: Option<String>,
    /// `imageMso`: the built-in picture it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<UiItem>,
}

/// The Quick Access Toolbar of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiToolbar {
    /// `sharedControls`: the person's, in every workbook.
    #[serde(default)]
    pub shared: Vec<UiItem>,
    /// `documentControls`: one workbook's.
    #[serde(default)]
    pub document: Vec<UiItem>,
}

/// What a settings file says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiCustomization {
    /// Names the file the host keeps. A write names the revision it edits.
    pub revision: String,
    /// `startFromScratch`: the built-in tabs do not show unless the file shows them.
    #[serde(default)]
    pub from_scratch: bool,
    #[serde(default)]
    pub tabs: Vec<UiItem>,
    /// The tabs the file puts into contextual tab sets, by the set's `idMso`.
    #[serde(default)]
    pub contextual: BTreeMap<String, Vec<UiItem>>,
    /// `None`: the file has no toolbar element. An element without controls is `Some` and empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toolbar: Option<UiToolbar>,
    /// What the file holds that is kept and not offered here, in the file's order.
    #[serde(default)]
    pub diagnostics: Vec<String>,
}

/// One change to the kept file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiEdit {
    /// Sets an attribute of the element at `path`; `None` takes it away. A callback cannot be set.
    Set { path: Vec<u32>, attribute: String, value: Option<String> },
    /// Adds an element of the ribbon grammar as child `index` of the element at `parent`.
    Insert { parent: Vec<u32>, index: u32, element: String, attributes: Vec<(String, String)> },
    /// Takes the element at `path` out, with everything in it.
    Remove { path: Vec<u32> },
}

/// Whether an attribute names code to run: a callback of the ribbon grammar (`onAction`, `getLabel`,
/// `loadImage` and the like). A settings file may hold them; nothing here runs or sets one.
pub fn is_callback_attribute(name: &str) -> bool {
    let local = name.rsplit(':').next().unwrap_or(name);
    let starts = |prefix: &str| local.strip_prefix(prefix).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()));
    starts("on") || starts("get") || local == "loadImage"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn callbacks_are_told_from_properties() {
        for name in ["onAction", "onLoad", "getLabel", "getVisible", "getItemCount", "loadImage", "mso:onAction"] {
            assert!(is_callback_attribute(name), "{name}");
        }
        for name in ["label", "visible", "idQ", "imageMso", "image", "once", "getaway", "on", "insertBeforeQ", "size", "keytip"] {
            assert!(!is_callback_attribute(name), "{name}");
        }
    }
}
