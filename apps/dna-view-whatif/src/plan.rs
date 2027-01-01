//! The page where a what-if model begins: which results a person looks at, and which inputs may be different. DNA Calc
//! proposes both, so one press is enough where it is right.

use crate::edits;
use crate::picture::{keys, percent};
use crate::reading::{RESULTS, Reading, SHOWN, address};
use crate::state::{Draft, State};
use calc_skin::grid::Key;
use calc_skin::{SourceRef, query};
use dna_kit::Session;
use dna_kit::changes::told;
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Kind { Results, Inputs }

/// A line of a list.
#[derive(Clone, PartialEq)]
struct Row {
    at: Key,
    label: String,
    /// What an input shows now, and how far it takes the results that are ticked: from 0 to 1.
    input: Option<(String, Option<f64>)>,
}

/// From this many lines a list has a field to search it.
const LONG: usize = 12;

pub(crate) fn page(session: Session, state: State, reading: Reading) -> impl IntoView {
    let results = Memo::new(move |_| reading.proposed.with(|plan| plan.as_ref().map(|plan| plan.results.iter().map(|result| result.at).collect::<Vec<_>>())).unwrap_or_default());
    // The inputs that move the ticked results most, until the person ticks others.
    let inputs = Memo::new(move |_| state.draft.with(|draft| draft.inputs.clone()).or_else(|| state.setting.with(|setting| setting.inputs.clone()))
        .unwrap_or_else(|| reading.proposed.with(|plan| plan.as_ref().map(|plan| {
            plan.inputs.iter().zip(&plan.weights).filter(|(_, weight)| **weight > 0.0 || state.calls_wait()).take(SHOWN).map(|(input, _)| input.at).collect()
        })).unwrap_or_default()));
    let own = Memo::new(move |_| state.draft.with(|draft| draft.inputs.is_some() || draft.results.is_some()));
    let begun = Memo::new(move |_| state.setting.with(|setting| setting.begun));
    let counts = Memo::new(move |_| reading.offer.with(|offer| offer.as_ref().map(|offer| (offer.results.len(), offer.inputs.len() as u64 + offer.more_inputs))).unwrap_or_default());
    let explore = move |_| {
        let draft = state.draft.get_untracked();
        state.planning.set(false);
        state.set(session, |setting| {
            setting.begun = true;
            // What the person left as it was stays the choice of the view, so it follows the workbook.
            if draft.results.is_some() {
                setting.results = draft.results;
            }
            if draft.inputs.is_some() {
                setting.inputs = draft.inputs;
            }
        });
        state.draft.set(Draft::default());
    };
    let propose = move |_| {
        state.draft.set(Draft::default());
        if begun.get_untracked() {
            state.set(session, |setting| { setting.results = None; setting.inputs = None; });
        }
    };
    view! {
        <div class="dna-whatif-plan" data-what-if="plan">
            <h2>"What do you want to explore?"</h2>
            <p>
                "Choose the results you look at and the inputs that could be different. "
                {move || match counts.get() { (results, inputs) => format!("The workbook has {} that no other formula reads, and {} that formulas read. ", counted(results as u64, "formula"), counted(inputs, "number")) }}
                {move || (!own.get() && !begun.get()).then_some("What is ticked is DNA Calc's proposal.")}
            </p>
            {crate::calls::note(state, true)}
            <div class="dna-whatif-lists">
                {list(session, state, reading, Kind::Results, results, inputs)}
                {list(session, state, reading, Kind::Inputs, results, inputs)}
            </div>
            <footer>
                <button type="button" class="dna-whatif-go" data-what-if="explore" disabled=move || results.with(Vec::is_empty) || inputs.with(Vec::is_empty) on:click=explore>"Explore"</button>
                {move || begun.get().then(|| view! {
                    <button type="button" data-what-if="cancel" on:click=move |_| { state.draft.set(Draft::default()); state.planning.set(false); }>"Cancel"</button>
                })}
                {move || (own.get() || state.setting.with(|setting| setting.inputs.is_some() || setting.results.is_some())).then(|| view! {
                    <button type="button" data-what-if="propose" on:click=propose>"Let DNA Calc choose"</button>
                })}
                <small>{if edits::writable(session) { "No cell changes. The choice is kept in the workbook, and you can come back to it." } else { "This workbook can't be changed, so the choice is not kept." }}</small>
            </footer>
        </div>
    }
}

fn counted(number: u64, what: &str) -> String {
    if number == 1 { format!("1 {what}") } else { format!("{number} {what}s") }
}

