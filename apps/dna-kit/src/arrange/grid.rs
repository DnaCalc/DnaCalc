//! The Grid is one view with two looks: the ribbon, or the menus and toolbars that Excel had before it. Each look
//! is a view document of its own underneath. The person sees one entry and a switch.

use dna_skin_runtime::workspace::{grid_look, is_grid};

use super::*;
use crate::Slot;
use crate::session::ViewCause;

/// The switch: menus and toolbars in place of the ribbon.
pub const MENUS: &str = "view.grid-menus";

/// The window offers both looks, so a list of views names the Grid once.
pub fn both(session: Session) -> bool {
    session.arrangement().is_some_and(|now| now.both_looks())
}

/// The look the Grid has now, or has when the person goes to it.
pub fn look(session: Session) -> ViewId {
    let shown = [Some(session.view()), session.staged(Slot::Stage), session.staged(Slot::Companion)];
    shown.into_iter().flatten().find(is_grid)
        .unwrap_or_else(|| grid_look(session.arrangement().is_some_and(|now| now.menus && now.both_looks())))
}

/// Gives the Grid the other look, and keeps that with the person's saved views for the next window.
pub fn switch(session: Session) -> Result<(), String> {
    let shown = untrack(|| session.view());
    if !untrack(|| both(session)) || !is_grid(&shown) {
        return Err("Show the Grid first.".into());
    }
    let menus = shown == grid_look(false);
    session.request_view(grid_look(menus), ViewCause::Person)?;
    // A window that an installation holds, or one that tries views on, changes its look for now only.
    if amend_ready(session).is_ok() {
        settings(session, |settings| settings.change(|workspace| workspace.menus = Some(menus)))?;
    }
    Ok(())
}
