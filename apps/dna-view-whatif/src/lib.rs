//! What-if: many states of one workbook in one picture. Each result has one scale down the page. The cases are marks on
//! it, and under them every input has a curve: where the result goes as that input goes from low to high.
//!
//! The view chooses the values to try and draws the answers. The engine works out every one of them, and the
//! worksheet changes only when the person enters a case.

mod asking;
mod edits;
mod field;
mod model;
mod picture;
mod reading;
mod start;
mod state;
mod tools;

use calc_skin::Selection;
use dna_kit::page::blocks::{BlockFocus, BlockSpec, Region, props};
use dna_kit::view::{Located, PartContext};
use dna_kit::{Composition, Registry, Session, StripContents, ViewCommand, ViewLayout};
use leptos::prelude::*;
use serde_json::json;
use state::State;

pub const ID: &str = "what-if";

const COMPOSITION: Composition = Composition {
    id: ID,
    title: "What-if",
    profile: "excel-365-win-en-us",
    layout: ViewLayout { stage: &[ID], strip: StripContents::General, contributions: &[], ribbon: false, own_entry: true },
    key_tips: None,
    panel: None,
};

pub fn install(registry: &mut Registry) {
    let mut spec = BlockSpec::new(ID, "What-if", &[Region::Stage])
        .states(&["loading", "no-model", "ready"])
        .focus(BlockFocus::Tab)
        .capability("write", false, "Cases can be tried and not kept")
        .example(json!({}), json!({}));
    spec.props_schema = props(&[("label", "string")], &[]);
    registry.block(spec, |part| view(part).into_any());
    registry.block_commands(ID, |scope, session| commands(scope, session, session.local()));
    registry.block_cancel(ID, |session| cancel(session, session.local()));
    registry.block_locate(ID, |_, selection| locate(selection));
    registry.compose(COMPOSITION);
}

fn locate(selection: &Selection) -> Located {
    if selection.active.is_some() { Located::Within { label: "What-if".into() } } else { Located::Absent }
}

fn commands(id: &dna_kit::view::Scope, _: Session, state: State) -> Vec<ViewCommand> {
    vec![
        ViewCommand::new(id, "what-if.keep", "Keep the values you try as a case", &["K"], move |_| {
            if state.trial.with_untracked(|trial| trial.is_empty()) {
                return Err("Drag a mark first: a case is what you try.".into());
            }
            state.naming.set(true);
            Ok(())
        }).when("writable"),
        ViewCommand::new(id, "what-if.now", "Back to the values of the worksheet", &["0"], move |_| {
            state.go(None);
            Ok(())
        }),
        ViewCommand::new(id, "what-if.every", "Show every input", &["A"], move |_| {
            state.every.update(|every| *every = !*every);
            Ok(())
        }),
    ]
}

/// Escape takes back the last thing first: the name being typed, the values tried, the case, the pair.
fn cancel(session: Session, state: State) -> bool {
    if session.view().0 != ID {
        return false;
    }
    if state.naming.get_untracked() {
        state.naming.set(false);
    } else if state.trial.with_untracked(|trial| !trial.is_empty()) {
        state.go(state.case.get_untracked());
    } else if state.case.with_untracked(Option::is_some) {
        state.go(None);
    } else if state.pair.with_untracked(|pair| !pair.is_empty()) {
        state.pair.update(Vec::clear);
    } else {
        return false;
    }
    true
}

fn view(part: PartContext) -> impl IntoView {
    let session = part.session;
    let state = session.local::<State>();
    state::follow(session, state);
    let reading = reading::follow(session, state);
    let nothing = Memo::new(move |_| reading.offer.with(|offer| offer.as_ref().map(|offer| offer.inputs.is_empty() || offer.results.is_empty())));
    let ready = Memo::new(move |_| reading.drawn.with(Option::is_some));
    let planned = Memo::new(move |before: Option<&bool>| {
        // The first picture takes a moment after the workbook was read.
        reading.plan.with(Option::is_some) || before.copied().unwrap_or(false)
    });
    view! {
        <section class="dna-whatif" data-dnacalc="what-if" aria-label=part.label tabindex="-1">
            {move || match (nothing.get(), ready.get()) {
                (Some(true), _) => start::page(session).into_any(),
                (_, true) => view! {
                    {tools::bar(session, state, reading)}
                    {picture::page(session, state, reading)}
                }.into_any(),
                (None, _) => note("Looking for the numbers that this workbook calculates with"),
                (Some(false), false) => view! {
                    {tools::bar(session, state, reading)}
                    {move || match reading.refused.get() {
                        Some(reason) => view! { <p class="dna-whatif-note" role="alert">{reason}</p> }.into_any(),
                        None if planned.get() => note("Trying values"),
                        None => note("Trying values. If nothing appears, no number here moves a result: choose others under Results and Inputs."),
                    }}
                }.into_any(),
            }}
        </section>
    }
}

fn note(text: &'static str) -> AnyView {
    view! { <p class="dna-whatif-note" role="status" aria-busy="true">{text}</p> }.into_any()
}
