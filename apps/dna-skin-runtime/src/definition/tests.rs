use super::*;
use crate::blocks::BlockSpec;
use crate::commands::{
    CommandId, CommandSpec, CommandTable, Context, InputMode, Invocation, KeyInput, Keymap, Layer, Resolution, When,
};
use crate::skin::validate_in;
use crate::view::Known;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

fn blocks() -> Blocks {
    let mut blocks = Blocks::standard();
    for id in ["grid", "chart-sheet", "print-preview"] {
        blocks.register(BlockSpec::new(id, id, &[Region::Stage]).example(json!({}), json!({}))).unwrap();
    }
    let mut page = BlockSpec::new("page", "Page", &[Region::Stage]).example(json!({}), json!({ "page": "home" }));
    page.props_schema = crate::blocks::props(&[("page", "string")], &["page"]);
    blocks.register(page).unwrap();
    blocks.register(BlockSpec::new("menu-bar", "Menus", &[Region::Chrome]).example(json!({}), json!({}))).unwrap();
    let mut bar = BlockSpec::new("toolbar", "Toolbar", &[Region::Chrome, Region::Page]).example(json!({}), json!({ "nodes": [] }));
    bar.props_schema = json!({
        "type": "object", "properties": { "nodes": { "type": "array", "format": COMMAND_NODES } }, "required": ["nodes"], "additionalProperties": false,
    });
    blocks.register(bar).unwrap();
    blocks
}

fn commands() -> CommandTable {
    let mut commands = CommandTable::default();
    for id in ["edit.commit", "edit.undo", "x.one", "x.two"] {
        let spec = CommandSpec { id: id.into(), label: id.into(), enabled: When::ALWAYS, state: None, about: Default::default() };
        commands.register(spec, |_| Ok(()));
    }
    commands
}

