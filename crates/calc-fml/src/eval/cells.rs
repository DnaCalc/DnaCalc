//! The one reader of an evaluation. The caller's [`ReferenceReader`] supplies every cell: the
//! evaluator reads a single cell through it directly, and a kernel reads a reference argument
//! through it as the `calc_func::CellReader` that [`ReaderCells`] makes of it. A run of values is
//! visited value by value, a run of blank cells is skipped (a cell a `CellReader` does not visit
//! is blank), and a run of missing cells ends the read as [`Unreadable`], recording the first
//! missing cell so that the evaluation reports which input it lacked.

use super::run::EvalFault;
use crate::reference::{
    CellRead, CellRun, ReadContractError, ReferenceReader, SpillExtent, read_cells,
    read_cells_with,
};
use calc_func::locale::CalcEnvironment;
use calc_func::value::{
    ArrayShape, CalcArray, CalcValue, CellKey, GridArea, ReferenceLike, SheetId, WorksheetErrorCode,
};
use calc_func::{CellReader, HostFacts, SubtotalExclusions, Unreadable};
use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;

/// Why the reader could not supply an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadRefusal {
    /// The reader reported this cell as missing: an input it cannot supply.
    Missing(CellKey),
    Denied(crate::ReadDenial),
    RequiresWorkbook,
    /// The reader's runs did not cover the area as its contract requires.
    Contract(ReadContractError),
}

impl ReadRefusal {
    pub(super) fn fault(self) -> EvalFault {
        match self {
            ReadRefusal::Denied(denial) => EvalFault::NotModelled {
                construct: denial.construct,
                owner: denial.owner,
            },
            ReadRefusal::RequiresWorkbook => EvalFault::NotModelled {
                construct: "formula requires a workbook",
                owner: "dc-iopjy",
            },
            ReadRefusal::Missing(cell) => EvalFault::MissingInput { cell },
            ReadRefusal::Contract(error) => EvalFault::ReadContract(error),
        }
    }
}

/// The caller's reader, shared by the evaluator and every kernel call of one evaluation. A lazy
/// call's arguments run while its kernel holds the services, so both reach the reader through
/// this shared cell; a read borrows it only while the read runs, and no read starts inside
/// another (a kernel's visit only consumes values).
pub(super) struct SharedReader<'r> {
    reader: RefCell<&'r mut dyn ReferenceReader>,
    host: RefCell<Option<&'r mut dyn HostFacts>>,
    /// The cell whose formula runs: the evaluated cell, or a D function's criterion while it runs.
    caller: Cell<Option<CellKey>>,
    environment: Option<CalcEnvironment>,
    request: crate::ReadRequest,
    refusal: Cell<Option<ReadRefusal>>,
    lotus_evaluation: bool,
    /// A function asked that every calculation calculates the formula ([`HostFacts::calculated_each_time`]), and no
    /// user function was called since.
    each_time: Cell<bool>,
}

impl<'r> SharedReader<'r> {
    pub(super) fn new(
        reader: &'r mut dyn ReferenceReader,
        host: Option<&'r mut dyn HostFacts>,
        caller: CellKey,
        environment: Option<CalcEnvironment>,
        request: crate::ReadRequest,
    ) -> Self {
        SharedReader {
            reader: RefCell::new(reader),
            host: RefCell::new(host),
            caller: Cell::new(Some(caller)),
            environment,
            request,
            refusal: Cell::new(None),
            lotus_evaluation: false,
            each_time: Cell::new(false),
        }
    }

    /// The formula's sheet has the Lotus evaluation option (dc-4oy5).
    pub(super) fn with_lotus_evaluation(mut self, on: bool) -> Self {
        self.lotus_evaluation = on;
        self
    }

    /// The host's facts, without making the formula depend on them.
    pub(super) fn unrecorded_workbook_facts(&self) -> Option<std::sync::Arc<dyn calc_func::WorkbookFacts>> {
        self.host.borrow_mut().as_deref_mut()?.workbook_facts()
    }

    /// Whether a function asked since the last time that the formula is calculated every time.
    pub(super) fn take_each_time(&self) -> bool {
        self.each_time.take()
    }

