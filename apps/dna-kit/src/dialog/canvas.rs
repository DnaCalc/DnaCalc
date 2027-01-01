//! The inside of a dialog as a form of CalcForms. The dialog's state decides everything; the form shows it and
//! says what the person did. A family can place the controls of a part itself.

use super::controls::{self, Asked};
use super::frame::{Family, Host, cancel, picks, read};
use super::layout::{Layout, Sizes, layout};
use super::model::{FieldId, KeyAction, Kind};
use super::controls::Pieces;
use crate::Session;
use super::model::{Own, Spec, State};
use dna_forms::{Event, Form, FormView, Handle, Kind as Drawn};
use leptos::{prelude::*, wasm_bindgen::JsCast, web_sys};
use std::collections::BTreeMap;

fn fields(spec: &Spec) -> impl Iterator<Item = (FieldId, &'static Own)> {
    spec.tabs.iter().flat_map(|tab| &tab.fields).filter_map(|field| match field.kind {
        Kind::Own(own) => Some((field.id, own)),
        _ => None,
    })
}

/// The largest form that the page has room for, with its title, in points.
fn largest() -> (f64, f64) {
    const AROUND: (f64, f64) = (24., 60.);
    if !cfg!(target_arch = "wasm32") {
        return (f64::MAX, f64::MAX);
    }
    let side = |side: Result<leptos::wasm_bindgen::JsValue, _>| side.ok().and_then(|side| side.as_f64()).unwrap_or(f64::MAX);
    let points = crate::office_panes::POINTS;
    (side(window().inner_width()) * points - AROUND.0, side(window().inner_height()) * points - AROUND.1)
}

fn owns(state: &State) -> Vec<(FieldId, &'static Own)> {
    fields(&state.spec).collect()
}

fn more_colors(host: Host, id: FieldId) -> Option<web_sys::HtmlElement> {
    host.element.get_untracked()?.query_selector(&format!("[data-field-more='{id}']")).ok().flatten()?.dyn_into().ok()
}

/// Gives a field the focus.
fn focus(host: Host, handle: Handle, pieces: Memo<Pieces>, id: FieldId) {
    if let Some(first) = pieces.with_untracked(|pieces| pieces.get(id).map(|piece| piece.first().map(str::to_owned))) {
        return match first {
            Some(first) => handle.focus(&format!("{id}:{first}")),
            None => handle.focus_beside(Some(id), true),
        };
    }
    let control = host.state.with_untracked(|state| state.as_ref().map(|state| controls::focus_id(state, id)));
    if let Some(control) = control {
        handle.focus(&control);
    }
}

/// Moves the focus where a key of the dialog says.
fn follow(host: Host, handle: Handle, pieces: Memo<Pieces>, action: &KeyAction) {
    match action {
        KeyAction::Focus(id) | KeyAction::Switch(id) | KeyAction::Press(id) => focus(host, handle, pieces, id),
        KeyAction::Choose(id, value) => handle.focus(&controls::option_id(id, value)),
        KeyAction::Keep | KeyAction::Show(_) | KeyAction::Accept | KeyAction::Cancel => {}
    }
}

/// Compiles the forms library after `wait`, so that a dialog opens at once. It holds the page for a moment.
pub(crate) fn warm_after(wait: std::time::Duration, failed: impl FnOnce(String) + 'static) {
    set_timeout(move || {
        if !untrack(dna_forms::ready)
            && let Err(reason) = dna_forms::warm()
        {
            failed(reason);
        }
    }, wait);
}

