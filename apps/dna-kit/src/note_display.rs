//! Show All Notes: the window keeps the choice. A single note that stands open is in the workbook.

use leptos::prelude::*;

#[derive(Clone, Copy, Default)]
pub struct NoteDisplay {
    /// Show All Notes is on.
    pub all: RwSignal<bool>,
}
