//! Classic's dialog boxes: one model, one frame, and one family per Excel dialog.

pub(crate) mod canvas;
mod controls;
mod file_prompt;
mod frame;
pub mod layout;
pub mod model;
pub mod piece;
mod prompt;
mod question;

pub use canvas::drawn;
pub use frame::open_with_target;
pub(crate) use frame::{allow, complete, focused, note, opening_takes};
pub use frame::{
    ACCEPT, CANCEL, Commit, Family, STANDARD_COLORS, Target, accept, change, close, close_left, commands, is_ready, key,
    mount, mount_docked, open, poll, press, probe, read, say, show, state, target,
};
pub(crate) use prompt::{addin_message, close_with_owner};
pub use prompt::{choose, mount_deletion, mount_prompts, sheet_use, sheet_uses};
pub use model::{Choice, Field, FieldId, Focus, KeyAction, Kind, Own, Picks, Spec, State, Tab, Value, caption};

use leptos::prelude::*;

/// The buttons that stay in the lower right corner of a dialog.
pub(crate) const CORNER: [&str; 2] = [controls::OK, controls::CLOSE];

/// A dialog's form at its first size, without what its families place themselves.
#[cfg(test)]
pub(crate) fn first_size(state: &State, placed: &layout::Layout) -> dna_forms::Form {
    controls::form(state, placed, &controls::Pieces::new(), &|_| true, true)
}

/// Opens a web page beside DNA Calc. Call it within the person's own press, because the browser stops a tab that opens by
/// itself.
pub(crate) fn open_page(address: &str) {
    if let Some(window) = leptos::web_sys::window() {
        let _ = window.open_with_url_and_target_and_features(address, "_blank", "noopener,noreferrer");
    }
}

/// Puts a dialog's left upper corner at a place of the window, in pixels.
fn put(dialog: &leptos::web_sys::HtmlDialogElement, x: f64, y: f64) {
    let style = leptos::web_sys::HtmlElement::style(dialog);
    for (name, value) in [("margin", "0".to_owned()), ("inset", format!("{y}px auto auto {x}px"))] {
        let _ = style.set_property(name, &value);
    }
}

/// Keeps a dialog's corner where it is while its size changes.
pub(crate) fn pin(element: NodeRef<leptos::html::Dialog>) {
    if let Some(dialog) = element.get_untracked() {
        let at = dialog.get_bounding_client_rect();
        put(&dialog, at.left(), at.top());
    }
}

/// The title of a dialog, which moves it.
pub(crate) fn heading(id: &'static str, element: NodeRef<leptos::html::Dialog>, title: impl Fn() -> String + Send + Sync + 'static) -> impl IntoView {
    use leptos::{ev::PointerEvent, wasm_bindgen::JsCast, web_sys::Element};
    // Where the mouse took the dialog, from its corner.
    let held = StoredValue::new(None::<(f64, f64)>);
    let take = move |event: PointerEvent| {
        let Some(dialog) = element.get_untracked().filter(|_| event.button() == 0) else { return };
        let at = dialog.get_bounding_client_rect();
        held.set_value(Some((f64::from(event.client_x()) - at.left(), f64::from(event.client_y()) - at.top())));
        if let Some(on) = event.current_target().and_then(|on| on.dyn_into::<Element>().ok()) {
            let _ = on.set_pointer_capture(event.pointer_id());
        }
    };
    let follow = move |event: PointerEvent| {
        let (Some((x, y)), Some(dialog)) = (held.get_value(), element.get_untracked()) else { return };
        let most = |side: Result<leptos::wasm_bindgen::JsValue, _>| side.ok().and_then(|side| side.as_f64()).unwrap_or(f64::MAX);
        let (wide, high) = (most(window().inner_width()), most(window().inner_height()));
        // Its title stays in reach.
        const REST: f64 = 48.;
        let width = dialog.get_bounding_client_rect().width();
        let x = (f64::from(event.client_x()) - x).min(wide - REST).max(REST - width);
        let y = (f64::from(event.client_y()) - y).min(high - REST).max(0.);
        put(&dialog, x, y);
    };
    view! {
        <h2 id=id class="dna-dialog-heading" on:mousedown=move |event| event.prevent_default() on:pointerdown=take on:pointermove=follow
            on:pointerup=move |_| held.set_value(None) on:pointercancel=move |_| held.set_value(None)>{title}</h2>
    }
}

/// The right edge, the lower edge and the corner of a window, which make it larger. `now`: how large its form is, in
/// points. `put` is told what the person makes of it, or `None` for a double click: its first size again. `take` runs
/// before that, for a window that stands in the middle and would move.
pub fn grips(now: impl Fn() -> (f64, f64) + Copy + 'static, take: impl Fn() + Copy + 'static, put: impl Fn(Option<(f64, f64)>) + Copy + 'static) -> impl IntoView {
    use crate::office_panes::POINTS;
    use leptos::{ev::PointerEvent, wasm_bindgen::JsCast, web_sys::Element};
    // Where the pointer took the edge, and how large the form was.
    let held = StoredValue::new(None::<((f64, f64), (f64, f64))>);
    let at = |event: &PointerEvent| (f64::from(event.client_x()), f64::from(event.client_y()));
    let edge = move |name: &'static str, across: bool, down: bool| {
        let hold = move |event: PointerEvent| {
            let Some(on) = event.current_target().and_then(|on| on.dyn_into::<Element>().ok()).filter(|_| event.button() == 0) else { return };
            event.prevent_default();
            event.stop_propagation();
            let _ = on.set_pointer_capture(event.pointer_id());
            take();
            held.set_value(Some((at(&event), now())));
        };
        let follow = move |event: PointerEvent| {
            let Some(((x, y), (wide, high))) = held.get_value() else { return };
            let (to_x, to_y) = at(&event);
            let by = |on: bool, by: f64| if on { by * POINTS } else { 0. };
            put(Some((wide + by(across, to_x - x), high + by(down, to_y - y))));
        };
        let leave = move |_: PointerEvent| held.set_value(None);
        view! {
            <div class=format!("dna-window-grip dna-window-grip-{name}") data-window-grip=name aria-hidden="true"
                on:mousedown=move |event| { event.prevent_default(); event.stop_propagation(); }
                on:pointerdown=hold on:pointermove=follow on:pointerup=leave on:pointercancel=leave
                on:dblclick=move |event| { event.stop_propagation(); put(None); }></div>
        }
    };
    (edge("right", true, false), edge("bottom", false, true), edge("corner", true, true))
}

/// The dialog, while it is open.
pub(crate) fn while_open(element: NodeRef<leptos::html::Dialog>) -> Box<dyn Fn() -> Option<leptos::web_sys::Element>> {
    Box::new(move || element.try_get_untracked().flatten().filter(|dialog| dialog.open()).map(Into::into))
}

/// Opens a mounted dialog beside the page's content, without taking the page from it.
pub(crate) fn show_docked(element: NodeRef<leptos::html::Dialog>) {
    Effect::new(move |_| {
        if let Some(dialog) = element.get()
            && !dialog.open()
        {
            dialog.show();
        }
    });
}

/// Open a mounted workbook dialog using native focus handling.
pub fn show_modal(element: NodeRef<leptos::html::Dialog>) {
    Effect::new(move |_| {
        if let Some(dialog) = element.get()
            && !dialog.open()
        {
            let _ = dialog.show_modal();
        }
    });
}
