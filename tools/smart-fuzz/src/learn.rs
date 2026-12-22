//! Which generators are worth their cost. An arm is a generator, named by a path such as
//! `edit/structure/insert-rows` or `money/RATE/number/near-integer`. Its rate is what it found for each
//! second it cost: new distinct findings, and new behaviours at a smaller weight. A repeat of a known finding
//! earns nothing. An arm with little record of its own is rated as its parent is, so what one function
//! or edit teaches passes to its relatives. Old results fade, and every arm keeps a share, so
//! that one that has gone quiet can come back.
//!
//! The state is a sorted text file, so runs on different days and machines build on each other.

use std::collections::{BTreeMap, BTreeSet};

const FORMAT: &str = "smart-fuzz-arms/1";

/// What a batch of an arm's cases gave.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Observation {
    pub cases: u64,
    /// Findings not known before.
    pub findings: u64,
    /// Behaviours not seen before.
    pub behaviours: u64,
    pub seconds: f64,
}

/// How the arms are rated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// What a new behaviour is worth beside a new finding, which is worth 1.
    pub behaviour_worth: f64,
    /// The seconds of its own record at which an arm counts as much as its parent.
    pub prior_seconds: f64,
    /// The seconds after which what an arm showed before counts half.
    pub half_life_seconds: f64,
    /// The part of every budget shared out equally.
    pub floor: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            behaviour_worth: 0.02,
            prior_seconds: 5.0,
            half_life_seconds: 600.0,
            floor: 0.2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Record {
    cases: f64,
    findings: f64,
    behaviours: f64,
    seconds: f64,
}

/// The arms and their records.
#[derive(Clone, Debug, Default)]
pub struct Arms {
    rules: Rules,
    /// Every arm and every parent of one; the root is the empty path.
    records: BTreeMap<String, Record>,
    arms: BTreeSet<String>,
}

fn parent(path: &str) -> Option<&str> {
    match path.rfind('/') {
        Some(at) => Some(&path[..at]),
        None => (!path.is_empty()).then_some(""),
    }
}

impl Arms {
    pub fn new(rules: Rules) -> Self {
        Self {
            rules,
            ..Self::default()
        }
    }

    /// Declares an arm. Only declared arms are given work; a loaded record of any other is kept.
    pub fn declare(&mut self, arm: &str) {
        debug_assert!(!arm.is_empty() && !arm.contains(['\t', '\n']));
        self.arms.insert(arm.to_owned());
    }

    /// Records what `arm`'s cases gave, in it and in every parent of it.
    pub fn observe(&mut self, arm: &str, observed: Observation) {
        let seconds = observed.seconds.max(1e-6);
        let mut at = Some(arm);
        while let Some(path) = at {
            let record = self.records.entry(path.to_owned()).or_default();
            // Half at the half-life, without a power: h / (h + t).
            let keep = self.rules.half_life_seconds / (self.rules.half_life_seconds + seconds);
            record.cases = record.cases * keep + observed.cases as f64;
            record.findings = record.findings * keep + observed.findings as f64;
            record.behaviours = record.behaviours * keep + observed.behaviours as f64;
            record.seconds = record.seconds * keep + seconds;
            at = parent(path);
        }
    }

    /// An arm's rate: its worth for each second, drawn towards its parent's while its record is short.
    pub fn rate(&self, path: &str) -> f64 {
        let above = parent(path).map_or(1e-3, |parent| self.rate(parent));
        let record = self.records.get(path).copied().unwrap_or_default();
        let worth = record.findings + self.rules.behaviour_worth * record.behaviours;
        (worth + self.rules.prior_seconds * above) / (record.seconds + self.rules.prior_seconds)
    }