    pub(super) fn lotus_evaluation(&self) -> bool {
        self.lotus_evaluation
    }

    pub(super) fn without_workbook(self) -> Self {
        self.caller.set(None);
        self
    }

    pub(super) fn caller(&self) -> Option<CellKey> {
        self.caller.get()
    }

    /// Has the formula of `caller` run from now on, and gives the cell whose formula ran before.
    pub(super) fn run_for(&self, caller: Option<CellKey>) -> Option<CellKey> {
        self.caller.replace(caller)
    }

    pub(super) fn workbook_available(&self) -> Result<(), EvalFault> {
        self.caller
            .get()
            .map(|_| ())
            .ok_or_else(|| ReadRefusal::RequiresWorkbook.fault())
    }

    pub(super) fn can_reuse_reads(&self) -> bool {
        self.reader.borrow().can_reuse_reads()
    }

    pub(super) fn pending_producer(&self, at: CellKey) -> bool {
        // A diagnostic snapshot admits no producer work or continuation. An
        // unavailable value is a terminal refusal even if the workbook is dirty.
        self.request.policy != crate::ReadPolicy::DiagnosticSnapshot
            && self.reader.borrow().pending_producer(at)
    }

    pub(super) fn provisional_argument_pending(&self, reference: &ReferenceLike) -> bool {
        self.reader.borrow().provisional_argument_pending(reference)
    }

    pub(super) fn provisional_observation_pending(&self, reference: &ReferenceLike) -> bool {
        self.reader
            .borrow()
            .provisional_observation_pending(reference)
    }

    pub(super) fn environment(&self) -> Option<CalcEnvironment> {
        self.environment
    }

    /// Brackets the reads made only to show a node: the reader records none of them and the
    /// refusal state is as it was.
    pub(super) fn display_reads(&self, on: bool) {
        self.reader.borrow_mut().display_reads(on);
    }

    /// Forgets any refusal, before a call whose refusal must be told apart.
    pub(super) fn clear_refusal(&self) {
        self.refusal.set(None);
    }

    pub(super) fn restore_refusal(&self, refusal: Option<ReadRefusal>) {
        self.refusal.set(refusal);
    }

    /// The refusal recorded since the last [`SharedReader::clear_refusal`], taken.
    pub(super) fn take_refusal(&self) -> Option<ReadRefusal> {
        self.refusal.take()
    }

    /// The value of a single-cell reference, where one value is needed: the cell's value, or
    /// [`CalcValue::empty`] for a blank cell. A reference to more than one cell is
    /// [`EvalFault::AreaAsValue`]; the evaluator intersects or lifts such a reference before it
    /// asks for a value.
    pub(super) fn value_of(&self, reference: &ReferenceLike) -> Result<CalcValue, EvalFault> {
        let area = match reference.areas() {
            [area] if area.cell_count() == 1 => *area,
            areas => return Err(EvalFault::AreaAsValue { area: areas[0] }),
        };
        let read = self
            .reader
            .borrow_mut()
            .read_cell(self.request, area.first());
        match read {
            Ok(CellRead::Value(value)) => Ok(value),
            Ok(CellRead::Blank) => Ok(CalcValue::empty()),
            Ok(CellRead::Missing) => Err(match self.reader.borrow().read_denial() {
                Some(denial) => EvalFault::NotModelled {
                    construct: denial.construct,
                    owner: denial.owner,
                },
                None => EvalFault::MissingInput { cell: area.first() },
            }),
            Err(error) => Err(EvalFault::ReadContract(error)),
        }
    }

    /// The values of a reference as an array, where a dynamic-array formula lifts over a range:
    /// a reference to one cell is the cell's value, a larger area the array of its values (a blank
    /// cell [`CalcValue::empty`]), and a reference of more than one area #VALUE!. An area of more
    /// than `MAX_LIFTED_CELLS` cells is refused as not modelled.
    pub(super) fn values_of(&self, reference: &ReferenceLike) -> Result<CalcValue, EvalFault> {
        self.values_filling(reference, None)
    }

