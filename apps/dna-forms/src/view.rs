//! The page's side of a form.

use crate::{Event, Form};
use dna_skin_runtime::commands::KeyInput;
use leptos::prelude::*;
use std::sync::Arc;

/// Moves the focus in a form that is on the page.
#[derive(Clone, Copy, Debug)]
pub struct Handle {
    wanted: RwSignal<Option<Move>>,
    focused: RwSignal<Option<String>>,
}

#[derive(Clone, Debug, PartialEq)]
enum Move {
    To(String),
    Beside(Option<String>, bool),
}

impl Default for Handle {
    fn default() -> Self {
        Self { wanted: RwSignal::new(None), focused: RwSignal::new(None) }
    }
}

impl Handle {
    /// Give a control the focus.
    pub fn focus(self, id: &str) {
        self.wanted.set(Some(Move::To(id.into())));
    }

    /// Give the focus to the next control after `id`, or the one before it, as the Tab key does.
    /// Without an `id` this is the form's first control, or its last.
    pub fn focus_beside(self, id: Option<&str>, forwards: bool) {
        self.wanted.set(Some(Move::Beside(id.map(Into::into), forwards)));
    }

    /// The control with the focus.
    pub fn focused(self) -> Signal<Option<String>> {
        self.focused.into()
    }
}

/// A form on the page. `on_key` is asked first about each key that is pressed in it, with the control that has
/// the focus, and gives whether it took the key. `hole` draws what stands in a [`crate::Kind::Hole`].
#[component]
pub fn FormView(
    #[prop(into)] form: Signal<Form>,
    #[prop(optional)] handle: Handle,
    on_event: Callback<Event>,
    #[prop(optional, into)] on_key: Option<Callback<(KeyInput, Option<String>), bool>>,
    #[prop(optional, into)] hole: Option<Hole>,
) -> impl IntoView {
    let _ = (form, handle, on_event, on_key, hole);
}

pub type Hole = Arc<dyn Fn(&str) -> AnyView + Send + Sync>;
