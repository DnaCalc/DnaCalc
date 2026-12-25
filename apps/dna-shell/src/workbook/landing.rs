//! Where the keys go when another view takes the stage.
//!
//! The browser drops the focus with the view that leaves. Without a place to go it stays on the page itself: Tab begins
//! again at the top, a screen reader loses its place, and the Notebook and the Board hear no keys until a person clicks.
//! So a view that comes on stage gets the focus, unless a person is already somewhere else: the field of a page they
//! last worked in, else the view's own keyboard surface.

use calc_skin::ViewId;
use dna_kit::{Session, Slot};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, FocusOptions, HtmlElement};
use std::collections::BTreeMap;

use super::sheet_tabs::StageNode;

/// The page part whose field had the keys last, for each view.
#[derive(Clone, Copy, Default)]
struct Parts(StoredValue<BTreeMap<ViewId, String>>);

const FIELDS: &str = "input, select, textarea";

/// The keyboard surface of a view, the first that is there.
const SURFACES: [&str; 4] =
    ["[data-dnacalc=grid][contenteditable=true]", "[data-dnacalc=notebook]", "[data-dnacalc=model-map]", "[data-dnacalc=board]"];

/// Notes the field of a page that gets the keys in the view of a slot.
pub(super) fn note(session: Session, slot: Slot, event: &leptos::ev::FocusEvent) {
    let Some(field) = event.target().and_then(|target| target.dyn_into::<Element>().ok()) else { return };
    let part = field.matches(FIELDS).unwrap_or(false)
        .then(|| field.closest("[data-page-part]").ok().flatten())
        .flatten()
        .and_then(|part| part.get_attribute("data-page-part"));
    if let (Some(part), Some(view)) = (part, untrack(|| session.staged(slot))) {
        session.local::<Parts>().0.update_value(|parts| { parts.insert(view, part); });
    }
}

/// Follows the view that has the input. A grid that comes after a page shows the cell of the field a person was in.
pub(super) fn follow(session: Session) {
    Effect::new(move |was: Option<ViewId>| {
        let view = session.view();
        if let Some(was) = was.filter(|was| *was != view) {
            untrack(|| {
                if let Some(at) = dna_kit::page::field_cell(session, &was)
                    && session.layout().places("grid")
                    && session.summary().is_some_and(|book| book.sheets.iter().any(|entry| {
                        entry.visible && (entry.sheet.0, entry.sheet.1) == (at.0, at.1)
                    }))
                {
                    session.select_cell(at);
                }
            });
            land(session, view.clone(), 120);
        }
        view
    });
}

/// Gives the view the keys once it is drawn, when nothing else has them. `frames`: how long to wait for it.
fn land(session: Session, view: ViewId, frames: u32) {
    request_animation_frame(move || {
        if untrack(|| session.view()) != view {
            return;
        }
        let page = document();
        let free = || page.active_element().is_none_or(|now| now.tag_name() == "BODY");
        if !free() || !page.has_focus().unwrap_or(false) {
            return;
        }
        let slot = match untrack(|| session.focused_slot()) { Slot::Stage => "stage", Slot::Companion => "companion" };
        let own = page.query_selector(&format!(".dna-book-mount[data-slot={slot}]")).ok().flatten();
        let part = session.local::<Parts>().0.with_value(|parts| parts.get(&view).cloned());
        if let Some(own) = &own {
            let field = part.and_then(|id| {
                let parts = own.query_selector_all("[data-page-part]").ok()?;
                (0..parts.length()).filter_map(|at| parts.item(at)?.dyn_into::<Element>().ok())
                    .find(|part| part.get_attribute("data-page-part").as_deref() == Some(id.as_str()))?
                    .query_selector(FIELDS).ok().flatten()
            });
            // A field that is still being read takes no focus: then the next frame tries again.
            let target = field.or_else(|| SURFACES.iter().find_map(|surface| own.query_selector(surface).ok().flatten()));
            if let Some(target) = target.and_then(|target| target.dyn_into::<HtmlElement>().ok()) {
                let options = FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = target.focus_with_options(&options);
            }
        }
        if !free() {
            return;
        }
        if frames > 0 {
            land(session, view, frames - 1);
        } else if let Some(stage) = session.local::<StageNode>().0.get_untracked() {
            let _ = stage.focus();
        }
    });
}
