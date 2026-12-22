//! A case as the list of choices that made it. A generator draws through [`Choices`]; the recorded list
//! replayed gives the same case, a changed list a neighbouring one, and a shorter list with smaller numbers a
//! simpler one, provided the generator puts its simplest option first. So any generator can be changed and
//! shrunk with no code of its own.
//!
//! The list means something only to the generator that drew it, and only until that changes. A fuzzer
//! whose cases have a lasting form of their own should keep and shrink that instead.

use crate::rng::Rng;
use crate::shrink::Reduce;

/// Draws, recorded; from a list first, then from `rng`, or zeros when there is none.
#[derive(Clone, Debug)]
pub struct Choices {
    given: Vec<u64>,
    drawn: Vec<u64>,
    rng: Option<Rng>,
}

impl Choices {
    pub fn random(rng: Rng) -> Self {
        Self {
            given: Vec::new(),
            drawn: Vec::new(),
            rng: Some(rng),
        }
    }

    /// The case of `given`. Past its end every choice is 0, the simplest.
    pub fn replay(given: Vec<u64>) -> Self {
        Self {
            given,
            drawn: Vec::new(),
            rng: None,
        }
    }

    /// A choice in `0..upper`. A replayed number past the range is taken as the last option.
    pub fn below(&mut self, upper: u64) -> u64 {
        let last = upper.max(1) - 1;
        let value = match (self.given.get(self.drawn.len()), &mut self.rng) {
            (Some(value), _) => (*value).min(last),
            (None, Some(rng)) => rng.below(upper as usize) as u64,
            (None, None) => 0,
        };
        self.drawn.push(value);
        value
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }

    /// Whether a list goes on. Asked before each element, so that cutting the element's choices out of the
    /// record, this one with them, cuts the element.
    pub fn more(&mut self, percent: u64) -> bool {
        self.below(100) >= 100 - percent.min(100)
    }

    /// The choices made so far.
    pub fn into_drawn(self) -> Vec<u64> {
        self.drawn
    }
}

/// How a list of choices becomes simpler: a run cut out, a number made 0, halved, or one less.
#[derive(Clone, Copy, Debug)]
pub enum Cut {
    Remove { first: usize, count: usize },
    Zero(usize),
    Halve(usize),
    Less(usize),
}

/// [`Reduce`] for a list of choices.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChoiceCuts;

impl Reduce for ChoiceCuts {
    type Case = Vec<u64>;
    type Cut = Cut;

    fn cuts(&self, case: &Vec<u64>) -> Vec<Cut> {
        let mut cuts: Vec<Cut> = crate::shrink::runs(case.len())
            .map(|(first, count)| Cut::Remove { first, count })
            .collect();
        for (index, value) in case.iter().enumerate() {
            if *value > 0 {
                cuts.push(Cut::Zero(index));
            }
            if *value > 3 {
                cuts.push(Cut::Halve(index));
            }
            if *value > 1 {
                cuts.push(Cut::Less(index));
            }
        }
        cuts
    }

    fn apply(&self, case: &Vec<u64>, cut: &Cut) -> Option<Vec<u64>> {
        let mut next = case.clone();
        match *cut {
            Cut::Remove { first, count } => {
                next.drain(first..first + count);
            }
            Cut::Zero(index) => next[index] = 0,
            Cut::Halve(index) => next[index] /= 2,
            Cut::Less(index) => next[index] -= 1,
        }
        Some(next)
    }

    fn name(&self, case: &Vec<u64>) -> u64 {
        let bytes: Vec<u8> = case.iter().flat_map(|value| value.to_le_bytes()).collect();
        crate::hash64(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shrink::minimize;

    fn list(choices: &mut Choices) -> Vec<u64> {
        let mut out = Vec::new();
        while out.len() < 50 && choices.more(90) {
            out.push(choices.below(1000));
        }
        out
    }

    #[test]
    fn a_record_replays_and_shrinks_to_the_smallest_case() {
        let fails = |given: &Vec<u64>| {
            let values = list(&mut Choices::replay(given.clone()));
            values.iter().any(|value| *value >= 137)
        };
        let given = (0..)
            .map(|seed| {
                let mut choices = Choices::random(Rng::from_seed(seed));
                let made = list(&mut choices);
                let given = choices.into_drawn();
                assert_eq!(list(&mut Choices::replay(given.clone())), made);
                given
            })
            .find(fails)
            .unwrap();
        let small = minimize(ChoiceCuts, given, 5000, fails);
        assert_eq!(list(&mut Choices::replay(small)), [137]);
    }
}
