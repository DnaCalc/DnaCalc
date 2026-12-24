//! The menu in the title bar: which view has the input, the views to switch to, a second view beside the
//! first, the panels, and what the person can do about the views. A line stands between the parts. A window
//! with nothing to offer shows no menu.

use calc_skin::ViewId;
use calc_skin::nodes::{CommandNode, NodeKind, Unavailable};
use dna_kit::command_bar::{BarKind, command_bar_with};
use dna_kit::dialogs::customize_ribbon;
use dna_kit::{Session, Slot, dock, session};
use leptos::prelude::*;
use std::rc::Rc;

use super::{arrangement, arranging, host_desktop, studio};

const MENU: &str = "views";
const TOOL: &str = "views.tool.";
const BESIDE: &str = "views.beside.";
const PANEL: &str = "views.panel.";
const PANELS: &str = "views.panels";
const FOLLOW: &str = "views.follow-desktop";
/// The App of the workbook and the builder that makes it. One place, so that either is easy to move.
const WORKBOOKS_OWN: [&str; 2] = ["app", "forms"];

/// The App page the open workbook holds, by the title its author gave it. `None` while the workbook has none.
fn workbooks_app(session: Session) -> Option<String> {
    let dna_kit::Live::Ready(answer) = session.view_part() else { return None };
    let page = answer.body.documents.iter().find(|page| page.sheet.is_none() && page.view.0 == calc_skin::Arrangement::APP)?;
    let title = page.body.get("title").and_then(serde_json::Value::as_str).map(str::trim).unwrap_or_default();
    Some(if title.is_empty() { session.view_name(&page.view) } else { title.to_owned() })
}

/// Every view is named the same way, whether it came with DNA Calc or is the person's own. The App is named
/// as its workbook names it.
fn name(session: Session, view: &ViewId) -> String {
    match view.0 == calc_skin::Arrangement::APP {
        true => workbooks_app(session).unwrap_or_else(|| session.view_name(view)),
        false => session.view_name(view),
    }
}

fn view_node(prefix: &str, session: Session, view: &ViewId) -> CommandNode {
    let command = session::show_command(session, view);
    CommandNode {
        args: command.args,
        ..CommandNode::toggle(&format!("{prefix}{}", view.0), &name(session, view), command.command.as_str())
    }
}

fn title(session: Session) -> String {
    name(session, &session.view())
}

/// The groups of the menu, with a line between them: the views, what belongs to the open workbook, what stands
/// beside a view, and what the person can change. The last two are short lists of their own.
fn groups(session: Session) -> Vec<Vec<CommandNode>> {
    let Some(now) = session.arrangement() else { return Vec::new() };
    let choices = arrangement::choices(session);
    let mut groups = Vec::new();
    let mut beside_it = Vec::new();
    if choices.len() > 1 {
        // A view makes sense with any workbook. An App belongs to the workbook that is open, as a sheet does,
        // so it stands apart, with the builder that makes and changes it. A workbook without an App shows
        // none, unless the window stands on it.
        let has_app = workbooks_app(session).is_some();
        let listed = |id: &&ViewId| id.0 != calc_skin::Arrangement::APP || has_app || session.view() == **id;
        let (apps, views): (Vec<&ViewId>, Vec<&ViewId>) = choices.iter().filter(listed).partition(|id| WORKBOOKS_OWN.contains(&id.0.as_str()));
        for group in [views, apps] {
            if !group.is_empty() {
                groups.push(group.into_iter().map(|id| view_node("views.", session, id)).collect());
            }
        }
        let mut beside: Vec<_> = choices.iter().filter(listed)
            .filter(|id| session.staged(Slot::Stage).as_ref() != Some(*id))
            .map(|id| CommandNode {
                args: serde_json::json!({ "id": id.0 }),
                ..CommandNode::toggle(&format!("{BESIDE}{}", id.0), &name(session, id), session::OPEN_COMPANION)
            })
            .collect();
        if session.staged(Slot::Companion).is_some() {
            beside.push(CommandNode::separator("views.beside-end"));
            beside.push(CommandNode::button("views.close-beside", "One view only", session::CLOSE_COMPANION));
        }
        // The first view stays; the choice stands beside it. The menu's own name can be either of the two, the
        // one with the input, so the entry names neither.
        beside_it.push(CommandNode::menu("views.beside", "Side by side with", beside));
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
        beside_it.push(CommandNode::menu(PANELS, "Panels", open));
    }
    if !beside_it.is_empty() {
        groups.push(beside_it);
    }
    if now.can_amend() {
        let view = session.view();
        let name = name(session, &view);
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
        // An App is changed in its builder, not as a view.
        let mut change = match (WORKBOOKS_OWN.contains(&view.0.as_str()), document.is_some() || grid || dna_kit::arrange::as_it_came(session, &view).is_some()) {
            (true, _) => Vec::new(),
            (false, true) => vec![itself, copy],
            (false, false) => vec![later(itself), later(copy)],
        };
        // The person's version of a view that came with DNA Calc goes, and the view is as it came.
        if dna_kit::arrange::is_customized(session, &view) {
            change.push(CommandNode::button("views.undo", "Undo customization", arranging::UNDO));
        }
        if document.is_some_and(|document| document.source.chrome.ribbon.as_ref().and_then(dna_kit::ribbon::renewal).is_some()) {
            change.push(CommandNode::button("views.renew-ribbon", "Take the new Excel ribbon…", studio::RENEW_RIBBON));
        }
        if !change.is_empty() {
            change.push(CommandNode::separator("views.customize-line"));
        }
        change.extend([
            CommandNode::button("views.new", "New view…", studio::NEW_VIEW),
            CommandNode::button("views.look", "Colors and spacing…", studio::OPEN),
        ]);
        if host_desktop::offers_look() {
            change.push(CommandNode::toggle(FOLLOW, "Use the desktop's colors", host_desktop::FOLLOW));
        }
        change.extend([
            CommandNode::button("views.arrange", "Manage views…", arranging::OPEN),
        ]);
        groups.push(vec![CommandNode::menu("views.customize", "Customize", change)]);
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
    if node.id == FOLLOW {
        return Some(host_desktop::follows(session));
    }
    if let Some(id) = node.id.strip_prefix(TOOL).or_else(|| node.id.strip_prefix(PANEL)) {
        let docks = session.docks();
        let dock = docks.iter().find(|dock| dock.id == id)?;
        return match dock.panel {
            // A panel that the person opens and moves is open where it has a place.
            Some(_) if dock.movable => Some(dock::placed(session, id).is_some()),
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
    fn labels(session: Session, nodes: &[CommandNode]) -> Vec<serde_json::Value> {
        nodes.iter().filter(|node| node.kind != NodeKind::Separator)
            .map(|node| serde_json::json!({
                "id": node.id, "label": node.label, "on": marked(session, node), "entries": labels(session, &node.children),
            }))
            .collect()
    }
    tree(session).map_or(serde_json::Value::Null, |menu| serde_json::json!({
        "label": menu.label, "entries": labels(session, &menu.children), "lines": menu.children.iter().filter(|node| node.kind == NodeKind::Separator).count(),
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
