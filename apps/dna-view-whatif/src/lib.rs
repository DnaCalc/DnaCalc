//! What-if: many states of one workbook in one picture. Each result has one scale down the page. The cases are marks on
//! it, and under them every input has a curve: where the result goes as that input goes from low to high.
//!
//! The view chooses the values to try and draws the answers. The engine works out every one of them, and the
//! worksheet changes only when the person enters a case.

mod acts;
mod answers;
mod asking;
mod calls;
mod edits;
mod field;
mod model;
mod picture;
mod plan;
mod questions;
mod ranges;
mod reading;
mod start;
mod state;
mod sure;
mod table;
mod tools;

use answers::Question;
use calc_skin::Selection;
use dna_kit::page::blocks::{BlockFocus, BlockSpec, Region, props};
use dna_kit::view::{Located, PartContext};
use dna_kit::{Composition, Registry, Session, StripContents, ViewCommand, ViewLayout};
use leptos::prelude::*;
use serde_json::json;
use state::{Part, State};

pub const ID: &str = "what-if";

const COMPOSITION: Composition = Composition {
    id: ID,
    title: "What-if",
    profile: "excel-365-win-en-us",
    layout: ViewLayout { stage: &[ID], strip: StripContents::General, contributions: &[], ribbon: false, own_entry: true },
    key_tips: None,
    panel: None,
};

/// The view's block, and each of its two parts as a block of its own, for a view that a person makes. All of them
/// show one what-if model: a value tried in one is tried in the others.
const BLOCKS: [(&str, &str, Option<Part>); 3] = [
    (ID, "What-if", None), ("what-if-table", "What-if table", Some(Part::Table)), ("what-if-picture", "What-if picture", Some(Part::Picture)),
];

pub fn install(registry: &mut Registry) {
    for (id, title, own) in BLOCKS {
        let mut spec = BlockSpec::new(id, title, &[Region::Stage])
            .states(&["loading", "no-model", "ready"])
            .focus(BlockFocus::Tab)
            .capability("write", false, "Cases can be tried and not kept")
            .example(json!({}), json!({}));
        spec.props_schema = props(&[("label", "string")], &[]);
        registry.block(spec, move |part| view(part, own).into_any());
        registry.block_cancel(id, |session| cancel(session.local()));
        registry.block_locate(id, |_, selection| locate(selection));
    }
    // One command belongs to one block. The parts have buttons for the same.
    registry.block_commands(ID, |scope, session| commands(scope, session.local()));
    registry.compose(COMPOSITION);
}

fn locate(selection: &Selection) -> Located {
    if selection.active.is_some() { Located::Within { label: "What-if".into() } } else { Located::Absent }
}

fn commands(id: &dna_kit::view::Scope, state: State) -> Vec<ViewCommand> {
    let mut commands = vec![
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
        ViewCommand::new(id, calls::SWITCH, "Suspend calling macros and add-in functions, or go on", &["P"], move |_| calls::switch(state)),
        ViewCommand::new(id, "what-if.every", "Show every input", &["A"], move |_| {
            state.every.update(|every| *every = !*every);
            Ok(())
        }),
    ];
    commands.extend(GO.map(|(command, label, key, question)| ViewCommand::new(id, command, label, key, move |_| {
        state.ask(question);
        Ok(())
    })));
    commands
}

/// The keys are the numbers in front of the questions. What is best has none until there is a Solver.
const GO: [(&str, &str, &[&str], Question); 4] = [
    ("what-if.act", "What if we do this?", &["1"], Question::Act),
    ("what-if.matters", "What matters?", &["2"], Question::Matters),
    ("what-if.takes", "What does it take?", &["3"], Question::Takes),
    ("what-if.sure", "How sure?", &["4"], Question::Sure),
];

/// Escape takes back the last thing first: the name being typed, the values tried, the case, the pair.
fn cancel(state: State) -> bool {
    if state.planning.get_untracked() {
        state.planning.set(false);
    } else if state.naming.get_untracked() {
        state.naming.set(false);
    } else if state.trial.with_untracked(|trial| !trial.is_empty()) {
        state.go(state.case.get_untracked());
    } else if state.case.with_untracked(Option::is_some) {
        state.go(None);
    } else if state.pair.with_untracked(|pair| !pair.is_empty()) {
        state.pair.update(Vec::clear);
    } else if state.question.with_untracked(Option::is_some) {
        state.question.set(None);
    } else {
        return false;
    }
    true
}

/// The width of the view, in points, from which the table and the picture stand beside each other.
const BOTH: f64 = 830.0;

