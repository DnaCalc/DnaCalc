//! A page over the whole window, as Excel's File page: what can be chosen at the left, and at the right what belongs to
//! it. Both are forms, and the arrow keys and Tab go through the buttons of the two as if they were one. Esc leaves.
use dna_forms::{Event, Form, FormView, Handle, Kind};
use dna_kit::pane_form::{self, KeyInput};
use dna_kit::{Focus, Session};
use leptos::prelude::*;

/// What the page shows and does.
pub(super) struct FullPage<L, R, E, K> {
    /// For screen readers.
    pub name: &'static str,
    /// The forms for the room there is, in points.
    pub left: L,
    pub right: R,
    pub pressed: E,
    /// A key that is not one for moving. Whether it did something.
    pub letter: K,
    /// The button that has the keys at first.
    pub first: Callback<(), String>,
    pub leave: Callback<()>,
}

/// The inside of the page's dialog.
pub(super) fn inside<L, R, E, K>(session: Session, page: FullPage<L, R, E, K>) -> impl IntoView
where
    L: Fn((f64, f64)) -> Form + Send + Sync + 'static,
    R: Fn((f64, f64)) -> Form + Send + Sync + 'static,
    E: Fn(String) + Send + Sync + 'static,
    K: Fn(&str) -> bool + Send + Sync + 'static,
{
    let FullPage { name, left: left_form, right: right_form, pressed, letter, first, leave } = page;
    let ready = pane_form::ready();
    let (nav, section) = (NodeRef::<leptos::html::Nav>::new(), NodeRef::<leptos::html::Section>::new());
    let (nav_size, section_size) = (pane_form::watched(nav), pane_form::watched(section));
    let left_form = Memo::new(move |_| left_form(nav_size.get()));
    let right_form = Memo::new(move |_| right_form(section_size.get()));
    let (left, right) = (Handle::default(), Handle::default());
    let step = move |from: Option<&str>, key: &str| {
        let buttons = |form: Memo<Form>| form.with_untracked(|form| {
            let usable = form.controls.iter().filter(|control| control.enabled && !matches!(control.kind, Kind::Label { .. }));
            usable.map(|control| control.id.clone()).collect::<Vec<_>>()
        });
        let first = buttons(left_form);
        let all: Vec<String> = first.iter().cloned().chain(buttons(right_form)).collect();
        let at = from.and_then(|from| all.iter().position(|id| id == from));
        let last = all.len().saturating_sub(1);
        let to = match (key, at) {
            ("Home", _) | (_, None) => 0,
            ("End", _) => last,
            ("ArrowDown", Some(at)) => if at == last { 0 } else { at + 1 },
            (_, Some(at)) => at.checked_sub(1).unwrap_or(last),
        };
        if let Some(id) = all.get(to) {
            if to < first.len() { left.focus(id) } else { right.focus(id) }
        }
    };
    let on_key = Callback::new(move |(key, from): (KeyInput, Option<String>)| {
        if key.composing {
            return false;
        }
        let function = key.key.len() > 1 && key.key.starts_with('F');
        if key.ctrl || key.alt || key.meta || function {
            return session.key_in_component(&key, Focus::Dialog, None);
        }
        match key.key.as_str() {
            "Escape" => leave.run(()),
            "Tab" => step(from.as_deref(), if key.shift { "ArrowUp" } else { "ArrowDown" }),
            to @ ("ArrowDown" | "ArrowUp" | "Home" | "End") => step(from.as_deref(), to),
            other => return letter(other),
        }
        true
    });
    let on_event = Callback::new(move |event: Event| {
        if let Event::Pressed { id } = event {
            // The pointer leaves the keys where they were: they follow to the entry it chose.
            if left_form.with_untracked(|form| form.controls.iter().any(|control| control.id == id)) {
                left.focus(&id);
            }
            pressed(id);
        }
    });
    let sized = |size: RwSignal<(f64, f64)>| move || ready.get() && size.with(|size| size.0 > 0.);
    // The keys that come before the forms are there, as in Alt F T typed in one go.
    let early = window_event_listener(leptos::ev::keydown, move |event| {
        use leptos::wasm_bindgen::JsCast;
        let on_form = event.target().and_then(|at| at.dyn_into::<leptos::web_sys::Element>().ok())
            .is_some_and(|at| at.closest(".dna-form").ok().flatten().is_some());
        if !on_form && !event.default_prevented() && on_key.run((super::key_input(&event), None)) {
            event.prevent_default();
        }
    });
    on_cleanup(move || early.remove());
    view! {
        <nav node_ref=nav aria-label=name>
            <Show when=sized(nav_size)>
                {left.focus(&first.run(()))}
                <FormView form=left_form handle=left on_event=on_event on_key=on_key beside=true/>
            </Show>
        </nav>
        <section node_ref=section>
            <Show when=sized(section_size)>
                <FormView form=right_form handle=right on_event=on_event on_key=on_key beside=true/>
            </Show>
        </section>
    }
}

/// Gives the keys back to the sheet once `open` ends, unless something that the page opened has them.
pub(super) fn keys_go_back(open: Memo<bool>, stage: NodeRef<leptos::html::Main>) {
    Effect::new(move |was: Option<bool>| {
        let open = open.get();
        if was == Some(true) && !open {
            request_animation_frame(move || {
                let free = document().active_element().is_none_or(|now| now.tag_name() == "BODY");
                if let Some(stage) = stage.get_untracked().filter(|_| free) {
                    let _ = stage.focus();
                }
            });
        }
        open
    });
}
