//! The person's Quick Access Toolbar in a window. The buttons, the digits after Alt and their tips all come from
//! [`slots`]. The person's list is kept with their saved views; the open workbook's own places are held for
//! that workbook while the window is open.

use std::collections::BTreeMap;

use dna_skin_runtime::qat::{self, Qat, QatPlacement, QatSlot};
use leptos::prelude::*;

use super::{Arranging, settings};
use crate::Session;
use crate::commands::{CommandId, Invocation};

/// The places each workbook brought, by the workbook.
#[derive(Clone, Copy, Default)]
struct BookPlaces(RwSignal<BTreeMap<String, Vec<QatPlacement>>>);

/// Moves when a provider's commands come or go.
#[derive(Clone, Copy, Default)]
pub(crate) struct Providers(pub(crate) RwSignal<u64>);

fn book(session: Session) -> Option<String> {
    let stamp = session.stamp()?;
    serde_json::to_string(&stamp.workbook).ok()
}

/// The person's toolbar: what they saved, or Save, Undo and Redo.
pub fn toolbar(session: Session) -> Qat {
    own(session).unwrap_or_default()
}

/// What the person saved of the toolbar, or nothing while it is as it came.
pub fn own(session: Session) -> Option<Qat> {
    let state = session.local::<Arranging>();
    state.settings.track();
    state.held.with_value(|held| held.as_ref().and_then(|held| held.settings.current()?.qat.clone()))
}

/// The open workbook's own places.
pub fn book_places(session: Session) -> Vec<QatPlacement> {
    let Some(book) = book(session) else { return Vec::new() };
    session.local::<BookPlaces>().0.with(|places| places.get(&book).cloned().unwrap_or_default())
}

/// What the window shows now, in order, each command with its digit.
pub fn slots(session: Session) -> Vec<QatSlot> {
    // Every built-in view has the one toolbar. A view document draws its own.
    if session.document().is_some() {
        return Vec::new();
    }
    session.local::<Providers>().0.track();
    toolbar(session).shown(&book_places(session), &|command| session.command_known(&CommandId::from(command)))
}

/// What the digit after Alt runs.
pub fn at_tip(session: Session, digit: &str) -> Option<Invocation> {
    let slots = untrack(|| slots(session));
    let slot = qat::at_tip(&slots, digit)?;
    Some(Invocation { command: CommandId::from(slot.placement.command.as_str()), args: slot.placement.args.clone() })
}

/// Changes the person's toolbar and saves it with their views. A change that leaves a list that cannot be drawn
/// is refused and nothing is saved.
pub fn change(session: Session, change: impl FnOnce(&mut Qat) -> Result<(), String>) -> Result<(), String> {
    let mut next = untrack(|| toolbar(session));
    change(&mut next)?;
    if let Some(fault) = next.faults().into_iter().next() {
        return Err(fault);
    }
    settings(session, |settings| settings.change(|workspace| workspace.qat = Some(next)))
}

/// Puts the ordinary toolbar back.
pub fn reset(session: Session) -> Result<(), String> {
    settings(session, |settings| settings.change(|workspace| workspace.qat = None))
}

/// Changes the open workbook's own places. They go when another workbook is opened and are there again when
/// this one comes back in the same window.
pub fn change_book(session: Session, change: impl FnOnce(&mut Vec<QatPlacement>)) -> Result<(), String> {
    let book = untrack(|| book(session)).ok_or("Open a workbook first")?;
    let mut next = untrack(|| book_places(session));
    change(&mut next);
    if let Some(fault) = qat::faults(&next, "book").into_iter().next() {
        return Err(fault);
    }
    session.local::<BookPlaces>().0.update(|places| drop(places.insert(book, next)));
    Ok(())
}
