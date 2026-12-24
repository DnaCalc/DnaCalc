//! The inside of a dialog as a form of CalcForms. The dialog's state decides everything; the form shows it and
//! says what the person did. Some fields are drawn by the page, in room that the form leaves free.

use super::controls::{self, Asked};
use super::frame::{Family, Host, cancel, custom, focus_of, key_input, read};
use super::layout::{Layout, Part, Sizes, layout};
use super::model::{FieldId, Focus, KeyAction, Kind};
use crate::Session;
use dna_forms::{Event, Form, FormView, Handle};
use leptos::{prelude::*, wasm_bindgen::{JsCast, closure::Closure}, web_sys};
use std::collections::BTreeMap;

/// Points in a pixel of the page.
const POINTS: f32 = 0.75;

/// Whether the page draws this kind of field, in a hole of the form.
fn drawn_by_page(kind: &Kind) -> bool {
    matches!(kind, Kind::Custom)
}

fn hole_element(host: Host, id: &str) -> Option<web_sys::Element> {
    host.element.get_untracked()?.query_selector(&format!("[data-dialog-hole='{id}']")).ok().flatten()
}

fn more_colors(host: Host, id: FieldId) -> Option<web_sys::HtmlElement> {
    host.element.get_untracked()?.query_selector(&format!("[data-field-more='{id}']")).ok().flatten()?.dyn_into().ok()
}

/// What can take the focus in a hole, in the order of the page.
fn stops(hole: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let Ok(all) = hole.query_selector_all("input, select, textarea, button, a[href], [tabindex]") else { return Vec::new() };
    (0..all.length()).filter_map(|at| all.item(at)?.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|one| one.tab_index() >= 0 && one.offset_width() > 0 && !one.matches(":disabled").unwrap_or(false))
        .collect()
}

/// Moves the focus into a hole at its first or last control, or past a hole without one.
fn enter(host: Host, handle: Handle, id: &str, forwards: bool) {
    let stops = hole_element(host, id).map(|hole| stops(&hole)).unwrap_or_default();
    match if forwards { stops.first() } else { stops.last() } {
        Some(stop) => {
            let _ = stop.focus();
        }
        None => handle.focus_beside(Some(id), forwards),
    }
}

/// Gives a field the focus.
fn focus(host: Host, handle: Handle, id: FieldId) {
    let place = host.state.with_untracked(|state| {
        let state = state.as_ref()?;
        Some((state.field(id).is_some_and(|field| drawn_by_page(&field.kind)), controls::focus_id(state, id)))
    });
    match place {
        Some((true, _)) => enter(host, handle, id, true),
        Some((false, control)) => handle.focus(&control),
        None => {}
    }
}

/// Moves the focus where a key of the dialog says.
fn follow(host: Host, handle: Handle, action: &KeyAction) {
    match action {
        KeyAction::Focus(id) | KeyAction::Switch(id) | KeyAction::Press(id) => focus(host, handle, id),
        KeyAction::Choose(id, value) => handle.focus(&controls::option_id(id, value)),
        KeyAction::Keep | KeyAction::Show(_) | KeyAction::Accept | KeyAction::Cancel => {}
    }
}

/// A field that the page draws, which says how much room it takes.
fn hole(session: Session, host: Host, family: &'static Family, handle: Handle, room: RwSignal<BTreeMap<FieldId, (f32, f32)>>, id: &str) -> AnyView {
    let Some(field) = host.state.with_untracked(|state| state.as_ref().and_then(|state| state.field(id).cloned())) else {
        return ().into_any();
    };
    let id = field.id;
    let inside = NodeRef::<leptos::html::Div>::new();
    let watched = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let Some(element) = inside.get() else { return };
        let measured = element.clone();
        let measure = Closure::<dyn FnMut()>::new(move || {
            let (width, height) = (measured.offset_width() as f32 * POINTS, measured.offset_height() as f32 * POINTS);
            let known = room.try_with_untracked(|room| room.get(id).copied());
            if width > 0. && known.is_some_and(|known| known != Some((width, height))) {
                // The next frame draws the form with the new room, outside the observer's own call.
                request_animation_frame(move || {
                    let _ = room.try_update(|room| room.insert(id, (width, height)));
                });
            }
        });
        if let Ok(observer) = web_sys::ResizeObserver::new(measure.as_ref().unchecked_ref()) {
            observer.observe(&element);
            watched.set_value(Some((observer, measure)));
        }
    });
    on_cleanup(move || {
        let _ = watched.try_update_value(|watched| {
            if let Some((observer, _)) = watched.take() {
                observer.disconnect();
            }
        });
    });
    // Tab at the edge of the hole goes on in the form.
    let keydown = move |event: leptos::ev::KeyboardEvent| {
        if event.key() != "Tab" || event.ctrl_key() || event.alt_key() {
            return;
        }
        let stops = hole_element(host, id).map(|hole| stops(&hole)).unwrap_or_default();
        let forwards = !event.shift_key();
        let edge = if forwards { stops.last() } else { stops.first() };
        let at = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
        if edge.map(|edge| edge.unchecked_ref::<web_sys::Element>()) == at.as_ref() {
            event.prevent_default();
            handle.focus_beside(Some(id), forwards);
        }
    };
    let off = move || !(host.ready.get() && !host.applying(session));
    view! {
        <fieldset class="dna-dialog-hole" data-dialog-hole=id disabled=off on:keydown=keydown>
            <div class="dna-dialog-hole-inside" node_ref=inside>{custom(session, host, family, field)}</div>
        </fieldset>
    }.into_any()
}

