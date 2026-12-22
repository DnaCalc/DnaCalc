//! The view documents a person can start a view of their own from. Each is plain data: what it does, the public
//! blocks and commands do. A view that was started from one is whole and its own, and keeps no tie to it.

use calc_skin::{ViewId, ViewManifest};
use serde_json::json;

use crate::ribbon::RibbonProfile;

/// Excel 2003's nine menus and its Standard and Formatting toolbars, in their order and with their letters, from
/// Microsoft's public documentation of that release. An entry DNA Calc cannot do says so and who owns it.
pub const RETRO: &str = match core::str::from_utf8(include_bytes!("../data/retro.view.json")) {
    Ok(text) => text,
    Err(_) => panic!("the document is UTF-8"),
};

/// The grid, a chat area and suggestions: `docs/design/front-end/AGENTIC_VIEW.md`.
pub const AGENTIC: &str = match core::str::from_utf8(include_bytes!("../data/agentic.view.json")) {
    Ok(text) => text,
    Err(_) => panic!("the document is UTF-8"),
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Starter {
    Retro,
    /// The public Excel ribbon as it is now, with none of a person's own Excel settings.
    ExcelRibbon,
    /// Few controls: the grid, a chat area, a microphone and suggestions.
    Agentic,
    /// One page with nothing on it.
    Blank,
}

impl Starter {
    /// In the order they are offered. The first is what a view starts from when nothing is said.
    pub const ALL: [Self; 4] = [Self::Retro, Self::ExcelRibbon, Self::Agentic, Self::Blank];

    pub fn key(self) -> &'static str {
        match self {
            Self::Retro => "retro",
            Self::ExcelRibbon => "excel-ribbon",
            Self::Agentic => "agentic",
            Self::Blank => "blank",
        }
    }

    /// The name on the choice, and of the view until the person gives it another.
    pub fn label(self) -> &'static str {
        match self {
            Self::Retro => "Retro",
            Self::ExcelRibbon => "Excel Ribbon",
            Self::Agentic => "Agentic",
            Self::Blank => "Blank",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Retro => "Menus and toolbars, as in Excel 2003",
            Self::ExcelRibbon => "A copy of the Excel ribbon that you can change",
            Self::Agentic => "The grid, a chat and suggestions, with few controls",
            Self::Blank => "An empty page to build on",
        }
    }

    pub fn named(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|starter| starter.key() == key)
    }

    /// A new view with this ID.
    pub fn view(self, id: ViewId) -> ViewManifest {
        let view: ViewManifest = match self {
            Self::Retro => serde_json::from_str(RETRO),
            Self::Agentic => serde_json::from_str(AGENTIC),
            Self::ExcelRibbon => serde_json::from_value(json!({
                "schema": "dna.view/1", "id": "custom.excel-ribbon", "name": self.label(),
                "stage": { "id": "main", "block": "grid" },
                "chrome": {
                    "ribbon": RibbonProfile::excel().snapshot(),
                    "bridge": ["name-box", "formula-bar"],
                    "sheet_tabs": true,
                    "status": ["application-status", "mode", "grouped-sheets", "clipboard", "notice", "calculation", "aggregates", "flags"],
                },
            })),
            Self::Blank => serde_json::from_value(json!({
                "schema": "dna.view/1", "id": "custom.blank", "name": self.label(),
                "stage": { "id": "main", "block": "page", "props": { "page": "home" } },
                "pages": { "home": { "schema": "dna.page/1", "title": "Home", "root": { "kind": "stack", "children": [] } } },
            })),
        }
        .expect("a starter reads");
        ViewManifest { id, ..view }
    }
}

/// The ID a view with this name asks for: `custom.` and the name's letters and digits. It is not yet known to
/// be free.
pub fn wanted_id(name: &str) -> ViewId {
    let words: Vec<String> = name.split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let mut slug: String = words.join("-").chars().take(48).collect();
    slug.truncate(slug.trim_end_matches('-').len());
    if slug.is_empty() {
        slug = "my-view".into();
    } else if crate::view::is_products(&slug) {
        slug.push_str("-view");
    }
    ViewId(format!("custom.{slug}"))
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_x7czy__each_starting_point_is_a_view_of_its_own() {
        for starter in Starter::ALL {
            let view = starter.view(ViewId("custom.mine".into()));
            assert_eq!((view.id.0.as_str(), view.name.as_str()), ("custom.mine", starter.label()));
            assert_eq!(Starter::named(starter.key()), Some(starter));
        }
        assert_eq!(Starter::named("sheet"), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_x7czy__a_name_gives_an_id_that_a_view_may_have() {
        for (name, id) in [
            ("My Ribbon", "custom.my-ribbon"),
            ("  Budget -- 2026! ", "custom.budget-2026"),
            ("Übersicht", "custom.bersicht"),
            ("表", "custom.my-view"),
            ("Classic", "custom.classic-view"),
        ] {
            assert_eq!(wanted_id(name).0, id, "{name}");
        }
        let long = wanted_id(&"word ".repeat(40)).0;
        assert!(long.len() <= "custom.".len() + 48 && !long.ends_with('-'), "{long}");
    }
}
