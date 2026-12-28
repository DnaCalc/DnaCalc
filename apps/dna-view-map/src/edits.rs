//! How the Model map changes the workbook: the kit's batches of ordinary cells and names, and what waits for the clock.

use super::*;
use crate::studio::Studio;
pub(super) use dna_kit::changes::{after, back_to, enter, literal, on_new_sheet, submit, told};

pub(super) fn settings(session: Session) -> Option<calc_skin::IterationChoice> {
    session.summary().and_then(|summary| summary.iteration)
}

/// Runs a step that needs the clock that the change before it added.
pub(super) fn later(session: Session, state: Studio, step: impl FnOnce() -> Result<(), String> + 'static) {
    let reading = state.reading;
    // The picture follows its cells a moment after the change is in.
    after(session, move || {
        reading.try_get().flatten().and_then(|reading| reading.picture.try_get()).flatten().is_some_and(|picture| picture.clock.is_some())
    }, step);
}
