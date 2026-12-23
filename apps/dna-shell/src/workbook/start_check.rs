//! The check of what each view asks of this window, run once when the window starts.
//!
//! A view that declares its stage (Classic, a composition a crate registered) is checked against what this
//! window really has installed: its blocks, its ribbon's commands, the commands it contributes, the shell's
//! own controls and its panel. The tests run the same check; this is the one a packaged window runs, where
//! the set of installed views and extensions can differ from the tests'. A fault is written to the console
//! and shown in the probe. It stops nothing: the view opens with what it has.

use calc_skin::ViewId;
use dna_kit::{Registry, Session};
use leptos::prelude::*;

/// The views the window registered, and what the check found in those that declare a stage. `found` is
/// `None` until it has run.
#[derive(Clone, Copy, Default)]
struct Check {
    views: StoredValue<Vec<ViewId>>,
    found: RwSignal<Option<(Vec<String>, Vec<String>)>>,
}

/// A page runs the check after its first frame, so that drawing does not wait for it. A test has no frame and
/// pays for the check only when it asks for the result.
pub(super) fn install(registry: &Registry, session: Session) {
    session.local::<Check>().views.set_value(registry.views().iter().map(|spec| spec.id.clone()).collect());
    #[cfg(target_arch = "wasm32")]
    leptos::leptos_dom::helpers::request_animation_frame(move || {
        run(session);
    });
}

fn run(session: Session) -> (Vec<String>, Vec<String>) {
    let check = session.local::<Check>();
    if let Some(found) = check.found.get_untracked() {
        return found;
    }
    // A view that declares no stage has nothing to check yet: its own code places what it shows.
    let declared: Vec<ViewId> =
        check.views.get_value().into_iter().filter(|view| !session.layout_of(view).stage.is_empty()).collect();
    let faults: Vec<String> =
        session.compositions_faults(&declared).iter().map(|(view, fault)| format!("{} · {fault}", view.0)).collect();
    for fault in &faults {
        leptos::logging::error!("DNA Calc: a view asks for what this window does not have: {fault}");
    }
    let found = (declared.into_iter().map(|view| view.0).collect(), faults);
    check.found.set(Some(found.clone()));
    found
}

/// What the check found. In a page this is `null` until the first frame has passed.
pub(super) fn probe(session: Session) -> serde_json::Value {
    #[cfg(not(target_arch = "wasm32"))]
    run(session);
    match session.local::<Check>().found.get_untracked() {
        Some((views, faults)) => serde_json::json!({ "views": views, "faults": faults }),
        None => serde_json::Value::Null,
    }
}
