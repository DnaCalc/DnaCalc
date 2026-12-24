//! Declarative skins and pages. Component bindings carry source addresses and anchor IDs.

use crate::nodes::CommandNode;
use crate::{Bound, ViewId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinManifest {
    pub schema: SkinSchema,
    pub id: String,
    pub name: String,
    pub extends: Option<String>,
    #[serde(default)]
    pub level: Level,
    pub theme: ThemeSettings,
    #[serde(default)]
    pub shell: ShellSettings,
    #[serde(default)]
    pub keymap: Option<Keymap>,
    #[serde(default)]
    pub commands: Vec<CommandSequence>,
    #[serde(default)]
    pub views: BTreeMap<ViewId, Value>,
    #[serde(default)]
    pub pages: BTreeMap<String, Page>,
    #[serde(default)]
    pub requires: Requirements,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkinSchema {
    #[serde(rename = "dna.skin/1")]
    V1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    Formula,
    #[default]
    Workbook,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeSettings {
    pub base: String,
    pub density: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellSettings {
    pub deck: Option<String>,
    #[serde(default)]
    pub panels: BTreeMap<String, Vec<DockPanel>>,
    #[serde(default)]
    pub strip_pins: Vec<StripPin>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DockPanel {
    Id(String),
    Sized {
        id: String,
        width_px: std::num::NonZeroU16,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StripPin {
    pub address: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keymap {
    pub profile: String,
    #[serde(default)]
    pub bindings: Vec<KeyBinding>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    pub when: String,
    pub chord: String,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSequence {
    pub id: String,
    pub label: String,
    pub steps: Vec<(String, Value)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirements {
    #[serde(default)]
    pub extensions: Vec<ExtensionRequirement>,
}

impl Requirements {
    pub fn is_empty(&self) -> bool {
        self.extensions.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionRequirement {
    pub id: String,
    pub version: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageSchema {
    #[serde(rename = "dna.page/1")]
    V1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InputPolicy {
    #[default]
    Live,
    Batched,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub schema: PageSchema,
    pub title: String,
    #[serde(default)]
    pub input: InputPolicy,
    pub root: PageNode,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PageNode {
    #[serde(alias = "Stack")]
    Stack { children: Vec<PageNode> },
    #[serde(alias = "Row")]
    Row { children: Vec<PageNode> },
    #[serde(alias = "Grid")]
    Grid {
        columns: std::num::NonZeroU8,
        children: Vec<PageNode>,
    },
    #[serde(alias = "Section")]
    Section {
        title: String,
        #[serde(default)]
        folded: bool,
        children: Vec<PageNode>,
    },
    #[serde(alias = "Tabs")]
    Tabs { tabs: Vec<PageTab> },
    #[serde(alias = "Part")]
    Part {
        id: String,
        component: String,
        #[serde(default)]
        bind: BTreeMap<String, Bound>,
        #[serde(default)]
        props: BTreeMap<String, Value>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageTab {
    pub label: String,
    pub body: PageNode,
}

impl PageNode {
    /// Visit component parts in authored reading order, including all tabs.
    pub fn try_for_each_part<'a, E>(
        &'a self,
        visit: &mut impl FnMut(&'a str, &'a str, &'a BTreeMap<String, Bound>) -> Result<(), E>,
    ) -> Result<(), E> {
        match self {
            Self::Stack { children }
            | Self::Row { children }
            | Self::Grid { children, .. }
            | Self::Section { children, .. } => children
                .iter()
                .try_for_each(|part| part.try_for_each_part(visit)),
            Self::Tabs { tabs } => tabs
                .iter()
                .try_for_each(|tab| tab.body.try_for_each_part(visit)),
            Self::Part {
                id,
                component,
                bind,
                ..
            } => visit(id, component, bind),
        }
    }

    pub fn for_each_part(&self, visit: &mut impl FnMut(&str, &str, &BTreeMap<String, Bound>)) {
        let _: Result<(), std::convert::Infallible> =
            self.try_for_each_part(&mut |id, component, bind| {
                visit(id, component, bind);
                Ok(())
            });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrangementSchema {
    #[serde(rename = "dna.arrangement/1")]
    V1,
}

/// Which views a window offers, in what order, which one opens first and which tools sit beside them. It
/// describes presentation only: where it came from and whether the installation locks it are the host's to
/// say, and are not written here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrangement {
    pub schema: ArrangementSchema,
    /// The arrangement's identity. Renaming it or reordering its views leaves this as it is.
    pub id: String,
    pub name: String,
    /// The stages offered, in order, each once.
    pub views: Vec<ViewId>,
    /// The stage a window opens on: one of `views`.
    pub first: ViewId,
    /// Whether the person can move between the views. When false the window stays on `first`.
    pub switch: bool,
    /// Whether the person can change the arrangement from this window.
    pub configure: bool,
    /// Dock commands offered beside the stages, in order, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// Append every installed Custom view that `views` does not name, in installation order.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include_installed: bool,
}

impl Arrangement {
    pub const CLASSIC: &'static str = "classic";
    pub const APP: &'static str = "app";
    /// The built-in stages in their Default order.
    pub const BUILT_IN: [&'static str; 6] = ["classic", "inspector", "notebook", "map", "app", "forms"];
    /// Built-in views that the Default arrangement leaves out, because each stands beside any view as a panel.
    /// The view stays installed: an arrangement that names it gets it, and a name taken out of this list is
    /// among the views again.
    pub const PANEL_ONLY: [&'static str; 1] = ["inspector"];
    pub const EXPLORER_TOOL: &'static str = "explorer.dock";
    /// The tag of the view document in which a workbook suggests an arrangement.
    pub const DOCUMENT: &'static str = "arrangement";

    fn preset(id: &str, name: &str, views: &[&str], first: &str, open: bool, tools: &[&str]) -> Self {
        Self {
            schema: ArrangementSchema::V1,
            id: id.into(),
            name: name.into(),
            views: views.iter().map(|id| ViewId((*id).into())).collect(),
            first: ViewId(first.into()),
            switch: open,
            configure: open,
            tools: tools.iter().map(|tool| (*tool).into()).collect(),
            include_installed: false,
        }
    }

    /// Every built-in view that is not a panel only, with Classic first, the Explorer tool, and each installed
    /// Custom view after them.
    pub fn default_preset() -> Self {
        let views: Vec<&str> = Self::BUILT_IN.into_iter().filter(|id| !Self::PANEL_ONLY.contains(id)).collect();
        Self {
            include_installed: true,
            ..Self::preset("default", "Default", &views, Self::CLASSIC, true, &[Self::EXPLORER_TOOL])
        }
    }

    /// The same arrangement with these tools offered too, after its own.
    pub fn with_tools(mut self, tools: &[&str]) -> Self {
        for tool in tools {
            if !self.tools.iter().any(|own| own == tool) {
                self.tools.push((*tool).to_owned());
            }
        }
        self
    }

    /// The grid alone: no view list, no tools.
    pub fn classic_only() -> Self {
        Self::preset("classic-only", "Classic only", &[Self::CLASSIC], Self::CLASSIC, false, &[])
    }

    /// The authored page alone: no grid, no tools, no switching.
    pub fn app_only() -> Self {
        Self::preset("app-only", "App only", &[Self::APP], Self::APP, false, &[])
    }

    /// The views a person picked, in the order picked, opening on `first`. One view alone cannot be switched.
    pub fn chosen(views: Vec<ViewId>, first: ViewId) -> Self {
        Self {
            schema: ArrangementSchema::V1,
            id: "chosen".into(),
            name: "Chosen".into(),
            switch: views.len() > 1,
            configure: true,
            views,
            first,
            tools: Vec::new(),
            include_installed: false,
        }
    }

    /// The same arrangement with its views in another order. `None` unless `views` is the same set.
    pub fn reordered(&self, views: Vec<ViewId>) -> Option<Self> {
        let same = views.len() == self.views.len() && self.views.iter().all(|id| views.contains(id));
        same.then(|| Self { views, ..self.clone() })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewSchema {
    #[serde(rename = "dna.view/1")]
    V1,
}

/// A complete workbook view as one document: its stage, what stands around it, its keys and its look. It
/// places public blocks and names registered commands. It carries no code, no style text and no authority,
/// and a member it does not know is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewManifest {
    pub schema: ViewSchema,
    /// `custom.` and a lowercase slug. Renaming the view leaves it as it is.
    pub id: ViewId,
    pub name: String,
    pub stage: BlockRef,
    /// A second work area beside the stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion: Option<BlockRef>,
    #[serde(default, skip_serializing_if = "ViewChrome::is_empty")]
    pub chrome: ViewChrome,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<ViewPanel>,
    /// The pages a `page` block names.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pages: BTreeMap<String, Page>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keymap: Option<Keymap>,
    /// Absent, the view takes the look it is opened in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeSettings>,
    /// Command sequences of this view alone. A step may name another of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<CommandSequence>,
    #[serde(default, skip_serializing_if = "Requirements::is_empty")]
    pub requires: Requirements,
}

/// One public block placed in a view. `id` names the place, unique in the document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockRef {
    pub id: String,
    pub block: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bind: BTreeMap<String, Bound>,
}

/// What stands around the stage. A region that is not written is not there.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ViewChrome {
    /// The menu bar's menus, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub menus: Vec<CommandNode>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub toolbars: Vec<ViewToolbar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ribbon: Option<ViewRibbon>,
    /// The quick access toolbar.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub qat: Vec<CommandNode>,
    /// Blocks of the band above the stage, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bridge: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sheet_tabs: bool,
    /// The parts of the status strip, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub status: Vec<String>,
    /// Context menus by what was clicked.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub context_menus: BTreeMap<String, Vec<CommandNode>>,
}

impl ViewChrome {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewToolbar {
    pub id: String,
    pub label: String,
    /// The key that reaches a ribbon tab after Alt. A toolbar has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keytip: Option<String>,
    /// What a ribbon tab runs instead of showing its items, as Excel's File does. It stands before
    /// the other tabs, and the keys after Alt still reach the items. A toolbar has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub items: Vec<CommandNode>,
}

/// A copy of a ribbon profile: the profile it was taken from and its tabs. In a tab each separator starts a
/// group, and its label is the name of the group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewRibbon {
    pub profile: String,
    /// What the tabs were when they were copied, as `dna_skin_runtime::ribbon` names it. A copy without one
    /// is not compared with its profile again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    pub tabs: Vec<ViewToolbar>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PanelSide {
    Right,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewPanel {
    pub id: String,
    pub side: PanelSide,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_px: Option<std::num::NonZeroU16>,
    pub content: BlockRef,
}

impl ViewManifest {
    /// The blocks the view places outside its pages, in document order, with the path of each.
    pub fn blocks(&self) -> impl Iterator<Item = (String, &BlockRef)> {
        std::iter::once(("stage".to_owned(), &self.stage))
            .chain(self.companion.iter().map(|block| ("companion".to_owned(), block)))
            .chain(self.panels.iter().enumerate().map(|(index, panel)| (format!("panels[{index}].content"), &panel.content)))
    }
}
