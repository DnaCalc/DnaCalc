//! What a person can do with a case, and with values that are only tried. The table and the picture both offer it.

use crate::edits;
use crate::reading::{Case, Reading};
use crate::state::State;
use dna_kit::Session;
use dna_kit::changes::told;
use leptos::prelude::*;

/// For the saved case of this name.
pub(crate) fn of_case(session: Session, state: State, reading: Reading, name: Signal<Option<String>>) -> impl IntoView {
    let act = move |act: fn(Session, State, Reading, &Case) -> Result<(), String>| {
        let found = reading.cases.with_untracked(|cases| cases.iter().find(|case| Some(&case.name) == name.get_untracked().as_ref()).cloned());
        if let Some(found) = found {
            told(session, act(session, state, reading, &found));
        }
    };
    view! {
        <span class="dna-whatif-acts">
            <button type="button" data-what-if="enter" title="Put these values in the cells of the worksheet. Undo takes them back." on:click=move |_| act(|session, state, reading, case| edits::enter_case(session, state, reading, &case.name, &case.values))>"Enter in cells"</button>
            <button type="button" data-what-if="delete" on:click=move |_| act(|session, state, _, case| edits::remove(session, state, case))>"Delete"</button>
        </span>
    }
}

/// For the values tried: keep them, enter them or let them go.
pub(crate) fn of_trial(session: Session, state: State, reading: Reading) -> impl IntoView {
    let name = RwSignal::new(String::new());
    let field = NodeRef::<leptos::html::Input>::new();
    let values = move || {
        let mut values = reading.cases.with_untracked(|cases| cases.iter().find(|case| Some(&case.name) == state.case.get_untracked().as_ref()).map(|case| case.values.clone())).unwrap_or_default();
        for (at, value) in state.trial.get_untracked() {
            values.retain(|(own, _)| *own != at);
            values.push((at, crate::asking::number(value)));
        }
        values
    };
    let keep = move || told(session, edits::keep(session, state, &name.get_untracked(), &values(), &reading.cases.get_untracked()));
    Effect::new(move |_| if state.naming.get() {
        let cases = reading.cases.get_untracked();
        let free = (1..).map(|number| format!("Case {number}")).find(|name| !cases.iter().any(|case| case.name.eq_ignore_ascii_case(name)));
        name.set(state.case.get_untracked().or(free).unwrap_or_default());
        if let Some(field) = field.get() {
            let _ = field.focus();
            field.select();
        }
    });
    view! {
        <span class="dna-whatif-acts">
            {move || if state.naming.get() { view! {
                <input type="text" data-what-if="name" aria-label="Name of the case" node_ref=field prop:value=move || name.get()
                    on:input=move |event| name.set(event_target_value(&event))
                    on:keydown=move |event| match event.key().as_str() {
                        "Escape" => {}
                        "Enter" => { event.stop_propagation(); event.prevent_default(); keep(); }
                        _ => event.stop_propagation(),
                    } />
                <button type="button" data-what-if="save" on:click=move |_| keep()>"Save"</button>
            }.into_any() } else { view! {
                <button type="button" data-what-if="keep" title="Save these values as an Excel scenario (K)" on:click=move |_| state.naming.set(true)>"Keep"</button>
                <button type="button" data-what-if="enter" title="Put these values in the cells of the worksheet. Undo takes them back." on:click=move |_| told(session, edits::enter_case(session, state, reading, "the values tried", &values()))>"Enter in cells"</button>
                <button type="button" data-what-if="drop" title="Let these values go (Esc)" on:click=move |_| state.go(state.case.get_untracked())>"Drop"</button>
            }.into_any() }}
        </span>
    }
}
