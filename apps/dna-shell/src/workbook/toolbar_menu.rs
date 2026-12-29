//! How the Quick Access Toolbar is changed where it stands: the arrow at its end, and a right click on it or on a
//! ribbon button. Its dialog has the rest.

use std::rc::Rc;

use calc_skin::ViewToolbar;
use calc_skin::nodes::CommandNode;
use dna_kit::arrange::qat;
use dna_kit::command_bar::{self, BarKind, command_bar_with};
use dna_kit::commands::CommandId;
use dna_kit::dialogs::{customize_ribbon, customize_toolbar};
use dna_kit::Session;
use dna_skin_runtime::qat::{LISTED, QatPosition, QatScope};
use dna_skin_runtime::ribbon::{ControlKind, RibbonProfile};
use leptos::ev::MouseEvent;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use serde_json::json;

use super::quick_access;

const LIST: &str = "toolbar.list.";

/// The menu of a right click, while it is open.
#[derive(Clone, Copy, Default)]
pub(super) struct Opened(RwSignal<Option<(u64, (i32, i32), Vec<CommandNode>)>>);

fn listed(node: &CommandNode) -> Option<&str> {
    node.id.strip_prefix(LIST)
}

fn on_toolbar(session: Session, command: &str) -> bool {
    qat::toolbar(session).placements.iter().any(|place| place.command == command && place.args.is_null() && !place.hidden)
}

fn position(session: Session, label: [&str; 2]) -> CommandNode {
    let (label, to) = match qat::toolbar(session).position {
        QatPosition::Above => (label[0], "below"),
        QatPosition::Below => (label[1], "above"),
    };
    CommandNode { args: json!(to), ..CommandNode::button("toolbar.position", label, quick_access::POSITION) }
}

/// The arrow at the end of the toolbar.
pub(super) fn arrow(session: Session) -> AnyView {
    let mut entries: Vec<_> = LISTED.iter()
        .filter(|(command, _)| session.command_known(&CommandId::from(*command)))
        .map(|(command, label)| CommandNode {
            args: json!({ "command": command }),
            ..CommandNode::toggle(&format!("{LIST}{command}"), label, quick_access::TOGGLE)
        })
        .collect();
    entries.push(CommandNode::separator("toolbar.line"));
    entries.push(CommandNode::button("toolbar.more", "More Commands…", customize_toolbar::COMMAND));
    entries.push(position(session, ["Show Below the Ribbon", "Show Above the Ribbon"]));
    let menu = CommandNode { icon: Some("toolbar-menu".into()), ..CommandNode::menu("toolbar", "Customize Quick Access Toolbar", entries) };
    command_bar_with(session, "quick-access-menu".into(), BarKind::Group, "Quick Access Toolbar menu".into(), vec![menu],
        Rc::new(move |node| listed(node).map(|command| on_toolbar(session, command))))
}

/// What a right click on `place` offers: a place of the toolbar when `own` is so, else a ribbon control of the
/// profile.
fn entries(session: Session, own: bool, place: Option<&str>, profile: &str, folded: Option<bool>) -> Vec<CommandNode> {
    let mut entries = Vec::new();
    if own {
        let slot = place.and_then(|place| {
            let (key, scope) = place.strip_prefix("book/").map_or((place, QatScope::Shared), |key| (key, QatScope::Book));
            qat::slots(session).into_iter().find(|slot| slot.placement.key == key && slot.scope == scope)
        });
        entries.extend(slot.map(|slot| CommandNode {
            args: json!({ "key": slot.placement.key, "book": slot.scope == QatScope::Book }),
            ..CommandNode::button("toolbar.remove", "Remove from Quick Access Toolbar", quick_access::REMOVE)
        }));
    } else {
        let control = place.and_then(|place| RibbonProfile::resolved(profile)?.control(place));
        // What is not built yet can be asked for, by its name and where it stands.
        let unbuilt = place.filter(|_| dna_kit::report::ADDRESS.is_some()).and_then(|place| RibbonProfile::resolved(profile)?.unbuilt(place));
        entries.extend(unbuilt.map(|command| CommandNode {
            args: json!({ "command": command }),
            ..CommandNode::button("toolbar.tell", "Tell us about this…", quick_access::TELL)
        }));
        let command = control.filter(|control| matches!(control.kind, ControlKind::Button | ControlKind::Toggle | ControlKind::CheckBox | ControlKind::Split))
            .and_then(|control| Some((control.command.clone()?, control.args.clone())))
            .filter(|(command, _)| session.command_known(&CommandId::from(command.as_str())));
        // One that is there already is not offered again.
        let there = |command: &str, args: &serde_json::Value| qat::toolbar(session).placements.iter()
            .any(|place| place.command == command && place.args == *args && !place.hidden);
        entries.extend(command.filter(|(command, args)| !there(command, args)).map(|(command, args)| CommandNode {
            args: json!({ "command": command, "args": args }),
            ..CommandNode::button("toolbar.add", "Add to Quick Access Toolbar", quick_access::ADD)
        }));
    }
    entries.push(CommandNode::button("toolbar.more", "Customize Quick Access Toolbar…", customize_toolbar::COMMAND));
    entries.push(position(session, ["Show Quick Access Toolbar Below the Ribbon", "Show Quick Access Toolbar Above the Ribbon"]));
    if let Some(folded) = folded {
        entries.push(CommandNode::separator("toolbar.line"));
        entries.push(CommandNode::button("toolbar.customize", "Customize…", super::customize::OPEN));
        entries.push(CommandNode::button("toolbar.ribbon", "Customize the Ribbon…", customize_ribbon::COMMAND));
        let label = if folded { "Expand the Ribbon" } else { "Collapse the Ribbon" };
        entries.push(CommandNode::button("toolbar.fold", label, command_bar::FOLD_RIBBON));
    }
    entries
}

/// The tip of each command of a ribbon tab that is not built yet names it and says where to ask for it.
pub(super) fn offer(tab: &mut ViewToolbar) {
    fn tell(nodes: &mut [CommandNode]) {
        for node in nodes {
            if let Some(missing) = &mut node.unavailable {
                missing.reason = format!("{} isn't built yet. Right-click it to tell us about this.", node.label.trim_end_matches("..."));
            }
            tell(&mut node.children);
        }
    }
    tell(&mut tab.items);
}

/// Opens the menu for a right click on the toolbar (`own`) or on the ribbon of `profile`.
pub(super) fn open(session: Session, own: bool, profile: &str, folded: Option<bool>, event: &MouseEvent) {
    event.prevent_default();
    event.stop_propagation();
    let place = event.target().and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
        .and_then(|element| element.closest("[data-node]").ok().flatten())
        .and_then(|element| element.get_attribute("data-node"));
    let entries = untrack(|| entries(session, own, place.as_deref(), profile, folded));
    session.local::<Opened>().0.update(|open| {
        let serial = open.as_ref().map_or(0, |(serial, ..)| serial + 1);
        *open = Some((serial, (event.client_x(), event.client_y()), entries));
    });
}

/// Where the menu shows. The window mounts it once.
pub(super) fn mount(session: Session) -> impl IntoView {
    let state = session.local::<Opened>().0;
    move || state.get().map(|(serial, at, entries)| {
        let closed = Callback::new(move |()| {
            if state.with_untracked(|now| now.as_ref().is_some_and(|(now, ..)| *now == serial)) {
                state.set(None);
            }
        });
        command_bar::context_menu(session, "quick-access-context".into(), "Quick Access Toolbar and ribbon".into(), entries, at, closed)
    })
}
