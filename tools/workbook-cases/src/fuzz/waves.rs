//! The TLA+ model `Waves` (docs/research/state-models/E1-recalculation/Waves.tla) as a judge of what the engine
//! did. The model was read out of the code by hand; that every recorded step is one it allows, and leaves the
//! tables as it says, is what ties its proofs to the engine (dc-v3ikr.19).
//!
//! Each action of the model is an arm of [`Model::step`]. Five things the engine does are not in the model and
//! are allowed here: a result carried over before the first formula is taken, a formula whose own spill changed
//! its size being calculated again, a repair (or, at the limit of waves, a refusal) of results after the work
//! was spent, a formula on a circle of waits that waits only for room and goes on without it, and whole rounds of waves left out when a wave would begin as an earlier one did (dc-v3ikr.34).

use calc_host::{ScheduleRecord, ScheduleStep};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(crate) struct Judged {
    /// Steps compared with the model.
    pub steps: usize,
    /// Recalculations the model does not cover.
    pub outside: usize,
    /// The rule that did not hold, and where.
    pub verdict: Result<(), (&'static str, String)>,
}

/// The variables of the model.
#[derive(Default)]
struct Model {
    /// `order` from `next` on.
    left: VecDeque<u32>,
    ready: VecDeque<u32>,
    waits_on: BTreeMap<u32, u32>,
    waiting: BTreeMap<u32, Vec<u32>>,
    scheduled: BTreeSet<u32>,
    evaluated: BTreeSet<u32>,
    rewave: BTreeSet<u32>,
    waves: u32,
    /// The engine's limit of them for the workbook (`wave_limit`).
    most: u32,
    /// The formulas each wave had to calculate again, by the waves before it.
    roots: BTreeMap<u32, BTreeSet<u32>>,
    /// Waves were left out just now.
    skipped: bool,
    current: Option<u32>,
    /// Formulas that are to be staged without an evaluation.
    owed: BTreeSet<u32>,
    refusing: bool,
    /// The owed formulas have a result, which a refusal replaces.
    rejecting: bool,
    taken: bool,
    done: bool,
}

pub(crate) fn follow(records: &[ScheduleRecord]) -> Judged {
    let mut judged = Judged {
        steps: 0,
        outside: 0,
        verdict: Ok(()),
    };
    let mut model = None;
    for (at, record) in records.iter().enumerate() {
        if let ScheduleStep::Begin(most) = record.step {
            model = Some(Model { most, ..Model::default() });
        }
        let Some(held) = &mut model else { continue };
        if record.outside.is_some() {
            judged.outside += 1;
            model = None;
            continue;
        }
        judged.steps += 1;
        if let Err(rule) = held.step(record).and_then(|()| held.agrees(record)) {
            let from = at.saturating_sub(6);
            judged.verdict = Err((
                rule,
                format!("{rule}, at step {at}: {:?}", &records[from..=at]),
            ));
            break;
        }
    }
    judged
}

/// The recalculations of at most `most` formulas as traces that `everystate conform` compares with `Waves.tla`
/// itself, each with its configuration. A trace gives the queue, the waits and the next wave after every step.
///
/// The model numbers the formulas in the order they are taken and orders every wave by those numbers, so a
/// recalculation whose waves order two formulas differently, or that takes a step not in the model, has none.
pub(crate) fn traces(records: &[ScheduleRecord], most: usize) -> Vec<(String, String)> {
    let starts = records.split(|record| matches!(record.step, ScheduleStep::Begin(_)));
    let begins = records.iter().filter(|r| matches!(r.step, ScheduleStep::Begin(_)));
    begins
        .zip(starts.skip(1))
        .filter_map(|(begin, rest)| trace(begin, rest, most))
        .collect()
}

fn trace(begin: &ScheduleRecord, rest: &[ScheduleRecord], most: usize) -> Option<(String, String)> {
    use ScheduleStep::*;
    let spent = rest.iter().position(|record| record.step == Spent)?;
    let rest = &rest[..=spent];
    if begin.outside.is_some()
        || matches!(rest.first()?.step, Stage(_))
        || rest.iter().any(|r| {
            r.outside.is_some()
                || matches!(r.step, Stuck(_) | Settle { .. } | Skip(_) | Refuse(_) | Reject(_) | Repair)
        })
        || rest
            .iter()
            .any(|r| matches!(r.step, Stage(node) if r.again.contains(&node)))
    {
        return None;
    }
    let mut order = begin.left.clone();
    for record in rest {
        for node in
            (record.left.iter().chain(&record.again)).chain(record.waits.iter().map(|w| &w.1))
        {
            if !order.contains(node) {
                order.push(*node);
            }
        }
    }
    let number = |node: &u32| {
        order
            .iter()
            .position(|held| held == node)
            .map_or(0, |at| at + 1)
    };
    let numbers = |nodes: &[u32]| nodes.iter().map(number).collect::<Vec<_>>();
    if order.len() > most || (rest.iter()).any(|r| r.step == Wave && !numbers(&r.left).is_sorted())
    {
        return None;
    }
    let mut lines = String::new();
    // The formulas of a circle are staged by one action of the model: its state is seen after the last.
    let mut owed = 0;
    let mut evaluated = BTreeSet::new();
    for record in std::iter::once(begin).chain(rest) {
        if record.step == Wave {
            evaluated.retain(|node| !record.left.contains(node));
        } else if let Stage(node) = record.step {
            evaluated.insert(node);
        }
        match &record.step {
            Cycle(members) => owed = members.len(),
            Stage(_) if owed > 0 => owed -= 1,
            _ => {}
        }
        if owed > 0 {
            continue;
        }
        let mut waits = vec![0; order.len()];
        for (node, on) in &record.waits {
            waits[number(node) - 1] = number(on);
        }
        let current = match &record.step {
            Take(node) => number(node),
            _ => 0,
        };
        let state = json!({
            "ready": numbers(&record.ready),
            "waitsOn": waits,
            "rewave": numbers(&record.again),
            "evaluated": evaluated.iter().map(number).collect::<Vec<_>>(),
            "current": current,
            "done": record.step == Spent,
        });
        lines.push_str(&json!({ "state": state }).to_string());
        lines.push('\n');
    }
    let set = |count: usize| {
        (1..=count)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let ScheduleStep::Begin(most_waves) = begin.step else { return None };
    let (nodes, dirty) = (set(order.len()), set(begin.left.len()));
    let config = format!(
        "SPECIFICATION Spec\nCONSTANTS\n  Nodes = {{{nodes}}}\n  Dirty = {{{dirty}}}\n  Anchors = {{{nodes}}}\n  \
         MaxWaves = {most_waves}\n  MaxYields = 0\n  WakeWaiters = TRUE\n  ClearWaitOnWake = TRUE\n  \
         RequeueOnYield = TRUE\n  CapWaves = TRUE\n  UnwaitMembers = TRUE\nINVARIANTS\n  WaitTablesAgree\n  \
         OncePerWave\n  ReadyIsClean\n  NothingLost\n  KeptOnlyBehindACycle\n  WavesBounded\n"
    );
    Some((lines, config))
}

fn rule(holds: bool, name: &'static str) -> Result<(), &'static str> {
    if holds { Ok(()) } else { Err(name) }
}

impl Model {
    fn step(&mut self, record: &ScheduleRecord) -> Result<(), &'static str> {
        use ScheduleStep::*;
        let between = self.current.is_none() && self.owed.is_empty();
        let skipped = std::mem::take(&mut self.skipped);
        match &record.step {
            Begin(_) => self.order(&record.left)?,
            Take(node) => {
                rule(
                    between && !self.done,
                    "a formula taken before the last one ended",
                )?;
                self.taken = true;
                let next = match self.ready.pop_front() {
                    Some(next) => Some(next),
                    None => loop {
                        match self.left.pop_front() {
                            Some(next)
                                if self.evaluated.contains(&next)
                                    || self.waits_on.contains_key(&next) => {}
                            next => break next,
                        }
                    },
                };
                rule(next == Some(*node), "a formula taken out of turn")?;
                rule(
                    !self.evaluated.contains(node),
                    "a formula evaluated twice in a wave",
                )?;
                self.current = Some(*node);
            }
            Yield(node) => {
                rule(
                    self.current == Some(*node),
                    "a formula that was not running put aside",
                )?;
                self.current = None;
                self.ready.push_front(*node);
            }
            Wait { node, on } => {
                rule(
                    self.current == Some(*node),
                    "a formula that was not running waits",
                )?;
                rule(
                    self.scheduled.contains(on) && !self.evaluated.contains(on),
                    "a wait for a formula that has its result",
                )?;
                rule(
                    !self.path(*on).contains(node),
                    "a wait that closes a circle",
                )?;
                self.current = None;
                self.waits_on.insert(*node, *on);
                self.waiting.entry(*on).or_default().push(*node);
            }
            Settle { node, on, settled } => {
                rule(
                    self.current == Some(*node),
                    "a formula that was not running waits for room",
                )?;
                let path = self.path(*on);
                rule(
                    path.contains(node) && path.contains(settled),
                    "a formula goes on without its room that is on no circle",
                )?;
                if settled == node {
                    self.current = None;
                } else {
                    self.unwait(*settled);
                }
                self.ready.push_back(*settled);
            }
            Cycle(members) => {
                let members: BTreeSet<u32> = members.iter().copied().collect();
                let current = self
                    .current
                    .take()
                    .ok_or("a circle without a formula that closes it")?;
                // `on` is where the circle goes on from the running formula.
                let closed = members.iter().any(|on| {
                    let mut path: BTreeSet<u32> = self.path(*on).into_iter().collect();
                    path.contains(&current) && {
                        path.insert(current);
                        path == members
                    }
                });
                rule(closed, "formulas kept as circular that are on no circle")?;
                for member in &members {
                    self.unwait(*member);
                }
                self.owed = members;
            }
            Stuck(_) => return Err("formulas left waiting with nothing to run"),
            Stage(node) => {
                let carried = !self.taken && self.waves == 0;
                let owed = self.owed.remove(node);
                rule(
                    owed || self.current.take() == Some(*node) || carried,
                    "a result of a formula that was not running",
                )?;
                rule(self.scheduled.contains(node), "a result nobody asked for")?;
                let first = self.evaluated.insert(*node);
                rule(first || (owed && self.rejecting), "two results in a wave")?;
                self.rejecting &= !self.owed.is_empty();
                let again: BTreeSet<u32> = record.again.iter().copied().collect();
                rule(
                    again.is_superset(&self.rewave),
                    "a formula to calculate again was forgotten",
                )?;
                rule(
                    again
                        .difference(&self.rewave)
                        .all(|n| self.evaluated.contains(n) || !self.scheduled.contains(n)),
                    "a formula still to be evaluated put into the next wave",
                )?;
                self.rewave = again;
                for waiter in self.waiting.remove(node).unwrap_or_default() {
                    self.waits_on.remove(&waiter);
                    self.ready.push_back(waiter);
                }
            }
            Wave => {
                self.wave_ends(between)?;
                let roots = std::mem::take(&mut self.rewave);
                self.roots.insert(self.waves, roots.clone());
                self.waves += 1;
                rule(self.waves <= self.most, "more waves than the limit")?;
                self.evaluated.retain(|node| !record.left.contains(node));
                self.order(&record.left)?;
                rule(
                    roots.iter().all(|root| record.left.contains(root)),
                    "a formula to calculate again is not in the next wave",
                )?;
            }
            Skip(waves) => {
                self.wave_ends(between)?;
                rule(
                    self.roots
                        .iter()
                        .any(|(at, roots)| *roots == self.rewave && waves % (self.waves - at) == 0),
                    "waves left out that are no rounds of the ones before",
                )?;
                self.waves += waves;
                rule(self.waves <= self.most, "more waves than the limit")?;
                self.skipped = true;
            }
            Refuse(roots) => {
                self.owed = roots.iter().copied().collect();
                self.wave_ends(between)?;
                rule(
                    self.waves >= self.most,
                    "formulas refused before the limit of waves",
                )?;
                self.waves += 1;
                rule(
                    self.owed == self.rewave,
                    "other formulas refused than were left",
                )?;
                self.scheduled.extend(roots);
                self.evaluated.retain(|node| !roots.contains(node));
                self.rewave.clear();
                self.refusing = true;
            }
            Reject(nodes) => {
                rule(
                    between && self.left.is_empty(),
                    "a result rejected while others run",
                )?;
                if skipped {
                    // What a repair after the last wave would calculate again is refused.
                    let refused: BTreeSet<u32> = nodes.iter().copied().collect();
                    rule(
                        std::mem::take(&mut self.rewave) == refused,
                        "other formulas rejected than were left",
                    )?;
                }
                self.owed = nodes.iter().copied().collect();
                rule(
                    self.owed.is_subset(&self.evaluated),
                    "a rejection of what has no result",
                )?;
                self.rejecting = true;
            }
            Spent => {
                rule(between, "the work ended with a formula running")?;
                self.skip_evaluated();
                if std::mem::take(&mut self.refusing) {
                    self.rewave.clear();
                }
                rule(
                    self.left.is_empty() && self.ready.is_empty() && self.waits_on.is_empty(),
                    "the work ended with formulas left",
                )?;
                rule(self.rewave.is_empty(), "the work ended with a wave left")?;
                rule(
                    self.scheduled.is_subset(&self.evaluated),
                    "a formula was lost",
                )?;
                self.done = true;
            }
            Repair => {
                rule(
                    between && self.left.is_empty(),
                    "a repair before the work was spent",
                )?;
                self.rewave = record.again.iter().copied().collect();
                rule(
                    self.rewave.is_subset(&self.evaluated),
                    "a repair of what has no result",
                )?;
                self.done = false;
            }
        }
        Ok(())
    }

    /// The tables are as the model leaves them.
    fn agrees(&self, record: &ScheduleRecord) -> Result<(), &'static str> {
        rule(
            self.ready.iter().eq(&record.ready),
            "the queue is not the model's",
        )?;
        rule(
            self.left.iter().eq(&record.left),
            "the order is not the model's",
        )?;
        rule(
            self.waits_on
                .iter()
                .map(|(a, b)| (*a, *b))
                .eq(record.waits.iter().copied()),
            "the waits are not the model's",
        )?;
        rule(
            self.refusing || self.rewave.iter().eq(&record.again),
            "the next wave is not the model's",
        )
    }

    fn order(&mut self, order: &[u32]) -> Result<(), &'static str> {
        self.left = order.iter().copied().collect();
        self.scheduled.extend(order);
        let once: BTreeSet<_> = order.iter().collect();
        rule(
            once.len() == order.len(),
            "a formula twice in a wave's order",
        )
    }

    fn wave_ends(&mut self, between: bool) -> Result<(), &'static str> {
        self.skip_evaluated();
        rule(
            between && self.left.is_empty() && self.ready.is_empty() && self.waits_on.is_empty(),
            "a wave began before the last one ended",
        )?;
        self.done = false;
        rule(!self.rewave.is_empty(), "a wave without a formula")
    }

    fn skip_evaluated(&mut self) {
        while let Some(next) = self.left.front()
            && self.evaluated.contains(next)
        {
            self.left.pop_front();
        }
    }

    /// The formula and those it waits for, one after another.
    fn path(&self, from: u32) -> Vec<u32> {
        let mut path = vec![from];
        while let Some(next) = self.waits_on.get(path.last().expect("not empty"))
            && !path.contains(next)
        {
            path.push(*next);
        }
        path
    }

    fn unwait(&mut self, node: u32) {
        if let Some(on) = self.waits_on.remove(&node)
            && let Some(waiters) = self.waiting.get_mut(&on)
        {
            waiters.retain(|waiter| *waiter != node);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::{case::Case, run};

    /// The recalculation of formulas that find out what they read only by reading it.
    fn recorded() -> Vec<ScheduleRecord> {
        record(json!({
            "A1": "=INDIRECT(\"A2\")+1", "A2": "=INDIRECT(\"A3\")+1", "A3": "=INDIRECT(\"B1\")+1",
            "B1": 5, "C1": "=SEQUENCE(B1)", "D1": "=SUM(INDIRECT(\"C1:C9\"))+INDIRECT(\"A1\")"
        }))
    }

    /// The recalculations of a sheet with `cells`, of an entry in `B1` and of the whole workbook.
    fn record(cells: serde_json::Value) -> Vec<ScheduleRecord> {
        record_after(cells, json!(["set", "S!B1", 7]))
    }

    fn record_after(cells: serde_json::Value, step: serde_json::Value) -> Vec<ScheduleRecord> {
        let case = json!({
            "format": "dnacalc-engine-scenario/1", "case": "waits", "description": "", "shape": [],
            "workbook": {"sheets": [{"name": "S", "cells": cells}]},
            "steps": [step, ["calculate-full"]]
        });
        let case = Case::read(&case).expect("a case");
        calc_host::record_schedule();
        run::run(&case, run::Way::default()).expect("a run");
        calc_host::take_schedule()
    }

    #[test]
    fn a_recorded_recalculation_follows_the_model() {
        let records = recorded();
        let judged = follow(&records);
        assert_eq!(judged.verdict, Ok(()));
        assert_eq!((judged.steps, judged.outside), (records.len(), 0));
        assert!(
            records
                .iter()
                .any(|r| matches!(r.step, ScheduleStep::Wait { .. })),
            "no formula waited, so the test shows little"
        );
        assert!(!traces(&records, 7).is_empty());
    }

    /// `C1` spills over the cells the MAP in `C5` reads, and that MAP over the cells `C1` reads: they never
    /// settle, and each of the 33 waves calculated `A4` beside them again (dc-v3ikr.34).
    #[test]
    fn waves_that_only_repeat_are_left_out() {
        let records = record(json!({
            "A4": "=SUM(C1:C20)", "C1": "=C2:C$5>1", "C5": "=MAP($C$3:$C8,LAMBDA(v,v+G1))"
        }));
        assert_eq!(follow(&records).verdict, Ok(()));
        let most = records
            .split(|record| matches!(record.step, ScheduleStep::Begin(_)))
            .map(|steps| {
                steps
                    .iter()
                    .filter(|r| r.step == ScheduleStep::Wave)
                    .count()
            })
            .max();
        assert!(most.is_some_and(|waves| waves <= 3), "{most:?} waves");
    }

    /// Two lists of which one waits for a value of the other, and that one for room: whichever closes the circle, one of
    /// them goes on.
    #[test]
    fn a_list_that_waits_only_for_room_goes_on() {
        let settles = |cells| {
            let records = record_after(cells, json!(["set", "S!B9", 1]));
            assert_eq!(follow(&records).verdict, Ok(()));
            let settled = |r: &ScheduleRecord| match r.step {
                ScheduleStep::Settle { node, settled, .. } => Some(node == settled),
                _ => None,
            };
            records.iter().filter_map(settled).collect::<Vec<_>>()
        };
        let lists = [
            json!({
                "I1": 5, "I2": 5, "I3": 6, "I4": "=7-B9", "A2": "=TRANSPOSE(MODE.MULT(I1:I4))", "B1": "=H1:H4+0*A2"
            }),
            json!({"D1": "=2-B9", "A2": "=SEQUENCE(1,3-D1,5)", "B1": "=SEQUENCE(D1)+0*IF(D1=1,INDIRECT(\"A2\"),0)"}),
        ];
        let seen: Vec<bool> = lists.into_iter().flat_map(settles).collect();
        assert!(seen.contains(&false) && seen.contains(&true), "{seen:?}");
    }

    #[test]
    fn a_step_left_out_or_changed_is_seen() {
        let records = recorded();
        let mut unseen = Vec::new();
        for at in 0..records.len() {
            // Without a start the rest of a recalculation is not judged.
            if matches!(records[at].step, ScheduleStep::Begin(_)) || records[at].step == ScheduleStep::Spent {
                continue;
            }
            let mut without = records.clone();
            let step = without.remove(at).step;
            if follow(&without).verdict.is_ok() {
                unseen.push(step);
            }
            let mut changed = records.clone();
            let next = records[at].left.first().copied().unwrap_or(0);
            changed[at].ready.push(next);
            assert!(follow(&changed).verdict.is_err(), "{:?}", records[at]);
        }
        assert_eq!(unseen, []);
    }
}
