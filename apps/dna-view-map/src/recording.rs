//! What the view saw the model's cells show, tick by tick, and how a scope draws it. Every number comes from an
//! answer of the engine for one calculation, so all channels of one tick belong together. A tick that the window
//! never saw is counted as missed, not filled in.

use super::*;
use std::collections::BTreeMap;

/// The most ticks that are kept. The oldest fifth goes when there are more.
const KEPT: usize = 5_000;

/// The ticks from one start of the clock to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Run {
    pub ticks: Vec<f64>,
    /// One number for each tick. `NAN` where the cell showed no number, or was not there yet.
    pub series: BTreeMap<Key, Vec<f64>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Recording {
    pub workbook: Option<WorkbookId>,
    pub now: Run,
    /// The run before, to compare with.
    pub before: Option<Run>,
    pub missed: u64,
}

impl Recording {
    /// Goes along with cells that have moved. What nobody can tell the place of is let go, or it would be taken for
    /// what stands there now.
    pub fn moved(&mut self, to: impl Fn(Key) -> Option<Key>) {
        for run in std::iter::once(&mut self.now).chain(&mut self.before) {
            run.series = std::mem::take(&mut run.series).into_iter().filter_map(|(at, series)| Some((to(at)?, series))).collect();
        }
    }

    /// Takes the values of one calculation. `tick` is `None` in a model without a clock: each calculation that
    /// changes something then counts as one. A value is `NAN` where the cell shows no number.
    pub fn take(&mut self, workbook: WorkbookId, tick: Option<f64>, values: impl IntoIterator<Item = (Key, f64)>) {
        if self.workbook != Some(workbook) {
            *self = Self { workbook: Some(workbook), ..Self::default() };
        }
        let last = self.now.ticks.last().copied();
        let tick = tick.unwrap_or_else(|| last.map_or(0.0, |last| last + 1.0));
        if last.is_some_and(|last| tick < last) {
            self.before = Some(std::mem::take(&mut self.now)).filter(|run| run.ticks.len() > 1);
            self.missed = 0;
        } else if let Some(last) = last && tick > last + 1.0 {
            self.missed += (tick - last - 1.0) as u64;
        }
        // Another calculation within the same tick, after an edit: its values stand for the tick.
        let again = self.now.ticks.last() == Some(&tick);
        if !again {
            self.now.ticks.push(tick);
        }
        let count = self.now.ticks.len();
        for (at, value) in values {
            // A cell that never showed a number has nothing to draw.
            if value.is_nan() && !self.now.series.contains_key(&at) {
                continue;
            }
            let series = self.now.series.entry(at).or_default();
            series.resize(count - 1, f64::NAN);
            series.push(value);
        }
        for series in self.now.series.values_mut() {
            series.resize(count, f64::NAN);
        }
        if count > KEPT {
            self.now.ticks.drain(..KEPT / 5);
            for series in self.now.series.values_mut() {
                series.drain(..KEPT / 5);
            }
        }
    }
}

/// When a scope starts to draw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Trigger {
    /// The newest ticks, moving along.
    #[default]
    Free,
    /// From where the first channel last passed this level upwards, or downwards.
    Rises(f64),
    Falls(f64),
}

/// The part of a run that a scope shows, `span` ticks or everything, and where in the run its trigger is.
pub(super) fn window(run: &Run, first: Option<Key>, span: Option<usize>, trigger: Trigger) -> (std::ops::Range<usize>, Option<usize>) {
    let count = run.ticks.len();
    let span = span.unwrap_or(count).min(count);
    let newest = (count - span..count, None);
    let (level, up) = match trigger {
        Trigger::Free => return newest,
        Trigger::Rises(level) => (level, true),
        Trigger::Falls(level) => (level, false),
    };
    let Some(series) = first.and_then(|at| run.series.get(&at)) else { return newest };
    let passes = |at: usize| {
        let (before, now) = (series[at - 1], series[at]);
        if up { before < level && now >= level } else { before > level && now <= level }
    };
    let ahead = span / 10;
    let mut crossings = (1..count).rev().filter(|&at| passes(at)).peekable();
    // The last pass that has a whole screen after it, or the first one there was.
    let newest_pass = crossings.peek().copied();
    let whole = crossings.find(|&at| at.saturating_sub(ahead) + span <= count);
    match whole.or(newest_pass) {
        Some(at) => {
            let start = at.saturating_sub(ahead);
            (start..(start + span).min(count), Some(at))
        }
        None => newest,
    }
}

