//! The Quick Access Toolbar of the built-in views: the person's own short row of commands, in the title bar or
//! below the view's bars, and the commands that arrange it. It is the one place of Undo and Redo in them. What it shows, in what order and under which digit after Alt
//! is `dna_kit::arrange::qat::slots`; this draws that and nothing else.

use dna_skin_runtime::nodes::{CommandNode, NodeKind};
use dna_kit::arrange::qat;
use dna_kit::command_bar::{BarKind, command_bar};
use dna_kit::commands::{Args, CommandId};
use dna_kit::dialogs::{customize_ribbon, report};
use dna_kit::report::About;
use dna_kit::dialogs::customize_toolbar::ARRANGE;
use dna_kit::{Session, ViewCommand};
use dna_skin_runtime::qat::{QatPlacement, QatPosition, QatScope, QatSlot};
use dna_skin_runtime::ribbon::RibbonProfile;
use leptos::prelude::*;
use serde_json::{Value, json};

use super::toolbar_menu;

const MOVE: &str = "qat.move";
const SEPARATOR: &str = "qat.separator";
const HIDE: &str = "qat.hide";
const SHOW: &str = "qat.show";
pub(super) const ADD: &str = "qat.add";
pub(super) const TOGGLE: &str = "qat.toggle";
pub(super) const REMOVE: &str = "qat.remove";
pub(super) const POSITION: &str = "qat.position";
const RESET: &str = "qat.reset";
pub(super) const TELL: &str = "ribbon.tell-us";

fn text<'a>(args: &'a Value, member: &str) -> Result<&'a str, String> {
    args.get(member).and_then(Value::as_str).ok_or_else(|| format!("{member} is needed"))
}

fn place(args: &Value, member: &str) -> Result<usize, String> {
    args.get(member).and_then(Value::as_u64).map(|at| at as usize).ok_or_else(|| format!("{member} is needed"))
}

fn key() -> Value {
    json!({ "type": "object", "properties": { "key": { "type": "string" } }, "required": ["key"], "additionalProperties": false })
}

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global(MOVE, "Move on the Quick Access Toolbar", &[], move |invocation| {
            let (key, to) = (text(&invocation.args, "key")?.to_owned(), place(&invocation.args, "to")?);
            qat::change(session, |toolbar| toolbar.move_to(&key, to))
        })
        .args(Args::Schema(json!({
            "type": "object",
            "properties": { "key": { "type": "string" }, "to": { "type": "integer", "minimum": 0 } },
            "required": ["key", "to"], "additionalProperties": false,
        }))),
        ViewCommand::global(SEPARATOR, "Add a separator to the Quick Access Toolbar", &[], move |invocation| {
            let at = place(&invocation.args, "at")?;
            qat::change(session, |toolbar| {
                toolbar.insert_separator(at);
                Ok(())
            })
        })
        .args(Args::Schema(json!({
            "type": "object", "properties": { "at": { "type": "integer", "minimum": 0 } },
            "required": ["at"], "additionalProperties": false,
        }))),
        ViewCommand::global(HIDE, "Hide on the Quick Access Toolbar", &[], move |invocation| {
            let key = text(&invocation.args, "key")?.to_owned();
            qat::change(session, |toolbar| toolbar.set_hidden(&key, true))
        })
        .args(Args::Schema(key())),
        ViewCommand::global(SHOW, "Show on the Quick Access Toolbar", &[], move |invocation| {
            let key = text(&invocation.args, "key")?.to_owned();
            qat::change(session, |toolbar| toolbar.set_hidden(&key, false))
        })
        .args(Args::Schema(key())),
        ViewCommand::global(ADD, "Add to the Quick Access Toolbar", &[], move |invocation| {
            let command = text(&invocation.args, "command")?.to_owned();
            if !session.command_known(&CommandId::from(command.as_str())) {
                return Err(format!("There is no command {command}"));
            }
            let args = invocation.args.get("args").cloned().unwrap_or(Value::Null);
            if invocation.args.get("book").and_then(Value::as_bool).unwrap_or(false) {
                return qat::change_book(session, |places| {
                    if !places.iter().any(|place| place.command == command && place.args == args) {
                        let taken = |key: &str| places.iter().any(|place| place.key == key);
                        let key = std::iter::once(command.clone()).chain((2..).map(|n| format!("{command}-{n}")))
                            .find(|key| !taken(key)).expect("some number is free");
                        places.push(QatPlacement { args, ..QatPlacement::command(&key, &command) });
                    }
                });
            }
            qat::change(session, |toolbar| {
                toolbar.add(&command, args);
                Ok(())
            })
        })
        .args(Args::Schema(json!({
            "type": "object",
            "properties": { "command": { "type": "string" }, "args": {}, "book": { "type": "boolean" } },
            "required": ["command"], "additionalProperties": false,
        }))),
        ViewCommand::global(REMOVE, "Remove from the Quick Access Toolbar", &[], move |invocation| {
            let key = text(&invocation.args, "key")?.to_owned();
            if invocation.args.get("book").and_then(Value::as_bool).unwrap_or(false) {
                return qat::change_book(session, |places| places.retain(|place| place.key != key));
            }
            qat::change(session, |toolbar| toolbar.remove(&key).map(drop))
        })
        .args(Args::Schema(json!({
            "type": "object", "properties": { "key": { "type": "string" }, "book": { "type": "boolean" } },
            "required": ["key"], "additionalProperties": false,
        }))),
        ViewCommand::global(TELL, "Tell us that a ribbon command is missing", &[], move |invocation| {
            let missing = text(&invocation.args, "command")?.to_owned();
            report::open(session, About { missing: vec![missing], met_in: "the ribbon", level: None })
        })
        .args(Args::Schema(json!({
            "type": "object", "properties": { "command": { "type": "string" } },
            "required": ["command"], "additionalProperties": false,
        }))),
        ViewCommand::global(POSITION, "Put the Quick Access Toolbar above or below the ribbon", &[], move |invocation| {
            let position = match invocation.args.as_str() {
                Some("above") => QatPosition::Above,
                Some("below") => QatPosition::Below,
                _ => return Err("above or below is needed".into()),
            };
            qat::change(session, |toolbar| {
                toolbar.position = position;
                Ok(())
            })
        })
        .args(Args::Schema(json!({ "enum": ["above", "below"] }))),
        ViewCommand::global(TOGGLE, "Show or hide a command on the Quick Access Toolbar", &[], move |invocation| {
            let command = text(&invocation.args, "command")?.to_owned();
            if !session.command_known(&CommandId::from(command.as_str())) {
                return Err(format!("There is no command {command}"));
            }
            qat::change(session, |toolbar| {
                let shown = toolbar.placements.iter().find(|place| place.command == command && place.args.is_null() && !place.hidden)
                    .map(|place| place.key.clone());
                match shown {
                    // It keeps its place, and comes back there.
                    Some(key) => toolbar.set_hidden(&key, true),
                    None => {
                        toolbar.add(&command, Value::Null);
                        Ok(())
                    }
                }
            })
        })
        .args(Args::Schema(json!({
            "type": "object", "properties": { "command": { "type": "string" } },
            "required": ["command"], "additionalProperties": false,
        }))),
        ViewCommand::global(ARRANGE, "Arrange the Quick Access Toolbar", &[], move |invocation| {
            let next = serde_json::from_value(invocation.args.clone()).map_err(|error| error.to_string())?;
            qat::change(session, |toolbar| {
                *toolbar = next;
                Ok(())
            })
        })
        .args(Args::Any),
        ViewCommand::global(customize_ribbon::ARRANGE, "Arrange the Ribbon", &[], move |invocation| {
            let layer = serde_json::from_value(invocation.args.clone()).map_err(|error| error.to_string())?;
            dna_kit::arrange::ribbon::change(session, layer)
        })
        .args(Args::Any),
        ViewCommand::global(RESET, "Reset the Quick Access Toolbar", &[], move |_| qat::reset(session)),
    ]
}

