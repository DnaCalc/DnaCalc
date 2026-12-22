//! Classic opens the workbook's one draft on the surface the user can edit.

use calc_skin::grid::Key;
use dna_kit::Session;

pub(super) fn from_key(session: Session, at: Key) {
    if super::preferences::direct_editing(session).enabled() && cell_is_visible(session, at) {
        session.begin_edit(at, None);
    } else {
        session.begin_edit_on_formula_bar(at);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn cell_is_visible(_: Session, _: Key) -> bool {
    true
}

#[cfg(target_arch = "wasm32")]
fn cell_is_visible(session: Session, at: Key) -> bool {
    use leptos::prelude::*;

    let Some(grid) = session
        .mounted::<super::autofit::GridElement>()
        .0
        .get_untracked()
    else {
        return false;
    };
    let Ok(Some(cell)) = grid.query_selector(&format!(
        "[data-cell={:?}]",
        calc_skin::address::address(at.2, at.3)
    )) else {
        return false;
    };
    let cell = cell.get_bounding_client_rect();
    let viewport = grid.get_bounding_client_rect();
    cell.width() > 0.0
        && cell.height() > 0.0
        && cell.left() < viewport.right()
        && cell.right() > viewport.left()
        && cell.top() < viewport.bottom()
        && cell.bottom() > viewport.top()
}