    /// [`Self::values_of`], of which only the first `fills` rows and columns are kept. An array formula of
    /// one cell whose result is a whole column shows its first value (`INDEX(L:L,MIN(..))` where MIN is 0),
    /// and an array of the column's million values took most of a workbook's time (dc-h25d7.6). The area is
    /// read to its end all the same: the formula waits for, and depends on, what it did.
    pub(super) fn values_filling(
        &self,
        reference: &ReferenceLike,
        fills: Option<(u32, u32)>,
    ) -> Result<CalcValue, EvalFault> {
        let area = match reference.areas() {
            [area] if area.cell_count() == 1 => return self.value_of(reference),
            [area] => *area,
            _ => return Ok(CalcValue::error(WorksheetErrorCode::Value)),
        };
        if area.cell_count() > MAX_LIFTED_CELLS {
            return Err(too_large_to_lift());
        }
        let (rows, columns) = fills.map_or((area.row_count(), area.column_count()), |(rows, columns)| {
            (rows.min(area.row_count()), columns.min(area.column_count()))
        });
        let whole = (rows, columns) == (area.row_count(), area.column_count());
        let mut cells = vec![CalcValue::empty(); rows as usize * columns as usize];
        let width = u64::from(area.column_count());
        let first = area.first();
        let mut missing = None;
        let mut reader = self.reader.borrow_mut();
        let read = read_cells(&mut **reader, self.request, area, &mut |start, run| {
            let offset = u64::from(start.row() - first.row()) * width
                + u64::from(start.column() - first.column());
            match run {
                CellRun::Values(values) if whole => {
                    for (index, value) in values.iter().enumerate() {
                        cells[offset as usize + index] = value.clone();
                    }
                    ControlFlow::Continue(())
                }
                CellRun::Values(values) => {
                    for (at, value) in (offset..).zip(values) {
                        let (row, column) = (at / width, at % width);
                        if row >= u64::from(rows) {
                            break;
                        }
                        if column < u64::from(columns) {
                            cells[(row * u64::from(columns) + column) as usize] = value.clone();
                        }
                    }
                    ControlFlow::Continue(())
                }
                CellRun::Blank(_) => ControlFlow::Continue(()),
                CellRun::Missing(_) => {
                    missing = Some(start);
                    ControlFlow::Break(())
                }
            }
        });
        drop(reader);
        if let Err(error) = read {
            return Err(EvalFault::ReadContract(error));
        }
        if let Some(cell) = missing {
            return Err(match self.reader.borrow().read_denial() {
                Some(denial) => EvalFault::NotModelled {
                    construct: denial.construct,
                    owner: denial.owner,
                },
                None => EvalFault::MissingInput { cell },
            });
        }
        let shape = ArrayShape {
            rows: rows as usize,
            cols: columns as usize,
        };
        Ok(CalcValue::array(
            CalcArray::new(shape, cells).expect("one value per cell kept"),
        ))
    }

