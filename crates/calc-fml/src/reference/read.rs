//! Value access for placed references: a [`ReferenceReader`] reports an area's cells as row-major
//! [`CellRun`]s, and [`read_cells`] asks it for one area and checks that the runs account for
//! every cell exactly once.

use crate::ReadRequest;
use calc_func::SubtotalExclusions;
use calc_func::value::{CalcValue, CellKey, GridArea};
use std::ops::ControlFlow;

/// What SUM came to over a whole area, and the runs of blank cells it met there: the position of the first
/// from 0, row by row, and how many.
#[derive(Clone, Debug, Default)]
pub struct AreaSum {
    pub sum: calc_func::RunningSum,
    pub blanks: Vec<(u64, u64)>,
}

/// The cells of a whole area that hold a value, and the runs of blank cells there as [`AreaSum`] gives them.
#[derive(Clone, Debug, Default)]
pub struct AreaCells {
    pub cells: std::sync::Arc<calc_func::HeldCells>,
    pub blanks: Vec<(u64, u64)>,
}

/// Supplies the cells of grid areas.
pub trait ReferenceReader {
    /// Allows an evaluator to reuse a successful read within one synchronous function call.
    /// Readers opting in supply stable values within that call and need only the first
    /// occurrence of a repeated read for dependency tracking and observation.
    fn can_reuse_reads(&self) -> bool {
        false
    }

    /// True only when this missing read is waiting for an admitted, unfinished producer.
    /// Terminal unavailable inputs and unloaded cells never authorize provisional values.
    fn pending_producer(&self, _at: CellKey) -> bool {
        false
    }

    /// Notes an actual value read of an explicit reference argument. A positive answer
    /// identifies an admitted unfinished producer for semantic reevaluation; it reads no
    /// value and must not admit out-of-scope or terminal-unavailable work.
    fn provisional_argument_pending(&self, _reference: &calc_func::value::ReferenceLike) -> bool {
        false
    }

    /// An observer-only cached read may reenter around already admitted independent work.
    /// It must never wait on its own caller or a producer that depends on that caller.
    fn provisional_observation_pending(
        &self,
        _reference: &calc_func::value::ReferenceLike,
    ) -> bool {
        false
    }

    /// Tells the reader that the reads which follow are made only to show a value (the trace of a
    /// formula), not by the formula: a reader that records its reads or their dependencies keeps
    /// none of them until this is called again with `false` (dc-ivzbx). The default does nothing.
    fn display_reads(&mut self, _on: bool) {}

    /// Returns the typed reason for a refused read, when the reader recorded one.
    fn read_denial(&self) -> Option<crate::ReadDenial>;
    /// Records a host question without demanding the cell's value. Metadata reads retain their
    /// own facets and invalidation policy through a value overlay.
    fn read_fact(&mut self, fact: crate::FactRead);

    /// Reports the cells of `area` to `sink` as runs in row-major order (each row left to right,
    /// rows top to bottom), starting at the area's first cell and continuing from the end of the
    /// previous run; a run may continue from the end of one row of the area to the start of the
    /// next. The runs cover every cell of the area exactly once, so blank and unsupplied cells
    /// are counted, not skipped. Once `sink` returns [`ControlFlow::Break`] the reader stops.
    fn read_area(
        &mut self,
        request: ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    );

    /// [`ReferenceReader::read_area`] for an evaluation that works out an element of an array
    /// only when a function uses it (dc-n15y2): a cell this read cannot supply yet is not yet one
    /// the evaluation waits for. A reader that marks such a cell as waited for leaves no mark
    /// here; the evaluation reads the cell again by itself if it uses it.
    fn read_area_lazily(
        &mut self,
        request: ReadRequest,
        area: GridArea,
        sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
    ) {
        self.read_area(request, area, sink);
    }

    /// An exact search of `area`, one row or one column, answered from an index of what earlier
    /// searches of it read ([`calc_func::CellReader::search_line`]). `None`, the default: the
    /// search reads the area. A reader that answers records what that search would have read.
    fn search_line(
        &mut self,
        _request: ReadRequest,
        _area: GridArea,
        _key: &calc_func::ExactKey<'_>,
    ) -> Option<LineSearch> {
        None
    }