fn definition(id: &str, step: &str) -> Definition {
    let run = json!([{ "id": "go", "kind": "button", "label": "Go", "command": "skin.go" },
        { "id": "undo", "kind": "button", "label": "Undo", "command": "edit.undo" }]);
    let source = json!({
        "schema": "dna.view/1", "id": id, "name": id,
        "stage": { "id": "main", "block": "page", "props": { "page": "home" } },
        "companion": { "id": "side", "block": "grid" },
        "pages": { "home": { "schema": "dna.page/1", "title": "Home", "root": { "kind": "stack", "children": [
            { "kind": "part", "id": "bar", "component": "toolbar", "props": { "nodes": run } },
        ] } } },
        "chrome": {
            "menus": [{ "id": "menu", "kind": "menu", "label": "Do", "children": run }],
            "toolbars": [{ "id": "bar", "label": "Bar", "items": run }],
        },
        "keymap": { "profile": "excel-365-win-en-us", "bindings": [{ "chord": "Ctrl+J", "when": "", "command": "skin.go" }] },
        "commands": [
            { "id": "skin.go", "label": "Go", "steps": [["skin.inner", null]] },
            { "id": "skin.inner", "label": "Inner", "steps": [[step, null]] },
        ],
    });
    let (blocks, commands) = (blocks(), commands());
    let known = Known { commands: Some(&commands), ..Known::blocks(&blocks) };
    Definition::new(validate_in(&source.to_string(), known).unwrap(), &blocks).unwrap()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_z6mj9__every_mention_of_a_views_own_command_carries_the_view() {
    let view = definition("custom.one", "x.one");
    assert_eq!(view.source.commands[0].id, "skin.go");
    let text = serde_json::to_string(&view.manifest).unwrap();
    assert_eq!(text.matches("\"skin.").count(), 0, "{text}");
    // The menu, the toolbar, the page's toolbar, the key and the sequence itself.
    assert_eq!(text.matches("custom.one/skin.go").count(), 5, "{text}");
    assert_eq!(text.matches("\"edit.undo\"").count(), 3);
    assert_eq!(view.stage, ["page", "grid", "chart-sheet", "print-preview"]);
    assert_eq!(view.alone, ["page"]);
    assert_eq!(view.look, None);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_z6mj9__two_views_with_the_same_names_and_keys_run_their_own_commands() {
    let views = [definition("custom.one", "x.one"), definition("custom.two", "x.two")];
    let (mut table, mut keymap) = (commands(), Keymap::default());
    keymap.bind(Layer::View, When::ALWAYS, "Ctrl+J", CommandId::new("edit.undo"));
    let ran = Rc::new(RefCell::new(Vec::new()));
    for view in &views {
        let ran = ran.clone();
        table.set_view_sequences(view.id(), &view.manifest.commands, move |step| {
            ran.borrow_mut().push(step.command.to_string());
            Ok(())
        });
        keymap.set_view(view.id(), view.manifest.keymap.as_ref().map(|keys| keys.bindings.as_slice()));
    }
    let at = |view: &str| Context {
        view: ViewId(view.into()), mode: InputMode::Ready, read_only: false, component: None, blocks: Vec::new(),
    };
    let press = KeyInput { key: "j".into(), ctrl: true, alt: false, shift: false, meta: false, alt_graph: false, composing: false };
    let go = |keymap: &Keymap, view: &str| keymap.resolve(&press, &at(view));
    assert_eq!(go(&keymap, "custom.one"), Resolution::Command("custom.one/skin.go".into()));
    assert_eq!(go(&keymap, "custom.two"), Resolution::Command("custom.two/skin.go".into()));
    assert_eq!(go(&keymap, "classic"), Resolution::Command("edit.undo".into()));
    // Enter keeps a typed entry in every view document, unless a stage block has its own Enter.
    let enter = KeyInput { key: "Enter".into(), ctrl: false, ..press.clone() };
    let typing = Context { mode: InputMode::Enter, blocks: vec!["grid".into()], ..at("custom.one") };
    assert_eq!(keymap.resolve(&enter, &typing), Resolution::Command("edit.commit".into()));
    let mut with_grid = Keymap::default();
    with_grid.bind(Layer::Editor, When::block("grid"), "Enter", CommandId::new("x.two"));
    with_grid.set_view(views[0].id(), Some(&[]));
    assert_eq!(with_grid.resolve(&enter, &typing), Resolution::Command("x.two".into()));
    assert_eq!(with_grid.resolve(&enter, &Context { blocks: Vec::new(), ..typing.clone() }), Resolution::Command("edit.commit".into()));
    // One view's command is not there in the other.
    table.run(&Invocation::of("custom.one/skin.inner".into()), &at("custom.one")).unwrap();
    assert!(table.run(&Invocation::of("custom.one/skin.inner".into()), &at("custom.two")).is_err());
    assert_eq!(*ran.borrow(), ["x.one"]);
    // A skin that comes and goes leaves the views' keys, and a removed view leaves nothing.
    keymap.set_skin(&[], &table).unwrap();
    assert_eq!(go(&keymap, "custom.one"), Resolution::Command("custom.one/skin.go".into()));
    keymap.set_view(views[0].id(), None);
    table.set_view_sequences(views[0].id(), &[], |_| Ok(()));
    assert_eq!(go(&keymap, "custom.one"), Resolution::Command("edit.undo".into()));
    assert!(table.iter().all(|spec| !spec.id.as_str().starts_with("custom.one")));
}

/// dc-1vsn6.7 item 3: a view's keys hold in that view alone, so a condition on another view is a mistake the
/// check names, not a key that silently never runs.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[allow(non_snake_case)]
fn dc_1vsn6_7__a_views_key_that_asks_for_another_view_is_refused_where_it_is_written() {
    let view = |bindings: serde_json::Value| json!({
        "schema": "dna.view/1", "id": "custom.ledger", "name": "Ledger",
        "stage": { "id": "main", "block": "grid" },
        "keymap": { "profile": "excel-365-win-en-us", "bindings": bindings },
    }).to_string();
    let (blocks, commands) = (blocks(), commands());
    let known = || Known { commands: Some(&commands), ..Known::blocks(&blocks) };
    let faults = |bindings| crate::skin::faults_in(&view(bindings), known()).map(drop).unwrap_or_else(|faults| panic!("{faults:?}"));
    // Its own id, no view at all, and against another view all hold in this view.
    faults(json!([
        { "chord": "Ctrl+J", "when": "view:custom.ledger && mode:ready", "command": "x.one" },
        { "chord": "Ctrl+K", "when": "", "command": "x.two" },
        { "chord": "Ctrl+L", "when": "!view:classic", "command": "x.two" },
    ]));
    let refused = crate::skin::faults_in(&view(json!([
        { "chord": "Ctrl+J", "when": "view:custom.leger && mode:ready", "command": "x.one" },
        { "chord": "Ctrl+K", "when": "!view:custom.ledger", "command": "x.two" },
    ])), known()).map(drop).unwrap_err();
    let said: Vec<String> = refused.iter().map(ToString::to_string).collect();
    assert_eq!(said, [
        "keymap.bindings[0].when · This view is custom.ledger: a key for view:custom.leger never runs in it",
        "keymap.bindings[1].when · This view is custom.ledger: a key for !view:custom.ledger never runs in it",
    ]);
}
