//! What the scheduler of a recalculation does, step by step, for the workbook fuzzer, which checks that the
//! TLA+ model `Waves` (docs/research/state-models/E1-recalculation) allows it (dc-v3ikr.19). Compiled only with
//! the feature `schedule-trace`, which no product build has, and silent until [`record_schedule`] is called.

use crate::recalc::RecalcWork;
use calc_value::NodeId;
use std::cell::RefCell;

/// A step of the scheduler. A formula is known by its node's slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleStep {
    /// A recalculation that runs at most so many waves starts with its first order.
    Begin(u32),
    /// The formula to evaluate next.
    Take(u32),
    /// The budget ended within the formula, which goes on first.
    Yield(u32),
    /// The formula read one that is still to be evaluated, and waits for it.
    Wait { node: u32, on: u32 },
    /// The running formula would close a circle by waiting for `on`, but `settled`, which is on it, waits only for room
    /// and goes on with the cells as they stand.
    Settle { node: u32, on: u32, settled: u32 },
    /// The formulas of a circle of waits, found by the wait that would close it; each is staged next.
    Cycle(Vec<u32>),
    /// Formulas left waiting with nothing to run; each is staged next.
    Stuck(Vec<u32>),
    /// The formula has its result.
    Stage(u32),
    /// The next wave's order is set.
    Wave,
    /// So many waves are counted as run, for the wave to begin starts as an earlier one did.
    Skip(u32),
    /// Too many waves: these formulas are refused, each staged next.
    Refuse(Vec<u32>),
    /// The reads of these results do not come to hold: they are refused, each staged once more.
    Reject(Vec<u32>),
    /// Nothing is left to run.
    Spent,
    /// Results whose reads no longer hold are to be calculated again.
    Repair,
}

/// A step and the scheduler's tables after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleRecord {
    pub step: ScheduleStep,
    /// The rest of the wave's order.
    pub left: Vec<u32>,
    pub ready: Vec<u32>,
    /// Each waiting formula and the one it waits for.
    pub waits: Vec<(u32, u32)>,
    /// The formulas to calculate again in the next wave.
    pub again: Vec<u32>,
    /// Why the model does not cover this recalculation, when it does not.
    pub outside: Option<&'static str>,
}

thread_local! {
    static RECORDS: RefCell<Option<Vec<ScheduleRecord>>> = const { RefCell::new(None) };
}

/// Starts recording the recalculations of this thread.
pub fn record_schedule() {
    RECORDS.with(|held| *held.borrow_mut() = Some(Vec::new()));
}

/// Ends the recording and gives it.
pub fn take_schedule() -> Vec<ScheduleRecord> {
    RECORDS.with(|held| held.borrow_mut().take().unwrap_or_default())
}

pub(crate) fn slots<'a>(nodes: impl IntoIterator<Item = &'a NodeId>) -> Vec<u32> {
    nodes.into_iter().map(|node| node.slot()).collect()
}

pub(crate) fn record(work: &RecalcWork, step: impl FnOnce() -> ScheduleStep) {
    RECORDS.with(|held| {
        if let Some(records) = held.borrow_mut().as_mut() {
            records.push(work.schedule_record(step()));
        }
    });
}
