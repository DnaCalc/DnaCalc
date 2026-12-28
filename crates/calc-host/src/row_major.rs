//! `Range.CalculateRowMajorOrder`: a range calculated cell by cell in reading order, whatever the
//! cells read. A formula that reads a later cell of the range takes the value that cell still has,
//! where `Range.Calculate` works the later cell out first. The cells stay waiting for the next F9, as after
//! `Range.Calculate` (Excel 16.0.20527, probe P02, `reverse-rowmajor`: with A1 `=B1+1`, B1 `=C1*2` and C1 changed
//! from 1 to 5, A1 is 3 after this call on A1:B1 and 11 after F9).

use crate::session::{HostSession, IntentReceipt};
use crate::{CalcScope, EvalSelection, HostState, SessionCommand};
use calc_doc::CalcMode;
use calc_doc_model::ArrayKind;
use calc_value::{CellKey, GridArea};
use std::collections::BTreeMap;

/// The place of a cell in reading order.
fn place(at: CellKey) -> (u32, u32) {
    (at.row(), at.column())
}

/// The part of `area` from one place to another in reading order: a piece of the first row, whole rows, a piece of
/// the last.
fn stretch(area: GridArea, from: CellKey, to: CellKey) -> Vec<GridArea> {
    let (left, right) = (area.first().column(), area.last().column());
    let part = |first: (u32, u32), last: (u32, u32)| {
        let cell = |(row, column)| CellKey::new(area.sheet(), row, column).expect("a cell of the area");
        GridArea::new(cell(first), cell(last)).expect("a part of the area")
    };
    if from.row() == to.row() {
        return vec![part(place(from), place(to))];
    }
    let mut parts = vec![part(place(from), (from.row(), right))];
    if to.row() - from.row() > 1 {
        parts.push(part((from.row() + 1, left), (to.row() - 1, right)));
    }
    parts.push(part((to.row(), left), place(to)));
    parts
}

/// What the formula at `at` reads, or `None` where that is known only as it runs, or its result fills other cells.
fn fixed_reads(host: &HostState, at: CellKey) -> Option<Vec<GridArea>> {
    let (placed, dynamic) = host.dependency_inputs(at)?;
    let fixed = dynamic.is_empty()
        && !placed.iter().any(|read| matches!(read, calc_engine::Prerequisite::Name(_)))
        && !host.chooses_references(at)
        && host.spill_area(at).is_none()
        && host.model().definitions().array_containing(at).is_none();
    fixed.then(|| host.precedents(at).unwrap_or_default())
}

/// Divides the formulas of one area into runs that an ordinary range calculation can take, one after the other,
/// with the answers of a calculation cell by cell. A run ends before a formula that one of the run has already read,
/// and a formula without [`fixed_reads`] is a run of its own.
fn runs(host: &HostState, area: GridArea) -> Vec<Vec<GridArea>> {
    let anchors: BTreeMap<_, _> = host.dependency_anchors(area).map(|at| (place(at), at)).collect();
    let mut runs = Vec::new();
    // The first and last formula of the run, and what its formulas read further on in the area.
    let mut run: Option<(CellKey, CellKey)> = None;
    let mut ahead: Vec<GridArea> = Vec::new();
    for at in anchors.into_values() {
        if run.is_some_and(|(_, last)| last.row() < at.row()) {
            ahead.retain(|read| read.last().row() >= at.row());
        }
        let reads = fixed_reads(host, at);
        if let Some((first, last)) = run
            && (reads.is_none() || ahead.iter().any(|read| read.contains(at)))
        {
            runs.push(stretch(area, first, last));
            ahead.clear();
            run = None;
        }
        let Some(reads) = reads else {
            let array = host.model().definitions().array_containing(at);
            let array = array.filter(|array| matches!(array.kind(), ArrayKind::Legacy));
            runs.push(vec![array.map_or(GridArea::cell(at), |array| array.area())]);
            continue;
        };
        run = Some((run.map_or(at, |(first, _)| first), at));
        for read in reads {
            if place(read.last()) > place(at) && read.intersection(area).is_some() && !ahead.contains(&read) {
                ahead.push(read);
            }
        }
    }
    runs.extend(run.map(|(first, last)| stretch(area, first, last)));
    runs
}

impl HostSession {
    /// Calculates every formula of `areas` cell by cell, row by row, one area after the other. `settle` brings each
    /// calculation this starts to its end; Calculate handlers run once all are done.
    pub fn calculate_row_major<E>(
        &mut self,
        areas: &[GridArea],
        mut settle: impl FnMut(&mut Self, IntentReceipt) -> Result<(), E>,
    ) -> Result<(), E> {
        self.with_deferred_calculation_events(|session| {
            let calculate = |areas| SessionCommand::CalculateRange { areas };
            // Under automatic calculation nothing waits, and Excel runs no formula for either call (P02, `auto-rowmajor`
            // and `except-rowmajor`: the functions of the range are not entered).
            let manual = session.host.calc_mode() == CalcMode::Manual;
            // The results of a what-if table stay as they are, as under Range.Calculate (engine case table-range-calculate).
            let runs: Vec<_> =
                session.outside_what_if_tables(areas).iter().filter(|_| manual).flat_map(|area| runs(&session.host, *area)).collect();
            // A range without formulas, and one the ordinary calculation refuses, are the ordinary calculation.
            if runs.is_empty() || session.divides_array(areas) {
                let receipt = session.execute(calculate(areas.to_vec()));
                return settle(session, receipt);
            }
            for run in runs {
                let receipt = session.execute(SessionCommand::Calculate {
                    scope: CalcScope::Range(run),
                    selection: EvalSelection::SinglePass,
                });
                settle(session, receipt)?;
            }
            Ok(())
        })
    }
}
