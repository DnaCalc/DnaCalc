//! The shortcut menu that a macro opens with `CommandBar.ShowPopup`.

use super::{Menus, close, panel, run};
use crate::worksheet_menu::{Row, focus_first, step_focus};
use crate::{Session, addin_ribbon};
use leptos::leptos_dom::helpers::window_event_listener;
use leptos::{ev, prelude::*, wasm_bindgen::JsCast, web_sys::Element};

const COMPONENT: &str = "command-bar-popup";
const SELECTOR: &str = "[data-dnacalc='command-bar-popup']";
const OFFICE: Menus = &[addin_ribbon::POPUP];

#[derive(Clone, Copy, PartialEq)]
struct Open {
    /// The opening's number: a later one of the same menu is another.
    opening: u64,
    x: i32,
    y: i32,
}

/// Shows the menu that a macro opened, at the place it asks for or else at the pointer. `back` gives the keys back.
pub fn popup(session: Session, back: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    // Where the pointer last was pressed, for a menu without a place.
    let pointer = StoredValue::new((0, 0));
    let seen = window_event_listener(ev::contextmenu, move |event| pointer.set_value((event.client_x(), event.client_y())));
    // The opening that the person has done with. The workbook hears of it a moment later.
    let done = RwSignal::new(None::<u64>);
    let wanted = Memo::new(move |_| addin_ribbon::popup(session));
    let open = Memo::new(move |was: Option<&Option<Open>>| {
        let (opening, at) = wanted.get().filter(|(opening, _)| done.get() != Some(*opening))?;
        if let Some(was) = was.copied().flatten().filter(|was| was.opening == opening) {
            return Some(was);
        }
        let window = window();
        let origin = |value: Result<leptos::wasm_bindgen::JsValue, _>| value.ok().and_then(|value| value.as_f64()).unwrap_or_default();
        let here = pointer.get_value();
        let place = |at: Option<f64>, origin: f64, here: i32| at.map_or(here, |at| (at - origin).max(0.0) as i32);
        Some(Open {
            opening,
            x: place(at.0, origin(window.screen_x().map(Into::into)), here.0),
            y: place(at.1, origin(window.screen_y().map(Into::into)), here.1),
        })
    });
    let dismiss = move || {
        if let Some(open) = open.get_untracked() {
            done.set(Some(open.opening));
            addin_ribbon::menus_open(session, OFFICE);
        }
    };
    let pressed = window_event_listener(ev::pointerdown, move |event| {
        pointer.set_value((event.client_x(), event.client_y()));
        let inside = event.target().and_then(|target| target.dyn_into::<Element>().ok())
            .is_some_and(|element| element.closest(&format!("{SELECTOR}, [data-addin-menu]")).ok().flatten().is_some());
        if !inside {
            dismiss();
        }
    });
    on_cleanup(move || {
        seen.remove();
        pressed.remove();
    });
    Effect::new(move |_| {
        if let Some(now) = open.get() {
            focus_first(SELECTOR.to_owned(), move || open.try_get_untracked().flatten() == Some(now));
        }
    });
    let keys = move |event: ev::KeyboardEvent| {
        if event.key() != "Escape" {
            return step_focus(COMPONENT, &event);
        }
        event.prevent_default();
        event.stop_propagation();
        if !close(session, COMPONENT) {
            dismiss();
            back();
        }
    };
    move || open.get().map(|now| {
        let menu = panel(
            session, OFFICE, COMPONENT, "Shortcut menu", (now.x, now.y), Vec::<Row>::new,
            // A press ends the opening by itself.
            move |command| if run(session, OFFICE, command) {
                done.set(Some(now.opening));
                back();
            },
            |_| None, |_| {},
        );
        view! { <div on:keydown=keys>{menu}</div> }
    })
}