    /// Shares `budget` cases among the declared arms; the counts add up to `budget`. When it is smaller than
    /// the number of arms, the part of it shared equally goes to the arms asked least.
    pub fn next(&self, budget: usize) -> Vec<(String, usize)> {
        if self.arms.is_empty() || budget == 0 {
            return Vec::new();
        }
        let rates: Vec<f64> = self.arms.iter().map(|arm| self.rate(arm)).collect();
        let total: f64 = rates.iter().sum();
        let equal = ((budget as f64 * self.rules.floor) as usize).max(1);
        let shared = budget - equal;
        let mut counts: Vec<usize> = rates
            .iter()
            .map(|rate| (shared as f64 * rate / total) as usize)
            .collect();
        // The rest of the rounding goes to the best arms, one each.
        let mut best: Vec<usize> = (0..rates.len()).collect();
        best.sort_by(|a, b| rates[*b].total_cmp(&rates[*a]).then(a.cmp(b)));
        let left = shared.saturating_sub(counts.iter().sum());
        for index in best.iter().cycle().take(left) {
            counts[*index] += 1;
        }
        let asked: Vec<f64> = self
            .arms
            .iter()
            .map(|arm| self.records.get(arm).map_or(0.0, |record| record.cases))
            .collect();
        let mut least: Vec<usize> = (0..rates.len()).collect();
        least.sort_by(|a, b| asked[*a].total_cmp(&asked[*b]).then(a.cmp(b)));
        for index in least.iter().cycle().take(equal) {
            counts[*index] += 1;
        }
        self.arms
            .iter()
            .cloned()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    /// The records as sorted text: path, cases, findings, behaviours, seconds.
    pub fn to_text(&self) -> String {
        let mut text = format!("{FORMAT}\n");
        for (path, record) in &self.records {
            let Record {
                cases,
                findings,
                behaviours,
                seconds,
            } = record;
            text += &format!("{path}\t{cases:.3}\t{findings:.6}\t{behaviours:.6}\t{seconds:.6}\n");
        }
        text
    }

    /// Replaces the records by those `to_text` wrote. The declared arms stay.
    pub fn load(&mut self, text: &str) -> Result<(), String> {
        let mut lines = text.lines();
        if lines.next() != Some(FORMAT) {
            return Err(format!("the arms file does not start with {FORMAT}"));
        }
        let mut records = BTreeMap::new();
        for line in lines.filter(|line| !line.is_empty()) {
            let bad = || format!("not a line of an arms file: {line:?}");
            let fields: Vec<&str> = line.split('\t').collect();
            let [path, numbers @ ..] = fields.as_slice() else {
                return Err(bad());
            };
            let numbers: Vec<f64> = numbers
                .iter()
                .map(|field| {
                    field
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite() && *n >= 0.0)
                })
                .collect::<Option<_>>()
                .ok_or_else(bad)?;
            let [cases, findings, behaviours, seconds] = numbers[..] else {
                return Err(bad());
            };
            records.insert(
                (*path).to_owned(),
                Record {
                    cases,
                    findings,
                    behaviours,
                    seconds,
                },
            );
        }
        self.records = records;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(cases: u64, findings: u64, seconds: f64) -> Observation {
        Observation {
            cases,
            findings,
            behaviours: 0,
            seconds,
        }
    }

    fn count(plan: &[(String, usize)], arm: &str) -> usize {
        plan.iter()
            .find(|(name, _)| name == arm)
            .map_or(0, |(_, count)| *count)
    }

    #[test]
    fn an_arm_that_finds_gets_more_and_none_gets_nothing() {
        let mut arms = Arms::default();
        for arm in ["money/RATE", "money/IRR", "text/LEFT", "text/MID"] {
            arms.declare(arm);
        }
        arms.observe("money/RATE", seen(100, 5, 10.0));
        arms.observe("text/LEFT", seen(100, 0, 10.0));
        let plan = arms.next(1000);
        assert_eq!(plan.iter().map(|(_, count)| count).sum::<usize>(), 1000);
        // IRR has no record of its own: it takes after its family.
        assert!(count(&plan, "money/RATE") > count(&plan, "money/IRR"));
        assert!(count(&plan, "money/IRR") > 2 * count(&plan, "text/MID"));
        assert!(count(&plan, "text/LEFT") >= 50, "{plan:?}");
        // A budget below the number of arms still reaches the ones not asked.
        assert_eq!(arms.next(1), [("money/IRR".to_owned(), 1)]);
    }

    #[test]
    fn old_results_fade_and_the_text_keeps_the_state() {
        let mut arms = Arms::default();
        arms.declare("a");
        arms.observe("a", seen(10, 3, 1.0));
        let fresh = arms.rate("a");
        for _ in 0..50 {
            arms.observe("a", seen(10, 0, 60.0));
        }
        assert!(arms.rate("a") < fresh / 100.0);
        let mut again = Arms::default();
        again.load(&arms.to_text()).unwrap();
        assert_eq!(again.to_text(), arms.to_text());
        assert!(again.load("something else").is_err());
        assert!(again.load("smart-fuzz-arms/1\na\t1\t2\n").is_err());
    }
}
