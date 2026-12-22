//! The chrome a view document names: its menus and toolbars, and which of the shell's own parts it keeps.
//!
//! There is one set of chrome in a window. It is that of the view with the focus.

use calc_skin::nodes::CommandNode;
use dna_kit::Session;
use dna_kit::command_bar::{BarKind, command_bar};
use leptos::prelude::*;

/// The parts of the band above the stage, in order. A view the window was built with has both.
pub(super) fn bridge(session: Session) -> Vec<String> {
    match session.document() {
        Some(document) => document.manifest.chrome.bridge.clone(),
        None => vec!["name-box".into(), "formula-bar".into()],
    }
}

pub(super) fn sheet_tabs(session: Session) -> bool {
    session.document().is_none_or(|document| document.manifest.chrome.sheet_tabs)
}

/// The menu bar, the quick access toolbar and the toolbars of a document, or nothing for any other view.
pub(super) fn bars(session: Session) -> impl IntoView {
    let shown = Memo::new(move |_| {
        let document = session.document()?;
        let chrome = &document.manifest.chrome;
        let mut bars: Vec<(String, Bar, String, Vec<CommandNode>)> = Vec::new();
        let id = &document.id().0;
        if !chrome.menus.is_empty() {
            bars.push((format!("{id}/menus"), Bar::Menu, "Menu bar".into(), chrome.menus.clone()));
        }
        if !chrome.qat.is_empty() {
            bars.push((format!("{id}/quick"), Bar::Tools, "Quick access".into(), chrome.qat.clone()));
        }
        bars.extend(chrome.toolbars.iter()
            .map(|bar| (format!("{id}/{}", bar.id), Bar::Tools, bar.label.clone(), bar.items.clone())));
        Some(bars)
    });
    move || shown.get().filter(|bars| !bars.is_empty()).map(|bars| view! {
        <div class="dna-book-bars" data-dnacalc="view-bars">
            {bars.into_iter().map(|(id, bar, label, nodes)| {
                command_bar(session, id, match bar { Bar::Menu => BarKind::Menu, Bar::Tools => BarKind::Toolbar }, label, nodes)
            }).collect_view()}
        </div>
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bar {
    Menu,
    Tools,
}
