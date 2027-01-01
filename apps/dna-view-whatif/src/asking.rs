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
    Effect::new(move |_| {
        again.track();
        let (cut, want) = (cut.get(), want.get());
        let Some(ask) = want.clone() else { return };
        if state.calling.get() == Calling::Suspended && state.calls.with(|calls| !calls.is_empty()) {
            return;
        }
        if busy.get_value() || asked.with_value(|asked| *asked == Some((cut, want.clone()))) {
            return;
        }
        busy.set_value(true);
        state.trying.set(Some((0, ask.states.len())));
        asked.set_value(Some((cut, want)));
        next(session, ask, (cut.1, cut.2), Vec::new(), move |answer| {
            if busy.try_set_value(false).is_some() {
                return;
            }
            state.trying.set(None);
            match answer {
                Ok(told) => { tried.refused.set(None); tried.told.set(Some(Arc::new(told))); }
                Err(reason) => tried.refused.set(Some(reason)),
            }
            again.update(|again| *again += 1);
        });
    });
    tried
}

/// Asks for the states that have no answer yet, in as many turns as it takes.
fn next<T: 'static>(session: Session, ask: Ask<T>, calls: (bool, bool), mut states: Vec<Vec<Shown>>, done: impl FnOnce(Result<Told<T>, String>) + 'static) {
    if states.len() == ask.states.len() || ask.results.is_empty() {
        return done(Ok(Told { about: ask.about, results: ask.results, states }));
    }
    let turn = (MOST_TRIALS / ask.results.len()).max(1);
    let part = ask.states.iter().skip(states.len()).take(turn).cloned().collect();
    let query = query::TrialsOf { states: part, results: ask.results.clone(), calls: calls.0, anyway: calls.1 };
    session.ask_once_with_budget(query, BUDGET, move |answer| match answer {
        Ok(answer) if !answer.body.is_empty() => {
            states.extend(answer.body.iter().map(|state| state.iter().map(Shown::of).collect()));
            session.local::<State>().trying.set(Some((states.len(), ask.states.len())));
            next(session, ask, calls, states, done);
        }
        Ok(_) => done(Err("The engine had no time for it. Choose fewer inputs or results.".into())),
        Err(Refusal::OverBudget { .. }) => done(Err("This workbook takes too long to try so many values. Choose fewer inputs or results.".into())),
        Err(reason) => done(Err(dna_kit::refusal_text(reason))),
    });
}
