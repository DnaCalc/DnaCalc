//! The clock of a model: adding one, and what its buttons enter in its cells.

use super::*;
use crate::blocks::Picture;
use crate::edits::{back_to, enter, on_new_sheet, settings, submit};
use crate::studio::{Studio, is_true, number};
use crate::time;
use calc_skin::{Change, ModelChange};
use dna_kit::named_line::entry;

/// Gives the model a clock, on a worksheet of its own.
pub(super) fn add_time(session: Session, state: Studio, then: impl FnOnce() + 'static) -> Result<(), String> {
    if state.drawn()?.clock.is_some() {
        return Err("This model has a clock already.".into());
    }
    let now = settings(session);
    let back = back_to(session);
    on_new_sheet(session, time::SHEET, "Add time", move |sheet, name| time::clock_changes(sheet, name, now), move || {
        back();
        then();
    })
}

/// Lets Excel calculate the circles that no memory breaks.
pub(super) fn iterate(session: Session) -> Result<(), String> {
    let choice = calc_skin::IterationChoice { enabled: true, max_iterations: 100, max_change_bits: 1e-9_f64.to_bits() };
    submit(session, "Turn on iterative calculation", vec![Change::Model(ModelChange::Iteration(choice))], || {})
}

/// What the buttons of the clock do.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) enum Turn {
    /// Runs, or pauses while it runs.
    Run,
    Step,
    Start,
    Rate(String),
    Size(String),
    Stop(String),
}

pub(super) fn turn(session: Session, state: Studio, turn: Turn) -> Result<(), String> {
    let picture = state.picture().ok_or("Open the Model map first.")?;
    let clock = picture.clock.ok_or("This model has no clock yet. Add time first.")?;
    let values = state.values();
    let own = |cell: Option<Key>, what: &str| cell.ok_or_else(|| format!("The clock's formula has no cell for {what}. Change its formula on the worksheet."));
    let count = |cell: Key| values.get(&cell).and_then(number).unwrap_or(0.0) + 1.0;
    let running = clock.running.is_some_and(|cell| is_true(values.get(&cell)));
    let pause = || clock.running.filter(|_| running).map(|cell| enter(cell, "FALSE"));
    let (label, changes) = match turn {
        Turn::Run => {
            let cell = own(clock.running, "running")?;
            if !running && is_true(clock.stop.and_then(|cell| values.get(&cell))) {
                return Err("The condition to stop holds, so the clock doesn't run. Go back to the start, or change the condition.".into());
            }
            if !running {
                show_stocks(state, &picture);
            }
            (if running { "Pause the clock" } else { "Run the clock" }, vec![enter(cell, if running { "FALSE" } else { "TRUE" })])
        }
        Turn::Step => {
            let cell = own(clock.by_hand, "steps by hand")?;
            // The clock moves on for a count that it has not had: after Undo that is not the next one.
            let next = count(cell).max(state.known.with_untracked(|known| known.steps) + 1.0);
            ("Step the clock", pause().into_iter().chain([enter(cell, next.to_string())]).collect())
        }
        Turn::Start => {
            let cell = own(clock.resets, "starting again")?;
            ("Back to the start", pause().into_iter().chain([enter(cell, count(cell).to_string())]).collect())
        }
        Turn::Rate(text) => ("Change the clock's speed", vec![enter(own(clock.rate, "its speed")?, text)]),
        Turn::Size(text) => {
            let mut changes = vec![enter(own(clock.step, "the size of a tick")?, entry(&text))];
            // The time is the ticks times their size, so the ticks that have gone by would get another time.
            if values.get(&clock.tick).and_then(number).is_some_and(|tick| tick > 0.0) {
                let cell = own(clock.resets, "starting again")?;
                changes.extend(pause().into_iter().chain([enter(cell, count(cell).to_string())]));
                return submit(session, "Change the size of a tick", changes, move || {
                    session.say("The clock went back to the start, because the ticks so far had another size.");
                });
            }
            ("Change the size of a tick", changes)
        }
        Turn::Stop(text) => {
            let text = if text.trim().is_empty() { "FALSE".into() } else { entry(&text) };
            ("Change when the clock stops", vec![enter(own(clock.stop, "a condition to stop")?, text)])
        }
    };
    submit(session, label, changes, || {})
}

/// A model that starts to run without anything on the scope gets its stocks and memories there.
fn show_stocks(state: Studio, picture: &Picture) {
    if state.probes.with_untracked(|probes| !probes.is_empty()) {
        return;
    }
    let stocks: Vec<_> = picture.blocks.iter().filter(|block| block.kind.remembers()).map(crate::blocks::Block::at).take(4).collect();
    if !stocks.is_empty() {
        state.probes.set(stocks);
        state.scope.set(true);
    }
}
