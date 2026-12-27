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
    /// Exact lookups answered from the index of a line searched before.
    pub indexed_searches: u64,
    /// Sums taken from an earlier SUM of the same range.
    pub shared_sums: u64,
    /// Ranges a conditional function took from an earlier one's read of the same cells.
    pub shared_cells: u64,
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

/// Engine work between two boundaries of a growth benchmark phase.
#[cfg(feature = "growth-counts")]
#[derive(Clone, Copy, Default)]
pub struct GrowthWork {
    /// Visits to cells in the graph, reference reader and result validator.
    pub visited: u64,
    /// Worksheet formula compilations, excluding placements of existing templates.
    pub compiled: u64,
}

#[cfg(feature = "growth-counts")]
thread_local! {
    static GROWTH: Cell<GrowthWork> = const { Cell::new(GrowthWork {visited:0, compiled:0}) };
}

/// Take this thread's work including all evaluation workers it joined.
#[cfg(feature = "growth-counts")]
pub fn take_growth_work() -> GrowthWork {
    GROWTH.with(Cell::take)
}

#[cfg(feature = "growth-counts")]
impl GrowthWork {
    pub(crate) fn merge(&mut self, other: Self) {
        self.visited += other.visited;
        self.compiled += other.compiled;
    }
    pub(crate) fn record(self) {
        GROWTH.with(|work| {
            let mut total = work.get();
            total.merge(self);
            work.set(total);
        });
    }
}

#[cfg(feature = "growth-counts")]
pub(crate) fn visit(n: u64) {
    GrowthWork {
        visited: n,
        compiled: 0,
    }
    .record();
}
