//! Classic opens the workbook's one draft on the surface the user can edit.

use calc_skin::{
    Refusal, Selection, SourceRef,
    grid::{Key, Sheet},
    query,
};
use dna_kit::{InputMode, Session};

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
        .local::<super::autofit::GridElement>()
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

pub(super) fn select_precedents(session: Session, at: Key) -> Result<(), String> {
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    let view = session.view();
    let sheet = Sheet(at.0, at.1);
    session.ask_once(query::Formula { at }, move |result| {
        if session.view() != view
            || session.mode() != InputMode::Ready
            || session.active() != Some(at)
            || !session
                .stamp()
                .is_some_and(|now| (now.workbook, now.model) == (stamp.workbook, stamp.model))
        {
            return;
        }
        let areas = match result {
            Ok(answer)
                if (answer.stamp.workbook, answer.stamp.model) == (stamp.workbook, stamp.model) =>
            {
                answer.body.precedents
            }
            Ok(_) => return,
            Err(reason) => {
                session.refuse(reason);
                return;
            }
        };
        let Some(first) = areas.first() else {
            return;
        };
        if areas.iter().any(|area| Sheet(area.0.0, area.0.1) != sheet) {
            session.refuse(Refusal::NotModelled {
                owner: "dc-s2xup".into(),
                what: "Selecting direct precedents on another worksheet".into(),
            });
            return;
        }
        session.select(Selection {
            seq: 0,
            active: Some(first.0),
            target: SourceRef::Cells { sheet, areas },
            grouped: Vec::new(),
            item: None,
        });
    });
    Ok(())
}
