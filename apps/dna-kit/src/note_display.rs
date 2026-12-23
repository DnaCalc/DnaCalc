//! Which notes stand open on the sheet. The window keeps the choice, as Excel does for Show All Notes.

use leptos::prelude::*;

#[derive(Clone, Copy, Default)]
pub struct NoteDisplay {
    /// Show All Notes is on.
    pub all: RwSignal<bool>,
}
