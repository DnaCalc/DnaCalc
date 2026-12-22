//! Every way a composed view can stop being one declaration. Each line the `views` check must report is
//! named in `arch::tests::a_composed_view_is_one_declaration`.

use dna_kit::{Composition, MountedView, Registry, Session, View, ViewSpec};
use leptos::prelude::*;

mod renderer;

pub const COMPOSITION: Composition = Composition { id: "wrong", ..dna_grid::LEDGER };

// A helper of its own.
fn tints(session: Session) -> bool {
    session.view_setting("wrong", "tints").is_some()
}

// A renderer of its own, with an element of its own.
struct Wrong;

impl View for Wrong {
    fn spec(&self) -> ViewSpec {
        ViewSpec { id: calc_skin::ViewId("wrong".into()), title: "Wrong".into(), profile: "p".into() }
    }
    fn mount(&self, session: Session) -> MountedView {
        let document = web_sys::window().and_then(|window| window.document());
        MountedView::exact(view! { <button on:click=move |_| drop(tints(session))>"Hidden"</button> })
    }
}

// A direct host call.
static HOST: fn() = || drop(calc_host::HostSession::open);

pub fn install(registry: &mut Registry) {
    registry.view(Wrong);
    registry.compose(COMPOSITION);
}