/// What a block shows: both parts as there is room, or one of them.
fn view(part: PartContext, own: Option<Part>) -> impl IntoView {
    let session = part.session;
    let state = session.local::<State>();
    state::follow(session, state);
    calls::in_strip(session, state);
    let reading = reading::follow(session, state);
    let nothing = Memo::new(move |_| reading.offer.with(|offer| offer.as_ref().map(|offer| offer.inputs.is_empty() || offer.results.is_empty())));
    let ready = Memo::new(move |_| reading.drawn.with(Option::is_some));
    let planning = Memo::new(move |_| state.planning.get() || !state.setting.with(|setting| setting.begun));
    let planned = Memo::new(move |before: Option<&bool>| {
        // The first picture takes a moment after the workbook was read.
        reading.plan.with(Option::is_some) || before.copied().unwrap_or(false)
    });
    let root = NodeRef::<leptos::html::Section>::new();
    let size = dna_kit::pane_form::watched(root);
    let room = Memo::new(move |_| size.get().0 >= BOTH);
    let shown = Memo::new(move |_| match (own.or(state.only.get()), room.get()) {
        (Some(part), _) => (part == Part::Table, part == Part::Picture),
        (None, room) => (room, true),
    });
    view! {
        <section class="dna-whatif" data-dnacalc="what-if" aria-label=part.label tabindex="-1" node_ref=root>
            {move || match (nothing.get(), ready.get()) {
                (Some(true), _) => start::page(session, state).into_any(),
                (Some(false), _) if planning.get() => view! {
                    <div class="dna-whatif-tools">{dna_kit::kept::switcher(session, state::MODELS)}</div>
                    {plan::page(session, state, reading)}
                }.into_any(),
                (_, true) => view! {
                    {tools::bar(session, state, reading, own.is_none().then_some((shown, room)))}
                    {calls::note(state, false)}
                    {notes(session, reading)}
                    {questions::row(state, reading)}
                    <div class="dna-whatif-parts">
                        {move || {
                            let (table, picture) = shown.get();
                            view! {
                                {table.then(|| table::page(session, state, reading, picture))}
                                {picture.then(|| picture::page(session, state, reading, !table))}
                            }
                        }}
                    </div>
                }.into_any(),
                (None, _) => note("Looking for the numbers that this workbook calculates with"),
                (Some(false), false) => view! {
                    {tools::bar(session, state, reading, None)}
                    {calls::note(state, false)}
                    {move || match reading.refused.get() {
                        // The note above says what to do.
                        _ if state.calls_wait() => ().into_any(),
                        Some(reason) => view! { <p class="dna-whatif-note" role="alert">{reason}</p> }.into_any(),
                        None if planned.get() => note("Trying values"),
                        None => match reading.idle.get() {
                            Some(tried) => view! {
                                <p class="dna-whatif-note">{format!("DNA Calc tried other values in {tried} cells that hold a number, and no result followed. Choose others under Results and inputs.")}</p>
                            }.into_any(),
                            None => note("Trying values"),
                        },
                    }}
                }.into_any(),
            }}
        </section>
    }
}

/// What a person must know before trusting the numbers: they wait for F9, or a case would write over a formula.
fn notes(session: Session, reading: reading::Reading) -> impl IntoView {
    let status = session.following::<calc_skin::query::CalcState>();
    let waits = Memo::new(move |_| matches!(status.at(Some(calc_skin::query::CalcState)), dna_kit::Live::Ready(answer) if answer.body.word() == "Calculate"));
    let over = Memo::new(move |_| {
        let formulas = reading.formulas.get();
        reading.cases.with(|cases| cases.iter().filter_map(|case| {
            let cells: Vec<String> = case.values.iter().filter(|(at, _)| formulas.contains(at)).map(|(at, _)| reading::address(*at)).collect();
            (!cells.is_empty()).then(|| format!("The case {} has a value for {}, where a formula stands now. Its results count with that value in place of the formula.", case.name, cells.join(", ")))
        }).collect::<Vec<_>>())
    });
    view! {
        {move || waits.get().then(|| view! { <p class="dna-whatif-calls" data-what-if="waits" role="status">"This workbook calculates when you press F9, and it changed since. Until then some of these results are old, so comparisons can be wrong."</p> })}
        {move || over.get().into_iter().map(|text| view! { <p class="dna-whatif-calls" data-what-if="over-formula" role="alert">{text}</p> }).collect_view()}
    }
}

fn note(text: &'static str) -> AnyView {
    view! { <p class="dna-whatif-note" role="status" aria-busy="true">{text}</p> }.into_any()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../../dna-shell/tests/page/mod.rs"]
mod page;
