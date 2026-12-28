//! The chrome a view document names: its menus and toolbars, and which of the shell's own parts it keeps.
//!
//! There is one set of chrome in a window. It is that of the view with the focus.

use calc_skin::ViewId;
use calc_skin::nodes::CommandNode;
use dna_kit::command_bar::{BarKind, command_bar, command_bar_with, ribbon};
use dna_kit::commands::Args;
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use serde_json::json;
use std::collections::BTreeSet;
use std::rc::Rc;

use super::strip;

/// Shows or hides one bar of the view: a toolbar by its ID, or one of those below.
pub(super) const TOGGLE_BAR: &str = "shell.toggle-bar";
const FORMULA_BAR: &str = "formula-bar";
const STATUS_BAR: &str = "status-bar";
const RIBBON: &str = "ribbon";

/// The bars a person hid, by view. They are back in a new window.
#[derive(Clone, Copy, Default)]
struct Hidden(RwSignal<BTreeSet<(ViewId, String)>>);

/// Whether the view with the keys shows this bar, or `None` when it has no such bar.
pub fn bar_shown(session: Session, bar: &str) -> Option<bool> {
    let document = session.document()?;
    let chrome = &document.manifest.chrome;
    let has = match bar {
        STATUS_BAR => return (!chrome.status.is_empty()).then(|| strip::layout(session, document.id()).is_some()),
        FORMULA_BAR => !chrome.bridge.is_empty(),
        RIBBON => chrome.ribbon.is_some(),
        toolbar => chrome.toolbars.iter().any(|own| own.id == toolbar),
    };
    has.then(|| !session.local::<Hidden>().0.with(|hidden| hidden.contains(&(document.id().clone(), bar.to_owned()))))
}

fn toggle_bar(session: Session, bar: &str) -> Result<(), String> {
    let view = untrack(|| session.view());
    let shown = untrack(|| bar_shown(session, bar)).ok_or_else(|| format!("This view has no bar {bar}"))?;
    if bar == STATUS_BAR {
        return strip::set_hidden(session, &view, shown);
    }
    session.local::<Hidden>().0.update(|hidden| {
        let key = (view, bar.to_owned());
        if !hidden.remove(&key) {
            hidden.insert(key);
        }
    });
    Ok(())
}

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global(TOGGLE_BAR, "Show or hide a bar of this view", &[], move |invocation| {
            toggle_bar(session, invocation.args.as_str().unwrap_or_default())
        })
        .args(Args::Schema(json!({ "type": "string" }))),
    ]
}

/// Everything is typed in the work area itself.
fn own_entry(session: Session) -> bool {
    session.layout().own_entry || session.local::<dna_kit::view::OwnEntry>().0.get()
}

/// The parts of the band above the stage, in order. A view the window was built with has both, unless
/// everything is typed in its own work area.
pub(super) fn bridge(session: Session) -> Vec<String> {
    match session.document() {
        Some(_) if bar_shown(session, FORMULA_BAR) == Some(false) => Vec::new(),
        Some(document) => document.manifest.chrome.bridge.clone(),
        None if own_entry(session) => Vec::new(),
        None => vec!["name-box".into(), "formula-bar".into()],
    }
}

/// Whether the sheet tabs are drawn. Over a view that shows no sheet they would only move a selection nobody sees.
pub(super) fn sheet_tabs(session: Session) -> bool {
    session.document().map_or_else(|| !own_entry(session), |document| document.manifest.chrome.sheet_tabs)
}

/// A place that shows or hides a bar is marked while the bar is there.
fn marked(session: Session, node: &CommandNode) -> Option<bool> {
    if node.command.as_deref() != Some(TOGGLE_BAR) {
        return None;
    }
    bar_shown(session, node.args.as_str()?)
}

/// The menu bar, the ribbon, the quick access toolbar and the toolbars of a document, or nothing for any other
/// view. The ribbon folds and unfolds with the shell's own Deck, and shows its key tips over the bars.
pub(super) fn bars<T: IntoView + 'static>(session: Session, folded: RwSignal<bool>, tips: impl Fn() -> T + Copy + Send + 'static) -> impl IntoView {
    let menus = Memo::new(move |_| {
        let document = session.document()?;
        let menus = &document.manifest.chrome.menus;
        (!menus.is_empty()).then(|| (format!("{}/menus", document.id().0), menus.clone()))
    });
    let tabs = Memo::new(move |_| {
        let document = session.document()?;
        let own = document.manifest.chrome.ribbon.as_ref().filter(|_| bar_shown(session, RIBBON) == Some(true))?;
        Some((format!("{}/ribbon", document.id().0), own.tabs.clone()))
    });
    // A bar that is hidden or shown again leaves the others as they are.
    let toolbars = Memo::new(move |_| {
        let Some(document) = session.document() else { return Vec::new() };
        let chrome = &document.manifest.chrome;
        let id = &document.id().0;
        let quick = (!chrome.qat.is_empty()).then(|| Toolbar {
            id: format!("{id}/quick"), label: "Quick access".into(), items: chrome.qat.clone(),
        });
        quick.into_iter()
            .chain(chrome.toolbars.iter().filter(|bar| bar_shown(session, &bar.id) == Some(true)).map(|bar| Toolbar {
                id: format!("{id}/{}", bar.id), label: bar.label.clone(), items: bar.items.clone(),
            }))
            .collect()
    });
    let any = Memo::new(move |_| menus.with(Option::is_some) || tabs.with(Option::is_some) || toolbars.with(|bars| !bars.is_empty()));
    move || any.get().then(|| view! {
        <div class="dna-book-bars" data-dnacalc="view-bars">
            {move || menus.get().map(|(id, menus)| command_bar_with(
                session, id, BarKind::ViewMenu, "Menu bar".into(), menus, Rc::new(move |node| marked(session, node)),
            ))}
            {move || tabs.get().map(|(id, tabs)| ribbon(session, id, tabs, folded.into(), Callback::new(move |()| folded.set(false))))}
            <For each=move || toolbars.get() key=Toolbar::key children=move |bar| {
                command_bar(session, bar.id, BarKind::Toolbar, bar.label, bar.items)
            }/>
            {tips()}
        </div>
    })
}

#[derive(Clone, PartialEq)]
struct Toolbar {
    id: String,
    label: String,
    items: Vec<CommandNode>,
}

impl Toolbar {
    fn key(&self) -> String {
        serde_json::json!([self.id, self.label, self.items]).to_string()
    }
}