/// Lets the person point at cells for the dialog's boxes that ask for them.
fn take_cells(session: Session, host: Host, handle: Handle) -> crate::range_pick::PickKeys {
    // The box with the focus, when it takes cells.
    let at = Memo::new(move |_| {
        let control = handle.focused().get();
        read(session, |state| {
            let super::Focus::Field(id) = controls::focus(state, control.as_deref()) else { return None };
            let field = state.field(id)?;
            Some((field.id, field.picks?))
        }).flatten()
    });
    Effect::new(move |_| {
        if let Some((id, _)) = at.get() && host.focused.get_untracked() != Some(id) {
            host.focused.set(Some(id));
        }
    });
    let keys = crate::range_pick::start(session, crate::range_pick::Taker {
        beside: false,
        inside: super::while_open(host.element),
        takes: Box::new(move || {
            let (id, picks) = at.try_get_untracked().flatten().filter(|_| host.ready.get_untracked())?;
            if host.pointing.get_untracked() != Some(id) {
                host.pointing.set(Some(id));
            }
            Some((id.to_owned(), picks))
        }),
        text: Box::new(move |id| super::state(session).map(|state| state.text(id).to_owned())),
        caret: Box::new(crate::range_pick::page_caret),
        put: Box::new(move |id, text, end| {
            let Some(id) = host.pointing.get_untracked().filter(|field| *field == id) else { return };
            host.change(id, super::model::Value::Text(text));
            handle.put_caret(id, end);
        }),
        focus: Box::new(move || {
            if let Some(id) = handle.focused().get_untracked() {
                handle.focus(&id);
            }
        }),
    });
    // The cells that the box names are outlined, typed or picked.
    let pick = session.local::<crate::range_pick::RangePick>();
    Effect::new(move |_| {
        let own = session.active_sheet();
        let areas = at.get().zip(own).and_then(|((id, _), own)| {
            read(session, |state| crate::range_pick::read(state.text(id), &state.sheets, own)).flatten()
        });
        pick.outline(areas.unwrap_or_default());
    });
    keys
}

/// What of a dialog's state decides its layout: the fields, which of them show, and what the notes say.
#[derive(Clone, PartialEq)]
struct Seen {
    spec: Spec,
    shown: Vec<FieldId>,
    said: BTreeMap<FieldId, String>,
}

impl Seen {
    fn of(family: &Family, state: &State) -> Self {
        let all = || state.spec.tabs.iter().flat_map(|tab| &tab.fields);
        let shown: Vec<FieldId> = all().map(|field| field.id).filter(|id| (family.shown)(state, id)).collect();
        let said = all().filter(|field| field.kind == Kind::Note && field.label.trim().is_empty() && shown.contains(&field.id))
            .map(|field| (field.id, state.text(field.id).to_owned())).collect();
        Self { spec: state.spec.clone(), shown, said }
    }

    fn owns(&self) -> Vec<(FieldId, &'static Own)> {
        fields(&self.spec).filter(|(id, _)| self.shown.contains(id)).collect()
    }

    fn placed(&self, sizes: &BTreeMap<FieldId, (f32, f32)>) -> Layout {
        let text = |text: &str| dna_forms::text_size(text, false, None).0 as f32;
        let own = |id: FieldId| sizes.get(id).copied();
        layout(&self.spec, &|id| self.shown.contains(&id), Sizes { text: &text, own: &own, said: &|id| self.said.get(id).cloned() })
    }
}

