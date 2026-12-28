//! Replacing one reference of a formula: which one, and what it reads instead. The change is shown before it is made.

use super::*;
use crate::commands::Rewire;
use calc_skin::{ReferenceOperands, Stamp};

/// The form for the chosen formula, once it is asked for.
pub(super) fn panel(session: Session, state: MapState, at: Key) -> impl IntoView {
    let operands = session.following::<query::ReferenceOperandsOf>();
    move || {
        let open = state.editing_wire(session, at);
        let read = operands.at(open.then_some(query::ReferenceOperandsOf { at }));
        open.then(|| read_error(read, "Reading the formula…", move |answer| form(session, at, answer.stamp, answer.body)))
    }
}

fn form(session: Session, at: Key, stamp: Stamp, operands: ReferenceOperands) -> impl IntoView {
    if operands.operands.is_empty() {
        return view! {
            <p data-map-rewire>"This formula has no reference to one cell that can be replaced here. Change the formula instead."</p>
        }.into_any();
    }
    let choice = NodeRef::<leptos::html::Select>::new();
    let replacement = NodeRef::<leptos::html::Input>::new();
    let options = operands
        .operands
        .iter()
        .enumerate()
        .map(|(i, operand)| {
            let option = format!(
                "{} · {} at character {}",
                i + 1,
                operand.text,
                operand.span.start + 1
            );
            view! { <option value=i>{option}</option> }
        })
        .collect_view();
    view! {
        <form class="dna-map-rewire" data-map-rewire data-command="map.replace"
            on:submit=move |event| {
                event.prevent_default();
                let Some(index) = choice.get().and_then(|choice| choice.value().parse::<usize>().ok()) else { return; };
                let Some(operand) = operands.operands.get(index) else { return; };
                let Some(with) = replacement.get().map(|field| field.value()) else { return; };
                invoke(session, "map.replace", Rewire {
                    at, expected_old: operands.formula.clone(), occurrence: operand.span, stamp, with,
                });
            }>
            <label>"Reference"<select node_ref=choice data-dna-action-field="">{options}</select></label>
            <label>"Read this cell or name instead"
                <input node_ref=replacement data-dna-action-field="" required/>
            </label>
            <button type="submit">"Show the change"</button>
        </form>
    }.into_any()
}
