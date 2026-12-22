//! A checked view document made ready to open beside others.
//!
//! Two documents may use the same local names. In a window every sequence of a view therefore goes by the
//! view's ID as well, and everything in the document that names one says so.

use calc_skin::nodes::CommandNode;
use calc_skin::{BlockRef, Page, PageNode, ViewId, ViewManifest};
use serde_json::Value;
use std::collections::BTreeMap;

use crate::blocks::{Blocks, COMMAND_NODES, Region};
use crate::skin::{Document, Validated};
use crate::view::SEQUENCE;

/// Stands between a view's ID and the name of one of its sequences. No authored name holds it.
pub(crate) const OWN: char = '/';

/// The look a view names for itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub base: String,
    pub density: String,
    /// The Strand declarations of the look, for the element that holds the view.
    pub style: String,
}

/// A view document this window can open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    /// The document as it was written.
    pub source: ViewManifest,
    /// The document as this window runs it, with its sequences under their names in the window.
    pub manifest: ViewManifest,
    /// `None` where the view takes the look it is opened in.
    pub look: Option<Look>,
    /// The stage blocks it places, as conditions and the shell ask for them.
    pub stage: Vec<String>,
    /// The same without its own companion, for when it stands beside another view.
    pub alone: Vec<String>,
}

/// The name one of a view's own sequences has in the window. Any other command keeps its name.
pub fn own_command(view: &ViewId, command: &str) -> String {
    if command.starts_with(SEQUENCE) { format!("{}{OWN}{command}", view.0) } else { command.to_owned() }
}

impl Definition {
    /// Of a document that [`crate::skin::validate_in`] accepted. `None` when it is not a view.
    pub fn new(validated: Validated, blocks: &Blocks) -> Option<Self> {
        let style = validated.inline_style();
        let Document::View(source) = validated.document else { return None };
        let source = *source;
        let look = source.theme.as_ref().zip(style).map(|(theme, style)| Look {
            base: theme.base.clone(),
            density: theme.density.clone(),
            style,
        });
        let mut manifest = source.clone();
        qualify(&mut manifest, blocks);
        let alone = stage_blocks(&manifest, std::iter::once(&manifest.stage), blocks);
        let stage = stage_blocks(&manifest, std::iter::once(&manifest.stage).chain(&manifest.companion), blocks);
        Some(Self { source, manifest, look, stage, alone })
    }

    pub fn id(&self) -> &ViewId {
        &self.source.id
    }

    pub fn places(&self, block: &str) -> bool {
        self.stage.iter().any(|placed| placed == block)
    }

    /// Whether the other document draws the same view under another name.
    pub fn differs_in_name_only(&self, other: &Self) -> bool {
        ViewManifest { name: other.source.name.clone(), ..self.source.clone() } == other.source
    }

    /// Whether one of its own panels shows this dock panel, so that the shell does not show it too.
    pub fn shows_panel(&self, panel: &str) -> bool {
        self.manifest.panels.iter().any(|own| {
            own.content.block == "panel" && own.content.props.get("panel").and_then(Value::as_str) == Some(panel)
        })
    }
}

fn stage_blocks<'a>(view: &ViewManifest, areas: impl Iterator<Item = &'a BlockRef>, blocks: &Blocks) -> Vec<String> {
    let mut found = Vec::new();
    let mut add = |id: &str| {
        if blocks.get(id).is_some_and(|spec| spec.regions.contains(&Region::Stage)) && !found.iter().any(|known| known == id) {
            found.push(id.to_owned());
        }
    };
    for placed in areas {
        add(&placed.block);
        let page = placed.props.get("page").and_then(Value::as_str).filter(|_| placed.block == "page");
        if let Some(page) = page.and_then(|page| view.pages.get(page)) {
            each_part(&page.root, &mut |component| add(component));
        }
    }
    with_what_a_worksheet_brings(found, blocks)
}

/// A worksheet shows the chart sheets of its workbook and prints, in every view that places it.
fn with_what_a_worksheet_brings(mut found: Vec<String>, blocks: &Blocks) -> Vec<String> {
    if found.iter().any(|id| id == "grid") {
        for id in ["chart-sheet", "print-preview"] {
            if blocks.get(id).is_some() && !found.iter().any(|known| known == id) {
                found.push(id.to_owned());
            }
        }
    }
    found
}

