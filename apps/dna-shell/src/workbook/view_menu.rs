//! The menu in the title bar: which view has the input, the views to switch to, a second view beside the
//! first, the panels, and what the person can do about the views. Each part stands under its heading. A window
//! with nothing to offer shows no menu.

use calc_skin::ViewId;
use calc_skin::nodes::{CommandNode, NodeKind, Unavailable};
use dna_kit::command_bar::{BarKind, command_bar_with};
use dna_kit::dialogs::customize_ribbon;
use dna_kit::{Session, Slot, dock, session};
use leptos::prelude::*;
use std::rc::Rc;

use super::{arrangement, arranging, studio};

const MENU: &str = "views";
const TOOL: &str = "views.tool.";
const BESIDE: &str = "views.beside.";
const PANEL: &str = "views.panel.";
/// The App of the workbook and the builder that makes it. One place, so that either is easy to move.
const WORKBOOKS_OWN: [&str; 2] = ["app", "forms"];

fn view_node(prefix: &str, session: Session, view: &ViewId) -> CommandNode {
    let command = session::show_command(session, view);
    CommandNode {
        args: command.args,
        ..CommandNode::toggle(&format!("{prefix}{}", view.0), &session.view_name(view), command.command.as_str())
    }
}

/// Every view is named the same way, whether it came with DNA Calc or is the person's own.
fn title(session: Session) -> String {
    session.view_name(&session.view())
}

/// The groups of the menu, each under its heading. A group without one stands after a line.
fn groups(session: Session) -> Vec<(&'static str, Vec<CommandNode>)> {
    let Some(now) = session.arrangement() else { return Vec::new() };
    let choices = arrangement::choices(session);
    let mut groups = Vec::new();
    if choices.len() > 1 {
        // A view makes sense with any workbook. An App belongs to the workbook that is open, as a sheet does,
        // so it stands under its own heading, with the builder that makes and changes it.
        let (apps, views): (Vec<&ViewId>, Vec<&ViewId>) = choices.iter().partition(|id| WORKBOOKS_OWN.contains(&id.0.as_str()));
        if !views.is_empty() {
            groups.push(("Views", views.into_iter().map(|id| view_node("views.", session, id)).collect()));
        }
        if !apps.is_empty() {
            groups.push(("Apps in this workbook", apps.into_iter().map(|id| view_node("views.", session, id)).collect()));
        }
        let mut beside: Vec<_> = choices.iter()
            .filter(|id| session.staged(Slot::Stage).as_ref() != Some(*id))
            .map(|id| CommandNode {
                args: serde_json::json!({ "id": id.0 }),
                ..CommandNode::toggle(&format!("{BESIDE}{}", id.0), &session.view_name(id), session::OPEN_COMPANION)
            })
            .collect();
        if session.staged(Slot::Companion).is_some() {
            beside.push(CommandNode::separator("views.beside-end"));
            beside.push(CommandNode::button("views.close-beside", "One view only", session::CLOSE_COMPANION));
        }
        // The first view stays; the choice stands beside it. The menu's own name can be either of the two, the
        // one with the input, so the entry names neither.
        groups.push(("", vec![CommandNode::menu("views.beside", "Side by side with", beside)]));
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
        .filter(|dock| !now.resolved.tools.contains(&dock.command))
        .map(|dock| CommandNode::toggle(&format!("{PANEL}{}", dock.id), &dock.label, &dock.command));
    let mut open: Vec<_> = tools.into_iter().chain(panels).collect();
    if !session.skin_pages().is_empty() {
        open.push(CommandNode::button("views.pages", "Workbook pages", studio::PAGES));
    }
    if !open.is_empty() {
        groups.push(("Panels", open));
    }
    if now.can_amend() {
        let view = session.view();
        let name = session.view_name(&view);
        let document = session.document();
        // A view that came with DNA Calc has no document of its own yet. The grid's ribbon can be changed and
        // copied all the same; for the others both ways are shown as not built.
        let later = |node: CommandNode| CommandNode {
            unavailable: Some(Unavailable { owner: "dc-1eqyi".into(), reason: format!("{name} cannot be changed yet") }),
            ..node
        };
        let grid = view.0 == calc_skin::Arrangement::CLASSIC;
        let itself = CommandNode::button("views.edit", &format!("Change {name} itself…"), match (&document, grid) {
            (None, true) => customize_ribbon::COMMAND,
            _ => studio::EDIT_VIEW,
        });
        let copy = CommandNode::button("views.copy", &format!("Make a new view that starts as {name}…"), studio::COPY_VIEW);
        let mut ways = match document.is_some() || grid || dna_kit::arrange::as_it_came(session, &view).is_some() {
            true => vec![itself, copy],
            false => vec![later(itself), later(copy)],
        };
        // The person's version of a view that came with DNA Calc goes, and the view is as it came.
        if dna_kit::arrange::is_customized(session, &view) {
            ways.push(CommandNode::button("views.undo", "Undo customization", arranging::UNDO));
        }
        // An App is changed in its builder, not as a view.
        let mut change = match WORKBOOKS_OWN.contains(&view.0.as_str()) {
            true => Vec::new(),
            false => vec![CommandNode::menu("views.customize", &format!("Customize {name}"), ways)],
        };
        if document.is_some_and(|document| document.source.chrome.ribbon.as_ref().and_then(dna_kit::ribbon::renewal).is_some()) {
            change.push(CommandNode::button("views.renew-ribbon", "Take the new Excel ribbon…", studio::RENEW_RIBBON));
        }
        change.extend([
            CommandNode::button("views.new", "New view…", studio::NEW_VIEW),
            CommandNode::button("views.look", "Colors and spacing…", studio::OPEN),
            CommandNode::button("views.arrange", "Manage views…", arranging::OPEN),
        ]);
        groups.push(("Customize", change));
    }
    groups
}

fn tree(session: Session) -> Option<CommandNode> {
    let mut entries = Vec::new();
    for (index, (heading, group)) in groups(session).into_iter().enumerate() {
        if !heading.is_empty() {
            entries.push(CommandNode::of(&format!("views.heading-{index}"), NodeKind::Separator, heading));
        } else if index > 0 {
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
