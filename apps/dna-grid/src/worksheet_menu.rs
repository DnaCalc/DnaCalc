//! The command buttons and focus shared by worksheet drop menus.

use dna_kit::Session;
use leptos::prelude::*;

pub(super) use dna_kit::worksheet_menu::{focus_item, focus_item_in, panel_with_handler};

pub(super) fn focus_grid(session: Session) {
    if let Some(grid) = session.mounted::<super::autofit::GridElement>().0.try_get_untracked().flatten() {
        let _ = grid.focus();
    }
}

pub(super) fn panel(
    session: Session,
    component: &'static str,
    title: &'static str,
    x: i32,
    y: i32,
    choices: impl IntoIterator<Item = (&'static str, &'static str)>,
) -> impl IntoView {
    panel_with_handler(component, title, x, y, choices, move |command| {
        let _ = session.command(command);
    })
}
