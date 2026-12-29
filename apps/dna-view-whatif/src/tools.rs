//! The first row of the view: which what-if model is open, what it looks at, and which of the two parts stand there.

use crate::reading::Reading;
use crate::state::{MODELS, Part, State};
use dna_kit::Session;
use dna_kit::kept::switcher;
use leptos::prelude::*;

/// Which parts stand there, and whether both have room.
type Parts = (Memo<(bool, bool)>, Memo<bool>);

pub(crate) fn bar(session: Session, state: State, reading: Reading, parts: Option<Parts>) -> impl IntoView {
    let count = Memo::new(move |_| reading.plan.with(|plan| plan.as_ref().map(|plan| (plan.inputs.len(), plan.left))).unwrap_or_default());
    let chosen = Memo::new(move |_| state.setting.with(|setting| setting.inputs.is_some()));
    let more = Memo::new(move |_| reading.offer.with(|offer| offer.as_ref().map_or(0, |offer| offer.more_inputs)));
    view! {
        <div class="dna-whatif-tools" role="group" aria-label="What the picture shows">
            {switcher(session, MODELS)}
            <button type="button" data-what-if="set-up" title="Choose the results that you look at and the inputs that could be different" on:click=move |_| state.planning.set(true)>"Results and inputs…"</button>
            <span class="dna-whatif-count" role="status">
                {move || match count.get() {
                    (1, 0) => "1 input".into(),
                    (shown, 0) => format!("{shown} inputs"),
                    (shown, _) if chosen.get() => format!("{shown} inputs, chosen by you"),
                    (1, left) => format!("The one input of {} that matters most", 1 + left),
                    (shown, left) => format!("The {shown} inputs of {} that matter most", shown + left),
                }}
                {move || (more.get() > 0).then(|| format!(". {} more in the workbook", more.get()))}
            </span>
            {move || (!chosen.get() && (count.get().1 > 0 || state.every.get())).then(|| view! {
                <button type="button" data-what-if="every" on:click=move |_| state.every.update(|every| *every = !*every)>
                    {move || if state.every.get() { "Only those that matter" } else { "Show all" }}
                </button>
            })}
            <span class="dna-whatif-gap"></span>
            {parts.map(|(shown, room)| switch(state, shown, room))}
        </div>
    }
}

/// Table and picture: both can stand there where they have room, otherwise one takes the place of the other.
fn switch(state: State, shown: Memo<(bool, bool)>, room: Memo<bool>) -> impl IntoView {
    let press = move |part: Part| {
        let (table, picture) = shown.get_untracked();
        let own = match part { Part::Table => table, Part::Picture => picture };
        let other = match part { Part::Table => Part::Picture, Part::Picture => Part::Table };
        state.only.set(match (room.get_untracked(), own, table && picture) {
            // The only one there stays.
            (_, true, false) => Some(part),
            (true, true, true) => Some(other),
            (true, false, _) => None,
            (false, _, _) => Some(part),
        });
    };
    view! {
        <span class="dna-whatif-switch" role="group" aria-label="Table and picture">
            <button type="button" data-what-if="table" aria-pressed=move || shown.get().0.to_string() on:click=move |_| press(Part::Table)>"Table"</button>
            <button type="button" data-what-if="picture" aria-pressed=move || shown.get().1.to_string() on:click=move |_| press(Part::Picture)>"Picture"</button>
        </span>
    }
}
