//! Macros and add-in functions in the model: DNA Calc calls them for values that nobody entered only while a person
//! explores, and the person can suspend it (docs/design/fast-calc/SPEC.md, 5.5).

use crate::state::State;
use calc_skin::FastCalcAnswer;
use dna_kit::Session;
use dna_kit::view::{Background, InBackground};
use leptos::prelude::*;

/// Whether they are called.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Calling {
    /// Not yet: the person has only opened the view.
    #[default]
    Waiting,
    On,
    /// The person has stopped it. What is shown stays, and nothing new is tried.
    Suspended,
}

/// The functions that a trial of the model calls, each once.
pub(crate) fn names(answer: &FastCalcAnswer) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for note in answer.remarks.iter().filter(|note| note.code == "UserFunction") {
        let Some(name) = &note.function else { continue };
        if !names.iter().any(|own| own.eq_ignore_ascii_case(name)) {
            names.push(name.clone());
        }
    }
    names
}

/// A time in thousandths of a second as a person says it.
fn about(millis: f64) -> String {
    let seconds = (millis / 1_000.).round();
    match (seconds / 60.).round() {
        _ if seconds < 90. => format!("about {seconds} seconds"),
        minutes => format!("about {minutes} minutes"),
    }
}

fn listed(names: &[String]) -> String {
    match names {
        [one] => one.clone(),
        [one, other] => format!("{one} and {other}"),
        [one, rest @ ..] => format!("{one} and {} other functions", rest.len()),
        [] => String::new(),
    }
}

/// Says that functions are called or will be, with the button that begins it, suspends it or goes on.
pub(crate) fn note(state: State, planning: bool) -> impl IntoView {
    move || {
        let names = state.calls.get();
        let calling = state.calling.get();
        (!names.is_empty()).then(|| {
            let who = listed(&names);
            let (text, button) = match calling {
                // Its own button, Explore, begins it.
                Calling::Waiting if planning => (format!("What-if calculates in the background while you explore. It calls {who}."), None),
                Calling::Waiting => (format!("What-if calculates in the background while you explore. It calls {who}."), Some(("Explore", Calling::On))),
                Calling::On => (format!("What-if calls {who} in the background."), Some(("Suspend", Calling::Suspended))),
                Calling::Suspended => ("What-if is suspended. No other values are tried.".to_owned(), Some(("Go on", Calling::On))),
            };
            let unlike = (calling == Calling::On && !state.anyway.get()).then(|| state.unlike.get()).flatten();
            let rest = (calling == Calling::On).then(|| state.rest.get()).flatten();
            view! {
                <p class="dna-whatif-calls" data-what-if="calls" role="status">
                    <span>{text}</span>
                    {button.map(|(label, to)| view! { <button type="button" data-what-if="calling" on:click=move |_| state.calling.set(to)>{label}</button> })}
                </p>
                {rest.map(|(done, all, left)| view! {
                    <p class="dna-whatif-calls" data-what-if="rest" role="status">
                        <span>{format!("What-if has calculated {done} of {all} values. The rest takes {}.", about(left))}</span>
                        <button type="button" data-what-if="patient" on:click=move |_| state.patient.set(true)>"Calculate the rest"</button>
                    </p>
                })}
                {unlike.map(|text| view! {
                    <p class="dna-whatif-calls" data-what-if="unlike" role="alert">
                        <span>{format!("{text}.")}</span>
                        <button type="button" data-what-if="anyway" on:click=move |_| state.anyway.set(true)>"Calculate it anyway"</button>
                    </p>
                })}
            }
        })
    }
}

pub(crate) const SWITCH: &str = "what-if.calls";

/// Suspends the calls, or goes on.
pub(crate) fn switch(state: State) -> Result<(), String> {
    if state.calls.with_untracked(Vec::is_empty) {
        return Err("This model calls no macros or add-in functions, so there is nothing to suspend.".into());
    }
    state.calling.update(|calling| *calling = if *calling == Calling::On { Calling::Suspended } else { Calling::On });
    Ok(())
}

/// Shows the state in the status strip while the view is there.
pub(crate) fn in_strip(session: Session, state: State) {
    let strip = session.local::<InBackground>().0;
    Effect::new(move |_| {
        let calls = state.calls.get();
        let (doing, tip) = match state.calling.get() {
            _ if calls.is_empty() => return strip.set(None),
            Calling::Waiting => return strip.set(None),
            Calling::On => (match state.trying.get() {
                Some((done, all)) if done > 0 => format!("{done} of {all}"),
                Some(_) => "calculating".into(),
                None => "ready".into(),
            }, format!("What-if calls {} for values that you explore. Click to suspend it.", listed(&calls))),
            Calling::Suspended => ("suspended".into(), "What-if tries no values. Click to go on.".into()),
        };
        strip.set(Some(Background { text: format!("What-if: {doing}"), tip, command: SWITCH }));
    });
    on_cleanup(move || {
        strip.try_set(None);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_are_named_once() {
        let note = |code: &str, function: &str| calc_skin::FastCalcNote {
            code: code.into(), at: calc_skin::grid::Key(0, 0, 1, 1), function: Some(function.into()), text: String::new(), results: vec![],
        };
        let remarks = vec![note("UserFunction", "GetPrice"), note("Random", "RAND"), note("UserFunction", "GETPRICE"), note("UserFunction", "Tax"), note("UserFunction", "Ship")];
        let found = names(&FastCalcAnswer { remarks, ..Default::default() });
        assert_eq!(found, ["GetPrice", "Tax", "Ship"]);
        assert_eq!([10_400., 89_000., 360_000.].map(about), ["about 10 seconds", "about 89 seconds", "about 6 minutes"]);
        assert_eq!(listed(&found), "GetPrice and 2 other functions");
    }
}
