//! The task panes in which C API add-ins show forms, beside the view.
//!
//! The add-in says what the form is and the host passes it on as JSON text (`dna_forms::wire`). What the person
//! does goes back the same way, numbered from 1. A form names the last number that the add-in knew of when it
//! made it. One that is behind waits here, or it would take back what the person has typed since.

use crate::Session;
use crate::office_panes::{POINTS, edge};
use crate::pane_form::{ready, watched};
use calc_skin::{Pane, SurfaceBody, SurfaceId, SurfaceInput};
use dna_forms::{Form, FormView, Handle, wire};
use leptos::prelude::*;
use serde_json::{Value, json};

/// The open panes, side by side.
pub fn mount(session: Session) -> impl IntoView {
    let panes = Memo::new(move |_| {
        let panes = session.surfaces().into_iter().filter_map(|surface| match surface.body {
            SurfaceBody::Pane(pane) if pane.content.0.starts_with("form:") => Some((surface.id, pane)),
            _ => None,
        });
        panes.collect::<Vec<_>>()
    });
    view! {
        <For each=move || panes.with(|panes| panes.iter().map(|(id, _)| *id).collect::<Vec<_>>()) key=|id| *id
            children=move |id| {
                let title = Memo::new(move |before: Option<&String>| {
                    let now = panes.with(|panes| panes.iter().find(|(open, _)| *open == id).map(|(_, pane)| pane.title.clone()));
                    now.or_else(|| before.cloned()).unwrap_or_default()
                });
                let size = untrack(|| panes.with(|panes| panes.iter().find(|(open, _)| *open == id).map(|(_, Pane { size, .. })| *size)));
                pane(session, id, title, f64::from(size.unwrap_or_default()) / POINTS)
            }/>
    }
}

fn pane(session: Session, id: SurfaceId, title: Memo<String>, width: f64) -> impl IntoView {
    let ready = ready();
    let (width, sizing) = (RwSignal::new(width), RwSignal::new(None));
    let (form, failed) = (RwSignal::new(None::<Form>), RwSignal::new(None::<String>));
    let sent = StoredValue::new(0u64);
    let element = NodeRef::<leptos::html::Div>::new();
    let room = watched(element);

    let post = move |text: Value| {
        session.surface_input(id, SurfaceInput::Posted(text.to_string()), move |taken| {
            if let Err(why) = taken {
                failed.try_set(Some(crate::refusal_text(why)));
            }
        });
    };
    let tell = move |event: Value| {
        sent.update_value(|sent| *sent += 1);
        post(json!({ "number": sent.get_value(), "event": event }));
    };
    post(json!({ "ready": true }));
    Effect::new(move |_| {
        for text in session.take_pane_posts(id) {
            let posted: Value = serde_json::from_str(&text).unwrap_or_default();
            if let Some(why) = posted["error"].as_str() {
                failed.set(Some(why.to_owned()));
            }
            let Some(text) = posted["form"].as_str().filter(|_| posted["seen"].as_u64() >= Some(sent.get_value())) else { continue };
            match wire::form(text) {
                Ok(next) => {
                    failed.set(None);
                    form.set(Some(next));
                }
                Err(why) => failed.set(Some(format!("The add-in's form can't be shown: {why}"))),
            }
        }
    });
    // Once there is a form, the add-in hears how much room the pane gives it, and of each change of that.
    let shown = Memo::new(move |_| form.with(Option::is_some));
    let given = Memo::new(move |_| room.get());
    Effect::new(move |_| {
        let (width, height) = given.get();
        if shown.get() && width > 0. && height > 0. && sizing.get().is_none() {
            tell(wire::resized(width, height));
        }
    });
    let on_event = Callback::new(move |event| {
        if let Some(event) = wire::event(&event) {
            tell(event);
        }
    });
    let close = move |_| session.surface_input(id, SurfaceInput::Closed, |_| {});
    view! {
        <aside class="dna-office-pane" class:is-sizing=move || sizing.get().is_some() aria-label=title
            data-dnacalc="add-in-pane" style:width=move || format!("{}px", width.get())>
            {edge(session, id, width, sizing)}
            <header>
                <h2>{title}</h2>
                <button type="button" aria-label="Close the pane" data-dnacalc="add-in-pane-close" on:click=close>"×"</button>
            </header>
            {move || failed.get().map(|why| view! { <p role="alert">{why}</p> })}
            <div class="dna-office-pane-form" node_ref=element>
                <Show when=move || ready.get() && shown.get()>
                    <FormView form=Signal::derive(move || form.get().unwrap_or_else(empty)) handle=Handle::default()
                        on_event=on_event beside=true/>
                </Show>
            </div>
        </aside>
    }
}

fn empty() -> Form {
    Form { title: String::new(), width: 1., height: 1., controls: Vec::new() }
}