/// Compiles the forms library after `wait`, so that a dialog opens at once. It holds the page for a moment.
pub(super) fn warm_after(wait: std::time::Duration, failed: impl FnOnce(String) + 'static) {
    set_timeout(move || {
        if !untrack(dna_forms::ready)
            && let Err(reason) = dna_forms::warm()
        {
            failed(reason);
        }
    }, wait);
}

/// The dialog's tabs, fields, messages and buttons.
pub(super) fn body(session: Session, host: Host, family: &'static Family, waiting: AnyView, message: AnyView) -> AnyView {
    // The dialog shows its title before the library holds the page, where it is not compiled yet.
    let broken = RwSignal::new(None::<String>);
    warm_after(std::time::Duration::from_millis(20), move |reason| {
        let _ = broken.try_set(Some(reason));
    });
    let handle = Handle::default();
    let room = RwSignal::new(BTreeMap::<FieldId, (f32, f32)>::new());
    // The layout is worked out again only when a field, a caption or the room of a hole changes.
    let seen = Memo::new(move |_| read(session, |state| {
        let ids: Vec<FieldId> = state.spec.tabs.iter().flat_map(|tab| &tab.fields).map(|field| field.id)
            .filter(|id| (family.shown)(state, id)).collect();
        (state.spec.clone(), ids)
    }));
    let placed = Memo::new(move |_| {
        if !dna_forms::ready() {
            return None;
        }
        seen.with(|seen| {
            let (spec, shown) = seen.as_ref()?;
            let holes = room.get();
            let text = |text: &str| dna_forms::text_size(text, false, None).0 as f32;
            let hole = |id: FieldId| {
                let field = spec.tabs.iter().flat_map(|tab| &tab.fields).find(|field| field.id == id)?;
                drawn_by_page(&field.kind).then(|| holes.get(id).copied().unwrap_or((220., 60.)))
            };
            Some(layout(spec, &|id| shown.contains(&id), Sizes { text: &text, hole: &hole }))
        })
    });
    let ready = move || host.ready.get() && !host.applying(session);
    let form = Memo::new(move |_| {
        placed.with(|placed| {
            let placed = placed.as_ref()?;
            read(session, |state| controls::form(state, placed, &|id| (family.enabled)(state, id), ready()))
        }).unwrap_or_default()
    });
    let started = StoredValue::new(false);
    Effect::new(move |_| {
        if started.get_value() || !ready() || placed.with(Option::is_none) {
            return;
        }
        started.set_value(true);
        let first = host.state.with_untracked(|state| {
            let state = state.as_ref()?;
            state.spec.tabs.get(state.tab)?.fields.iter()
                .find(|field| field.kind != Kind::Note && (family.shown)(state, field.id) && (family.enabled)(state, field.id))
                .map(|field| field.id)
        });
        match first {
            Some(id) => focus(host, handle, id),
            None => handle.focus_beside(None, true),
        }
    });
    let answer = move |asked: Asked| match asked {
        Asked::Change(id, value) => host.change(id, value),
        Asked::Switch(id) => host.switch(id),
        Asked::Press(id) => host.press(session, id),
        Asked::MoreColors(id) => {
            if let Some(more) = more_colors(host, id) {
                more.click();
            }
        }
        Asked::Show(tab) => host.state.update(|state| {
            if let Some(state) = state {
                state.show(tab);
            }
        }),
        Asked::Accept => {
            let _ = super::accept(session);
        }
        Asked::Cancel => cancel(session),
    };
    let on_event = Callback::new(move |event: Event| {
        if let Event::EnteredHole { id, forwards } = &event {
            enter(host, handle, id, *forwards);
            return;
        }
        if !untrack(ready) && !matches!(&event, Event::Pressed { id } if id == controls::CLOSE) {
            return;
        }
        if let Some(asked) = host.state.with_untracked(|state| state.as_ref().and_then(|state| controls::asked(state, &event))) {
            answer(asked);
        }
    });
    let on_key = Callback::new(move |(input, control): (dna_skin_runtime::commands::KeyInput, Option<String>)| {
        // Enter on Cancel is Cancel's own.
        if input.key == "Enter" && control.as_deref() == Some(controls::CLOSE) {
            return false;
        }
        let up = input.key == "ArrowUp";
        if (up || input.key == "ArrowDown") && !input.shift && !input.ctrl && !input.alt && untrack(ready)
            && let Some(asked) = host.state.with_untracked(|state| controls::stepped(state.as_ref()?, control.as_deref()?, up))
        {
            answer(asked);
            return true;
        }
        let Some(at) = host.state.with_untracked(|state| state.as_ref().map(|state| controls::focus(state, control.as_deref()))) else {
            return false;
        };
        let action = super::key(session, &input, at);
        follow(host, handle, &action);
        action != KeyAction::Keep
    });
    let holes: dna_forms::Hole = std::sync::Arc::new(move |id: &str| hole(session, host, family, handle, room, id));
    let keydown = move |event: leptos::ev::KeyboardEvent| {
        // The form has seen its own keys. This is for a key in a field that the page draws.
        let at = event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
        if !at.is_some_and(|at| at.closest("[data-dialog-hole]").is_ok_and(|hole| hole.is_some())) {
            return;
        }
        let Some(at) = host.state.with_untracked(|state| state.as_ref().map(|state| focus_of(&event, state))) else { return };
        debug_assert!(at != Focus::Tabs);
        let action = super::key(session, &key_input(&event), at);
        if action != KeyAction::Keep {
            follow(host, handle, &action);
            event.prevent_default();
        }
    };
    // Single properties: the page's policy allows no style attribute.
    let points = |of: fn(&Layout) -> f32| move || placed.with(|placed| placed.as_ref().map(|placed| format!("{}pt", of(placed))));
    // The browser's own color dialog, for More Colors, opens at the field.
    let more = move || seen.with(|seen| {
        let spec = &seen.as_ref()?.0;
        let colors = spec.tabs.iter().flat_map(|tab| &tab.fields)
            .filter(|field| matches!(field.kind, Kind::Color { .. } | Kind::Palette { .. })).map(|field| field.id);
        Some(colors.map(|id| {
            let place = move |of: fn(super::layout::Rect) -> f32| move || placed.with(|placed| {
                let one = placed.as_ref()?.panels.iter().flatten()
                    .find(|one| one.field == Some(id) && matches!(one.part, Part::Color | Part::Palette))?;
                Some(format!("{}pt", of(one.at)))
            });
            view! {
                <input type="color" class="dna-dialog-more-colors" data-field-more=id tabindex="-1" aria-hidden="true"
                    style:left=place(|at| at.x) style:top=place(|at| at.bottom())
                    prop:value=move || format!("#{}", read(session, |state| state.choice(id).and_then(controls::digits).map(str::to_owned))
                        .flatten().unwrap_or_else(|| "000000".into()))
                    on:input=move |event| {
                        let value = event_target_value(&event);
                        host.change(id, super::model::Value::Choice(Some(value.trim_start_matches('#').to_ascii_uppercase())));
                    }/>
            }
        }).collect_view())
    });
    let shown = Memo::new(move |_| form.with(|form: &Form| !form.controls.is_empty()));
    view! {
        <div class="dna-dialog-form" style:width=points(|at| at.width) style:height=points(|at| at.height) on:keydown=keydown>
            <Show when=move || shown.get()>
                <FormView form=form handle=handle on_event=on_event on_key=on_key hole=holes.clone()/>
            </Show>
            {more}
            <div class="dna-dialog-lines" style:left=points(|at| at.message.x) style:top=points(|at| at.message.y)
                style:width=points(|at| at.message.width) style:height=points(|at| at.message.height)>
                <p class="dna-dialog-status" role="status" data-dnacalc="dialog-status">{waiting}</p>
                <p class="dna-dialog-message" role="alert" data-dnacalc="dialog-message">{message}{move || broken.get()}</p>
            </div>
        </div>
    }.into_any()
}