fn drawn_pieces(session: Session, owns: Vec<(FieldId, &'static Own)>) -> Pieces {
    owns.into_iter().map(|(id, own)| (id, (own.draw)(session))).collect()
}

fn sizes(pieces: &Pieces) -> BTreeMap<FieldId, (f32, f32)> {
    pieces.iter().map(|(id, piece)| (*id, (piece.width as f32, piece.height as f32))).collect()
}

/// The open dialog as its form is now, without a page: for tests that look at what is drawn.
pub fn drawn(session: Session) -> Option<Form> {
    let host = session.local::<Host>();
    let (family, state) = (host.family()?, host.state.get_untracked()?);
    untrack(|| {
        let seen = Seen::of(family, &state);
        let pieces = drawn_pieces(session, seen.owns());
        let placed = seen.placed(&sizes(&pieces));
        Some(controls::form(&state, &placed, &pieces, &|id| (family.enabled)(&state, id), host.ready.get()))
    })
}

/// The dialog's tabs, fields, messages and buttons, or while it is `folded` only the box that takes cells.
pub(super) fn body(session: Session, host: Host, family: &'static Family, folded: Memo<bool>, waiting: AnyView, message: AnyView) -> AnyView {
    // The dialog shows its title before the library holds the page, where it is not compiled yet.
    let broken = RwSignal::new(None::<String>);
    warm_after(std::time::Duration::from_millis(20), move |reason| {
        let _ = broken.try_set(Some(reason));
    });
    let handle = Handle::default();
    let pointing = host.state.with_untracked(|state| state.as_ref().is_some_and(|state| picks(&state.spec)))
        .then(|| take_cells(session, host, handle));
    // The layout is worked out again only when a field, a caption or the size of a part changes.
    let seen = Memo::new(move |_| read(session, |state| Seen::of(family, state)));
    for own in host.state.with_untracked(|state| state.as_ref().map(owns).unwrap_or_default()) {
        (own.1.start)(session);
    }
    let pieces = Memo::new(move |_| {
        if !dna_forms::ready() {
            return Pieces::new();
        }
        let owns = seen.with(|seen| seen.as_ref().map(Seen::owns));
        drawn_pieces(session, owns.unwrap_or_default())
    });
    let sizes = Memo::new(move |_| pieces.with(sizes));
    let placed = Memo::new(move |_| {
        if !dna_forms::ready() {
            return None;
        }
        seen.with(|seen| Some(seen.as_ref()?.placed(&sizes.get())))
    });
    let ready = move || host.ready.get() && !host.applying(session);
    // What the person's size of the window adds to the room that the dialog needs.
    let more_room = Memo::new(move |_| {
        let Some((wide, high)) = host.size.get() else { return (0., 0.) };
        let (most_wide, most_high) = largest();
        placed.with(|placed| placed.as_ref().map_or((0., 0.), |placed| {
            ((wide.min(most_wide) - f64::from(placed.width)).max(0.), (high.min(most_high) - f64::from(placed.height)).max(0.))
        }))
    });
    let form = Memo::new(move |_| {
        let whole = placed.with(|placed| {
            let placed = placed.as_ref()?;
            read(session, |state| pieces.with(|pieces| controls::form(state, placed, pieces, &|id| (family.enabled)(state, id), ready())))
        }).unwrap_or_default();
        let (wide, high) = more_room.get();
        let whole = whole.grown(wide, high, &super::CORNER);
        match host.pointing.get().filter(|_| folded.get()) {
            Some(id) => whole.folded_to(id),
            None => whole,
        }
    });
    let started = StoredValue::new(false);
    Effect::new(move |_| {
        if started.get_value() || !ready() || placed.with(Option::is_none) {
            return;
        }
        started.set_value(true);
        let first = host.state.with_untracked(|state| {
            let state = state.as_ref()?;
            let fields = &state.spec.tabs.get(state.tab)?.fields;
            fields.iter().filter(|field| field.begins).chain(fields.iter())
                .find(|field| field.kind != Kind::Note
                    && pieces.with_untracked(|pieces| pieces.get(field.id).is_none_or(|piece| piece.first().is_some())) && (family.shown)(state, field.id) && (family.enabled)(state, field.id))
                .map(|field| field.id)
        });
        match first {
            Some(id) => focus(host, handle, pieces, id),
            None => handle.focus_beside(None, true),
        }
        host.hears.set(true);
        let early = host.early.try_update(std::mem::take).unwrap_or_default();
        if !early.is_empty() {
            handle.press(early);
        }
    });
    Effect::new(move |before: Option<u32>| {
        let now = host.to_accept.get();
        if before.is_some_and(|before| before != now) {
            // The form has OK as a button to press only after this turn of the page.
            set_timeout(move || {
                if host.state.try_with_untracked(Option::is_some) == Some(true) {
                    handle.focus(controls::OK);
                }
            }, std::time::Duration::ZERO);
        }
        now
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
        Asked::Fold(id) => {
            host.pointing.set(Some(id));
            host.folded.update(|folded| *folded = !*folded);
            handle.focus(id);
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
        if !untrack(ready) && !matches!(&event, Event::Pressed { id } if id == controls::CLOSE) {
            return;
        }
        let mut heard = event.clone();
        let id = heard.id_mut();
        let own = host.state.with_untracked(|state| {
            let (own, name) = controls::own(state.as_ref()?, id)?;
            Some((own, name.to_owned()))
        });
        if let Some((own, name)) = own {
            *id = name;
            return (own.hear)(session, &heard);
        }
        if let Some(asked) = host.state.with_untracked(|state| state.as_ref().and_then(|state| controls::asked(state, &event))) {
            answer(asked);
        }
    });
    let on_key = Callback::new(move |(input, control): (dna_skin_runtime::commands::KeyInput, Option<String>)| {
        // OK or Cancel was pressed and this form is on its way out: the key is for what comes next.
        if host.family().is_none_or(|open| !std::ptr::eq(open, family)) || input.key != "Escape" && untrack(|| host.applying(session)) {
            session.key_in_turn(input);
            return true;
        }
        if super::opening_takes(session, &input) {
            return true;
        }
        // Where a dialog has tabs, Ctrl+Page Down is for them.
        let turns = input.ctrl && matches!(input.key.as_str(), "PageDown" | "PageUp") && !host.folded.get_untracked()
            && host.state.with_untracked(|state| state.as_ref().is_some_and(|state| state.spec.tabs.len() > 1));
        if !turns && pointing.is_some_and(|pointing| pointing.key(&input)) {
            return true;
        }
        // While it is folded, Enter and Escape bring the dialog back.
        if matches!(input.key.as_str(), "Enter" | "Escape") && host.folded.get_untracked() {
            host.folded.set(false);
            return true;
        }
        // Enter on Cancel is Cancel's own.
        if input.key == "Enter" && control.as_deref() == Some(controls::CLOSE) {
            return false;
        }
        if input.key == "Enter" && !input.shift && !input.ctrl && !input.alt && !input.composing && untrack(ready)
            && let Some(id) = &control
            && let Some((own, name)) = host.state.with_untracked(|state| {
                let (own, name) = controls::own(state.as_ref()?, id)?;
                Some((own, name.to_owned()))
            })
        {
            if (own.enter)(session, &name) {
                return true;
            }
            // A button is pressed, and a gallery takes the picture that is marked.
            let takes = |control: &dna_forms::Control| matches!(control.kind, Drawn::Button { .. } | Drawn::Gallery { .. });
            if form.with_untracked(|form| form.controls.iter().any(|one| one.id == *id && takes(one))) {
                return false;
            }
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
        follow(host, handle, pieces, &action);
        action != KeyAction::Keep
    });
    // Single properties: the page's policy allows no style attribute.
    let points = |of: fn(&Layout, (f32, f32)) -> f32| move || {
        let (wide, high) = more_room.get();
        placed.with(|placed| placed.as_ref().map(|placed| format!("{}pt", of(placed, (wide as f32, high as f32)))))
    };
    // The browser's own color dialog, for More Colors, opens at the field.
    let more = move || seen.with(|seen| {
        let spec = &seen.as_ref()?.spec;
        let colors = spec.tabs.iter().flat_map(|tab| &tab.fields)
            .filter(|field| matches!(field.kind, Kind::Color { .. } | Kind::Palette { .. })).map(|field| field.id);
        Some(colors.map(|id| {
            let place = move |of: fn(dna_forms::Place) -> f64| move || form.with(|form| {
                form.controls.iter().find(|control| control.id == id).map(|control| format!("{}pt", of(control.place)))
            });
            view! {
                <input type="color" class="dna-dialog-more-colors" data-field-more=id tabindex="-1" aria-hidden="true"
                    style:left=place(|at| at.x) style:top=place(|at| at.y + at.h)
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
    let grows = Memo::new(move |_| !folded.get() && form.with(Form::can_grow));
    let size = |of: fn(&Form) -> f64| move || form.with(|form| (!form.controls.is_empty()).then(|| format!("{}pt", of(form))));
    view! {
        <div class="dna-dialog-form" style:width=size(|form| form.width) style:height=size(|form| form.height)>
            <Show when=move || shown.get()>
                <FormView form=form handle=handle on_event=on_event on_key=on_key/>
            </Show>
            {more}
            <div class="dna-dialog-lines" style:left=points(|at, _| at.message.x) style:top=points(|at, (_, high)| at.message.y + high)
                style:width=points(|at, (wide, _)| at.message.width + wide) style:height=points(|at, _| at.message.height)>
                <p class="dna-dialog-status" role="status" data-dnacalc="dialog-status">{waiting}</p>
                <p class="dna-dialog-message" role="alert" data-dnacalc="dialog-message">{message}{move || broken.get()}</p>
            </div>
            <Show when=move || grows.get()>
                {super::grips(
                    move || form.with_untracked(|form| (form.width, form.height)),
                    move || if family.modal { super::pin(host.element) },
                    move |size| host.size.set(size),
                )}
            </Show>
        </div>
    }.into_any()
}