    /// [`Self::values_of`] for an operand lifted over its elements, where Excel works out an
    /// element only when a function uses it (dc-n15y2): a cell the reader cannot supply yet (the
    /// formula's own, one in a circle, one not calculated) is the element [`CalcValue::unread`],
    /// and the cells after it are read as well. The evaluator reads such a cell only where it is
    /// used.
    pub(super) fn values_of_lazily(
        &self,
        reference: &ReferenceLike,
    ) -> Result<CalcValue, EvalFault> {
        let area = match reference.areas() {
            [area] if area.cell_count() == 1 => return self.value_of(reference),
            [area] => *area,
            _ => return Ok(CalcValue::error(WorksheetErrorCode::Value)),
        };
        if area.cell_count() > MAX_LIFTED_CELLS {
            return Err(too_large_to_lift());
        }
        let total = area.cell_count() as usize;
        let mut cells = vec![CalcValue::empty(); total];
        let width = u64::from(area.column_count());
        let first = area.first();
        let mut missing = None;
        let mut reader = self.reader.borrow_mut();
        let read = read_cells_with(&mut **reader, self.request, area, true, &mut |start, run| {
            let offset = u64::from(start.row() - first.row()) * width
                + u64::from(start.column() - first.column());
            match run {
                CellRun::Values(values) => {
                    for (index, value) in values.iter().enumerate() {
                        cells[offset as usize + index] = value.clone();
                    }
                    ControlFlow::Continue(())
                }
                CellRun::Blank(_) => ControlFlow::Continue(()),
                CellRun::Missing(count) => {
                    missing.get_or_insert(start);
                    for index in 0..count {
                        let at = offset + index;
                        let row = u32::try_from(at / width).expect("a row of the area");
                        let column = u32::try_from(at % width).expect("a column of the area");
                        let cell = CellKey::new(first.sheet(), first.row() + row, first.column() + column)
                        .expect("a cell of the area");
                        cells[at as usize] = CalcValue::unread(cell);
                    }
                    ControlFlow::Continue(())
                }
            }
        });
        drop(reader);
        if let Err(error) = read {
            return Err(EvalFault::ReadContract(error));
        }
        if missing.is_some()
            && let Some(denial) = self.reader.borrow().read_denial()
        {
            return Err(EvalFault::NotModelled {
                construct: denial.construct,
                owner: denial.owner,
            });
        }
        let shape = ArrayShape {
            rows: area.row_count() as usize,
            cols: area.column_count() as usize,
        };
        Ok(CalcValue::array(
            CalcArray::new(shape, cells).expect("one value per cell of the area"),
        ))
    }

    /// The range spilled from `anchor`, as the caller's reader knows it.
    pub(super) fn spill_extent(&self, anchor: CellKey) -> SpillExtent {
        self.reader.borrow_mut().spill_extent(anchor)
    }

    /// Excel 20625 (dc-mlhgn). INDIRECT("A1#") requires an array formula
    /// even for a one-cell extent. INDIRECT("A1")# accepts scalars too.
    pub(super) fn text_spill(&self, anchor: CellKey) -> calc_func::TextReference {
        use calc_func::TextReference;
        match self.spill_extent(anchor) {
            SpillExtent::Area(area) => match self.reader.borrow().is_dynamic_array(anchor) {
                Some(true) => TextReference::Area(area),
                Some(false) => TextReference::Invalid,
                None if area.cell_count() > 1 => TextReference::Area(area),
                None => TextReference::NotModelled,
            },
            SpillExtent::None => TextReference::Invalid,
            SpillExtent::NotModelled => TextReference::NotModelled,
        }
    }
}

/// The largest range lifted as an array: 2^24 cells, sixteen whole columns.
pub(super) const MAX_LIFTED_CELLS: u64 = 1 << 24;

/// The refusal of a range of more than [`MAX_LIFTED_CELLS`] cells.
pub(super) fn too_large_to_lift() -> EvalFault {
    EvalFault::NotModelled {
        construct: "a range of more than 2^24 cells lifted as an array",
        owner: "dc-b1l",
    }
}

/// The shared reader as calc-func's [`CellReader`].
pub(super) struct ReaderCells<'a, 'r> {
    shared: &'a SharedReader<'r>,
}

impl<'a, 'r> ReaderCells<'a, 'r> {
    pub(super) fn new(shared: &'a SharedReader<'r>) -> Self {
        ReaderCells { shared }
    }
}

impl ReaderCells<'_, '_> {
    /// Reads `area` for [`CellReader::read_area`], or with `lazily` for [`CellReader::read_ready_area`],
    /// which leaves no refusal: the caller reads what it needs again.
    fn read(
        &mut self,
        area: GridArea,
        lazily: bool,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
    ) -> Result<(), Unreadable> {
        let first = area.first();
        let last = area.last();
        let mut missing = None;
        let mut reader = self.shared.reader.borrow_mut();
        let read = read_cells_with(
            &mut **reader,
            self.shared.request,
            area,
            lazily,
            &mut |start, run| {
                match run {
                    CellRun::Values(values) => {
                        // `read_cells` has checked that the run lies inside the area, so each value's
                        // cell is the next one of the area in row-major order.
                        let (mut row, mut column) = (start.row(), start.column());
                        for value in values {
                            let cell = CellKey::new(first.sheet(), row, column)
                                .expect("read_cells keeps every run inside the area");
                            visit(cell, value)?;
                            if column == last.column() {
                                column = first.column();
                                row += 1;
                            } else {
                                column += 1;
                            }
                        }
                        ControlFlow::Continue(())
                    }
                    CellRun::Blank(_) => ControlFlow::Continue(()),
                    CellRun::Missing(_) => {
                        missing = Some(start);
                        ControlFlow::Break(())
                    }
                }
            },
        );
        drop(reader);
        let refusal = match (read, missing) {
            (Err(error), _) => ReadRefusal::Contract(error),
            (Ok(()), Some(cell)) => match self.shared.reader.borrow().read_denial() {
                Some(denial) => ReadRefusal::Denied(denial),
                None => ReadRefusal::Missing(cell),
            },
            (Ok(()), None) => return Ok(()),
        };
        if !lazily {
            self.shared.refusal.set(Some(refusal));
        }
        Err(Unreadable)
    }
}

