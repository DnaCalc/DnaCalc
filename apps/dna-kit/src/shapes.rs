//! The shapes that Insert > Shapes offers, and what the pointer draws on the worksheet until it is done.
//!
//! The list and the pictures are in data/shapes.tsv: Excel's groups and captions, each with the DrawingML name of its
//! outline and a small drawing of it, which calc-skin-host's tests write as the sheet draws the shape.

use calc_skin::NewDrawing;
use calc_skin::nodes::{CommandNode, NodeKind};
use leptos::prelude::*;
use serde_json::Value;

/// The command that takes up a shape to draw.
pub const DRAW: &str = "grid.draw-shape";
/// What the Shapes menu's own entry gives [`DRAW`]: all shapes stand in its place.
const ALL: &str = "shapes:";
/// Before the outline's name in a node's icon.
const ICON: &str = "shape:";

// include_bytes!, not include_str!: the portable-package scan allows only the former.
const LIST: &[u8] = include_bytes!("../data/shapes.tsv");

/// The lines, which are no outlines: their name, their caption, and whether they have an arrowhead at each end.
const LINES: [(&str, &str, bool, bool); 3] =
    [("line", "Line", false, false), ("arrow", "Line Arrow", false, true), ("double-arrow", "Line Arrow: Double", true, true)];

struct Entry {
    outline: &'static str,
    caption: &'static str,
    /// How far down the 16 by 16 picture the drawing begins, and the drawing.
    top: &'static str,
    path: &'static str,
}

fn entries() -> impl Iterator<Item = Result<Entry, &'static str>> {
    std::str::from_utf8(LIST).expect("the list is UTF-8").lines().filter(|line| !line.is_empty()).map(|line| {
        if let Some(heading) = line.strip_prefix("# ") {
            return Err(heading);
        }
        let mut fields = line.split('\t');
        let mut next = || fields.next().unwrap_or_default();
        Ok(Entry { outline: next(), caption: next(), top: next(), path: next() })
    })
}

fn entry(outline: &str) -> Option<Entry> {
    entries().filter_map(Result::ok).find(|entry| entry.outline == outline)
}

/// What the pointer draws next.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub caption: &'static str,
    pub object: NewDrawing,
}

/// The drawing with this name in the Shapes menu: an outline or one of the lines.
pub fn drawing(name: &str) -> Option<Drawing> {
    if let Some((_, caption, start_arrow, end_arrow)) = LINES.into_iter().find(|(line, ..)| *line == name) {
        let object = NewDrawing::Line { start_arrow, end_arrow, flip_horizontal: false, flip_vertical: false };
        return Some(Drawing { caption, object });
    }
    let Entry { outline, caption, .. } = entry(name)?;
    Some(Drawing { caption, object: NewDrawing::Shape { geometry: outline.into(), caption: caption.into() } })
}

/// What the pointer draws on the sheet, until it is drawn or given up.
#[derive(Clone, Copy, Default)]
pub struct ObjectPen(pub RwSignal<Option<Drawing>>);

/// Select Objects is on: the pointer takes hold of objects and not of cells.
#[derive(Clone, Copy, Default)]
pub struct ObjectPicker(pub RwSignal<bool>);

impl ObjectPicker {
    /// What the status bar says meanwhile.
    pub fn notice(self) -> Option<&'static str> {
        self.0.get().then_some("Select Objects. Drag around objects to select them. Press Esc to stop.")
    }
}

impl ObjectPen {
    /// What the status bar says meanwhile.
    pub fn notice(self) -> Option<String> {
        self.0.with(|drawing| drawing.as_ref().map(|drawing| {
            format!("{}. Drag on the sheet to draw it, or click for its usual size. Press Esc to stop.", drawing.caption)
        }))
    }
}

/// The inside of the 16 by 16 picture of an icon that names a shape.
pub(crate) fn picture(icon: &str) -> Option<String> {
    let name = icon.strip_prefix(ICON)?;
    let line = r#"<path d="M2.5 2.5l11 11"/>"#;
    match name {
        "line" => return Some(line.into()),
        "arrow" => return Some(format!(r#"{line}<path d="M9.5 13.5h4v-4"/>"#)),
        "double-arrow" => return Some(format!(r#"{line}<path d="M9.5 13.5h4v-4 M6.5 2.5h-4v4"/>"#)),
        _ => {}
    }
    let Entry { top, path, .. } = entry(name)?;
    Some(format!(r#"<path transform="translate(1.5 {top})" stroke-width=".9" d="{path}"/>"#))
}

pub(crate) fn is_shape(icon: &str) -> bool {
    icon.starts_with(ICON)
}

fn stands_for_all(node: &CommandNode) -> bool {
    node.command.as_deref() == Some(DRAW) && node.args.as_str() == Some(ALL)
}

pub(crate) fn holds(tree: &[CommandNode]) -> bool {
    tree.iter().any(|node| stands_for_all(node) || holds(&node.children))
}

/// Whether the node opens the menu of shapes.
pub(crate) fn fills(node: &CommandNode) -> bool {
    node.children.iter().any(|child| child.icon.as_deref().is_some_and(is_shape))
}

/// The tree with every shape under its heading in place of the entry that stands for them.
pub(crate) fn with_shapes(tree: &[CommandNode]) -> Vec<CommandNode> {
    tree.iter().map(|node| {
        let mut node = node.clone();
        node.children = with_shapes(&node.children);
        if let Some(place) = node.children.iter().position(stands_for_all) {
            let heading = |label: &str| CommandNode::of(&format!("{}.{label}", node.id), NodeKind::Separator, label);
            let shape = |name: &str, caption: &str| CommandNode {
                command: Some(DRAW.into()),
                args: Value::String(name.into()),
                icon: Some(format!("{ICON}{name}")),
                ..CommandNode::of(&format!("{}.{name}", node.id), NodeKind::Button, caption)
            };
            let lines = std::iter::once(heading("Lines")).chain(LINES.into_iter().map(|(name, caption, ..)| shape(name, caption)));
            let shapes: Vec<_> = lines.chain(entries().map(|entry| match entry {
                Ok(entry) => shape(entry.outline, entry.caption),
                Err(label) => heading(label),
            })).collect();
            node.children.splice(place..=place, shapes);
        }
        node
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__every_shape_of_the_menu_has_a_picture_and_can_be_drawn() {
        let menu = CommandNode {
            children: vec![CommandNode { args: ALL.into(), ..CommandNode::button("all", "Shapes", DRAW) }],
            ..CommandNode::of("shapes", NodeKind::Menu, "Shapes")
        };
        assert!(holds(std::slice::from_ref(&menu)));
        let menu = with_shapes(&[menu]).remove(0);
        assert!(!holds(std::slice::from_ref(&menu)));
        let (headings, shapes): (Vec<_>, Vec<_>) = menu.children.iter().partition(|node| node.kind == NodeKind::Separator);
        assert_eq!(headings.len(), 8);
        assert!(shapes.len() > 140);
        for shape in &shapes {
            let inside = picture(shape.icon.as_deref().unwrap()).unwrap();
            assert!(inside.contains("d=\"M"), "{inside}");
            assert_eq!(drawing(shape.args.as_str().unwrap()).unwrap().caption, shape.label);
        }
        let ids: BTreeSet<_> = menu.children.iter().map(|node| &node.id).collect();
        assert_eq!(ids.len(), menu.children.len());
        assert_eq!(drawing("blob"), None);
    }
}