fn list(session: Session, state: State, reading: Reading, kind: Kind, results: Memo<Vec<Key>>, inputs: Memo<Vec<Key>>) -> impl IntoView {
    let ticked = match kind { Kind::Results => results, Kind::Inputs => inputs };
    let rows = Memo::new(move |_| match kind {
        Kind::Results => reading.offer.with(|offer| offer.as_ref().map(|offer| {
            offer.results.iter().map(|result| Row { at: result.at, label: result.label.clone(), input: None }).collect::<Vec<_>>()
        })),
        // In the order of what each does to the ticked results. Until that is known, in the order of the workbook.
        Kind::Inputs => reading.proposed.with(|plan| plan.as_ref().map(|plan| {
            let most = plan.weights.iter().copied().fold(0.0, f64::max);
            plan.inputs.iter().zip(&plan.weights).map(|(input, weight)| Row {
                at: input.at, label: input.label.clone(), // Until its functions are called, nobody knows whether an input does nothing.
                input: Some((input.text.clone(), (*weight > 0.0 || !state.calls_wait()).then(|| if most > 0.0 { weight / most } else { 0.0 }))),
            }).collect()
        })).or_else(|| reading.offer.with(|offer| offer.as_ref().map(|offer| {
            offer.inputs.iter().map(|input| Row { at: input.at, label: input.label.clone(), input: Some((input.text.clone(), None)) }).collect()
        }))),
    }.unwrap_or_default());
    let find = RwSignal::new(String::new());
    let found = Memo::new(move |_| {
        let find = find.get().trim().to_lowercase();
        rows.with(|rows| rows.iter().filter(|row| find.is_empty() || row.label.to_lowercase().contains(&find) || address(row.at).to_lowercase() == find).cloned().collect::<Vec<_>>())
    });
    let sheets = Memo::new(move |_| crate::ranges::sheets(session));
    let place = move |at: Key| {
        let sheet = sheets.with(|sheets| sheets.iter().find(|(_, sheet)| (sheet.0, sheet.1) == (at.0, at.1)).filter(|_| sheets.len() > 1).map(|(name, _)| name.clone()));
        sheet.map_or_else(|| address(at), |sheet| format!("{sheet} {}", address(at)))
    };
    let choose = move |at: Key, on: bool| {
        let mut list = ticked.get_untracked();
        list.retain(|own| *own != at);
        if on {
            list.push(at);
        }
        if kind == Kind::Results && list.len() > RESULTS {
            return told(session, Err(format!("There is room for {RESULTS} results. Take one out first.")));
        }
        // Results stand in the order of the workbook.
        if kind == Kind::Results {
            list.sort();
        }
        state.begin();
        state.draft.update(|draft| match kind { Kind::Results => draft.results = Some(list), Kind::Inputs => draft.inputs = Some(list) });
    };
    let missing = Memo::new(move |_| (kind == Kind::Inputs).then(|| {
        reading.offer.with(|offer| ticked.get().into_iter().find(|at| offer.as_ref().is_some_and(|offer| !offer.inputs.iter().any(|input| input.at == *at))))
    }).flatten());
    let add = move |event: leptos::web_sys::Event| {
        let text = event_target_value(&event);
        if text.trim().is_empty() {
            return;
        }
        session.ask_once(query::Resolve { address: text.trim().to_owned() }, move |answer| match answer.map(|answer| answer.body) {
            Ok(SourceRef::Cells { areas, .. }) if areas.len() == 1 => choose(areas[0].0, true),
            Ok(_) => told(session, Err(format!("{text} is not one cell."))),
            Err(reason) => session.refuse(reason),
        });
    };
    let (title, what, id) = match kind {
        Kind::Results => ("Results", "What you look at, up to three", "results"),
        Kind::Inputs => ("Inputs", "What you decide or don't know. The bar says how much each one moves the results you ticked", "inputs"),
    };
    view! {
        <section data-what-if=id>
            <h3>{title}<small>{what}</small></h3>
            {move || (rows.with(Vec::len) > LONG).then(|| view! {
                <input type="search" placeholder="Find" aria-label=format!("Find in {title}") prop:value=find on:keydown=|event| event.stop_propagation() on:input=move |event| find.set(event_target_value(&event)) />
            })}
            <div class="dna-whatif-ticks-list">
                <For each=move || found.get() key=|row| (row.at, row.label.clone(), row.input.as_ref().map(|(text, weight)| (text.clone(), weight.map(f64::to_bits)))) children=move |row| {
                    let at = row.at;
                    view! {
                        <label data-what-if-tick=address(at)>
                            <input type="checkbox" prop:checked=move || ticked.with(|ticked| ticked.contains(&at))
                                on:change=move |event| {
                                    choose(at, event_target_checked(&event));
                                    // A tick that was refused goes again.
                                    use leptos::wasm_bindgen::JsCast;
                                    if let Some(field) = event.target().and_then(|field| field.dyn_into::<leptos::web_sys::HtmlInputElement>().ok()) {
                                        field.set_checked(ticked.with_untracked(|ticked| ticked.contains(&at)));
                                    }
                                } />
                            <span>{row.label}<small>{place(at)}</small></span>
                            {row.input.map(|(text, weight)| view! {
                                <b>{text}</b>
                                <i class="dna-whatif-weight">{weight.map(|weight| if weight > 0.0 { view! { <i style:width=percent((weight * 100.0).max(2.0))></i> }.into_any() } else { view! { <small>"no effect"</small> }.into_any() })}</i>
                            })}
                        </label>
                    }
                } />
            </div>
            <label class="dna-whatif-another">"Another cell " <input type="text" data-what-if="add" placeholder="B7 or a name" on:keydown=keys on:change=add /></label>
            {move || missing.get().map(|at| view! { <p role="status">{format!("{} holds no number, so it can't be an input.", place(at))}</p> })}
            {move || (kind == Kind::Inputs).then(|| reading.offer.with(|offer| offer.as_ref().map(|offer| offer.more_inputs)).filter(|more| *more > 0)).flatten()
                .map(|more| view! { <p>{format!("{more} more are not listed. Add one by its cell or name.")}</p> })}
        </section>
    }
}
