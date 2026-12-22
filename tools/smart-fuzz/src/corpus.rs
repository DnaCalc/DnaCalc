//! The cases that showed something new. A behaviour is a number the fuzzer supplies: a covered place in the
//! code, a route through a kernel, a kind of outcome. A case is kept when it shows one no kept case has
//! shown, and is picked to be changed more often when its behaviours are rare and it has been picked little.

use crate::rng::Rng;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Entry<C> {
    case: C,
    /// Those it was the first to show. Its others were seen before, so they are hardly rarer.
    first: Vec<u64>,
    picked: u32,
}

/// The kept cases and how often every behaviour was seen, in all cases and not only the kept.
#[derive(Clone, Debug)]
pub struct Corpus<C> {
    entries: Vec<Entry<C>>,
    seen: BTreeMap<u64, u32>,
}

impl<C> Default for Corpus<C> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            seen: BTreeMap::new(),
        }
    }
}

impl<C> Corpus<C> {
    /// Counts a run case's behaviours and keeps the case when some are new; how many were.
    pub fn offer(&mut self, case: C, mut behaviours: Vec<u64>) -> usize {
        behaviours.sort_unstable();
        behaviours.dedup();
        let mut first = Vec::new();
        for behaviour in behaviours {
            let count = self.seen.entry(behaviour).or_insert(0);
            if *count == 0 {
                first.push(behaviour);
            }
            *count = count.saturating_add(1);
        }
        let new = first.len();
        if new > 0 {
            self.entries.push(Entry {
                case,
                first,
                picked: 0,
            });
        }
        new
    }

    /// A kept case to change next.
    pub fn pick(&mut self, rng: &mut Rng) -> Option<&C> {
        let weights: Vec<f64> = self
            .entries
            .iter()
            .map(|entry| {
                let rarest = entry.first.iter().map(|b| self.seen[b]).min();
                1.0 / (f64::from(rarest.unwrap_or(1)) * f64::from(1 + entry.picked))
            })
            .collect();
        let entry = &mut self.entries[rng.weighted(&weights)?];
        entry.picked += 1;
        Some(&entry.case)
    }

    /// Any kept case, each as likely: the other half of a splice.
    pub fn any(&self, rng: &mut Rng) -> Option<&C> {
        (!self.entries.is_empty()).then(|| &self.entries[rng.below(self.entries.len())].case)
    }

    pub fn cases(&self) -> impl Iterator<Item = &C> {
        self.entries.iter().map(|entry| &entry.case)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How many different behaviours have been seen.
    pub fn behaviours(&self) -> usize {
        self.seen.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_case_is_kept_for_new_behaviour_and_rare_ones_are_picked_more() {
        let mut corpus = Corpus::default();
        assert_eq!(corpus.offer("common", vec![1, 1]), 1);
        assert_eq!(corpus.offer("rare", vec![1, 2]), 1);
        for _ in 0..50 {
            assert_eq!(corpus.offer("again", vec![1]), 0);
        }
        assert_eq!((corpus.len(), corpus.behaviours()), (2, 2));
        let mut rng = Rng::from_seed(1);
        let rare = (0..20)
            .filter(|_| corpus.pick(&mut rng) == Some(&"rare"))
            .count();
        assert!(rare > 14, "{rare} of 20");
    }
}
