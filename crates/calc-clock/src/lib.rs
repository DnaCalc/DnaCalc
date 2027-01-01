//! The RTD clock `DnaCalc.Clock`, without the parts that belong to one program.
//!
//! `=RTD("DnaCalc.Clock",,model,"tick",rate,running,steps,resets)` counts from 0. It moves on by itself `rate` times a
//! second while `running` is `TRUE`. When `steps` goes
//! higher than it has been, a clock that stands moves on once: Undo and Redo of a step are no steps. When `resets` changes, it
//! starts again at 0.
//! Excel makes a new topic when an argument changes, so a model is known by its name and keeps its tick.
//!
//! [`Ticker`] is one model. The clock inside DNA Calc (calc-host's `ModelClock`) and the add-in for Excel
//! (calc-clock-addin) both count with it. [`Server`] is what the add-in serves to Excel.
mod server;
pub use server::{Server, Update};

use std::time::Duration;

/// The name of the server in a formula. Excel and DNA Calc read it without regard to case.
pub const PROG_ID: &str = "DnaCalc.Clock";
/// The last whole number up to which a cell counts by one.
const LAST_TICK: u64 = 1 << 53;
/// Time that a busy workbook owes to the clock. More would run on at full speed long after the workbook was free.
const LONGEST_DEBT: Duration = Duration::from_secs(1);

/// TRUE and FALSE in the languages of Excel that write them with Latin letters and most people use.
const RUNNING: [&str; 8] = ["TRUE", "1", "WAHR", "VRAI", "VERDADERO", "VERDADEIRO", "VERO", "WAAR"];
const PAUSED: [&str; 6] = ["FALSE", "0", "FALSCH", "FAUX", "FALSO", "ONWAAR"];

/// What the arguments of the formula say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controls {
    period: Duration,
    running: bool,
    steps: u64,
    resets: u64,
}

impl Controls {
    /// The name of the model and its controls, from the texts after the server's two names.
    pub fn read(strings: &[String]) -> Option<(&str, Self)> {
        let [model, kind, controls @ ..] = strings else { return None };
        if model.is_empty() || kind != "tick" || controls.len() > 4 {
            return None;
        }
        let text = |index: usize| controls.get(index).map(String::as_str).filter(|text| !text.is_empty());
        // Excel writes the arguments as the computer's region and Excel's language do.
        let rate: f64 = text(0).unwrap_or("1").replace(',', ".").parse().ok()?;
        let period = Duration::try_from_secs_f64(rate.recip()).ok().filter(|period| !period.is_zero())?;
        let running = text(1).unwrap_or("TRUE");
        let running = if RUNNING.contains(&running) {
            true
        } else if PAUSED.contains(&running) {
            false
        } else {
            return None;
        };
        let count = |index| text(index).unwrap_or("0").parse().ok();
        Some((model, Self { period, running, steps: count(2)?, resets: count(3)? }))
    }
}

/// The tick of one model.
#[derive(Clone, Debug)]
pub struct Ticker {
    controls: Controls,
    /// The highest count of steps so far.
    stepped: u64,
    tick: u64,
    owed: Duration,
}

impl Ticker {
    pub fn new(controls: Controls) -> Self {
        Self::resume(controls, 0)
    }

    /// Goes on from a tick that the workbook was saved at. What the model remembers was saved with it.
    pub fn resume(controls: Controls, tick: u64) -> Self {
        Self { stepped: controls.steps, controls, tick: tick.min(LAST_TICK), owed: Duration::ZERO }
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// The count of resets that this sequence of ticks belongs to.
    pub fn resets(&self) -> u64 {
        self.controls.resets
    }

    /// The formula has other arguments now.
    pub fn change(&mut self, controls: Controls) {
        if self.controls.resets != controls.resets {
            self.tick = 0;
            self.owed = Duration::ZERO;
        } else {
            // The tick of a running clock may not be calculated yet, and a second one would replace it unseen. A step
            // then only stops the clock.
            if controls.steps > self.stepped && !self.controls.running {
                self.tick = (self.tick + 1).min(LAST_TICK);
            }
            if self.controls.running != controls.running || self.controls.period != controls.period {
                self.owed = Duration::ZERO;
            }
        }
        self.stepped = self.stepped.max(controls.steps);
        self.controls = controls;
    }

    /// `elapsed` more time has gone by. The clock moves on by at most one tick, and only when the workbook is `ready`:
    /// a model that remembers the tick before would miss one that it never calculated.
    pub fn advance(&mut self, elapsed: Duration, ready: bool) -> bool {
        if !self.controls.running || self.tick == LAST_TICK {
            return false;
        }
        self.owed = self.owed.saturating_add(elapsed);
        let due = ready && self.owed >= self.controls.period;
        if due {
            self.owed -= self.controls.period;
            self.tick += 1;
        }
        self.owed = self.owed.min(self.controls.period.saturating_add(LONGEST_DEBT));
        due
    }
}

#[cfg(test)]
pub(crate) fn strings(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|&text| text.to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls(texts: &[&str]) -> Controls {
        Controls::read(&strings(texts)).unwrap().1
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn arguments_have_defaults_and_wrong_ones_are_refused() {
        assert_eq!(controls(&["m", "tick"]), controls(&["m", "tick", "1", "TRUE", "0", ""]));
        assert_eq!(controls(&["m", "tick", "0,5", "FALSCH"]), controls(&["m", "tick", "0.5", "FALSE"]));
        for wrong in [
            &["", "tick"][..], &["m"], &["m", "price"], &["m", "tick", "0"], &["m", "tick", "-1"], &["m", "tick", "x"],
            &["m", "tick", "1", "yes"], &["m", "tick", "1", "TRUE", "-1"], &["m", "tick", "1", "TRUE", "0", "0", "0"],
        ] {
            assert_eq!(Controls::read(&strings(wrong)), None, "{wrong:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn it_counts_one_at_a_time_and_only_for_a_ready_workbook() {
        let mut ticker = Ticker::new(controls(&["m", "tick", "4"]));
        let ms = Duration::from_millis;
        assert!(!ticker.advance(ms(249), true) && ticker.advance(ms(1), true));
        // A minute of calculation: one tick, then the second that is owed, and no more.
        assert!(!ticker.advance(Duration::from_secs(60), false));
        let caught_up = (0..100).filter(|_| ticker.advance(Duration::ZERO, true)).count();
        assert_eq!((caught_up, ticker.tick()), (5, 6));
        ticker.change(controls(&["m", "tick", "4", "FALSE", "7"]));
        assert_eq!(ticker.tick(), 6);
        assert!(!ticker.advance(Duration::from_secs(1), true));
        for (steps, tick) in [("8", 7), ("7", 7), ("8", 7), ("9", 8)] {
            ticker.change(controls(&["m", "tick", "4", "FALSE", steps]));
            assert_eq!(ticker.tick(), tick, "Undo and Redo of step 8 are no steps");
        }
        ticker.change(controls(&["m", "tick", "4", "FALSE", "10", "1"]));
        assert_eq!((ticker.tick(), ticker.resets()), (0, 1));
        assert_eq!(Ticker::resume(controls(&["m", "tick"]), 6).tick(), 6);
    }
}