    /// What SUM came to over the whole of `area`, from an earlier one ([`calc_func::CellReader::shared_sum`]).
    /// `None`, the default: SUM reads the area. A reader that answers records what that read would have.
    fn shared_sum(&mut self, _request: ReadRequest, _area: GridArea) -> Option<AreaSum> {
        None
    }

    /// Offers what the read of the whole of `area` just made came to.
    fn keep_sum(&mut self, _area: GridArea, _sum: AreaSum) {}

    /// The cells of the whole of `area` from an earlier read ([`calc_func::CellReader::shared_cells`]), as
    /// [`ReferenceReader::shared_sum`] gives a sum.
    fn shared_cells(&mut self, _request: ReadRequest, _area: GridArea, _stops_at_error: bool) -> Option<AreaCells> {
        None
    }

    /// Whether the read of `area` about to be made is worth keeping: another was asked for before it.
    fn wants_cells(&mut self, _area: GridArea) -> bool {
        false
    }

    /// Offers the cells the read of the whole of `area` just made gave.
    fn keep_cells(&mut self, _area: GridArea, _cells: AreaCells) {}

    /// The one cell `at`: what [`ReferenceReader::read_area`] of that cell's area reports, as
    /// one value (dc-dxm: a single-cell reference, the most common read, then passes through no
    /// run and no sink). The default reads it through `read_area` ([`read_cell_by_area`]); a
    /// reader that answers it itself must give what `read_area` would.
    fn read_cell(
        &mut self,
        request: ReadRequest,
        at: CellKey,
    ) -> Result<CellRead, ReadContractError> {
        read_cell_by_area(self, request, at)
    }

    /// The cell `at` past the end of a reference ([`calc_func::CellReader::read_unfiled`]): read as any other, and a
    /// reader that keeps what a formula follows from leaves it out.
    fn read_unfiled(&mut self, request: ReadRequest, at: CellKey) -> Result<CellRead, ReadContractError> {
        self.read_cell(request, at)
    }

    /// The range spilled from the dynamic-array formula at `anchor`, which a spill reference
    /// (`A1#`) names. A reader that does not know
    /// spills returns [`SpillExtent::NotModelled`], and the reference is refused.
    fn spill_extent(&mut self, anchor: CellKey) -> SpillExtent;

    /// Whether a one-cell extent belongs to a dynamic array. INDIRECT("A1#")
    /// distinguishes that case from an ordinary scalar formula. Readers that
    /// cannot tell leave the reference unresolved.
    fn is_dynamic_array(&self, _anchor: CellKey) -> Option<bool> {
        None
    }

    /// Whether `area` holds a cell, or over whole rows a hidden row (calc-func's
    /// [`calc_func::CellReader::holds_a_cell`]); it reads no value and records no dependency.
    /// `None` says the reader cannot tell, and COUNTBLANK then counts exactly.
    fn holds_a_cell(&mut self, _area: GridArea) -> Option<bool> {
        None
    }

    /// What SUBTOTAL and AGGREGATE leave out of `area` (calc-func's
    /// [`calc_func::CellReader::subtotal_exclusions`]): the cells holding a SUBTOTAL or AGGREGATE
    /// formula and the hidden and filtered rows. An explicit `None` says the reader cannot
    /// tell, and those functions refuse a reference rather than count cells Excel leaves out.
    fn subtotal_exclusions(&mut self, area: GridArea) -> Option<SubtotalExclusions>;
}

/// The answer of [`ReferenceReader::search_line`], with what the search it stands for reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineSearch {
    /// The position of the cell the search ends at; `None` when no cell is equal.
    pub at: Option<u64>,
    /// How many cells of the line, from its first, the search reads.
    pub read: u64,
    /// The runs of blank cells among them, each its offset and length.
    pub blanks: Vec<(u64, u64)>,
}

/// What a [`ReferenceReader`] knows of the range spilled from a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpillExtent {
    /// The cell's formula spills over this area, the cell its first.
    Area(GridArea),
    /// The cell spills nothing: the spill reference is #REF!.
    None,
    /// The reader does not know spills.
    NotModelled,
}