impl CellReader for ReaderCells<'_, '_> {
    fn read_area(
        &mut self,
        area: GridArea,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
    ) -> Result<(), Unreadable> {
        self.read(area, false, visit)
    }

    fn read_ready_area(
        &mut self,
        area: GridArea,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
    ) -> Result<(), Unreadable> {
        self.read(area, true, visit)
    }

    fn read_unfiled(&mut self, at: CellKey) -> Result<CalcValue, Unreadable> {
        let read = self.shared.reader.borrow_mut().read_unfiled(self.shared.request, at);
        let refusal = match read {
            Ok(crate::reference::CellRead::Value(value)) => return Ok(value),
            Ok(crate::reference::CellRead::Blank) => return Ok(CalcValue::empty()),
            Ok(crate::reference::CellRead::Missing) => match self.shared.reader.borrow().read_denial() {
                Some(denial) => ReadRefusal::Denied(denial),
                None => ReadRefusal::Missing(at),
            },
            Err(error) => ReadRefusal::Contract(error),
        };
        self.shared.refusal.set(Some(refusal));
        Err(Unreadable)
    }

    fn search_line(&mut self, area: GridArea, key: &calc_func::ExactKey<'_>) -> Option<Option<u64>> {
        let mut reader = self.shared.reader.borrow_mut();
        reader.search_line(self.shared.request, area, key).map(|found| found.at)
    }

    fn shared_sum(&mut self, area: GridArea) -> Option<calc_func::RunningSum> {
        self.shared.reader.borrow_mut().shared_sum(self.shared.request, area).map(|kept| kept.sum)
    }

    fn keep_sum(&mut self, area: GridArea, sum: calc_func::RunningSum) {
        self.shared.reader.borrow_mut().keep_sum(area, crate::reference::AreaSum { sum, blanks: Vec::new() });
    }

    fn shared_cells(&mut self, area: GridArea, stops_at_error: bool) -> Option<std::sync::Arc<calc_func::HeldCells>> {
        self.shared.reader.borrow_mut().shared_cells(self.shared.request, area, stops_at_error).map(|kept| kept.cells)
    }

    fn wants_cells(&mut self, area: GridArea) -> bool {
        self.shared.reader.borrow_mut().wants_cells(area)
    }

    fn keep_cells(&mut self, area: GridArea, cells: std::sync::Arc<calc_func::HeldCells>) {
        self.shared.reader.borrow_mut().keep_cells(area, crate::reference::AreaCells { cells, blanks: Vec::new() });
    }

    fn holds_a_cell(&mut self, area: GridArea) -> Option<bool> {
        self.shared.reader.borrow_mut().holds_a_cell(area)
    }

    fn subtotal_exclusions(&mut self, area: GridArea) -> Option<SubtotalExclusions> {
        self.shared.reader.borrow_mut().subtotal_exclusions(area)
    }
}

/// The caller's host facts, each asked of its reader while the shared reader is borrowed for that
/// one question.
pub(super) struct ReaderHost<'a, 'r> {
    pub(super) shared: &'a SharedReader<'r>,
}

