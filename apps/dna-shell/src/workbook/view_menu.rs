//! The menu in the title bar: which view has the input, the views to switch to, the tools beside them, and
//! what the person can do about the views. A window with nothing to offer shows no menu.

use calc_skin::ViewId;
use calc_skin::nodes::{CommandNode, NodeKind};
use dna_kit::command_bar::{BarKind, command_bar_with};
use dna_kit::{Session, Slot, dock, session};
use leptos::prelude::*;
use std::rc::Rc;

use super::{arrangement, arranging, studio};

const MENU: &str = "views";
const TOOL: &str = "views.tool.";
const BESIDE: &str = "views.beside.";
const PANEL: &str = "views.panel.";

fn view_node(prefix: &str, session: Session, view: &ViewId) -> CommandNode {
    let command = session::show_command(session, view);
    CommandNode {
        args: command.args,
        ..CommandNode::toggle(&format!("{prefix}{}", view.0), &session.view_title(view), command.command.as_str())
    }
}

/// A view document's name is the person's or the workbook's, so its kind stands before it.
fn title(session: Session) -> String {
    let view = session.view();
    let title = session.view_title(&view);
    if session.view_document(&view).is_some() { format!("Custom · {title}") } else { title }
}

/// The groups of the menu, each after a separator.
fn groups(session: Session) -> Vec<Vec<CommandNode>> {
    let Some(now) = session.arrangement() else { return Vec::new() };
    let choices = arrangement::choices(session);
    let mut groups = Vec::new();
    if choices.len() > 1 {
        groups.push(choices.iter().map(|id| view_node("views.", session, id)).collect());
        let mut beside: Vec<_> = choices.iter()
            .filter(|id| session.staged(Slot::Stage).as_ref() != Some(*id))
            .map(|id| CommandNode {
                args: serde_json::json!({ "id": id.0 }),
                ..CommandNode::toggle(&format!("{BESIDE}{}", id.0), &session.view_title(id), session::OPEN_COMPANION)
            })
            .collect();
        if session.staged(Slot::Companion).is_some() {
            beside.push(CommandNode::separator("views.beside-end"));
            beside.push(CommandNode::button("views.close-beside", "Close", session::CLOSE_COMPANION));
        }
        // The one on the stage stays; the choice stands beside it.
        let stage = session.staged(Slot::Stage).map_or_else(|| "this view".into(), |id| session.view_title(&id));
        groups.push(vec![CommandNode::menu("views.beside", &format!("Open beside {stage}"), beside)]);
    }
    let docks = session.docks();
    let commands = session.command_descriptors();
    // A tool about the selected cell is named by what it does with that cell.
    let label = |dock: &dna_kit::DockSpec| match dock.panel.is_none() && !dock.movable {
        true => commands.iter().find(|command| command.id == dock.command)
            .map_or_else(|| dock.label.clone(), |command| command.label.clone()),
        false => dock.label.clone(),
    };
    let tools: Vec<_> = now.resolved.tools.iter()
        .filter_map(|command| docks.iter().find(|dock| dock.command == *command))
        .map(|dock| CommandNode::toggle(&format!("{TOOL}{}", dock.id), &label(dock), &dock.command))
        .collect();
    // A panel that stands beside any view. One that belongs to a work area, as the Selection Pane does, is on
    // that view's own bars.
    let panels = docks.iter()
        .filter(|dock| dock.panel.is_some() && dock.movable && session.offers_command(&dock.command))
        .map(|dock| CommandNode::toggle(&format!("{PANEL}{}", dock.id), &dock.label, &dock.command));
    let mut open: Vec<_> = tools.into_iter().chain(panels).collect();
    if !session.skin_pages().is_empty() {
        open.push(CommandNode::button("views.pages", "Workbook pages", studio::PAGES));
    }
    if !open.is_empty() {
        groups.push(open);
    }
    if now.can_amend() {
        let mut change = vec![
            CommandNode::button("views.look", "Colors and spacing…", studio::OPEN),
            CommandNode::button("views.new", "New Custom view…", studio::NEW_VIEW),
        ];
        if let Some(document) = session.document() {
            change.push(CommandNode::button("views.edit", "Edit this view…", studio::EDIT_VIEW));
            if document.source.chrome.ribbon.as_ref().and_then(dna_kit::ribbon::renewal).is_some() {
                change.push(CommandNode::button("views.renew-ribbon", "Take the new Excel ribbon…", studio::RENEW_RIBBON));
            }
        }
        change.push(CommandNode::button("views.arrange", "Manage views…", arranging::OPEN));
        groups.push(change);
    }
    groups
}

fn tree(session: Session) -> Option<CommandNode> {
    let mut entries = Vec::new();
    for (index, group) in groups(session).into_iter().enumerate() {
        if index > 0 {
            entries.push(CommandNode::separator(&format!("views.line-{index}")));
        }
        entries.extend(group);
    }
    (!entries.is_empty()).then(|| CommandNode::menu(MENU, &title(session), entries))
}

/// Which view has the input, which one stands beside the stage, and which tools are open.
fn marked(session: Session, node: &CommandNode) -> Option<bool> {
    if node.kind != NodeKind::Toggle {
        return None;
    }
    if let Some(id) = node.id.strip_prefix(TOOL).or_else(|| node.id.strip_prefix(PANEL)) {
        let docks = session.docks();
        let dock = docks.iter().find(|dock| dock.id == id)?;
        return match dock.panel {
            Some(panel) => Some((panel.visible)(session)),
            // A tool that keeps its own place does not say whether it is open.
            None => dock.movable.then(|| dock::placed(session, id).is_some()),
        };
    }
    if let Some(id) = node.id.strip_prefix(BESIDE) {
        return Some(session.staged(Slot::Companion).is_some_and(|view| view.0 == id));
    }
    Some(session.view().0 == node.id.strip_prefix("views.")?)
}

pub(super) fn probe(session: Session) -> serde_json::Value {
    let labels = |nodes: &[CommandNode]| nodes.iter().filter(|node| node.kind != NodeKind::Separator)
        .map(|node| serde_json::json!({ "id": node.id, "label": node.label, "on": marked(session, node) }))
        .collect::<Vec<_>>();
    tree(session).map_or(serde_json::Value::Null, |menu| serde_json::json!({
        "label": menu.label, "entries": labels(&menu.children),
    }))
}

pub(super) fn view(session: Session) -> impl IntoView {
    let tree = Memo::new(move |_| tree(session));
    view! {
        <div class="dna-view-menu" data-dnacalc="view-menu">
            {move || tree.get().map(|menu| command_bar_with(
                session, "view-menu".into(), BarKind::Menu, "Views".into(), vec![menu], Rc::new(move |node| marked(session, node)),
            ))}
        </div>
    }
}
