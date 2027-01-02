//! The pages of dnacalc.com the applications link to.
//!
//! An application names a page here and never spells a site URL itself. The site build
//! (`cargo xtask site pack content`) refuses to pack when a page listed here is not built, so a
//! link in a shipped application cannot point at a page the site lacks.

/// The public content host.
pub const SITE: &str = "https://dnacalc.com";
/// The Handbook of Excel Functions.
pub const HANDBOOK: &str = "https://handbook.dnacalc.com/catalogue/index.html";

/// The Handbook's function pages, vendored from its machine index (`api/index.json`) by
/// `tools/site/refresh-handbook-index.py`, so an offline build keeps its links.
// include_bytes!, not include_str!: the portable-package scan allows only the former.
const HANDBOOK_INDEX: &[u8] = include_bytes!("../data/handbook-index.tsv");

/// A Handbook function page: its catalogue ID and address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandbookPage {
    pub name: &'static str,
    pub id: &'static str,
    pub url: &'static str,
}

/// Every function page in the vendored Handbook index, in name order.
pub fn handbook_pages() -> impl Iterator<Item = HandbookPage> {
    std::str::from_utf8(HANDBOOK_INDEX)
        .expect("the vendored Handbook index is UTF-8")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some(HandbookPage {
                name: fields.next()?,
                id: fields.next()?,
                url: fields.next()?,
            })
        })
}

/// The Handbook page of the function spelt `name` (any case, with or without `_xlfn.`), when the
/// Handbook has one.
pub fn handbook_page(name: &str) -> Option<HandbookPage> {
    let name = name.trim();
    let name = name
        .get(..6)
        .filter(|prefix| prefix.eq_ignore_ascii_case("_xlfn."))
        .map_or(name, |_| &name[6..]);
    handbook_pages().find(|page| page.name.eq_ignore_ascii_case(name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SitePage {
    Home,
    /// The five views and what each shows today.
    Views,
    /// VBA, XLL, COM and Office.js hosting.
    Automation,
    /// The calculation engine, the runner and the crates.
    Engine,
    /// Windows, the browser and Linux, with what each host can do.
    Platforms,
    /// What an agent can read and change.
    Agents,
    /// The Formula Explorer product page.
    Explorer,
    /// The workbook application in the browser.
    App,
    Download,
    /// The measurements against Excel.
    Status,
    ClassicGridGuide,
    /// What DNA Calc has that Excel does not.
    Help,
    /// The levels of macro security.
    MacrosGuide,
    /// Which add-ins load where.
    AddinsGuide,
    /// Where DNA Calc differs from Excel, and what a person can choose about it.
    CompatibilityGuide,
    /// When each view helps, and how to set it up.
    ViewsGuide,
    /// How a board works.
    BoardGuide,
}

impl SitePage {
    pub const ALL: [Self; 17] = [
        Self::Home,
        Self::Views,
        Self::Automation,
        Self::Engine,
        Self::Platforms,
        Self::Agents,
        Self::Explorer,
        Self::App,
        Self::Download,
        Self::Status,
        Self::ClassicGridGuide,
        Self::Help,
        Self::MacrosGuide,
        Self::AddinsGuide,
        Self::CompatibilityGuide,
        Self::ViewsGuide,
        Self::BoardGuide,
    ];

    /// The path on the content host, starting and ending with `/`.
    pub fn route(self) -> &'static str {
        match self {
            Self::Home => "/",
            Self::Views => "/views/",
            Self::Automation => "/automation/",
            Self::Engine => "/engine/",
            Self::Platforms => "/platforms/",
            Self::Agents => "/agents/",
            Self::Explorer => "/onecalc/",
            Self::App => "/app/",
            Self::Download => "/download/",
            Self::Status => "/status/",
            Self::ClassicGridGuide => "/help/classic-grid/",
            Self::Help => "/help/",
            Self::MacrosGuide => "/help/macros/",
            Self::AddinsGuide => "/help/add-ins/",
            Self::CompatibilityGuide => "/help/compatibility/",
            Self::ViewsGuide => "/help/views/",
            Self::BoardGuide => "/help/board/",
        }
    }

    pub fn url(self) -> String {
        format!("{SITE}{}", self.route())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn handbook_pages_resolve_by_name() {
        let round = handbook_page("round").unwrap();
        assert_eq!(round.url, "https://handbook.dnacalc.com/functions/ROUND.html");
        assert_eq!(round.id, "FUNC.ROUND");
        assert_eq!(handbook_page("_xlfn.NORM.S.INV").unwrap().name, "NORM.S.INV");
        assert_eq!(handbook_page("MISPLED"), None);
        let pages: Vec<_> = handbook_pages().collect();
        assert!(pages.len() > 500, "{}", pages.len());
        for page in pages {
            assert!(page.url.starts_with("https://handbook.dnacalc.com/functions/"), "{page:?}");
            assert!(page.id.starts_with("FUNC."), "{page:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    fn routes_are_distinct_site_paths() {
        let mut seen = std::collections::BTreeSet::new();
        for page in SitePage::ALL {
            let route = page.route();
            assert!(route.starts_with('/') && route.ends_with('/'), "{route}");
            assert!(seen.insert(route), "{route} listed twice");
            assert_eq!(page.url(), format!("https://dnacalc.com{route}"));
        }
    }
}