/// The lowest and highest number of these series, `None` where there is none.
pub(super) fn bounds<'a>(series: impl IntoIterator<Item = &'a [f64]>) -> Option<(f64, f64)> {
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for value in series.into_iter().flatten().filter(|value| value.is_finite()) {
        (low, high) = (low.min(*value), high.max(*value));
    }
    (low <= high).then_some((low, high))
}

/// Round numbers around the values, and the step between the lines of a scale.
pub(super) fn scale((low, high): (f64, f64)) -> (f64, f64, f64) {
    let (low, high) = if high - low > (low.abs() + high.abs()) * 1e-12 { (low, high) } else {
        let room = if low == 0.0 { 1.0 } else { low.abs() / 2.0 };
        (low - room, high + room)
    };
    let rough = (high - low) / 4.0;
    let power = 10_f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|times| times * power).find(|step| *step >= rough).unwrap_or(rough);
    ((low / step).floor() * step, (high / step).ceil() * step, step)
}

/// The width and height of a plot in its own units. The page stretches it to the room there is.
pub(super) const PLOT: (f64, f64) = (1000.0, 300.0);

/// A trace: each value stands until the next tick, as it does in the workbook. Breaks where there is no number.
/// `ticks` is the span of the horizontal scale.
pub(super) fn trace(ticks: &[f64], values: &[f64], (first, last): (f64, f64), (low, high): (f64, f64)) -> String {
    let across = |tick: f64| (tick - first) / (last - first).max(1.0) * PLOT.0;
    let up = |value: f64| PLOT.1 - (value - low) / (high - low) * PLOT.1;
    let steps = values.len() <= 160;
    let mut path = String::new();
    let mut drawing = false;
    for (tick, value) in ticks.iter().zip(values) {
        if !value.is_finite() {
            drawing = false;
            continue;
        }
        let (x, y) = (across(*tick), up(*value));
        match (drawing, steps) {
            (false, _) => path.push_str(&format!("M{x:.1} {y:.1}")),
            (true, true) => path.push_str(&format!("H{x:.1}V{y:.1}")),
            (true, false) => path.push_str(&format!("L{x:.1} {y:.1}")),
        }
        drawing = true;
    }
    // One value alone is a short line, or it would not be seen.
    if values.iter().filter(|value| value.is_finite()).count() == 1 {
        path.push_str("h6");
    }
    path
}

/// One channel against another.
pub(super) fn orbit(across: &[f64], up: &[f64], (left, right): (f64, f64), (low, high): (f64, f64)) -> String {
    let mut path = String::new();
    for (x, y) in across.iter().zip(up).filter(|(x, y)| x.is_finite() && y.is_finite()) {
        let x = (x - left) / (right - left) * PLOT.0;
        let y = PLOT.1 - (y - low) / (high - low) * PLOT.1;
        path.push_str(&format!("{}{x:.1} {y:.1}", if path.is_empty() { "M" } else { "L" }));
    }
    path
}

/// A small line of the newest values, 100 by 20.
pub(super) fn spark(values: &[f64]) -> String {
    let values = &values[values.len().saturating_sub(80)..];
    let Some((low, high)) = bounds([values]) else { return String::new() };
    let span = if high > low { high - low } else { 1.0 };
    let mut path = String::new();
    for (at, value) in values.iter().enumerate().filter(|(_, value)| value.is_finite()) {
        let x = at as f64 / (values.len() - 1).max(1) as f64 * 100.0;
        let y = 18.0 - (value - low) / span * 16.0;
        path.push_str(&format!("{}{x:.1} {y:.1}", if path.is_empty() { "M" } else { "L" }));
    }
    path
}