impl ReaderHost<'_, '_> {
    fn record_formula_kind(&self, cell: CellKey) {
        self.fact(
            crate::FactSubject::Cell(cell),
            crate::ReadPurpose::FormulaKind,
            crate::ObservableFacets::FormulaKind,
            crate::FactInvalidation::OnChange,
        );
    }

    /// An authored formula blocks a spill independently of its result.
    /// Otherwise the caller reads the cell, so only a blocker needs a
    /// separate formula-kind dependency.
    pub(super) fn formula_blocks_spill(&self, cell: CellKey) -> bool {
        let formula = self
            .shared
            .host
            .borrow_mut()
            .as_deref_mut()
            .and_then(|host| host.is_formula(cell));
        if formula != Some(true) {
            return false;
        }
        self.record_formula_kind(cell);
        true
    }

    fn fact(
        &self,
        subject: crate::FactSubject,
        purpose: crate::ReadPurpose,
        facets: crate::ObservableFacets,
        invalidation: crate::FactInvalidation,
    ) {
        self.shared.reader.borrow_mut().read_fact(crate::FactRead {
            request: crate::ReadRequest {
                policy: self.shared.request.policy,
                purpose,
                facets,
            },
            subject,
            invalidation,
        });
    }
}

impl HostFacts for ReaderHost<'_, '_> {
    fn pivot_data_cell(
        &mut self,
        data_field: &str,
        reference: &[GridArea],
        fields: &[(String, CalcValue)],
    ) -> calc_func::PivotLookup {
        self.fact(
            crate::FactSubject::Workbook,
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        let value = self
            .shared
            .host
            .borrow_mut()
            .as_deref_mut()
            .map_or(calc_func::PivotLookup::NotModelled, |host| {
                host.pivot_data_cell(data_field, reference, fields)
            });
        if matches!(value, calc_func::PivotLookup::NotModelled) {
            self.shared
                .refusal
                .set(Some(ReadRefusal::Denied(crate::ReadDenial {
                    construct: "GETPIVOTDATA pivot layout",
                    owner: "dc-8wp",
                })));
        }
        value
    }

    fn pivot_table_at(&mut self, areas: &[GridArea]) -> Option<bool> {
        self.fact(
            crate::FactSubject::Workbook,
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()
            .and_then(|host| host.pivot_table_at(areas))
    }

    fn pivot_legacy_cell(&mut self, name: &str, pivot_table: &[GridArea]) -> calc_func::PivotLookup {
        self.fact(
            crate::FactSubject::Workbook,
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        let value = self
            .shared
            .host
            .borrow_mut()
            .as_deref_mut()
            .map_or(calc_func::PivotLookup::NotModelled, |host| {
                host.pivot_legacy_cell(name, pivot_table)
            });
        if matches!(value, calc_func::PivotLookup::NotModelled) {
            self.shared
                .refusal
                .set(Some(ReadRefusal::Denied(crate::ReadDenial {
                    construct: "GETPIVOTDATA legacy name",
                    owner: "dc-8wp",
                })));
        }
        value
    }

    fn caller(&mut self) -> Option<CellKey> {
        if self.shared.caller().is_none() {
            self.shared.refusal.set(Some(ReadRefusal::RequiresWorkbook));
        }
        self.shared.caller()
    }

    fn is_external_sheet(&mut self, sheet: SheetId) -> bool {
        self.fact(
            crate::FactSubject::Sheet(sheet),
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()
            .is_some_and(|host| host.is_external_sheet(sheet))
    }

    fn is_formula(&mut self, cell: CellKey) -> Option<bool> {
        self.record_formula_kind(cell);
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()?
            .is_formula(cell)
    }

    fn formula_text(&mut self, cell: CellKey) -> Option<Option<String>> {
        self.fact(
            crate::FactSubject::Cell(cell),
            crate::ReadPurpose::FormulaText,
            crate::ObservableFacets::FormulaText,
            crate::FactInvalidation::OnChange,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()?
            .formula_text(cell)
    }

    fn formula_kinds(&mut self, area: GridArea) -> Option<Vec<bool>> {
        self.fact(
            crate::FactSubject::Area(area),
            crate::ReadPurpose::FormulaKind,
            crate::ObservableFacets::FormulaKind,
            crate::FactInvalidation::OnChange,
        );
        let mut host = self.shared.host.borrow_mut();
        let host = host.as_deref_mut()?;
        calc_func::area_cells(area)
            .map(|cell| host.is_formula(cell))
            .collect()
    }

    fn formula_texts(&mut self, area: GridArea) -> Option<Vec<Option<String>>> {
        self.fact(
            crate::FactSubject::Area(area),
            crate::ReadPurpose::FormulaText,
            crate::ObservableFacets::FormulaText,
            crate::FactInvalidation::OnChange,
        );
        let mut host = self.shared.host.borrow_mut();
        let host = host.as_deref_mut()?;
        calc_func::area_cells(area)
            .map(|cell| host.formula_text(cell))
            .collect()
    }

    fn sheet_index(&mut self, sheet: SheetId) -> Option<u32> {
        self.caller()?;
        self.fact(
            crate::FactSubject::Sheet(sheet),
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()?
            .sheet_index(sheet)
    }

    fn sheet_named(&mut self, name: &str) -> Option<SheetId> {
        self.caller()?;
        self.fact(
            crate::FactSubject::Workbook,
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()?
            .sheet_named(name)
    }

    fn sheet_name(&mut self, sheet: SheetId) -> Option<String> {
        self.fact(
            crate::FactSubject::Sheet(sheet),
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()?
            .sheet_name(sheet)
    }

    fn sheet_count(&mut self) -> Option<u32> {
        if self.caller().is_none() {
            return None;
        }
        self.fact(
            crate::FactSubject::Workbook,
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        self.shared.host.borrow_mut().as_deref_mut()?.sheet_count()
    }

    fn calculated_each_time(&mut self) {
        self.shared.each_time.set(true);
    }

    /// Read without being followed: a cell outside its references that makes the sheet longer does
    /// not calculate a formula again (Excel 16.0.20625, 2026-12-17, dc-gev3i.1: `=DCOUNT(A:B,,E1:E2)`
    /// stays 2 when H10 is entered and is 9 once it is calculated again).
    fn last_used_row(&mut self, sheet: SheetId) -> Option<u32> {
        self.fact(
            crate::FactSubject::Sheet(sheet),
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::ObservationOnly,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()?
            .last_used_row(sheet)
    }

    fn workbook_name(&mut self) -> Option<String> {
        self.fact(
            crate::FactSubject::Workbook,
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnChange,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()?
            .workbook_name()
    }

    fn workbook_facts(&mut self) -> Option<std::sync::Arc<dyn calc_func::WorkbookFacts>> {
        self.caller()?;
        self.fact(
            crate::FactSubject::Workbook,
            crate::ReadPurpose::SheetMetadata,
            crate::ObservableFacets::SheetMetadata,
            crate::FactInvalidation::OnNextAuthorizedCalculation,
        );
        self.shared
            .host
            .borrow_mut()
            .as_deref_mut()?
            .workbook_facts()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_func::value::{IdAllocator, SheetId};

    /// A reader that replays fixed runs and counts the areas it is asked for.
    struct Replay {
        runs: Vec<CellRun<'static>>,
        asked: usize,
        facts: Vec<crate::FactRead>,
    }

    impl ReferenceReader for Replay {
        fn read_denial(&self) -> Option<crate::ReadDenial> {
            None
        }

        fn read_fact(&mut self, fact: crate::FactRead) {
            self.facts.push(fact);
        }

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
            self.asked += 1;
            for run in &self.runs {
                if sink(*run).is_break() {
                    return;
                }
            }
        }
    }

    static TWO: [CalcValue; 2] = [
        CalcValue::new(calc_func::value::CoreValue::Logical(true)),
        CalcValue::new(calc_func::value::CoreValue::Logical(false)),
    ];

    fn b2_c4() -> GridArea {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = sheets.issue().unwrap();
        GridArea::new(
            CellKey::new(sheet, 2, 2).unwrap(),
            CellKey::new(sheet, 4, 3).unwrap(),
        )
        .unwrap()
    }

    /// Each value is visited with its own cell, wrapping from the end of a row of the area to the
    /// start of the next; blank runs are not visited.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn values_are_visited_cell_by_cell_and_blanks_skipped() {
        let area = b2_c4();
        let mut reader = Replay {
            runs: vec![
                CellRun::Blank(1),
                CellRun::Values(&TWO),
                CellRun::Blank(1),
                CellRun::Values(&TWO),
            ],
            asked: 0,
            facts: Vec::new(),
        };
        let shared = SharedReader::new(
            &mut reader,
            None,
            area.first(),
            None,
            crate::ReadRequest::DEPENDENCY,
        );
        let mut seen = Vec::new();
        let read = ReaderCells::new(&shared).read_area(area, &mut |cell, value| {
            seen.push((cell.row(), cell.column(), value.as_logical()));
            ControlFlow::Continue(())
        });
        assert_eq!(read, Ok(()));
        assert_eq!(
            seen,
            [
                (2, 3, Some(true)),
                (3, 2, Some(false)),
                (4, 2, Some(true)),
                (4, 3, Some(false)),
            ]
        );
        assert_eq!(shared.take_refusal(), None);
    }

    /// A missing run ends the read as Unreadable and records its first cell; a visit that stops
    /// the read is not a refusal.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn missing_cells_are_unreadable() {
        let area = b2_c4();
        let mut reader = Replay {
            runs: vec![
                CellRun::Values(&TWO),
                CellRun::Missing(1),
                CellRun::Blank(3),
            ],
            asked: 0,
            facts: Vec::new(),
        };
        let shared = SharedReader::new(
            &mut reader,
            None,
            area.first(),
            None,
            crate::ReadRequest::DEPENDENCY,
        );
        let mut visits = 0;
        let read = ReaderCells::new(&shared).read_area(area, &mut |_, _| {
            visits += 1;
            ControlFlow::Continue(())
        });
        assert_eq!(read, Err(Unreadable));
        assert_eq!(visits, 2);
        assert_eq!(
            shared.take_refusal(),
            Some(ReadRefusal::Missing(
                CellKey::new(area.sheet(), 3, 2).unwrap()
            ))
        );
        let stopped = ReaderCells::new(&shared).read_area(area, &mut |_, _| ControlFlow::Break(()));
        assert_eq!(stopped, Ok(()));
        assert_eq!(shared.take_refusal(), None);
        assert_eq!(reader.asked, 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_short_read_breaks_the_contract() {
        let area = b2_c4();
        let mut reader = Replay {
            runs: vec![CellRun::Blank(5)],
            asked: 0,
            facts: Vec::new(),
        };
        let shared = SharedReader::new(
            &mut reader,
            None,
            area.first(),
            None,
            crate::ReadRequest::DEPENDENCY,
        );
        let read = ReaderCells::new(&shared).read_area(area, &mut |_, _| ControlFlow::Continue(()));
        assert_eq!(read, Err(Unreadable));
        assert_eq!(
            shared.take_refusal(),
            Some(ReadRefusal::Contract(ReadContractError {
                area,
                covered: 5
            }))
        );
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn metadata_questions_keep_their_facets_without_reading_values() {
        let at = b2_c4().first();
        let mut reader = Replay {
            runs: Vec::new(),
            asked: 0,
            facts: Vec::new(),
        };
        {
            let shared =
                SharedReader::new(&mut reader, None, at, None, crate::ReadRequest::DEPENDENCY);
            let mut host = ReaderHost { shared: &shared };
            assert_eq!(host.formula_text(at), None);
            assert_eq!(host.is_formula(at), None);
            assert_eq!(host.caller(), Some(at));
        }
        assert_eq!(reader.asked, 0);
        assert_eq!(reader.facts.len(), 2);
        assert_eq!(reader.facts[0].subject, crate::FactSubject::Cell(at));
        assert_eq!(
            reader.facts[0].request.facets,
            crate::ObservableFacets::FormulaText
        );
        assert_eq!(
            reader.facts[1].request.facets,
            crate::ObservableFacets::FormulaKind
        );
        assert_eq!(
            reader.facts[0].invalidation,
            crate::FactInvalidation::OnChange
        );
    }
}
