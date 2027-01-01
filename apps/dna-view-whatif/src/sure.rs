//! How sure a result is: the model calculated some hundred times, each time with a value for every input that is not
//! sure. The engine draws the values, with DNACALC.UNCERTAIN, and calculates each run. The view puts the results in
//! order and counts.

use crate::asking::{self, Ask, Told, Values, number};
use crate::model::Shown;
use crate::ranges::{self, Ranges, Unsure};
use crate::reading::{Case, Plan, with_values};
use crate::state::State;
use calc_skin::grid::Key;
use calc_skin::query;
use dna_kit::{Live, Session};
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// How often the model is calculated for each line: three times each hundredth of every input's spread.
pub(crate) const RUNS: usize = 300;
/// How many dots stand for them, each as likely as another.
pub(crate) const DOTS: usize = 50;

/// What the runs are for: which inputs move, their value in each run, and the lines that were calculated.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Luck {
    pub inputs: Vec<Unsure>,
    /// For each run, the value of each input.
    pub draws: Arc<Vec<Vec<f64>>>,
    pub lines: Vec<Which>,
    pub results: Vec<Key>,
    /// The cases that were calculated, with their values.
    pub cases: Vec<Case>,
    pub case: Option<String>,
    pub trial: BTreeMap<Key, f64>,
}

/// A line of the picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Which { Now, Case(String), Trial }

/// One result in all runs, from the lowest.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Spread {
    /// The number, its text and its run.
    pub sorted: Vec<(f64, String, usize)>,
    /// Runs without a number, such as an error.
    pub without: usize,
}

impl Spread {
    fn of(shown: impl Iterator<Item = Shown>) -> Self {
        let mut own = Self::default();
        for (run, shown) in shown.enumerate() {
            match shown.number {
                Some(value) => own.sorted.push((value, shown.text, run)),
                None => own.without += 1,
            }
        }
        own.sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        own
    }

    /// One run in ten is lower than the first, and one in ten is higher than the second.
    pub(crate) fn most(&self) -> Option<[&(f64, String, usize); 2]> {
        let tenth = self.sorted.len() / 10;
        Some([self.sorted.get(tenth)?, self.sorted.get(self.sorted.len().checked_sub(1 + tenth)?)?])
    }

    /// Whether the runs differ.
    pub(crate) fn moves(&self) -> bool {
        self.without > 0 && !self.sorted.is_empty() || self.sorted.first().zip(self.sorted.last()).is_some_and(|(low, high)| low.0 != high.0)
    }

    /// The runs that stand for all: from the middle of each of so many equal parts. Runs without a number have no
    /// place, so there are fewer dots then.
    pub(crate) fn dots(&self) -> Vec<&(f64, String, usize)> {
        let all = self.sorted.len() + self.without;
        (0..DOTS).filter_map(|dot| self.sorted.get(((dot as f64 + 0.5) / DOTS as f64 * all as f64) as usize)).collect()
    }

    /// In how many of 100 runs the result is at least `target`. Runs without a number do not reach it.
    pub(crate) fn reaching(&self, target: f64) -> Option<usize> {
        let all = self.sorted.len() + self.without;
        let reached = self.sorted.iter().filter(|(value, _, _)| *value >= target).count();
        (all > 0).then(|| {
            let share = (reached * 100 + all / 2) / all;
            // Not every run and not no run is said as what it is.
            if reached > 0 && reached < all { share.clamp(1, 99) } else { share }
        })
    }
}

