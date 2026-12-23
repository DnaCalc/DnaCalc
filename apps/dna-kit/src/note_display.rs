//! Show All Notes and Show Comments: the window keeps the choices. A single note that stands open is in the workbook.

use leptos::prelude::*;

#[derive(Clone, Copy, Default)]
pub struct NoteDisplay {
    /// Show All Notes is on.
    pub all: RwSignal<bool>,
    /// The view that shows the Comments pane.
    pub comments: RwSignal<Option<calc_skin::ViewId>>,
    /// The view that shows the Navigation pane.
    pub navigation: RwSignal<Option<calc_skin::ViewId>>,
}

impl NoteDisplay {
    pub fn comments_beside(&self, view: &calc_skin::ViewId) -> bool {
        self.comments.with(|owner| owner.as_ref() == Some(view))
    }

    pub fn navigation_beside(&self, view: &calc_skin::ViewId) -> bool {
        self.navigation.with(|owner| owner.as_ref() == Some(view))
    }
}

/// The view that shows Watch Window.
#[derive(Clone, Copy, Default)]
pub struct WatchDisplay {
    pub owner: RwSignal<Option<calc_skin::ViewId>>,
}

impl WatchDisplay {
    pub fn beside(&self, view: &calc_skin::ViewId) -> bool {
        self.owner.with(|owner| owner.as_ref() == Some(view))
    }
}
