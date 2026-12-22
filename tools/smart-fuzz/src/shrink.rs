//! From a failing case to a small one. The fuzzer says how its cases can be cut ([`Reduce`]) and the
//! [`Shrinker`] decides which cut to try next. It hands out candidates in groups and is told later which
//! still fail, so a judge that answers thousands of questions at once is used as well as one that answers
//! in place ([`minimize`]).

use std::collections::BTreeSet;

/// How cases of one kind become smaller.
pub trait Reduce {
    type Case: Clone;
    type Cut;

    /// The cuts worth trying on `case`, the largest first. Every cut must lead to a simpler case, by an order
    /// that has no endless descent, or the search does not end.
    fn cuts(&self, case: &Self::Case) -> Vec<Self::Cut>;

    /// `case` with the cut made; `None` when that gives no case.
    fn apply(&self, case: &Self::Case, cut: &Self::Cut) -> Option<Self::Case>;

    /// A name for the case, equal for equal cases: a case is tried once.
    fn name(&self, case: &Self::Case) -> u64;
}

/// Runs to cut out of a list of `length`: the whole, then halves, quarters and so on down to single elements,
/// the last ones first because later elements more often depend on earlier ones.
pub fn runs(length: usize) -> impl Iterator<Item = (usize, usize)> {
    let mut size = length;
    std::iter::from_fn(move || {
        (size > 0).then(|| {
            let this = size;
            size /= 2;
            (0..length.div_ceil(this)).rev().map(move |i| {
                let first = i * this;
                (first, this.min(length - first))
            })
        })
    })
    .flatten()
}

/// What the judge said of a candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It shows the same fault.
    Fails,
    Passes,
    /// No answer; it may be proposed again.
    Unanswered,
}

struct Proposed<C> {
    ticket: u64,
    case: C,
    /// Its place among the cuts, where the search goes on when this one is taken.
    place: usize,
}

/// The search. Ask [`Shrinker::propose`], judge, tell [`Shrinker::answer`], until nothing is proposed.
pub struct Shrinker<R: Reduce> {
    reduce: R,
    best: R::Case,
    cuts: Vec<R::Cut>,
    place: usize,
    /// Whether a cut was taken since the last pass over all cuts began.
    progress: bool,
    tried: BTreeSet<u64>,
    open: Vec<Proposed<R::Case>>,
    next_ticket: u64,
}

impl<R: Reduce> Shrinker<R> {
    /// Starts from `case`, which fails.
    pub fn new(reduce: R, case: R::Case) -> Self {
        let cuts = reduce.cuts(&case);
        let tried = BTreeSet::from([reduce.name(&case)]);
        Self {
            reduce,
            best: case,
            cuts,
            place: 0,
            progress: false,
            tried,
            open: Vec::new(),
            next_ticket: 0,
        }
    }

    /// The smallest failing case so far.
    pub fn best(&self) -> &R::Case {
        &self.best
    }

    pub fn into_best(self) -> R::Case {
        self.best
    }

    /// Up to `count` cases to judge, each with the ticket its answer is given under. None while answers are
    /// owed means wait; none with nothing owed means `best` can be cut no further.
    pub fn propose(&mut self, count: usize) -> Vec<(u64, R::Case)> {
        let mut out = Vec::new();
        while out.len() < count {
            if self.place == self.cuts.len() {
                // A new pass starts only when this one's answers are in: they decide whether there is one.
                if !self.progress || !self.open.is_empty() {
                    break;
                }
                self.progress = false;
                self.place = 0;
                continue;
            }
            let place = self.place;
            self.place += 1;
            let Some(case) = self.reduce.apply(&self.best, &self.cuts[place]) else {
                continue;
            };
            if !self.tried.insert(self.reduce.name(&case)) {
                continue;
            }
            let ticket = self.next_ticket;
            self.next_ticket += 1;
            self.open.push(Proposed {
                ticket,
                case: case.clone(),
                place,
            });
            out.push((ticket, case));
        }
        out
    }