fn node(session: Session, slot: QatSlot) -> CommandNode {
    let QatSlot { placement, scope, tip } = slot;
    let id = match scope {
        QatScope::Shared => placement.key.clone(),
        QatScope::Book => format!("book/{}", placement.key),
    };
    if placement.separator {
        return CommandNode::of(&id, NodeKind::Separator, "");
    }
    let label = session.command_label(&CommandId::from(placement.command.as_str())).unwrap_or_else(|| placement.command.clone());
    let icon = picture_of(&placement.command, &placement.args);
    CommandNode { command: Some(placement.command), args: placement.args, keytip: tip, icon, ..CommandNode::of(&id, NodeKind::Button, &label) }
}

/// The picture a command has on the ribbon. The three the toolbar starts with are not on a tab.
fn picture_of(command: &str, args: &Value) -> Option<String> {
    let own = match command {
        "file.save" => "save",
        "edit.undo" => "undo",
        "edit.redo" => "redo",
        _ => {
            return RibbonProfile::resolved(&RibbonProfile::excel().id)?.controls.iter()
                .find(|control| control.command.as_deref() == Some(command) && control.args == *args && control.image.is_some())
                .and_then(|control| control.image.clone());
        }
    };
    Some(own.into())
}

/// The toolbar where the person put it. A view document draws its own.
/// Whether the toolbar stands on the row below the title bar.
pub(super) fn is_below(session: Session) -> bool {
    session.document().is_none() && qat::toolbar(session).position == QatPosition::Below
}

pub(super) fn bar(session: Session, position: QatPosition) -> impl IntoView {
    move || {
        (session.document().is_none() && qat::toolbar(session).position == position).then(|| {
            let nodes: Vec<CommandNode> = qat::slots(session).into_iter().map(|slot| node(session, slot)).collect();
            let place = match position {
                QatPosition::Above => "above",
                QatPosition::Below => "below",
            };
            view! {
                <div class="dna-quick-access" data-dnacalc="quick-access" data-position=place
                    on:contextmenu=move |event| toolbar_menu::open(session, true, "", None, &event)>
                    {command_bar(session, "quick-access".into(), BarKind::Quick, "Quick Access Toolbar".into(), nodes)}
                    {toolbar_menu::arrow(session)}
                </div>
            }
        })
    }
}

/// What the probe says of it: each shown place with its digit.
pub(super) fn probe(session: Session) -> Value {
    let toolbar = qat::toolbar(session);
    json!({
        "position": toolbar.position,
        "slots": qat::slots(session).into_iter().map(|slot| json!({
            "key": slot.placement.key, "command": slot.placement.command, "separator": slot.placement.separator,
            "tip": slot.tip, "book": slot.scope == QatScope::Book,
        })).collect::<Vec<_>>(),
    })
}
