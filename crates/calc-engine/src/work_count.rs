//! Counts of the work a recalculation does per cell where a dynamic-array formula's spill holds
//! its own anchor (dc-mlhgn): its reads of the anchor, the placement checks, and the read stamps
//! the evaluation's reads become. A test reads them to show that each grows in proportion to the
//! spill: `=AC1:AC100000` in AC1 took time that grew with the square of the spill while each
//! read was looked up against all the reads stamped before it.

use std::cell::Cell;

/// Work counted on this thread since [`take_spill_work`] last took it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpillWork {
    /// Formula evaluations started.
    pub evaluations: u64,
    /// Reads of a spill's own anchor as the provisional zero (`spill_anchor_read`).
    pub anchor_reads: u64,
    /// Reads of several cells that left the spill's own anchor unread (`lazy_anchor`).
    pub lazy_anchor_reads: u64,
    /// Cells read as the blank they held before a circular spill expanded over them
    /// (`prior_blank_read`).
    pub prior_blank_reads: u64,
    /// Placement checks of a result's spill area against what blocks it.
    pub placement_checks: u64,
    /// Reads of one cell, as the final reference's placement check reads its area.
    pub cell_reads: u64,
    /// Lookups of an evaluation's reads among the reads already stamped.
    pub stamp_lookups: u64,
}

thread_local! {
    static WORK: Cell<SpillWork> = Cell::new(SpillWork::default());
}

pub(crate) fn add(count: impl FnOnce(&mut SpillWork)) {
    WORK.with(|work| {
        let mut counted = work.get();
        count(&mut counted);
        work.set(counted);
    });
}

/// The work counted on this thread since the last call, which starts the count again.
pub fn take_spill_work() -> SpillWork {
    WORK.with(Cell::take)
}