/// Consecutive cells of a read, in row-major order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CellRun<'a> {
    /// Cells holding these values, borrowed from the reader's storage, one value per cell.
    Values(&'a [CalcValue]),
    /// This many cells that exist and hold nothing.
    Blank(u64),
    /// This many cells whose values the reader cannot supply, such as inputs a fixture leaves
    /// unresolved. They are neither blank nor any value, and a consumer must not treat them as
    /// either. (Unrelated to [`CalcValue::missing`], an omitted argument.)
    Missing(u64),
}

impl CellRun<'_> {
    /// The number of cells in the run.
    pub fn len(&self) -> u64 {
        match self {
            CellRun::Values(values) => values.len() as u64,
            CellRun::Blank(count) | CellRun::Missing(count) => *count,
        }
    }

    /// Reports whether this run accounts for zero cells.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What one cell holds, as [`ReferenceReader::read_cell`] gives it.
#[derive(Clone, Debug, PartialEq)]
pub enum CellRead {
    /// The cell's value.
    Value(CalcValue),
    /// The cell exists and holds nothing.
    Blank,
    /// The reader cannot supply the cell's value ([`CellRun::Missing`]).
    Missing,
}

/// [`ReferenceReader::read_cell`] through [`ReferenceReader::read_area`]: the first run of the
/// cell's area, which must cover the one cell and no more.
pub fn read_cell_by_area<R: ReferenceReader + ?Sized>(
    reader: &mut R,
    request: ReadRequest,
    at: CellKey,
) -> Result<CellRead, ReadContractError> {
    let area = GridArea::cell(at);
    let mut read = None;
    let mut overrun = false;
    reader.read_area(request, area, &mut |run| {
        if run.is_empty() {
            return ControlFlow::Continue(());
        }
        if run.len() > 1 {
            overrun = true;
            return ControlFlow::Break(());
        }
        read = Some(match run {
            CellRun::Values(values) => CellRead::Value(values[0].clone()),
            CellRun::Blank(_) => CellRead::Blank,
            CellRun::Missing(_) => CellRead::Missing,
        });
        ControlFlow::Break(())
    });
    match read {
        Some(read) if !overrun => Ok(read),
        _ => Err(ReadContractError {
            area,
            covered: if overrun { 2 } else { 0 },
        }),
    }
}

/// A reader broke its contract for `area`: its runs covered `covered` cells, more than the area
/// holds, or fewer although the visit never stopped the read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadContractError {
    /// The requested area whose reported runs broke the contract.
    pub area: GridArea,
    /// The number of cells accounted for by the reported runs.
    pub covered: u64,
}

