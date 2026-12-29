//! The one row above the picture: which results and inputs it has, and what comes later.

use crate::edits;
use crate::picture::keys;
use crate::ranges;
use crate::reading::{RESULTS, Reading, address};
use crate::state::{Part, State};
use calc_skin::grid::Key;
use calc_skin::{SourceRef, query};
use dna_kit::Session;
use dna_kit::changes::told;
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Kind { Results, Inputs }

/// Which parts stand there, and whether both have room.
type Parts = (Memo<(bool, bool)>, Memo<bool>);

pub(crate) fn bar(session: Session, state: State, reading: Reading, parts: Option<Parts>) -> impl IntoView {
    let count = Memo::new(move |_| reading.plan.with(|plan| plan.as_ref().map(|plan| (plan.inputs.len(), plan.left))).unwrap_or_default());
    let chosen = Memo::new(move |_| state.setting.with(|setting| setting.inputs.is_some()));
    let more = Memo::new(move |_| reading.offer.with(|offer| offer.as_ref().map_or(0, |offer| offer.more_inputs)));
    view! {
        <div class="dna-whatif-tools" role="group" aria-label="What the picture shows">
            {picker(session, state, reading, Kind::Results)}
            {picker(session, state, reading, Kind::Inputs)}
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
            {move || (reading.ranges.with(|ranges| ranges.as_ref().is_some_and(|ranges| ranges.table.is_none())) && edits::writable(session)).then(|| view! {
                <button type="button" data-what-if="unsure-all" title="Give each input shown a low, a most likely and a high value, in a table on a worksheet of its own. Then the workbook is calculated some hundred times."
                    on:click=move |_| told(session, ranges::make(session, reading.plan.with_untracked(|plan| plan.as_ref().map(|plan| plan.inputs.clone())).unwrap_or_default()))>"How sure?"</button>
            })}
            <span class="dna-whatif-gap"></span>
            {parts.map(|(shown, room)| switch(state, shown, room))}
            <button type="button" disabled=true data-what-if="solver" title="Finding the best values by itself is not in DNA Calc yet">"Solver…"</button>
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

/// A list to tick, and a field for a cell that is not in it.
fn picker(session: Session, state: State, reading: Reading, kind: Kind) -> impl IntoView {
    let (title, id) = match kind { Kind::Results => ("Results", "results"), Kind::Inputs => ("Inputs", "inputs") };
    let offered = Memo::new(move |_| reading.offer.with(|offer| offer.as_ref().map(|offer| match kind {
        Kind::Results => offer.results.iter().map(|result| (result.at, result.label.clone())).collect::<Vec<_>>(),
        Kind::Inputs => offer.inputs.iter().map(|input| (input.at, input.label.clone())).collect(),
    })).unwrap_or_default());
    let shown = Memo::new(move |_| reading.plan.with(|plan| plan.as_ref().map(|plan| match kind {
        Kind::Results => plan.results.iter().map(|result| result.at).collect::<Vec<_>>(),
        Kind::Inputs => plan.inputs.iter().map(|input| input.at).collect(),
    })).unwrap_or_default());
    let choose = move |change: &dyn Fn(&mut Vec<Key>)| {
        let mut list = shown.get_untracked();
        change(&mut list);
        // Results stand in the order of the workbook.
        let order = offered.get_untracked();
        list.sort_by_key(|at| order.iter().position(|(own, _)| own == at));
        if kind == Kind::Results && list.len() > RESULTS {
            return told(session, Err(format!("The picture has room for {RESULTS} results. Take one out first.")));
        }
        state.set(session, |setting| {
            let list = (!list.is_empty()).then_some(list);
            match kind { Kind::Results => setting.results = list, Kind::Inputs => setting.inputs = list }
        });
    };
    let add = move |event: leptos::web_sys::Event| {
        let text = event_target_value(&event);
        if text.trim().is_empty() {
            return;
        }
        session.ask_once(query::Resolve { address: text.trim().to_owned() }, move |answer| match answer.map(|answer| answer.body) {
            Ok(SourceRef::Cells { areas, .. }) if areas.len() == 1 => choose(&|list| if !list.contains(&areas[0].0) { list.push(areas[0].0) }),
            Ok(_) => told(session, Err(format!("{text} is not one cell."))),
            Err(reason) => session.refuse(reason),
        });
    };
    view! {
        <details class="dna-whatif-picker" data-what-if=id>
            <summary>{title}</summary>
            <div>
                <fieldset>
                    <legend>{match kind { Kind::Results => "Formulas that no other number is calculated from", Kind::Inputs => "Numbers that formulas read" }}</legend>
                    {move || offered.get().into_iter().map(|(at, label)| view! {
                        <label class="dna-whatif-check">
                            <input type="checkbox" prop:checked=move || shown.with(|shown| shown.contains(&at))
                                on:change=move |event| {
                                    let on = event_target_checked(&event);
                                    choose(&|list| { list.retain(|own| *own != at); if on { list.push(at) } });
                                } />
                            <span>{label}</span>
                            <small>{address(at)}</small>
                        </label>
                    }).collect_view()}
                </fieldset>
                <label>"Another cell " <input type="text" data-what-if="add" placeholder="B7 or a name" on:keydown=keys on:change=add /></label>
                <button type="button" on:click=move |_| state.set(session, |setting| match kind { Kind::Results => setting.results = None, Kind::Inputs => setting.inputs = None })>
                    "Let DNA Calc choose"
                </button>
            </div>
        </details>
    }
}
