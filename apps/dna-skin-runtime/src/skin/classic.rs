//! What a skin may not change of Classic, and the way to have it all the same: a view of the person's own.

use calc_skin::nodes::CommandNode;
use calc_skin::{
    Arrangement, BlockRef, DockPanel, KeyBinding, Keymap, PanelSide, SkinManifest, ViewChrome, ViewId, ViewManifest, ViewPanel,
    ViewSchema, ViewToolbar,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What Classic leaves out of a skin, in words: it takes the theme, the density and the type, and stays
/// Excel's grid in everything else.
pub fn left_out(skin: &SkinManifest) -> Vec<String> {
    let count = |number: usize, one: &str, many: &str| match number {
        0 => None,
        1 => Some(format!("1 {one}")),
        number => Some(format!("{number} {many}")),
    };
    let settings = skin.views.get(&ViewId(Arrangement::CLASSIC.into())).and_then(Value::as_object);
    [
        count(skin.keymap.as_ref().map_or(0, |keys| keys.bindings.len()), "key", "keys"),
        count(skin.commands.len(), "command", "commands"),
        count(skin.shell.panels.values().map(Vec::len).sum(), "panel", "panels"),
        count(skin.pages.len(), "page", "pages"),
        count(skin.shell.strip_pins.len(), "pinned cell", "pinned cells"),
        count(usize::from(skin.shell.deck.is_some()), "command bar setting", "command bar settings"),
        count(settings.map_or(0, serde_json::Map::len), "Classic setting", "Classic settings"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The skin as a view document: a worksheet with the skin's look, keys, commands, panels and pages. The skin
/// stays as it is. The answer also names what a view has no place for.
pub fn as_view(skin: &SkinManifest, id: ViewId) -> (ViewManifest, Vec<String>) {
    let mut lost = Vec::new();
    let mut bindings = Vec::new();
    for binding in skin.keymap.iter().flat_map(|keys| &keys.bindings) {
        match in_the_view(&binding.when) {
            Some(when) => bindings.push(KeyBinding { when, ..binding.clone() }),
            None => lost.push(format!("{} · It is a key of another view", binding.chord)),
        }
    }
    lost.extend(skin.shell.strip_pins.iter().map(|pin| format!("{} · A view pins no cells", pin.address)));
    let mut panels = Vec::new();
    for (side, name) in [(PanelSide::Right, "right"), (PanelSide::Bottom, "bottom")] {
        for panel in skin.shell.panels.get(name).into_iter().flatten() {
            let (id, width) = match panel {
                DockPanel::Id(id) => (id, None),
                DockPanel::Sized { id, width_px } => (id, Some(*width_px)),
            };
            let block = if skin.pages.contains_key(id) { "page" } else { "panel" };
            let place = format!("panel-{}", panels.len() + 1);
            panels.push(ViewPanel {
                side,
                width_px: width.filter(|_| side == PanelSide::Right),
                content: BlockRef {
                    id: format!("{place}-content"),
                    block: block.into(),
                    props: [(block.to_owned(), json!(id))].into(),
                    bind: BTreeMap::new(),
                },
                id: place,
            });
        }
    }
    let own = skin.commands.iter().enumerate()
        .map(|(index, command)| CommandNode::button(&format!("own-{}", index + 1), &command.label, &command.id));
    let items = [CommandNode::button("undo", "Undo", "edit.undo"), CommandNode::button("redo", "Redo", "edit.redo")];
    let view = ViewManifest {
        schema: ViewSchema::V1,
        id,
        name: skin.name.clone(),
        stage: BlockRef { id: "main".into(), block: "grid".into(), props: BTreeMap::new(), bind: BTreeMap::new() },
        companion: None,
        chrome: ViewChrome {
            toolbars: vec![ViewToolbar { id: "commands".into(), label: "Commands".into(), keytip: None, command: None, items: items.into_iter().chain(own).collect() }],
            bridge: vec!["name-box".into(), "formula-bar".into()],
            sheet_tabs: true,
            status: vec!["mode".into(), "aggregates".into()],
            ..ViewChrome::default()
        },
        panels,
        pages: skin.pages.clone(),
        keymap: skin.keymap.as_ref().map(|keys| Keymap { bindings, ..keys.clone() }),
        theme: Some(skin.theme.clone()),
        commands: skin.commands.clone(),
        requires: skin.requires.clone(),
    };
    (view, lost)
}

/// The condition of a key as it reads inside the one view that has it. `None` for a key of another view.
fn in_the_view(when: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in when.split("&&").map(str::trim).filter(|part| !part.is_empty()) {
        match part.strip_prefix("view:") {
            Some(Arrangement::CLASSIC) => {}
            Some(_) => return None,
            // It was meant for every view but one, and this is another one.
            None if part.trim_start_matches('!').trim().starts_with("view:") => {}
            None => parts.push(part),
        }
    }
    Some(parts.join(" && "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ukuui__a_skin_reads_as_a_view_and_says_what_classic_and_a_view_leave_out() {
        let mut skin: SkinManifest =
            serde_json::from_str(include_str!("../../../../docs/guide/skinning/examples/calm-review.dnaskin.json")).unwrap();
        assert_eq!(left_out(&skin), [
            "1 key", "1 command", "2 panels", "1 page", "1 pinned cell", "1 command bar setting", "1 Classic setting",
        ]);
        let mut other = skin.keymap.as_ref().unwrap().bindings[0].clone();
        other.when = "view:notebook".into();
        skin.keymap.as_mut().unwrap().bindings.push(other);
        let (view, lost) = as_view(&skin, ViewId("custom.calm-review".into()));
        assert_eq!(lost.len(), 2, "{lost:?}");
        let keys = view.keymap.as_ref().unwrap();
        assert_eq!((keys.bindings.len(), keys.bindings[0].when.as_str()), (1, "mode:ready"));
        assert_eq!(view.panels.iter().map(|panel| panel.content.block.as_str()).collect::<Vec<_>>(), ["panel", "page"]);
        crate::view::parse(&serde_json::to_string(&view).unwrap()).unwrap();

        // A skin that is only a look loses nothing in Classic.
        let plain: SkinManifest = serde_json::from_value(json!({
            "schema": "dna.skin/1", "id": "dark", "name": "Dark", "theme": { "base": "cockpit-dark", "density": "working" },
        }))
        .unwrap();
        assert_eq!(left_out(&plain), [""; 0]);
    }
}