/// The stage blocks a view places when this block is its work area: the block and what it brings with it.
/// Empty when it is not an installed stage block.
pub fn brought(area: &str, blocks: &Blocks) -> Vec<String> {
    let stage = blocks.get(area).is_some_and(|spec| spec.regions.contains(&Region::Stage));
    with_what_a_worksheet_brings(stage.then(|| area.to_owned()).into_iter().collect(), blocks)
}

fn each_part(node: &PageNode, found: &mut dyn FnMut(&str)) {
    match node {
        PageNode::Part { component, .. } => found(component),
        PageNode::Stack { children } | PageNode::Row { children } | PageNode::Grid { children, .. }
        | PageNode::Section { children, .. } => children.iter().for_each(|child| each_part(child, found)),
        PageNode::Tabs { tabs } => tabs.iter().for_each(|tab| each_part(&tab.body, found)),
    }
}

/// Renames every mention of the view's own sequences.
fn qualify(view: &mut ViewManifest, blocks: &Blocks) {
    let id = view.id.clone();
    let own = |command: &mut String| *command = own_command(&id, command);
    for sequence in &mut view.commands {
        own(&mut sequence.id);
        sequence.steps.iter_mut().for_each(|(command, _)| own(command));
    }
    let chrome = &mut view.chrome;
    let trees = [&mut chrome.menus, &mut chrome.qat].into_iter()
        .chain(chrome.toolbars.iter_mut().map(|bar| &mut bar.items))
        .chain(chrome.ribbon.iter_mut().flat_map(|ribbon| &mut ribbon.tabs).map(|bar| &mut bar.items))
        .chain(chrome.context_menus.values_mut());
    for tree in trees {
        nodes(tree, &own);
    }
    chrome.ribbon.iter_mut().flat_map(|ribbon| &mut ribbon.tabs).filter_map(|tab| tab.command.as_mut()).for_each(own);
    for binding in view.keymap.iter_mut().flat_map(|keymap| &mut keymap.bindings) {
        own(&mut binding.command);
    }
    let placed = std::iter::once(&mut view.stage)
        .chain(&mut view.companion)
        .chain(view.panels.iter_mut().map(|panel| &mut panel.content));
    for block in placed {
        props(&block.block, &mut block.props, blocks, &own);
    }
    for Page { root, .. } in view.pages.values_mut() {
        page(root, blocks, &own);
    }
}

fn nodes(tree: &mut [CommandNode], own: &dyn Fn(&mut String)) {
    for node in tree {
        node.command.iter_mut().chain(&mut node.state).for_each(own);
        nodes(&mut node.children, own);
    }
}

/// A block takes command nodes in the property its descriptor says.
fn props(block: &str, given: &mut BTreeMap<String, Value>, blocks: &Blocks, own: &dyn Fn(&mut String)) {
    let Some(known) = blocks.get(block).and_then(|spec| spec.props_schema.get("properties")) else { return };
    for (name, value) in given {
        if known.get(name).and_then(|schema| schema.get("format")).and_then(Value::as_str) == Some(COMMAND_NODES)
            && let Ok(mut tree) = serde_json::from_value::<Vec<CommandNode>>(value.clone())
        {
            nodes(&mut tree, own);
            *value = serde_json::to_value(tree).expect("plain data");
        }
    }
}

fn page(node: &mut PageNode, blocks: &Blocks, own: &dyn Fn(&mut String)) {
    match node {
        PageNode::Part { component, props: given, .. } => props(component, given, blocks, own),
        PageNode::Stack { children } | PageNode::Row { children } | PageNode::Grid { children, .. }
        | PageNode::Section { children, .. } => children.iter_mut().for_each(|child| page(child, blocks, own)),
        PageNode::Tabs { tabs } => tabs.iter_mut().for_each(|tab| page(&mut tab.body, blocks, own)),
    }
}

#[cfg(test)]
mod tests;