/// A number as short as it can be for reading at a glance; the workbook's cell has all its digits.
pub(super) fn short(value: f64) -> String {
    if !value.is_finite() {
        return "–".into();
    }
    let size = value.abs();
    if size != 0.0 && !(1e-4..1e9).contains(&size) {
        return format!("{value:.3e}");
    }
    let places = if size >= 1000.0 { 0 } else if size >= 100.0 { 1 } else if size >= 1.0 { 3 } else { 4 };
    let text = format!("{value:.places$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').into() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOK: WorkbookId = WorkbookId(1);

    fn at(row: u32) -> Key {
        Key(0, 0, row, 1)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_recording_keeps_ticks_apart_from_edits_and_runs_apart_from_each_other() {
        let mut log = Recording::default();
        for (tick, value) in [(0.0, 5.0), (1.0, 6.0), (1.0, 7.0), (4.0, 8.0)] {
            log.take(BOOK, Some(tick), [(at(1), value)]);
        }
        assert_eq!((log.now.ticks.as_slice(), log.now.series[&at(1)].as_slice()), (&[0.0, 1.0, 4.0][..], &[5.0, 7.0, 8.0][..]));
        assert_eq!(log.missed, 2);
        log.take(BOOK, Some(0.0), [(at(1), 5.0), (at(2), 1.0)]);
        assert_eq!((log.before.as_ref().unwrap().ticks.len(), log.now.ticks.len(), log.missed), (3, 1, 0));
        // A cell that is added later has no numbers before it.
        log.take(BOOK, Some(1.0), [(at(1), 6.0), (at(3), 2.0)]);
        assert!(log.now.series[&at(3)][0].is_nan() && log.now.series[&at(2)][1].is_nan());
        log.take(WorkbookId(2), None, [(at(1), 1.0)]);
        assert_eq!((log.now.ticks.len(), &log.before), (1, &None));
        // An error within a tick takes the number away, and a cell that never had one is not kept.
        log.take(WorkbookId(2), Some(0.0), [(at(1), f64::NAN), (at(2), f64::NAN)]);
        assert_eq!((log.now.ticks.len(), log.now.series.len()), (1, 1));
        assert!(log.now.series[&at(1)][0].is_nan());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_trigger_starts_the_picture_where_the_first_channel_passes_the_level() {
        let wave: Vec<f64> = (0..100).map(|tick| f64::from(tick % 20)).collect();
        let run = Run { ticks: (0..100).map(f64::from).collect(), series: BTreeMap::from([(at(1), wave)]) };
        assert_eq!(window(&run, Some(at(1)), Some(30), Trigger::Free), (70..100, None));
        assert_eq!(window(&run, Some(at(1)), Some(30), Trigger::Rises(10.0)), (67..97, Some(70)));
        assert_eq!(window(&run, Some(at(1)), Some(30), Trigger::Falls(10.0)), (57..87, Some(60)));
        assert_eq!(window(&run, Some(at(1)), Some(30), Trigger::Rises(50.0)), (70..100, None), "a level it never passes");
        assert_eq!(window(&run, None, None, Trigger::Free), (0..100, None));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn traces_stand_until_the_next_tick_and_break_without_a_number() {
        let path = trace(&[0.0, 1.0, 2.0, 3.0], &[0.0, 10.0, f64::NAN, 5.0], (0.0, 4.0), (0.0, 10.0));
        assert_eq!(path, "M0.0 300.0H250.0V0.0M750.0 150.0");
        assert_eq!(scale((0.0, 97.0)), (0.0, 100.0, 25.0));
        assert_eq!(scale((5.0, 5.0)).0, 2.0);
        assert_eq!((short(0.1 + 0.2), short(1234.56), short(-2.0), short(1e-9)), ("0.3".into(), "1235".into(), "-2".into(), "1.000e-9".into()));
    }
}