/// Reads `area` through `reader`, passing `visit` each non-empty run with the cell it starts at,
/// until the runs end or `visit` returns [`ControlFlow::Break`].
pub fn read_cells(
    reader: &mut dyn ReferenceReader,
    request: ReadRequest,
    area: GridArea,
    visit: &mut dyn FnMut(CellKey, CellRun<'_>) -> ControlFlow<()>,
) -> Result<(), ReadContractError> {
    read_cells_with(reader, request, area, false, visit)
}

/// [`read_cells`], by [`ReferenceReader::read_area_lazily`] when `lazily`.
pub fn read_cells_with(
    reader: &mut dyn ReferenceReader,
    request: ReadRequest,
    area: GridArea,
    lazily: bool,
    visit: &mut dyn FnMut(CellKey, CellRun<'_>) -> ControlFlow<()>,
) -> Result<(), ReadContractError> {
    let total = area.cell_count();
    let width = u64::from(area.column_count());
    let first = area.first();
    let mut covered = 0u64;
    let mut overrun = false;
    let mut stopped = false;
    let mut sink = |run: CellRun<'_>| {
        if stopped || overrun {
            return ControlFlow::Break(());
        }
        let len = run.len();
        if len == 0 {
            return ControlFlow::Continue(());
        }
        if len > total - covered {
            overrun = true;
            return ControlFlow::Break(());
        }
        // `covered` is below `total`, so the row offset fits the area's rows and the column
        // offset its columns.
        let row = first.row() + (covered / width) as u32;
        let column = first.column() + (covered % width) as u32;
        let Ok(start) = CellKey::new(first.sheet(), row, column) else {
            overrun = true;
            return ControlFlow::Break(());
        };
        covered += len;
        let flow = visit(start, run);
        if flow.is_break() {
            stopped = true;
        }
        flow
    };
    if lazily {
        reader.read_area_lazily(request, area, &mut sink);
    } else {
        reader.read_area(request, area, &mut sink);
    }
    if overrun || (!stopped && covered != total) {
        return Err(ReadContractError { area, covered });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::value::{IdAllocator, SheetId};

    /// A reader that replays fixed runs, whatever area it is asked for.
    struct Replay(Vec<CellRun<'static>>);

    impl ReferenceReader for Replay {
        fn read_denial(&self) -> Option<crate::ReadDenial> {
            None
        }

        fn read_fact(&mut self, _fact: crate::FactRead) {}

        fn spill_extent(&mut self, _: calc_func::value::CellKey) -> crate::reference::SpillExtent {
            crate::reference::SpillExtent::NotModelled
        }

        fn subtotal_exclusions(
            &mut self,
            _: calc_func::value::GridArea,
        ) -> Option<calc_func::SubtotalExclusions> {
            None
        }

        fn read_area(
            &mut self,
            _request: crate::ReadRequest,
            _: GridArea,
            sink: &mut dyn FnMut(CellRun<'_>) -> ControlFlow<()>,
        ) {
            for run in &self.0 {
                if sink(*run).is_break() {
                    return;
                }
            }
        }
    }

    fn area_b2_c3() -> GridArea {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = sheets.issue().unwrap();
        GridArea::new(
            CellKey::new(sheet, 2, 2).unwrap(),
            CellKey::new(sheet, 3, 3).unwrap(),
        )
        .unwrap()
    }

    /// Each visited run's starting row and column and its length.
    type Starts = Vec<(u32, u32, u64)>;

    fn starts(runs: Vec<CellRun<'static>>) -> (Result<(), ReadContractError>, Starts) {
        let mut seen = Vec::new();
        let result = read_cells(
            &mut Replay(runs),
            crate::ReadRequest::DEPENDENCY,
            area_b2_c3(),
            &mut |start, run| {
                seen.push((start.row(), start.column(), run.len()));
                ControlFlow::Continue(())
            },
        );
        (result, seen)
    }

    static ONE: [CalcValue; 1] = [CalcValue::new(calc_func::value::CoreValue::Logical(true))];

    /// Runs wrap from the end of one row of the area to the start of the next, and each starts
    /// where the previous one ended.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn runs_start_where_the_previous_run_ended() {
        let (result, seen) = starts(vec![
            CellRun::Values(&ONE),
            CellRun::Blank(0),
            CellRun::Blank(2),
            CellRun::Missing(1),
        ]);
        assert_eq!(result, Ok(()));
        assert_eq!(seen, [(2, 2, 1), (2, 3, 2), (3, 3, 1)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn too_few_or_too_many_cells_break_the_contract() {
        let area = area_b2_c3();
        let (short, _) = starts(vec![CellRun::Blank(3)]);
        assert_eq!(short, Err(ReadContractError { area, covered: 3 }));
        let (long, seen) = starts(vec![CellRun::Blank(3), CellRun::Missing(2)]);
        assert_eq!(long, Err(ReadContractError { area, covered: 3 }));
        assert_eq!(seen, [(2, 2, 3)]);
    }

    /// A visit that stops the read early is not a short read.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_stopped_read_is_not_short() {
        let mut visits = 0;
        let result = read_cells(
            &mut Replay(vec![
                CellRun::Blank(1),
                CellRun::Blank(1),
                CellRun::Blank(2),
            ]),
            crate::ReadRequest::DEPENDENCY,
            area_b2_c3(),
            &mut |_, _| {
                visits += 1;
                ControlFlow::Break(())
            },
        );
        assert_eq!(result, Ok(()));
        assert_eq!(visits, 1);
    }
}