/// Where each dot stands: its part of the way along, and its place in the pile there. `places` are parts of 100.
pub(crate) fn piles(places: &[f64], wide: f64) -> Vec<(f64, usize)> {
    let mut held: BTreeMap<i64, usize> = BTreeMap::new();
    places.iter().map(|place| {
        let column = (place / wide).floor() as i64;
        let height = held.entry(column).or_default();
        *height += 1;
        ((column as f64 + 0.5) * wide, *height - 1)
    }).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sure {
    pub about: Luck,
    /// For each line, each result.
    pub spreads: Vec<Vec<Spread>>,
}

impl Sure {
    pub(crate) fn line(&self, which: &Which) -> Option<&[Spread]> {
        self.spreads.get(self.about.lines.iter().position(|own| own == which)?).map(Vec::as_slice)
    }

    /// The values of the inputs in one run.
    pub(crate) fn run(&self, run: usize) -> Vec<(Key, f64)> {
        self.about.draws.get(run).map(|draws| self.about.inputs.iter().map(|input| input.at).zip(draws.iter().copied()).collect()).unwrap_or_default()
    }
}

fn read(told: &Told<Luck>) -> Sure {
    Sure {
        spreads: told.states.chunks(RUNS).map(|runs| {
            (0..told.about.results.len()).map(|result| Spread::of(runs.iter().map(|shown| shown.get(result).cloned().unwrap_or_default()))).collect()
        }).collect(),
        about: told.about.clone(),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Runs {
    pub sure: Memo<Option<Arc<Sure>>>,
    pub refused: Memo<Option<String>>,
}

pub(crate) fn follow(session: Session, state: State, ranges: Memo<Option<Ranges>>, plan: Memo<Option<Plan>>, cases: Memo<Vec<Case>>, whole: Memo<BTreeSet<Key>>) -> Runs {
    let drawing = session.following_with_budget::<query::EvaluateDraftPart>(asking::BUDGET);
    let unsure = Memo::new(move |_| ranges.with(|ranges| ranges.as_ref().map(|ranges| (ranges.table, ranges.sound().cloned().collect::<Vec<_>>()))).unwrap_or_default());
    let failed = RwSignal::new(None::<String>);
    let draws = Memo::new(move |before: Option<&Option<(Vec<Unsure>, Arc<Vec<Vec<f64>>>)>>| {
        let (table, inputs) = unsure.get();
        let first = table?.0.0;
        if inputs.is_empty() {
            return None;
        }
        let formula = ranges::draws(&inputs, RUNS);
        let asked = query::EvaluateDraftPart { at: first, len: formula.encode_utf16().count() - 1, formula, start: 1, calls: false };
        let literal = match drawing.at(Some(asked)) {
            Live::Ready(answer) => answer.body.literal,
            Live::Refused(reason) => { failed.set(Some(dna_kit::refusal_text(reason))); return None }
            _ => return before.cloned().flatten(),
        };
        let values = dna_kit::array_text::values(&literal);
        let rows: Option<Vec<Vec<f64>>> = values.chunks(inputs.len()).map(|row| row.iter().map(|value| value.parse().ok()).collect()).collect();
        match rows.filter(|rows| rows.len() == RUNS) {
            Some(rows) => { failed.set(None); Some((inputs, Arc::new(rows))) }
            None => { failed.set(Some("DNACALC.UNCERTAIN gave no values for these ranges.".into())); None }
        }
    });
    let told = asking::follow(session, Memo::new(move |before: Option<&Option<Ask<Luck>>>| {
        // The runs follow when a mark is let go.
        if state.dragging.get() {
            return before.cloned().flatten();
        }
        let ((inputs, mut draws), plan) = (draws.get()?, plan.get()?);
        // Half a guest is no future where the cell takes whole numbers alone.
        whole.with(|whole| if inputs.iter().any(|input| whole.contains(&input.at)) {
            for run in Arc::make_mut(&mut draws) {
                for (value, _) in run.iter_mut().zip(&inputs).filter(|(_, input)| whole.contains(&input.at)) {
                    *value = value.round();
                }
            }
        });
        let (cases, case, trial) = (cases.get(), state.case.get(), state.trial.get());
        let mut lines: Vec<(Which, Values)> = vec![(Which::Now, vec![])];
        lines.extend(cases.iter().map(|case| (Which::Case(case.name.clone()), case.values.clone())));
        if !trial.is_empty() {
            let base = cases.iter().find(|own| Some(&own.name) == case.as_ref()).map(|case| case.values.clone()).unwrap_or_default();
            lines.push((Which::Trial, with_values(base, trial.iter().map(|(at, value)| (*at, number(*value))))));
        }
        // What a case or a trial sets is decided, so it does not move there.
        let states = lines.iter().flat_map(|(_, values)| draws.iter().map(|run| {
            let moving = inputs.iter().zip(run).filter(|(input, _)| !values.iter().any(|(at, _)| *at == input.at));
            with_values(values.clone(), moving.map(|(input, value)| (input.at, number(*value))))
        }).collect::<Vec<_>>()).collect();
        let results: Vec<Key> = plan.results.iter().map(|result| result.at).collect();
        let about = Luck { inputs, draws, lines: lines.into_iter().map(|(which, _)| which).collect(), results: results.clone(), cases, case, trial };
        Some(Ask { about, states, results })
    }));
    let any = Memo::new(move |_| unsure.with(|(_, inputs)| !inputs.is_empty()));
    let sure = Memo::new(move |_| if any.get() { told.told.get().map(|told| Arc::new(read(&told))) } else { None });
    let refused = Memo::new(move |_| if any.get() { failed.get().or_else(|| told.refused.get()) } else { None });
    Runs { sure, refused }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spread(values: impl Iterator<Item = f64>) -> Spread {
        Spread::of(values.map(|value| Shown { number: value.is_finite().then_some(value), text: value.to_string(), why: None }))
    }

    #[test]
    fn eight_in_ten_lie_between_the_two_ends() {
        let own = spread((0..300).rev().map(f64::from));
        let [low, high] = own.most().unwrap();
        assert_eq!((low.0, high.0), (30.0, 269.0));
        assert_eq!(own.sorted.iter().filter(|(value, _, _)| (low.0..=high.0).contains(value)).count(), 240);
        assert_eq!(own.dots().len(), DOTS);
        assert_eq!((own.dots()[0].0, own.dots()[49].0), (3.0, 297.0));
        assert_eq!(own.dots()[0].2, 296);
    }

    #[test]
    fn a_target_is_reached_in_so_many_of_a_hundred() {
        let own = spread((0..300).map(f64::from));
        assert_eq!([-1.0, 0.0, 1.0, 150.0, 299.0, 300.0].map(|target| own.reaching(target).unwrap()), [100, 100, 99, 50, 1, 0]);
        // An error reaches nothing.
        let half = spread((0..300).map(|value| if value < 150 { f64::NAN } else { 7.0 }));
        assert_eq!((half.reaching(7.0), half.without, half.moves()), (Some(50), 150, true));
        assert_eq!(half.dots().len(), DOTS / 2);
        assert_eq!(spread(std::iter::empty()).reaching(1.0), None);
    }

    #[test]
    fn dots_near_each_other_stand_on_each_other() {
        assert_eq!(piles(&[0.5, 1.5, 2.1, 9.0], 2.0), [(1.0, 0), (1.0, 1), (3.0, 0), (9.0, 0)]);
    }
}
