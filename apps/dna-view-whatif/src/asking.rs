//! Asks the engine what results would show, one question at a time: while a mark is dragged the newest question waits
//! for the answer before it, and those in between are never asked.

use crate::calls::Calling;
use crate::model::Shown;
use crate::state::State;
use calc_skin::grid::Key;
use calc_skin::{Budget, MOST_TRIALS, RawValue, Refusal, query};
use dna_kit::Session;
use leptos::prelude::*;
use std::sync::Arc;

pub(crate) const BUDGET: Budget = Budget { cells: 2_000_000, nodes: 32_768, edges: 2_000_000, bytes: 4 * 1024 * 1024, millis: 1_500 };

/// Cells and the values they have in one state.
pub(crate) type Values = Vec<(Key, RawValue)>;

pub(crate) fn number(value: f64) -> RawValue {
    RawValue::Number { bits: value.to_bits() }
}

/// States to try, and what they are for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ask<T> {
    pub about: T,
    pub states: Vec<Values>,
    pub results: Vec<Key>,
}

/// What each state shows, in the order of its question.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told<T> {
    pub about: T,
    pub results: Vec<Key>,
    pub states: Vec<Vec<Shown>>,
}

impl<T> Told<T> {
    pub(crate) fn place(&self, at: Key) -> Option<usize> {
        self.results.iter().position(|own| *own == at)
    }

    pub(crate) fn shown(&self, state: usize, at: Key) -> Option<&Shown> {
        self.states.get(state)?.get(self.place(at)?)
    }
}

type Answer<T> = RwSignal<Option<Arc<Told<T>>>>;

/// The answer to the newest question that has one, and why the last question had none.
#[derive(Clone, Copy)]
pub(crate) struct Tried<T: Send + Sync + 'static> {
    pub told: Answer<T>,
    pub refused: RwSignal<Option<String>>,
}

pub(crate) fn follow<T: Clone + PartialEq + Send + Sync + 'static>(session: Session, want: Memo<Option<Ask<T>>>) -> Tried<T> {
    let tried = Tried { told: RwSignal::new(None), refused: RwSignal::new(None) };
    let busy = StoredValue::new(false);
    // Counts up when an answer came for a question that is not the newest any more.
    let again = RwSignal::new(0_u32);
    // Another workbook, another value in it and another calculation each make every answer old.
    let state = session.local::<State>();
    let cut = Memo::new(move |_| (session.stamp().map(|stamp| (stamp.workbook, stamp.model, stamp.calc)), state.calling.get() == Calling::On, state.anyway.get()));
    let asked = StoredValue::new(None);
    // The answers so far to a question that was left.
    let kept = StoredValue::new((None, Vec::new()));
    // Whether the person is asked about this question.
    let mine = StoredValue::new(false);
    Effect::new(move |_| {
        again.track();
        let (cut, patient) = (cut.get(), state.patient.get());
        let now = want.get();
        let Some(ask) = now.clone() else { return };
        let calls = state.calls.with(|calls| !calls.is_empty());
        if state.calling.get() == Calling::Suspended && calls {
            return;
        }
        let this = Some((cut, now.clone()));
        if busy.get_value() || asked.with_value(|asked| *asked == this) {
            return;
        }
        let begun = kept.try_update_value(|(of, states)| if *of == this { std::mem::take(states) } else { Vec::new() }).unwrap_or_default();
        busy.set_value(true);
        if mine.try_update_value(std::mem::take) == Some(true) {
            state.rest.set(None);
        }
        state.trying.set(Some((begun.len(), ask.states.len())));
        asked.set_value(this.clone());
        // Calls can be slow, so they stop for a person who suspends them or asks something newer. What takes long waits
        // until the person wants it.
        let goes_on = move |done: usize, all: usize, each: f64| {
            if !calls {
                return true;
            }
            let left = (all - done) as f64 * each;
            if left > LONG && !patient {
                mine.set_value(true);
                state.rest.set(Some((done, all, left)));
                return false;
            }
            state.calling.get_untracked() != Calling::Suspended && want.with_untracked(|want| *want == now)
        };
        next(session, ask, (cut.1, cut.2), begun, goes_on, move |answer| {
            if busy.try_set_value(false).is_some() {
                return;
            }
            state.trying.set(None);
            match answer {
                Ok(Said::All(told)) => { tried.refused.set(None); tried.told.set(Some(Arc::new(told))); }
                Ok(Said::Some(states)) => {
                    kept.set_value((this, states));
                    // While it waits for the person, it isn't asked again.
                    if state.rest.with_untracked(Option::is_none) || state.patient.get_untracked() {
                        asked.set_value(None);
                    }
                }
                Err(reason) => tried.refused.set(Some(reason)),
            }
            again.update(|again| *again += 1);
        });
    });
    // The person wants the rest.
    Effect::new(move |_| {
        if state.patient.get() && !busy.get_value() {
            asked.set_value(None);
            again.update(|again| *again += 1);
        }
    });
    tried
}

/// The time, in thousandths of a second, that values with calls may still take before the person is asked.
const LONG: f64 = 10_000.;

/// The time in thousandths of a second. The tests of this crate have no page to ask.
fn now() -> f64 {
    if cfg!(target_arch = "wasm32") { leptos::web_sys::js_sys::Date::now() } else { 0. }
}

/// All answers, or those before it was left.
enum Said<T> {
    All(Told<T>),
    Some(Vec<Vec<Shown>>),
}

/// Asks for the states that have no answer yet, in as many turns as it takes.
/// `goes_on` hears after each turn how many have one, of how many, and how long each took.
fn next<T: 'static>(
    session: Session,
    ask: Ask<T>,
    calls: (bool, bool),
    mut states: Vec<Vec<Shown>>,
    goes_on: impl Fn(usize, usize, f64) -> bool + 'static,
    done: impl FnOnce(Result<Said<T>, String>) + 'static,
) {
    if states.len() == ask.states.len() || ask.results.is_empty() {
        return done(Ok(Said::All(Told { about: ask.about, results: ask.results, states })));
    }
    let turn = (MOST_TRIALS / ask.results.len()).max(1);
    let began = now();
    let part = ask.states.iter().skip(states.len()).take(turn).cloned().collect();
    let query = query::TrialsOf { states: part, results: ask.results.clone(), calls: calls.0, anyway: calls.1 };
    session.ask_once_with_budget(query, BUDGET, move |answer| match answer {
        Ok(answer) if !answer.body.is_empty() => {
            let each = (now() - began) / answer.body.len() as f64;
            states.extend(answer.body.iter().map(|state| state.iter().map(Shown::of).collect()));
            session.local::<State>().trying.set(Some((states.len(), ask.states.len())));
            if states.len() < ask.states.len() && !goes_on(states.len(), ask.states.len(), each) {
                return done(Ok(Said::Some(states)));
            }
            next(session, ask, calls, states, goes_on, done);
        }
        Ok(_) => done(Err("The engine had no time for it. Choose fewer inputs or results.".into())),
        Err(Refusal::OverBudget { .. }) => done(Err("This workbook takes too long to try so many values. Choose fewer inputs or results.".into())),
        Err(reason) => done(Err(dna_kit::refusal_text(reason))),
    });
}