    /// The answers to proposed cases, in any order and in any groups. The first failing one among a group is
    /// taken, being the largest cut, and what else was proposed from the old case is dropped.
    pub fn answer(&mut self, verdicts: &[(u64, Verdict)]) {
        let mut taken: Option<Proposed<R::Case>> = None;
        for (ticket, verdict) in verdicts {
            let Some(index) = self.open.iter().position(|open| open.ticket == *ticket) else {
                continue;
            };
            let proposed = self.open.remove(index);
            match verdict {
                Verdict::Passes => {}
                Verdict::Unanswered => {
                    self.tried.remove(&self.reduce.name(&proposed.case));
                    self.progress = true;
                }
                Verdict::Fails => {
                    if taken
                        .as_ref()
                        .is_none_or(|held| proposed.ticket < held.ticket)
                    {
                        taken = Some(proposed);
                    }
                }
            }
        }
        if let Some(taken) = taken {
            for dropped in self.open.drain(..) {
                self.tried.remove(&self.reduce.name(&dropped.case));
            }
            self.best = taken.case;
            self.cuts = self.reduce.cuts(&self.best);
            self.place = taken.place.min(self.cuts.len());
            self.progress = true;
        }
    }
}

/// Shrinks with a judge that answers at once, asking it at most `limit` times.
pub fn minimize<R: Reduce>(
    reduce: R,
    case: R::Case,
    limit: usize,
    mut fails: impl FnMut(&R::Case) -> bool,
) -> R::Case {
    let mut shrinker = Shrinker::new(reduce, case);
    for _ in 0..limit {
        let Some((ticket, candidate)) = shrinker.propose(1).pop() else {
            break;
        };
        let verdict = if fails(&candidate) {
            Verdict::Fails
        } else {
            Verdict::Passes
        };
        shrinker.answer(&[(ticket, verdict)]);
    }
    shrinker.into_best()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::choices::ChoiceCuts;

    #[test]
    fn runs_cover_a_list_at_every_size() {
        let expected = [
            (0, 5),
            (4, 1),
            (2, 2),
            (0, 2),
            (4, 1),
            (3, 1),
            (2, 1),
            (1, 1),
            (0, 1),
        ];
        assert_eq!(runs(5).collect::<Vec<_>>(), expected);
        assert_eq!(runs(0).count(), 0);
    }

    fn fails(case: &[u64]) -> bool {
        case.contains(&7) && case.iter().filter(|value| **value == 3).count() >= 2
    }

    /// Batches of 64, answered late and with every third question lost at first.
    #[test]
    fn a_batched_judge_that_loses_answers_reaches_the_same_case() {
        let case: Vec<u64> = (0..60).map(|i| [3, 9, 1, 7, 5][i % 5]).collect();
        let mut shrinker = Shrinker::new(ChoiceCuts, case.clone());
        let mut asked = 0u64;
        loop {
            let proposed = shrinker.propose(64);
            if proposed.is_empty() {
                break;
            }
            let answers: Vec<_> = proposed
                .iter()
                .map(|(ticket, case)| {
                    asked += 1;
                    let verdict = match (asked.is_multiple_of(3) && asked < 200, fails(case)) {
                        (true, _) => Verdict::Unanswered,
                        (_, true) => Verdict::Fails,
                        _ => Verdict::Passes,
                    };
                    (*ticket, verdict)
                })
                .collect();
            shrinker.answer(&answers);
            assert!(asked < 20_000, "it ends");
        }
        let mut best = shrinker.into_best();
        best.sort_unstable();
        assert_eq!(best, [3, 3, 7]);
        let mut direct = minimize(ChoiceCuts, case, 20_000, |case| fails(case));
        direct.sort_unstable();
        assert_eq!(direct, [3, 3, 7]);
    }
}
