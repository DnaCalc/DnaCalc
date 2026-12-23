//! Page bindings for installed and unavailable extensions.

use super::{missing, resolve_bound, schedule, single_cell};
use crate::{Live, Session, live_tree};
use calc_skin::Bound;
use leptos::prelude::*;
use std::collections::BTreeMap;

pub(super) fn part(
    session: Session,
    id: String,
    component: String,
    mut bindings: BTreeMap<String, Bound>,
) -> AnyView {
    let body = if component == live_tree::ID {
        match bindings.remove("expression") {
            Some(bound) => expression(session, bound),
            None => missing(),
        }
    } else {
        fallback(session, component, bindings)
    };
    view! { <section class="dna-page-card" data-page-part=id>{body}</section> }.into_any()
}

fn expression(session: Session, bound: Bound) -> AnyView {
    let source = resolve_bound(session, bound);
    (move || match source.get() {
        Live::Ready(source) => match single_cell(&source) {
            Some(at) => view! {
                <h3>"Expression structure"</h3>
                {live_tree::live_tree(session, at)}
            }.into_any(),
            None => missing(),
        },
        Live::Refused(_) => missing(),
        _ => view! { <p aria-busy="true">"Reading source…"</p> }.into_any(),
    })
    .into_any()
}

fn fallback(session: Session, component: String, bindings: BTreeMap<String, Bound>) -> AnyView {
    let shown = RwSignal::new(false);
    let have_sources = !bindings.is_empty();
    let bindings = StoredValue::new(bindings);
    view! {
        <div data-dnaext-missing=component.clone()>
            <p>{format!("Needs extension {component} · not installed")}</p>
            {have_sources.then(|| view! {
                <button type="button" aria-expanded=move || shown.get().to_string()
                    on:click=move |_| shown.update(|open| *open = !*open)>
                    {move || if shown.get() { "Hide bound source" } else { "Show bound source as table" }}
                </button>
                <Show when=move || shown.get()>
                    {move || bindings.get_value().into_iter().map(|(slot, bound)| {
                        let title = format!("{} · {}", slot, bound.address);
                        let resolved = resolve_bound(session, bound);
                        let table = move || match resolved.get() {
                            Live::Ready(source) => schedule(session, source, None),
                            Live::Refused(_) => missing(),
                            _ => view! { <p aria-busy="true">"Reading source…"</p> }.into_any(),
                        };
                        view! { <h3>{title}</h3>{table} }
                    }).collect_view()}
                </Show>
            })}
        </div>
    }.into_any()
}
