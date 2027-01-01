//! The call interface: [`invoke`] runs a resolved catalogue entry on the arguments its caller
//! supplies through [`PreparedArguments`], with services ([`EvalServices`]) and scratch storage
//! ([`FunctionCallScratch`]) that the caller owns and reuses.
//!
//! The entry's declarations decide the order of work: the arity is checked before any argument
//! is asked for; an eager entry's arguments are asked for once each, in order, and admitted
//! against their parameter classes before its kernel runs; a lazy entry's kernel asks for the
//! arguments it selects itself, each admitted when it is asked for, so an argument it does not
//! select is never evaluated.

use crate::Availability;
use crate::catalogue::{CatalogueEntry, FunctionCallTarget, FunctionId, Kernel, ParameterClass};
use crate::kernel::{Exit, Site, Step};
use crate::declared::{Running, uses};
use crate::locale::CalcEnvironment;
use crate::ported::excel_numeric::AnsweringAs;
use crate::value::{
    CalcValue, CellKey, CoreRef, GridArea, NumericMode, SheetId, WorksheetErrorCode,
};
use calc_catalogue::ContextFacility;
use std::fmt;
use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

/// The arguments of one call. The caller produces each value when the call interface asks for
/// it, so a lazy entry's held-back arguments are never evaluated by the interface.
pub trait PreparedArguments {
    /// The number of arguments at the call site, omitted ones included.
    fn count(&self) -> usize;

    /// Argument `index`, below [`PreparedArguments::count`]. An omitted argument is
    /// [`CalcValue::missing`].
    fn argument(&mut self, index: usize) -> CalcValue;

    /// All the arguments where they lie, when the caller has evaluated them already: a kernel that
    /// takes them as they are reads them there, without a copy.
    fn evaluated(&self) -> Option<&[CalcValue]> {
        None
    }

    /// Whether a lazy kernel that is entered again asked for argument `index` on an earlier entry,
    /// which has worked it out since. A kernel given all its arguments at once is entered once.
    fn selected_before(&self, index: usize) -> bool {
        let _ = index;
        false
    }
}

/// Typed read access to the cells that a reference argument names, supplied by the caller with
/// the services. A kernel reads a reference only through it and never reaches workbook state.
pub trait CellReader {
    /// Whether reference positions are the original worksheet positions. A reader can supply
    /// captured values at relocated positions while being unable to supply their addresses; such
    /// a reader must return false. CELL and FORMULATEXT consult this before using an address;
    /// callers must independently refuse other position-dependent operations when it is false.
    /// Ordinary workbook readers retain the default of true.
    fn reference_positions_known(&self) -> bool {
        true
    }

    /// Whether reference columns are their original worksheet columns, even if rows are
    /// relocated. This does not make the row or the full address known.
    fn reference_columns_known(&self) -> bool {
        self.reference_positions_known()
    }

    /// Calls `visit` for the cells of `area` that hold a value, in row-major order (each row left
    /// to right, rows top to bottom), until `visit` returns [`ControlFlow::Break`]; it then
    /// returns `Ok`. A cell it does not visit is blank, and it may also visit a blank cell as
    /// [`CoreRef::Empty`]. [`Unreadable`] when it cannot supply the values of `area`.
    fn read_area(
        &mut self,
        area: GridArea,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
    ) -> Result<(), Unreadable>;

    /// [`CellReader::read_area`] for a caller that can do without cells the reader can't give yet: refused,
    /// it leaves no mark that the formula waits for them. The caller then reads the cells it needs by
    /// themselves. The default is the ordinary read.
    fn read_ready_area(
        &mut self,
        area: GridArea,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
    ) -> Result<(), Unreadable> {
        self.read_area(area, visit)
    }

    /// The value of the cell `at`, past the end of the reference the formula names, blank as [`CoreRef::Empty`].
    /// Excel files no dependency on it (LOOKUP with a result line shorter than an array of keys). A reader that
    /// keeps what a formula reads leaves this cell out.
    fn read_unfiled(&mut self, at: CellKey) -> Result<CalcValue, Unreadable> {
        let mut found = CalcValue::empty();
        self.read_area(GridArea::cell(at), &mut |_, value| {
            found = value.clone();
            ControlFlow::Break(())
        })?;
        Ok(found)
    }

    /// Where the exact search for `key` ends in `area`, one row or one column (its position from 0,
    /// or `Some(None)` when no cell is equal), from an index of the cells earlier searches of the
    /// same area read ([`crate::LineIndex`]). `None`: the reader keeps none or cannot answer from
    /// it, and the caller searches the area. An answer stands for that search in all it records.
    fn search_line(&mut self, _area: GridArea, _key: &crate::ExactKey<'_>) -> Option<Option<u64>> {
        None
    }

    /// What SUM had come to after `area`, read from its first cell to its last with nothing before it, when an
    /// earlier SUM or AVERAGE of the same cells left it with the reader ([`CellReader::keep_sum`]). `None`: the
    /// caller reads the area. An answer stands for that read in all it records.
    fn shared_sum(&mut self, _area: GridArea) -> Option<RunningSum> {
        None
    }

    /// Offers the reader what the read of `area` just made came to, for the next SUM or AVERAGE of it.
    fn keep_sum(&mut self, _area: GridArea, _sum: RunningSum) {}

    /// The cells of `area` as an earlier complete read gave them, when that read left them with the reader
    /// ([`CellReader::keep_cells`]). `None`: the caller reads the area. An answer stands for that read in all
    /// it records, so for one that `stops_at_error` cells are given only when none of them holds an error.
    fn shared_cells(&mut self, _area: GridArea, _stops_at_error: bool) -> Option<Arc<HeldCells>> {
        None
    }

    /// Whether the read of `area` about to be made is worth keeping: another was asked for before it.
    fn wants_cells(&mut self, _area: GridArea) -> bool {
        false
    }

    /// Offers the reader the cells the complete read of `area` just made gave.
    fn keep_cells(&mut self, _area: GridArea, _cells: Arc<HeldCells>) {}

    /// Whether `area` holds a cell: a constant, a formula or what an array fills, whatever its value, and over whole
    /// rows a hidden row too. `None` when the reader cannot say. It reads no value and names no dependency: COUNTBLANK
    /// asks it about the 16-row blocks of its range and the cells around them (dc-nvvb9), which Excel counts from the
    /// sheet's storage, not from the cells the formula references.
    fn holds_a_cell(&mut self, _area: GridArea) -> Option<bool> {
        None
    }

    /// What SUBTOTAL and AGGREGATE leave out of `area`: the cells holding a SUBTOTAL or
    /// AGGREGATE formula (one that a defined name computes is counted), and the rows that are hidden or filtered out. An explicit `None` when
    /// the reader cannot say; those functions then refuse a reference argument as not modelled
    /// rather than count cells Excel would leave out.
    fn subtotal_exclusions(&mut self, area: GridArea) -> Option<SubtotalExclusions>;
}

/// The cells of a range that hold a value, as one read of the whole of it gave them.
#[derive(Debug, Default)]
pub struct HeldCells {
    cells: Vec<(u64, CalcValue)>,
    holds_error: bool,
    is_plain: bool,
    alike: OnceLock<Alike>,
}

/// Which cells of a range no criterion can tell from each other, as groups numbered from 0.
#[derive(Debug)]
pub(crate) struct Alike {
    /// The group of each cell.
    pub(crate) group: Vec<u32>,
    /// Where each group begins in `members`, and their end.
    starts: Vec<u32>,
    members: Vec<u32>,
}

impl Alike {
    pub(crate) fn new(group: Vec<u32>, groups: usize) -> Self {
        let mut starts = vec![0u32; groups + 1];
        for of in &group {
            starts[*of as usize + 1] += 1;
        }
        for at in 1..starts.len() {
            starts[at] += starts[at - 1];
        }
        let (mut next, mut members) = (starts.clone(), vec![0; group.len()]);
        for (cell, of) in (0..).zip(&group) {
            let place = &mut next[*of as usize];
            members[*place as usize] = cell;
            *place += 1;
        }
        Alike { group, starts, members }
    }
    /// How many groups there are.
    pub(crate) fn groups(&self) -> usize {
        self.starts.len() - 1
    }
    /// The cells of `group`, in order; there is at least one.
    pub(crate) fn members(&self, group: usize) -> &[u32] {
        &self.members[self.starts[group] as usize..self.starts[group + 1] as usize]
    }
}

impl HeldCells {
    /// `cells` by their offsets in the range, row by row, in increasing order.
    pub(crate) fn new(cells: Vec<(u64, CalcValue)>) -> Self {
        let (mut holds_error, mut is_plain) = (false, true);
        for (_, value) in &cells {
            match value.core_ref() {
                CoreRef::Number(n) => is_plain &= (n == 0.0 || n.is_normal()) && !value.is_excel_overflow(),
                CoreRef::Error(_) => holds_error = true,
                CoreRef::Text(_) | CoreRef::Logical(_) => {}
                _ => is_plain = false,
            }
        }
        HeldCells { cells, holds_error, is_plain, alike: OnceLock::new() }
    }

    /// Whether one of the cells holds an error, at which many functions stop reading.
    pub fn holds_error(&self) -> bool {
        self.holds_error
    }

    /// Whether every one holds an ordinary number, a text, a logical value or an error.
    pub(crate) fn is_plain(&self) -> bool {
        self.is_plain
    }

    /// The cells that hold a value, each with its offset in the range, row by row.
    pub fn cells(&self) -> &[(u64, CalcValue)] {
        &self.cells
    }

    /// The cells that no criterion can tell from each other.
    pub(crate) fn alike(&self) -> &Alike {
        self.alike.get_or_init(|| crate::catalogue::conditional::alike(&self.cells))
    }

    /// Which of the cells is at `offset` in the range.
    pub(crate) fn at(&self, offset: u64) -> Option<usize> {
        // Where no cell of the range is blank, each is at its own offset.
        let same = usize::try_from(offset).ok().filter(|at| self.cells.get(*at).is_some_and(|(held, _)| *held == offset));
        same.or_else(|| self.cells.binary_search_by_key(&offset, |(at, _)| *at).ok())
    }
}

/// Where SUM's addition stands: the total, and the total before the last number, which the
/// adjustment of the last addition needs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RunningSum {
    pub total: f64,
    pub last_left: f64,
    /// How many numbers were added.
    pub numbers: u64,
}

/// The cells of an area that SUBTOTAL and AGGREGATE leave out, as a [`CellReader`] reports them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubtotalExclusions {
    /// The cells whose formula calls SUBTOTAL or AGGREGATE itself, not through a defined name.
    pub nested_subtotals: Vec<CellKey>,
    /// The rows hidden by hand (SUBTOTAL's function numbers 101 to 111 leave them out).
    pub hidden_rows: Vec<u32>,
    /// The rows a filter hides (every function number leaves them out).
    pub filtered_rows: Vec<u32>,
}

/// A source of uniform random numbers for RAND, RANDBETWEEN and RANDARRAY, which the caller
/// supplies with the services. Without one a call requiring a random choice is refused.
/// RANDBETWEEN can still return the only possible integer in a collapsed range.
pub trait RandomSource {
    /// A number in [0, 1).
    fn next_unit(&mut self) -> f64;
}

/// The week start the last WEEKNUM or ISOWEEKNUM of a calculation pass left, which a WEEKNUM
/// whose return type is below 1 or from 22 up reads (dc-amhpx; Excel 16.0.20527, serial
/// Touchstone requests with primers, fn2 2026-11-16: with no such call earlier in the pass it is
/// #NUM!; after types 1 and 17 it numbers weeks from Sunday, after 2, 11, 21 and ISOWEEKNUM from
/// Monday as type 2 does; after types 12 to 16, type 0 or an erroring WEEKNUM it is #NUM!).
pub trait WeekState {
    /// `Some(None)`: no week start (the result is #NUM!); `Some(Some(t))`: number weeks as
    /// return type `t` does; `None`: not known in this evaluation (the call is refused).
    fn week_start(&self) -> Option<Option<u8>>;
    /// Records what a WEEKNUM or ISOWEEKNUM call left; `None` makes it unknown.
    fn set_week_start(&mut self, start: Option<Option<u8>>);
}

/// A [`CellReader`]'s refusal to supply the values of an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

/// Resolves reference text, as INDIRECT reads it, in the calling formula's workbook context: its
/// sheets, and its cell, from which relative R1C1 text is offset. calc-func holds neither, and
/// no reference grammar, so the caller supplies the resolution with the services
/// ([`EvalServices::with_reference_text`]); calc-fml implements it with its reference binder.
pub trait ReferenceText {
    /// The reference `text` (UTF-16 code units) names, read in A1 notation when `a1` is true and
    /// in R1C1 notation otherwise.
    fn resolve(&mut self, text: &[u16], a1: bool) -> TextReference;
}

/// What a [`ReferenceText`] resolution gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextReference {
    /// The text names this area.
    Area(GridArea),
    /// The text names no reference: the worksheet error #REF!.
    Invalid,
    /// What the text names is not modelled (a defined name, another workbook), and the call is
    /// refused.
    NotModelled,
}

/// The host identifies a visible pivot output; its value is read through the normal cell reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PivotLookup {
    /// Worksheet cell that contains the pivot result.
    Cell(CellKey),
    /// Worksheet error to return for the requested pivot lookup.
    Error(WorksheetErrorCode),
    /// The host cannot model the requested pivot lookup.
    NotModelled,
}

/// Facts about the workbook and its cells that only the host holds, which CELL, INFO, ISFORMULA,
/// FORMULATEXT, SHEET and SHEETS read (ported from OxFunc's `host_info.rs` HostInfoProvider, at
/// 6fca3518). Every question is required. An explicit `None` refuses a fact the host cannot supply.
pub trait HostFacts {
    /// Locate a visible pivot result for a data field and its field-item filters.
    fn pivot_data_cell(
        &mut self,
        data_field: &str,
        pivot_table: &[GridArea],
        fields: &[(String, CalcValue)],
    ) -> PivotLookup;

    /// Whether any of `areas` touches a pivot table, `None` when the host cannot say.
    /// GETPIVOTDATA with a reference first (the legacy order) asks it: #REF! without a pivot
    /// table, and with one the legacy name is looked up ([`HostFacts::pivot_legacy_cell`]).
    fn pivot_table_at(&mut self, areas: &[GridArea]) -> Option<bool> {
        let _ = areas;
        None
    }

    /// The legacy form GETPIVOTDATA(pivot_table, name): the cell that `name` names in the one
    /// pivot table `pivot_table` touches, the worksheet error of a name that names none, or
    /// not modelled.
    fn pivot_legacy_cell(&mut self, name: &str, pivot_table: &[GridArea]) -> PivotLookup {
        let _ = (name, pivot_table);
        PivotLookup::NotModelled
    }

    /// Whether `sheet` is a sheet of another workbook, read from the workbook's link to it
    /// (dc-ylr): Excel 16.0.20527 (2026-10-30, the other book closed) gives SUMIF, COUNTIF,
    /// SUMIFS, COUNTIFS, AVERAGEIF and OFFSET #VALUE! for a reference to it, and CELL, ISFORMULA
    /// and FORMULATEXT #N/A. The default says no sheet is.
    fn is_external_sheet(&mut self, sheet: SheetId) -> bool;

    /// The cell whose formula is being evaluated.
    fn caller(&mut self) -> Option<CellKey>;

    /// Whether `cell` holds a formula.
    fn is_formula(&mut self, cell: CellKey) -> Option<bool>;

    /// The formula `cell` holds, as Excel shows it (with its leading `=`), `Some(None)` when it
    /// holds none.
    fn formula_text(&mut self, cell: CellKey) -> Option<Option<String>>;

    /// Whether each cell of `area` holds a formula, row by row: one question for the whole area
    /// (ISFORMULA of a range), so a host that records what was asked records one fact for it.
    fn formula_kinds(&mut self, area: GridArea) -> Option<Vec<bool>> {
        area_cells(area).map(|cell| self.is_formula(cell)).collect()
    }

    /// The formula each cell of `area` holds, row by row, as [`Self::formula_text`] gives it:
    /// one question for the whole area (FORMULATEXT of a range).
    fn formula_texts(&mut self, area: GridArea) -> Option<Vec<Option<String>>> {
        area_cells(area)
            .map(|cell| self.formula_text(cell))
            .collect()
    }

    /// The one-based position of `sheet` among the workbook's sheets.
    fn sheet_index(&mut self, sheet: SheetId) -> Option<u32>;

    /// The sheet named `name` (any case).
    fn sheet_named(&mut self, name: &str) -> Option<SheetId>;

    /// The name of `sheet`.
    fn sheet_name(&mut self, sheet: SheetId) -> Option<String>;

    /// The current workbook identity in the pinned model, including a successful Save As.
    /// This is namespace metadata, independent of the file facts used by CELL and INFO.
    fn workbook_name(&mut self) -> Option<String> {
        None
    }

    /// How many sheets the workbook holds.
    fn sheet_count(&mut self) -> Option<u32>;

    /// The last row of `sheet`'s used range: the D functions count no blank record below it (Excel
    /// 16.0.20625, 2026-12-16: `=DCOUNT(A1:B5,,E1:E2)` over a, blank, b with nothing on the sheet
    /// below row 4 is 3, `=DCOUNT(A1:B3,,E1:E2)` 2). A row is used that holds a cell with a value, a
    /// formula, a format or a note, or that has a format, a height, or is hidden or grouped; a
    /// validation, a conditional format or a column's format uses none (2026-12-17, dc-gev3i.1).
    /// So does any row element of the file, a bare `<row r="12"/>` too.
    /// Excel keeps a row it once used until something reads UsedRange; here a cleared row is
    /// unused at once. The default does not say.
    fn last_used_row(&mut self, sheet: SheetId) -> Option<u32> {
        let _ = sheet;
        None
    }

    /// The call makes its formula one that every calculation calculates, as SUMIF does with a sum range smaller than its
    /// range (docs/architecture/VOLATILITY.md, section 3). By default nothing keeps that.
    fn calculated_each_time(&mut self) {}

    /// The host's facts about the workbook's file, formats and views and about the application
    /// ([`WorkbookFacts`]), which CELL and INFO read (dc-uar).
    fn workbook_facts(&mut self) -> Option<Arc<dyn WorkbookFacts>>;
}

/// Facts about the workbook that only its host holds, beyond the cells' values: the file it was
/// opened from, each cell's format, the columns' widths, the sheets' views, the calculation mode
/// and the application (dc-uar). CELL reads the first four, INFO the rest. Every question is required; an explicit `None` refuses an unavailable fact. The host gives one snapshot per recalculation, shared by the threads that
/// evaluate it.
pub trait WorkbookFacts: Send + Sync + fmt::Debug {
    /// The format of `cell`: its number format code, horizontal alignment and whether it is
    /// locked.
    fn cell_format(&self, cell: CellKey) -> Option<CellFormatFacts>;

    /// Rounds a stored numeric result to the cell format when the workbook requests it.
    fn displayed_precision_number(&self, cell: CellKey, value: f64) -> Option<f64> {
        crate::format::round_displayed_precision(value, &self.cell_format(cell)?.number_format)
    }

    /// The width of `column` (1-based) of `sheet` as Excel shows it.
    fn column_width(&self, sheet: SheetId, column: u32) -> Option<ColumnWidth>;

    /// The workbook's file: its folder and file name.
    fn file(&self) -> Option<WorkbookFile>;

    /// The active cell of the workbook's active sheet, which CELL without a reference reads.
    fn active_cell(&self) -> Option<CellKey>;

    /// The top left cell of `sheet`'s window, which INFO("origin") reads.
    fn top_left_cell(&self, sheet: SheetId) -> Option<CellKey>;

    /// The last row of `sheet` that is used although it may hold nothing: one with a format, a
    /// height, a merge or a note, a hidden or grouped one, or the last row the file has an element
    /// for ([`HostFacts::last_used_row`]).
    fn last_formatted_row(&self, sheet: SheetId) -> Option<u32> {
        let _ = sheet;
        None
    }

    /// Whether a row from `first` to `last` of `sheet` was hidden until the edit that started this calculation: for
    /// COUNTBLANK it still is in use.
    fn rows_were_hidden(&self, sheet: SheetId, first: u32, last: u32) -> bool {
        let _ = (sheet, first, last);
        false
    }

    /// The merged areas of `sheet`, imported or authored since: a spill does not cover them
    /// (dc-0hs9q). None by default.
    fn merged_areas(&self, sheet: SheetId) -> std::sync::Arc<[calc_value::GridArea]> {
        let _ = sheet;
        std::sync::Arc::from([])
    }

    /// The cells of the array formula entered over a range that `cell` belongs to. None by default.
    fn array_area(&self, cell: CellKey) -> Option<calc_value::GridArea> {
        let _ = cell;
        None
    }

    /// The calculation mode, which INFO("recalc") reads.
    fn calculation_mode(&self) -> Option<CalculationMode>;

    /// The facts about the application and its platform that INFO reads.
    fn application(&self) -> Option<ApplicationFacts>;

    /// The worksheets in all open workbooks, chart sheets left out, which INFO("numfile") counts.
    /// `None` by default: the workbook's own sheets.
    fn open_worksheets(&self) -> Option<u32> {
        None
    }

    /// The answer of one of Excel's macro functions about a workbook (GET.CELL, GET.WORKBOOK and the others), by its
    /// C API number. `read` gives the value that a cell shows. `Err` has the status that an add-in gets, or `None`
    /// when the host answers none of them.
    fn information(
        &self,
        function: i32,
        operands: &[CalcValue],
        home: Option<SheetId>,
        view: Option<crate::udf::UserView>,
        read: &mut dyn FnMut(CellKey) -> Result<CalcValue, String>,
    ) -> Option<Result<CalcValue, (i32, String)>> {
        let _ = (function, operands, home, view, read);
        None
    }

    /// What a CUBE function's connection name reaches.
    fn cube_model(&self, _connection: &str) -> crate::cube::CubeLookup {
        crate::cube::CubeLookup::NoConnection
    }
}

/// A cell's format as CELL reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellFormatFacts {
    /// The number format code, as the file writes it (`General`, `0.00`, ...).
    pub number_format: String,
    /// The built-in number format ID the cell's format names, when the workbook does not declare
    /// that ID itself: the locale-dependent ones (14, 22) class by the locale's own code.
    pub builtin: Option<u32>,
    /// Horizontal alignment recorded in the cell format.
    pub horizontal: HorizontalAlignment,
    /// Whether the cell is locked (protection's `locked`, which is true unless a format clears
    /// it).
    pub locked: bool,
}

/// A cell format's horizontal alignment (`<alignment horizontal>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorizontalAlignment {
    /// Excel chooses alignment according to the value type.
    General,
    /// Align to the left edge.
    Left,
    /// Center within the cell.
    Center,
    /// Align to the right edge.
    Right,
    /// Repeat the content to fill the cell.
    Fill,
    /// Justify the content within the cell.
    Justify,
    /// Center across the selected cells.
    CenterContinuous,
    /// Distribute the content evenly within the cell.
    Distributed,
}

/// A column's width as Excel shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnWidth {
    /// The width in characters of the default font's widest digit, as Excel's column width
    /// shows it (8.43 for the default column of a Calibri or Aptos Narrow 11 workbook); 0 for a
    /// hidden column.
    pub characters: f64,
    /// Whether the column has the sheet's default width (no width of its own).
    pub default: bool,
}

/// The workbook's file as CELL("filename") and a reference to another sheet name it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkbookFile {
    /// The folder the file was opened from, with its trailing separator; `None` for a workbook
    /// never saved, whose file name CELL("filename") gives as empty text.
    pub folder: Option<String>,
    /// The file name (`Book1.xlsx`), or a never-saved workbook's name (`Book1`).
    pub name: String,
}

/// The calculation mode INFO("recalc") reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalculationMode {
    /// Recalculate automatically when inputs change.
    Automatic,
    /// Recalculate automatically, with data tables calculated on demand.
    AutomaticExceptTables,
    /// Recalculate on explicit request.
    Manual,
}

/// The facts about the application and its platform that INFO reads; a `None` field refuses its
/// type as not modelled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplicationFacts {
    /// INFO("release"): the application's version (`16.0`).
    pub release: Option<String>,
    /// INFO("osversion"): the operating system (`Windows (64-bit) NT 10.00`).
    pub os_version: Option<String>,
    /// INFO("system"): `pcdos` on Windows, `mac` on a Mac.
    pub system: Option<String>,
    /// INFO("directory"): the current folder, with its trailing separator.
    pub directory: Option<String>,
}

/// Calls LAMBDA values, as MAP, REDUCE, SCAN, BYROW, BYCOL and MAKEARRAY call the LAMBDA they
/// are given. calc-func holds no formula evaluator, so the caller supplies one with the services
/// ([`EvalServices::with_callables`]); calc-fml implements it with its own evaluator. Without one
/// those functions are refused as not modelled.
pub trait CallableInvoker {
    /// The value of calling `callable` (a value whose [`CalcValue::callable_value`] is set) with
    /// `arguments`. A call that is not a LAMBDA call's value (a callable of another formula, a
    /// call of the wrong number of arguments) is the worksheet error Excel gives it. When the
    /// evaluation of the call stops with a fault, the invoker keeps the fault for its caller and
    /// returns [`CallAbandoned`]; the kernel then stops, and the caller reports the kept fault.
    fn call(
        &mut self,
        callable: &CalcValue,
        arguments: &[CalcValue],
    ) -> Result<CalcValue, CallAbandoned>;

    /// Advances the same helper invocation. `None` retains its arguments and activation;
    /// the helper must not move to another item until it receives a value.
    fn call_slice(
        &mut self,
        callable: &CalcValue,
        arguments: &[CalcValue],
    ) -> Result<Option<CalcValue>, CallAbandoned> {
        self.call(callable, arguments).map(Some)
    }

    /// [`call_slice`](Self::call_slice), except that a call whose value is a reference gives the
    /// reference itself rather than its values (REDUCE's result may be one: Excel 16.0.20527,
    /// `=ISREF(REDUCE(0,B1:B3,LAMBDA(a,v,v)))` is TRUE). The caller reads it where it needs values.
    fn call_slice_keeping_reference(
        &mut self,
        callable: &CalcValue,
        arguments: &[CalcValue],
    ) -> Result<Option<CalcValue>, CallAbandoned> {
        self.call_slice(callable, arguments)
    }

    /// The value of the formula in `cell`, a criterion of a D function under a heading that names
    /// no field, for the record `record` (from 0) of `records`, the list's rows below its labels
    /// down to the sheet's last used row. Excel reads the formula as written for the first record:
    /// each row-relative corner of a reference moves down with the record, and such a reference
    /// keeps only what lies in `records` (#REF! for nothing); a name the workbook does not hold
    /// is the record's cell in the column `label` gives for it. The formula's operations meet
    /// the D function's floating-point `status` ([`crate::FloatStatus`]). `None` when the invoker
    /// cannot read the formula.
    fn criterion(
        &mut self,
        cell: CellKey,
        records: GridArea,
        record: u32,
        label: &LabelColumn<'_>,
        status: &crate::FloatStatus,
    ) -> Result<Option<CalcValue>, CallAbandoned> {
        let _ = (cell, records, record, label, status);
        Ok(None)
    }
}

/// The column (from 0) of a list whose label a name spells, `None` for none; an error when the
/// comparison cannot decide.
pub type LabelColumn<'l> = dyn Fn(&[u16]) -> Result<Option<usize>, CallAbandoned> + 'l;

/// A [`CallableInvoker`]'s report that a call stopped with a fault it keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallAbandoned;

/// The services a call runs with, owned by the caller: the numeric policy, which every
/// arithmetic site reads instead of assuming one, the typed reader of reference arguments, and
/// the resolution of reference text.
pub struct EvalServices<'s> {
    numeric: &'s NumericMode,
    cells: Option<&'s mut dyn CellReader>,
    random: Option<&'s mut dyn RandomSource>,
    reference_text: Option<&'s mut dyn ReferenceText>,
    environment: Option<&'s CalcEnvironment>,
    number_separators: Option<(&'s str, &'s str)>,
    host: Option<&'s mut dyn HostFacts>,
    callables: Option<&'s mut dyn CallableInvoker>,
    week: Option<&'s mut dyn WeekState>,
    conditional: Option<&'s mut dyn crate::ConditionalObserver>,
    lotus_evaluation: bool,
    float_status: Option<&'s crate::FloatStatus>,
    whole_arrays: bool,
    /// The ranges read so far in a call that runs once for each of several criteria, which reads
    /// them for each; `None` outside one.
    pub(crate) kept_ranges: Option<Vec<KeptRange>>,
}

/// What a complete read of a criteria or target range gave.
pub(crate) struct KeptRange {
    pub(crate) area: GridArea,
    pub(crate) width: u32,
    pub(crate) held: Arc<HeldCells>,
}

impl<'s> EvalServices<'s> {
    /// Services without a cell reader: a reference argument that a kernel must read is refused
    /// with [`FunctionFault::ReferenceUnreadable`].
    pub fn new(numeric: &'s NumericMode) -> Self {
        EvalServices {
            numeric,
            cells: None,
            random: None,
            reference_text: None,
            environment: None,
            number_separators: None,
            host: None,
            callables: None,
            week: None,
            conditional: None,
            lotus_evaluation: false,
            float_status: None,
            whole_arrays: false,
            kept_ranges: None,
        }
    }

    /// Services whose kernels read reference arguments through `cells`.
    pub fn with_cells(numeric: &'s NumericMode, cells: &'s mut dyn CellReader) -> Self {
        EvalServices {
            numeric,
            cells: Some(cells),
            random: None,
            reference_text: None,
            environment: None,
            number_separators: None,
            host: None,
            callables: None,
            week: None,
            conditional: None,
            lotus_evaluation: false,
            float_status: None,
            whole_arrays: false,
            kept_ranges: None,
        }
    }

    /// These services, with reference text resolved by `resolution`. Without one, a call that
    /// must resolve reference text (INDIRECT's) is refused as not modelled.
    pub fn with_reference_text(self, resolution: &'s mut dyn ReferenceText) -> Self {
        EvalServices {
            reference_text: Some(resolution),
            ..self
        }
    }

    /// These services with `random` as the source of RAND, RANDBETWEEN and RANDARRAY.
    pub fn with_random(mut self, random: &'s mut dyn RandomSource) -> Self {
        self.random = Some(random);
        self
    }

    /// These services with the calculation pass's WEEKNUM state ([`WeekState`]).
    pub fn with_week_state(mut self, week: &'s mut dyn WeekState) -> Self {
        self.week = Some(week);
        self
    }

    /// Supplies a bounded diagnostic observer for conditional aggregates.
    pub fn with_conditional_observer(mut self, observer: &'s mut dyn crate::ConditionalObserver) -> Self {
        self.conditional = Some(observer);
        self
    }

    pub(crate) fn conditional_observer(&mut self) -> Option<&mut (dyn crate::ConditionalObserver + 's)> {
        self.conditional.as_deref_mut()
    }

    /// These services in `environment`: the date system, locale profile and clock that the
    /// date, time and number-format kernels read. Without one those kernels are refused as not
    /// modelled.
    pub fn with_environment(mut self, environment: &'s CalcEnvironment) -> Self {
        self.environment = Some(environment);
        self
    }

    /// Known decimal and grouping separators when a complete locale is unavailable.
    /// These supply NUMBERVALUE's defaults; they do not establish currency or date grammar.
    /// A complete environment profile, when supplied, takes precedence.
    pub fn with_number_separators(mut self, decimal: &'s str, group: &'s str) -> Self {
        self.number_separators = Some((decimal, group));
        self
    }

    /// The environment and the separators as a call's [`Site`] keeps them, which notes their use.
    pub(crate) fn locale_for_site(&self) -> (Option<CalcEnvironment>, Option<(&'s str, &'s str)>) {
        (self.environment.copied(), self.number_separators)
    }

    /// These services with `callables` as the caller of LAMBDA values ([`CallableInvoker`]).
    pub fn with_callables(mut self, callables: &'s mut dyn CallableInvoker) -> Self {
        self.callables = Some(callables);
        self
    }

    pub(crate) fn callables(&mut self) -> Option<&mut (dyn CallableInvoker + 's)> {
        uses(ContextFacility::Callables);
        self.callables.as_deref_mut()
    }

    /// These services with `host` as the source of the host's facts ([`HostFacts`]).
    pub fn with_host(mut self, host: &'s mut dyn HostFacts) -> Self {
        self.host = Some(host);
        self
    }

    /// These services for a formula on a sheet with the Lotus evaluation option
    /// (`sheetPr transitionEvaluation`), which reads text as 0 where the default mode gives
    /// #VALUE! (dc-4oy5). Only the operators named in the arithmetic module read it.
    pub fn with_lotus_evaluation(mut self) -> Self {
        self.lotus_evaluation = true;
        self
    }

    /// These services inside a D function's criterion, whose operations meet the call's
    /// floating-point `status` ([`crate::FloatStatus`]).
    pub fn with_float_status(mut self, status: &'s crate::FloatStatus) -> Self {
        self.float_status = Some(status);
        self
    }

    /// The floating-point status of the D function's call whose criterion this call runs in.
    pub(crate) fn float_status(&self) -> Option<&'s crate::FloatStatus> {
        self.float_status
    }

    /// These services for a call in an array formula, or in a LAMBDA's body in any formula
    /// ([`Self::whole_arrays`]).
    pub fn with_whole_arrays(mut self, whole: bool) -> Self {
        self.whole_arrays = whole;
        self
    }

    /// Whether the call reads an array held in a cell of an array as the array it is, as every call
    /// of an array formula and of a LAMBDA's body does; an ordinary formula reads it as a legacy
    /// formula reads a reference ([`crate::value::CalcArray::boxed`]).
    pub(crate) fn whole_arrays(&self) -> bool {
        self.whole_arrays
    }

    /// Whether the formula's sheet has the Lotus evaluation option.
    pub(crate) fn lotus_evaluation(&self) -> bool {
        uses(ContextFacility::LotusEvaluation);
        self.lotus_evaluation
    }

    /// The version of Excel the call answers as: the newest known where the caller names none.
    pub(crate) fn excel_version(&self) -> crate::ExcelVersion {
        uses(ContextFacility::ExcelVersion);
        self.environment.map_or_else(Default::default, |environment| environment.excel_version)
    }

    /// The explicit environment for this invocation.
    pub(crate) fn environment(&self) -> Option<CalcEnvironment> {
        uses(ContextFacility::Environment);
        self.environment.copied()
    }

    /// The explicit host questions for this invocation.
    pub(crate) fn host(&mut self) -> Option<&mut (dyn HostFacts + 's)> {
        uses(ContextFacility::Host);
        self.host.as_deref_mut()
    }

    /// Return the arithmetic policy selected by the caller.
    pub fn numeric_mode(&self) -> &'s NumericMode {
        self.numeric
    }

    pub(crate) fn cells(&mut self) -> Option<&mut (dyn CellReader + 's)> {
        uses(ContextFacility::Cells);
        self.cells.as_deref_mut()
    }

    pub(crate) fn random(&mut self) -> Option<&mut (dyn RandomSource + 's)> {
        uses(ContextFacility::Random);
        self.random.as_deref_mut()
    }

    /// Ends the week start an earlier call of the pass left, without reading it.
    pub(crate) fn end_week_start(&mut self) {
        uses(ContextFacility::WeekReset);
        if let Some(week) = self.week.as_deref_mut() {
            week.set_week_start(Some(None));
        }
    }

    pub(crate) fn week_state(&mut self) -> Option<&mut (dyn WeekState + 's)> {
        uses(ContextFacility::WeekState);
        self.week.as_deref_mut()
    }

    pub(crate) fn reference_text(&mut self) -> Option<&mut (dyn ReferenceText + 's)> {
        uses(ContextFacility::ReferenceText);
        self.reference_text.as_deref_mut()
    }
}

impl fmt::Debug for EvalServices<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EvalServices")
            .field("numeric", self.numeric)
            .field("cells", &self.cells.is_some())
            .field("random", &self.random.is_some())
            .field("reference_text", &self.reference_text.is_some())
            .field("environment", &self.environment)
            .field("host", &self.host.is_some())
            .field("callables", &self.callables.is_some())
            .finish()
    }
}

/// Argument storage the caller owns and reuses across calls, so a call on warm scratch does not
/// allocate for its arguments.
#[derive(Debug, Default)]
pub struct FunctionCallScratch {
    arguments: Vec<CalcValue>,
    task: Option<Box<dyn KernelTask>>,
    task_target: Option<FunctionId>,
    /// How the task's call met the floating-point status as it started; its arguments stay in
    /// `arguments` until it ends ([`crate::float_status::end`]).
    task_begun: Option<crate::float_status::Begun>,
}

impl FunctionCallScratch {
    /// Create empty scratch for the first call.
    pub fn new() -> Self {
        Self::default()
    }
}

/// An infrastructure or admission failure of a call, distinct from a worksheet error value that
/// a kernel computes. A caller reports a call that ends in a fault as not calculated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FunctionFault {
    /// Excel knows this entry, but its implementation belongs to another work package.
    NotHeld {
        /// Catalogue entry that the caller requested.
        id: FunctionId,
        /// Work package that owns the implementation.
        owner: &'static str,
    },
    /// The owner has deferred this class of entry.
    Deferred {
        /// Catalogue entry that the caller requested.
        id: FunctionId,
        /// Deferral category attached to the catalogue entry.
        class: crate::Deferral,
    },
    /// Binding forms are evaluated by the formula language.
    Binding {
        /// Catalogue entry for the language binding form.
        id: FunctionId,
    },
    /// Scratch still owns an activation of another catalogue entry. It is preserved for the
    /// original caller rather than silently replaced or executed twice.
    ContinuationTarget {
        /// Catalogue entry that owns the suspended task.
        expected: FunctionId,
        /// Catalogue entry passed to this invocation.
        received: FunctionId,
    },
    /// The call supplies a number of arguments that the entry's arity does not admit.
    ArityMismatch {
        /// Catalogue entry that rejected the call.
        id: FunctionId,
        /// Number of arguments the caller supplied.
        supplied: usize,
    },
    /// A value parameter received a reference; the caller dereferences before the call.
    ReferenceArgument {
        /// Catalogue entry that rejected the call.
        id: FunctionId,
        /// Zero-based index of the argument requiring dereferencing.
        index: usize,
    },
    /// A reference-only parameter received something other than a reference.
    ReferenceRequired {
        /// Catalogue entry that rejected the call.
        id: FunctionId,
        /// Zero-based index of the reference-only argument.
        index: usize,
    },
    /// The kernel must read the reference at argument `index`, and the services have no
    /// [`CellReader`] or the reader refused an area of it.
    ReferenceUnreadable {
        /// Catalogue entry whose read failed.
        id: FunctionId,
        /// Zero-based index of the unreadable argument.
        index: usize,
    },
    /// The kernel does not model Excel's result for this call; `argument` names the argument
    /// responsible when one is.
    NotImplemented {
        /// Catalogue entry that reached the unsupported case.
        id: FunctionId,
        /// Zero-based argument index when the unsupported case can be attributed to one argument.
        argument: Option<usize>,
    },
    /// The call reaches an arithmetic site under [`NumericMode::Exact`], for which no
    /// implementation exists.
    ExactUnavailable {
        /// Catalogue entry that reached the unavailable arithmetic site.
        id: FunctionId,
    },
    /// The kernel used an element of an array argument that is not read yet
    /// ([`CalcValue::unread`]): the caller reads that cell and calls again. A search uses only the
    /// elements it probes, so a formula whose own cell sits where a search never looks calculates
    /// as in Excel (dc-n15y2).
    UnreadElement {
        /// The cell the element comes from.
        cell: CellKey,
    },
}

/// The kernel of an eager entry: its arguments, all evaluated and admitted, and the services.
pub(crate) type EagerKernel =
    fn(&[CalcValue], &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault>;

/// An eager kernel's owned state at a binary64 store boundary. It borrows no caller service.
pub(crate) trait KernelTask: std::fmt::Debug + Send {
    fn advance(
        &mut self,
        elements: usize,
        services: &mut EvalServices<'_>,
    ) -> Result<Option<CalcValue>, FunctionFault>;
    fn completed_elements(&self) -> usize;
    /// Whether the fault it just ended with is a read it can ask for again, its progress kept.
    fn reads_again(&self) -> bool {
        false
    }
}

pub(crate) type StartKernel =
    fn(&[CalcValue], &mut EvalServices<'_>) -> Result<Box<dyn KernelTask>, FunctionFault>;

#[derive(Debug)]
pub(crate) struct ReadyTask(pub Option<CalcValue>);

impl KernelTask for ReadyTask {
    fn advance(
        &mut self,
        _: usize,
        _: &mut EvalServices<'_>,
    ) -> Result<Option<CalcValue>, FunctionFault> {
        Ok(self.0.take())
    }
    fn completed_elements(&self) -> usize {
        0
    }
}

impl FunctionCallScratch {
    /// Return the active kernel's completed element count, or zero with no active kernel.
    pub fn completed_elements(&self) -> usize {
        self.task
            .as_ref()
            .map_or(0, |task| task.completed_elements())
    }

    /// Whether the call that ended with a fault goes on from its read when it is invoked again.
    pub fn reads_again(&self) -> bool {
        self.task.as_ref().is_some_and(|task| task.reads_again())
    }

    /// Give up a call that will not be invoked again, so that another can use this scratch.
    pub fn abandon(&mut self) {
        self.task = None;
        self.task_target = None;
        self.task_begun = None;
        self.arguments.clear();
    }
}

/// The kernel of a lazy entry: the arguments it selects from, and the services.
pub(crate) type LazyKernel =
    fn(&mut LazyArguments<'_>, &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault>;

/// The arguments of a lazy entry's call. The caller evaluates each one only when the kernel asks
/// for it, and it is admitted against its parameter class before the kernel sees it.
pub(crate) struct LazyArguments<'a> {
    entry: &'a CatalogueEntry,
    source: &'a mut dyn PreparedArguments,
    count: usize,
}

impl LazyArguments<'_> {
    /// The number of arguments at the call site, omitted ones included.
    pub(crate) fn count(&self) -> usize {
        self.count
    }

    /// Whether argument `index` was asked for on an earlier entry of the kernel
    /// ([`PreparedArguments::selected_before`]).
    pub(crate) fn selected_before(&self, index: usize) -> bool {
        self.source.selected_before(index)
    }

    /// Argument `index`, below [`LazyArguments::count`], evaluated now.
    pub(crate) fn argument(&mut self, index: usize) -> Result<CalcValue, FunctionFault> {
        let value = self.source.argument(index);
        admit_argument(self.entry, index, &value)?;
        Ok(value)
    }
}

/// Runs the entry `target` resolved to. See the module documentation for the order of work.
pub fn invoke(
    target: FunctionCallTarget<'_>,
    arguments: &mut dyn PreparedArguments,
    services: &mut EvalServices<'_>,
    scratch: &mut FunctionCallScratch,
) -> Result<CalcValue, FunctionFault> {
    let _answering = AnsweringAs::mode(services.numeric_mode());
    let _running = Running::entry(target.entry.id);
    if let Some(expected) = scratch.task_target.filter(|id| *id != target.entry.id) {
        return Err(FunctionFault::ContinuationTarget {
            expected,
            received: target.entry.id,
        });
    }
    if target.is_resumable() {
        let result = invoke_slice(target, arguments, services, scratch, usize::MAX);
        if result.is_err() {
            scratch.abandon();
        }
        return result.and_then(|value| {
            value.ok_or(FunctionFault::NotImplemented {
                id: target.entry.id,
                argument: None,
            })
        });
    }
    let entry = target.entry;
    match entry.kernel {
        Kernel::Binding => return Err(FunctionFault::Binding { id: entry.id }),
        Kernel::NotHeld { owner } => {
            return Err(FunctionFault::NotHeld {
                id: entry.id,
                owner,
            });
        }
        Kernel::Deferred { class } => {
            // The Lists-in-Cells functions (HAS, HASANY, HASALL, FLATTEN) exist only in the
            // Insider Beta, for workbooks of compatibility version 3: Excel 16.0.20527 answers
            // every call in a version-2 workbook #NAME?, the answer of a missing name (9,877
            // recorded bank rows). Version 3 stays deferred.
            if entry.availability == Availability::ListsInCellsBeta
                && services
                    .environment()
                    .is_some_and(|environment| environment.compatibility_version < 3)
            {
                return Ok(CalcValue::error(WorksheetErrorCode::Name));
            }
            return Err(FunctionFault::Deferred {
                id: entry.id,
                class,
            });
        }
        _ => {}
    }
    let supplied = arguments.count();
    if !entry.arity.accepts(supplied) {
        return Err(FunctionFault::ArityMismatch {
            id: entry.id,
            supplied,
        });
    }
    match entry.kernel {
        Kernel::Lazy(kernel) => {
            let mut selectable = LazyArguments {
                entry,
                source: arguments,
                count: supplied,
            };
            kernel(&mut selectable, services)
        }
        Kernel::Eager(kernel) => {
            if let Some(values) = arguments.evaluated().filter(|values| taken_as_given(entry, values)) {
                return crate::float_status::call(entry, services, values, |services| kernel(values, services));
            }
            scratch.arguments.clear();
            let result = match prepare_eager(entry, arguments, services, &mut scratch.arguments) {
                Err(fault) => Err(fault),
                Ok(decided) => {
                    let evaluated = &scratch.arguments;
                    crate::float_status::call(entry, services, evaluated, |services| match decided {
                        Some(value) => Ok(value),
                        None => kernel(evaluated, services),
                    })
                }
            };
            scratch.arguments.clear();
            result
        }
        Kernel::Binding | Kernel::NotHeld { .. } | Kernel::Deferred { .. } | Kernel::Resumable(_) => {
            unreachable!("handled before admission")
        }
    }
}

/// Advances an eager kernel, retaining its arguments and owned state between calls. Entries
/// without a continuation run to completion and are explicitly non-preemptible here.
///
/// A fault after which [`FunctionCallScratch::reads_again`] is true keeps the call: the caller
/// invokes it again once the cell can be read, or abandons the scratch.
pub fn invoke_slice(
    target: FunctionCallTarget<'_>,
    arguments: &mut dyn PreparedArguments,
    services: &mut EvalServices<'_>,
    scratch: &mut FunctionCallScratch,
    elements: usize,
) -> Result<Option<CalcValue>, FunctionFault> {
    let Kernel::Resumable(start) = target.entry.kernel else {
        return invoke(target, arguments, services, scratch).map(Some);
    };
    let _answering = AnsweringAs::mode(services.numeric_mode());
    let _running = Running::entry(target.entry.id);
    if let Some(expected) = scratch.task_target.filter(|id| *id != target.entry.id) {
        return Err(FunctionFault::ContinuationTarget {
            expected,
            received: target.entry.id,
        });
    }
    if scratch.task.is_none() {
        if !target.entry.arity.accepts(arguments.count()) {
            return Err(FunctionFault::ArityMismatch {
                id: target.entry.id,
                supplied: arguments.count(),
            });
        }
        scratch.arguments.clear();
        let decided = prepare_eager(target.entry, arguments, services, &mut scratch.arguments)?;
        let begun = crate::float_status::begin(target.entry, services, &scratch.arguments);
        if let Some(value) = decided {
            let ended = crate::float_status::end(target.entry, services, &scratch.arguments, begun, Ok(value));
            scratch.arguments.clear();
            return ended.map(Some);
        }
        match start(&scratch.arguments, services) {
            Ok(task) => scratch.task = Some(task),
            Err(fault) => {
                scratch.arguments.clear();
                return Err(fault);
            }
        }
        scratch.task_target = Some(target.entry.id);
        scratch.task_begun = Some(begun);
    }
    let result = scratch
        .task
        .as_mut()
        .expect("started above")
        .advance(elements, services);
    let result = match result {
        Ok(None) => return Ok(None),
        Ok(Some(value)) => Ok(value),
        Err(fault) if scratch.reads_again() => return Err(fault),
        Err(fault) => Err(fault),
    };
    scratch.task = None;
    scratch.task_target = None;
    let begun = scratch.task_begun.take().expect("begun with the task");
    let ended = crate::float_status::end(target.entry, services, &scratch.arguments, begun, result);
    scratch.arguments.clear();
    ended.map(Some)
}

/// Whether the kernel of `entry` takes `values` as they are given: what [`prepare_eager`] decides
/// is about references, LAMBDAs and arguments left out.
fn taken_as_given(entry: &CatalogueEntry, values: &[CalcValue]) -> bool {
    values.iter().enumerate().all(|(index, value)| {
        value.is_plain() && entry.parameter_class(index) != ParameterClass::Reference
    })
}

fn prepare_eager(
    entry: &CatalogueEntry,
    arguments: &mut dyn PreparedArguments,
    services: &EvalServices<'_>,
    evaluated: &mut Vec<CalcValue>,
) -> Result<Option<CalcValue>, FunctionFault> {
    // Every argument is evaluated first, into the scratch the kernel reads.
    let start = evaluated.len();
    for index in 0..arguments.count() {
        evaluated.push(arguments.argument(index));
    }
    if taken_as_given(entry, &evaluated[start..]) {
        return Ok(None);
    }
    if let Some(refused) = not_a_reference(entry, &evaluated[start..]) {
        let result = Site::finish(refusal(entry, &evaluated[start..], refused, services));
        evaluated.truncate(start);
        return result.map(Some);
    }
    let mut kept = start;
    for read in start..evaluated.len() {
        let value = std::mem::replace(&mut evaluated[read], CalcValue::empty());
        match given_as(entry, read - start, value) {
            Given::Value(value) => {
                admit_argument(entry, read - start, &value)?;
                evaluated[kept] = value;
                kept += 1;
            }
            Given::Skipped => {}
        }
    }
    evaluated.truncate(kept);
    Ok(None)
}

/// A parameter that takes only a reference, given a value a formula computed, decides the call.
/// The parameters before it are read first, left to right, each as the call reads it
/// ([`calc_catalogue::Reading`]): the first that fails is the result. A value parameter fails
/// on an error or a LAMBDA (#VALUE!), one read as a number also on text that is no number, a
/// value-or-reference parameter on an error, and a criterion never. Else the refused value's own
/// error is the result, or #VALUE! for a blank, a number, text, an array or a LAMBDA (dc-ifc,
/// Excel 16.0.20430 on 2026-10-27: OFFSET(#REF!,0,0), AREAS(#REF!), ISFORMULA(#REF!),
/// FORMULATEXT(#REF!), CELL("row",#REF!), SUMIF(#REF!,1) and ROWS(#REF!) are #REF!; Excel
/// 16.0.20625 on 2026-12-16: `=SUMIF(IF(TRUE,5),1)`, `=SUMIF(CHOOSE(1,,A1:A3),1)`,
/// `=OFFSET(LAMBDA([x],x)(),0,0)` and `=RANK(1,CHOOSE(1,,B2:B3))` are #VALUE!,
/// `=SUMIF(IF(TRUE,#N/A),1)` #N/A, `=CELL(#DIV/0!,#REF!)` #DIV/0!, `=CELL(LAMBDA(x,x),IF(TRUE,#N/A))`
/// #VALUE!; 2026-12-17, lookup r3b/REFPARAM: `=RANK("x",IF(TRUE,#N/A))` and
/// `=SUBTOTAL("",IF(TRUE,#N/A))` #VALUE!, `=AGGREGATE(9,0,IF(TRUE,#DIV/0!),A1:A3,LAMBDA(x,x))`
/// #DIV/0!, `=COUNTIFS(A1:A3,#DIV/0!,IF(TRUE,#N/A),1)` #N/A). A LAMBDA is no reference also where
/// a formula must write one (the D functions' database, AGGREGATE's ref2). CalcFml has lifted
/// such a call over its arrays before. An array holding a reference reaches the kernel, which
/// refuses it. `None` when every such parameter has a reference.
fn not_a_reference(entry: &CatalogueEntry, values: &[CalcValue]) -> Option<usize> {
    values.iter().enumerate().position(|(index, value)| {
        let callable = value.callable_value().is_some();
        (entry.parameter_class(index) == ParameterClass::Reference
            || callable && entry.entry_class(index) == calc_catalogue::EntryClass::Reference)
            && (callable || value.as_reference().is_none())
            && !value.as_array().is_some_and(|array| {
                array.iter_row_major().any(|element| element.as_reference().is_some())
            })
    })
}

/// The answer of a call whose parameter `refused` has no reference ([`not_a_reference`]). The
/// numbers before it are read by the reader the call itself uses ([`Site::number_as_stored`]).
fn refusal(
    entry: &CatalogueEntry,
    values: &[CalcValue],
    refused: usize,
    services: &EvalServices<'_>,
) -> Step<CalcValue> {
    use calc_catalogue::Reading;
    let site = Site::new(entry.id, services);
    for (index, value) in values[..refused].iter().enumerate() {
        let class = entry.parameter_class(index);
        if class == ParameterClass::Reference {
            continue;
        }
        match (entry.reading(index), value.core_ref()) {
            (Reading::Criterion, _) => {}
            _ if value.callable_value().is_some() => {
                if class == ParameterClass::Value
                    && !calc_catalogue::arguments::takes_value_as_is(entry.spelling, index)
                {
                    return Err(Exit::Error(WorksheetErrorCode::Value));
                }
            }
            (_, CoreRef::Error(code)) => return Err(Exit::Error(code)),
            (Reading::Number, _) if value.as_array().is_none() && value.as_reference().is_none() => {
                site.number_as_stored(index, value)?;
            }
            _ => {}
        }
    }
    Ok(CalcValue::error(match values[refused].core_ref() {
        CoreRef::Error(code) if values[refused].callable_value().is_none() => code,
        _ => WorksheetErrorCode::Value,
    }))
}

/// What an argument becomes before an eager kernel reads it.
enum Given {
    /// This value, at the argument's position.
    Value(CalcValue),
    /// Nothing: the argument is passed over.
    Skipped,
}

/// Two kinds of argument reach a kernel as something else, or never (Excel 16.0.20625, lane cf-stats,
/// 2026-12-16; `calc_catalogue::arguments` lists the calls).
///
/// A LAMBDA given where a value is read is #VALUE! (`=VALUE(LAMBDA(x,x))`, `=TEXT(..,"0")`,
/// `=IMABS(..)`), except to the functions that ask what kind of value they were given
/// ([`calc_catalogue::arguments::takes_value_as_is`]: `=ISERROR(LAMBDA(x,x))` is FALSE,
/// `=MATCH(LAMBDA(x,x),{1;2;3},0)` #N/A). Given where only a reference is taken it decides the
/// call ([`not_a_reference`]: `=ROW(LAMBDA(x,x))`, `=SUMIF(LAMBDA(x,x),">1")` and
/// `=SUBTOTAL(9,..)` are #VALUE!). Given where a reference or an array is taken it stays itself:
/// the kernel reads it as a one-element array (`=ROWS(LAMBDA(x,x))` is 1), whose element is
/// #VALUE! read as a number ([`crate::catalogue`]'s argument readers).
///
/// An argument left out at a required position of a ToolPak function is #N/A, one left out in
/// its repeated list is passed over, and a reference of several areas given to it is #VALUE!
/// ([`calc_catalogue::arguments::toolpak`]); every other omitted argument reaches the kernel as
/// Missing.
fn given_as(entry: &CatalogueEntry, index: usize, value: CalcValue) -> Given {
    use calc_catalogue::arguments as rule;
    if value.callable_value().is_some() {
        return match entry.parameter_class(index) {
            ParameterClass::Value if !rule::takes_value_as_is(entry.spelling, index) => {
                Given::Value(CalcValue::error(WorksheetErrorCode::Value))
            }
            _ => Given::Value(value),
        };
    }
    let several_areas = value.as_reference().is_some_and(|reference| reference.areas().len() > 1);
    if !(several_areas || value.is_missing()) || !rule::toolpak(entry.spelling) {
        return Given::Value(value);
    }
    if several_areas {
        return Given::Value(CalcValue::error(WorksheetErrorCode::Value));
    }
    if value.is_missing() {
        if index < entry.arity.min && !rule::omitted_takes_default(entry.spelling, index) {
            return Given::Value(CalcValue::error(WorksheetErrorCode::NA));
        }
        if entry.repeats(index) {
            return Given::Skipped;
        }
    }
    Given::Value(value)
}

fn admit_argument(
    entry: &CatalogueEntry,
    index: usize,
    value: &CalcValue,
) -> Result<(), FunctionFault> {
    let is_reference = matches!(value.core_ref(), CoreRef::Reference(_));
    match entry.parameter_class(index) {
        ParameterClass::Value if is_reference => Err(FunctionFault::ReferenceArgument {
            id: entry.id,
            index,
        }),
        ParameterClass::Reference if !is_reference => Err(FunctionFault::ReferenceRequired {
            id: entry.id,
            index,
        }),
        ParameterClass::Value | ParameterClass::ValueOrReference | ParameterClass::Reference => {
            Ok(())
        }
    }
}

impl FunctionCallTarget<'_> {
    /// Whether ordinary numbers are all this entry needs of a formula when it is given `count` of
    /// them: [`Self::of_ordinary_numbers`] or [`Self::kernel_of_ordinary_numbers`] can answer.
    pub fn takes_ordinary_numbers(self, count: usize) -> bool {
        // Each reads numbers, gives a number, and asks for nothing but the numeric mode then.
        const KERNELS: &[&str] = &[
            "ABS", "COS", "EXP", "INT", "LN", "LOG", "LOG10", "MOD", "NORM.S.DIST", "NORM.S.INV", "NORMSDIST",
            "NORMSINV", "POWER", "ROUND", "ROUNDDOWN", "ROUNDUP", "SIGN", "SIN", "SQRT", "TRUNC", "^",
        ];
        crate::catalogue::arithmetic::takes_ordinary_numbers(self.entry.id, count)
            || matches!(self.entry.kernel, Kernel::Eager(_))
                && (1..=2).contains(&count)
                && self.accepts(count)
                && KERNELS.contains(&self.spelling())
    }

    /// Whether the last of the two arguments is a logical that the entry reads as the number 1 or 0.
    pub fn ends_with_a_logical(self) -> bool {
        self.spelling() == "NORM.S.DIST"
    }

    /// Whether [`Self::compares_ordinary_numbers`] can answer.
    pub fn is_comparison(self) -> bool {
        crate::catalogue::comparison::takes_ordinary_numbers(self.entry.id)
    }

    /// The answer [`Self::invoke`] gives where the entry is one of the simplest (`+ - * /`, `%`, the
    /// prefix `-`, MAX and MIN) and `arguments` are ordinary numbers, which needs none of the call's
    /// preparation; `None` where the call has to be made. Exact arithmetic is the kernel's to refuse,
    /// and a raised [`crate::FloatStatus`] the call's to meet: ask only with none.
    pub fn of_ordinary_numbers(self, arguments: &[f64], mode: &NumericMode) -> Option<f64> {
        if matches!(mode, NumericMode::Exact(_)) {
            return None;
        }
        crate::catalogue::arithmetic::of_ordinary_numbers(self.entry.id, arguments)
    }

    /// The answer of a comparison over two ordinary numbers, as [`Self::of_ordinary_numbers`] gives a
    /// number.
    pub fn compares_ordinary_numbers(self, a: f64, b: f64, mode: &NumericMode) -> Option<bool> {
        if matches!(mode, NumericMode::Exact(_)) {
            return None;
        }
        crate::catalogue::comparison::of_ordinary_numbers(self.entry.id, a, b)
    }

    /// What the kernel of an entry that [`Self::takes_ordinary_numbers`] gives for one or two ordinary
    /// numbers, when that is an ordinary number too and nothing else came of the call.
    pub fn kernel_of_ordinary_numbers(self, arguments: &[f64], mode: &NumericMode) -> Option<f64> {
        let ordinary = |number: &f64| *number == 0.0 || number.is_normal();
        let Kernel::Eager(kernel) = self.entry.kernel else { return None };
        if !arguments.iter().all(ordinary) {
            return None;
        }
        let _answering = AnsweringAs::mode(mode);
        let _running = Running::entry(self.entry.id);
        let status = crate::FloatStatus::default();
        let mut services = EvalServices::new(mode).with_float_status(&status);
        let value = match *arguments {
            [a] => kernel(&[CalcValue::number(a)], &mut services),
            [a, b] => kernel(&[CalcValue::number(a), CalcValue::number(b)], &mut services),
            _ => return None,
        }
        .ok()?;
        value.as_number().filter(|number| value.is_plain() && ordinary(number) && !status.is_raised())
    }

    /// Whether [`invoke`] is all a call of this entry with `count` plain values needs: no cells, no host
    /// and no other service than the numeric mode and the environment. An entry that asks for another
    /// answers with a fault then. A cell can be given by its value where the parameter takes a value.
    pub fn takes_plain_values(self, count: usize) -> bool {
        use calc_catalogue::ContextFacility as Uses;
        let traits = self.traits();
        matches!(self.entry.kernel, Kernel::Eager(_))
            && self.accepts(count)
            && !traits.volatile
            && !traits.computed_criteria
            && !traits.lift_computed_array
            && traits.paired_result == calc_catalogue::PairedResult::None
            && !calc_catalogue::arguments::bounds_computed_text(self.spelling())
            && (0..count).all(|index| self.entry.parameter_class(index) != ParameterClass::Reference)
            && self.context_facilities().is_some_and(|uses| {
                uses.iter().all(|uses| {
                    matches!(
                        uses,
                        Uses::NumericMode | Uses::Environment | Uses::NumberSeparators | Uses::LotusEvaluation | Uses::Cells
                    )
                })
            })
    }

    /// Runs this entry through [`invoke`].
    pub fn invoke(
        self,
        arguments: &mut dyn PreparedArguments,
        services: &mut EvalServices<'_>,
        scratch: &mut FunctionCallScratch,
    ) -> Result<CalcValue, FunctionFault> {
        invoke(self, arguments, services, scratch)
    }
}

/// Two boundary rules, on test entries that exist only here: no admitted kernel returns Missing,
/// and a reference-only parameter, like COUNTBLANK's, admits a reference and refuses every other
/// kind of value. Each test runs natively and, as a wasm-bindgen test, in Chrome and Firefox.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::{ArgumentDemand, Notation, Parameter};
    use crate::value::{CallableArityShape, CellKey, IdAllocator, ReferenceLike, SheetId};

    struct Given(Vec<CalcValue>);

    impl PreparedArguments for Given {
        fn count(&self) -> usize {
            self.0.len()
        }

        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }

    fn returns_empty(
        _: &[CalcValue],
        _: &mut EvalServices<'_>,
    ) -> Result<CalcValue, FunctionFault> {
        Ok(CalcValue::empty())
    }

    const TEST_ID: FunctionId = FunctionId::new(0xFFFF, 1);

    const REFERENCE: &[Parameter] = &[Parameter::of("reference", ParameterClass::Reference)];
    const VALUE_OR_REFERENCE: &[Parameter] =
        &[Parameter::of("value", ParameterClass::ValueOrReference)];

    const fn entry(class: ParameterClass, kernel: crate::call::EagerKernel) -> CatalogueEntry {
        CatalogueEntry {
            id: TEST_ID,
            spelling: "TEST.BOUNDARY",
            notation: Notation::Call,
            kind: crate::catalogue::EntryKind::Worksheet,
            availability: crate::catalogue::Availability::Unspecified,
            arity: CallableArityShape::exact(1),
            groups: None,
            parameters: match class {
                ParameterClass::Reference => REFERENCE,
                _ => VALUE_OR_REFERENCE,
            },
            result: crate::catalogue::ResultForm::Value,
            demand: ArgumentDemand::Eager,
            traits: crate::catalogue::EntryTraits::NONE,
            kernel: Kernel::Eager(kernel),
        }
    }

    fn call(entry: &CatalogueEntry, argument: CalcValue) -> Result<CalcValue, FunctionFault> {
        let mode = NumericMode::Fast;
        invoke(
            FunctionCallTarget { entry },
            &mut Given(vec![argument]),
            &mut EvalServices::new(&mode),
            &mut FunctionCallScratch::new(),
        )
    }

    /// [`FunctionCallTarget::of_ordinary_numbers`] gives the kernel's bits or leaves the call to it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ordinary_numbers_have_the_kernels_answer() {
        let mut numbers = vec![
            0.0, -0.0, 1.0, 3.0, 0.1, 0.2, 1e15 + 0.5, 1e-300, 1e300, f64::MAX, f64::MIN_POSITIVE,
            f64::MIN_POSITIVE / 2.0, f64::EPSILON, 1.0 + f64::EPSILON, 9_007_199_254_740_993.0,
        ];
        numbers.extend(numbers.clone().iter().map(|n| -n));
        // LN of the first and EXP of the second have another last bit on Intel's processors than on AMD's.
        numbers.extend([0x420b_e30a_078f_ed72, 0x4004_392a_8b7a_0e81].map(f64::from_bits));
        let models = [crate::value::ProcessorModel::Intel, crate::value::ProcessorModel::Amd].map(NumericMode::Model);
        for mode in models.into_iter().chain([NumericMode::Fast]) {
            numbers_have_the_kernels_answer(&numbers, mode);
        }
    }

    fn numbers_have_the_kernels_answer(numbers: &[f64], mode: NumericMode) {
        let mut direct = 0;
        let operators = calc_catalogue::operators::arithmetic::ENTRIES.iter().map(|entry| entry.id);
        let operators = operators.map(|id| crate::catalogue::catalogue().resolve(id).expect("an operator"));
        let functions = ["MAX", "MIN", "ABS", "COS", "EXP", "INT", "LN", "LOG", "MOD", "NORM.S.DIST", "NORM.S.INV", "POWER", "ROUND", "ROUNDUP", "SQRT", "TRUNC"]
            .map(|name| crate::catalogue::catalogue().resolve_surface(calc_catalogue::Notation::Call, name).expect("a function"));
        for target in operators.chain(functions) {
            let pairs = numbers.iter().flat_map(|a| numbers.iter().map(move |b| vec![*a, *b]));
            for given in pairs.chain(numbers.iter().map(|a| vec![*a])) {
                if !target.takes_ordinary_numbers(given.len()) {
                    assert_eq!(target.of_ordinary_numbers(&given, &mode), None);
                    continue;
                }
                let simple = target.of_ordinary_numbers(&given, &mode);
                let Some(answer) = simple.or_else(|| target.kernel_of_ordinary_numbers(&given, &mode)) else { continue };
                let called = target.invoke(
                    &mut Given(given.iter().copied().map(CalcValue::number).collect()),
                    &mut EvalServices::new(&mode),
                    &mut FunctionCallScratch::new(),
                );
                let called = called.unwrap();
                assert!(called.is_plain());
                assert_eq!(Some(answer.to_bits()), called.as_number().map(f64::to_bits), "{} of {given:?}", target.spelling());
                direct += 1;
            }
        }
        assert!(direct > 6_000, "only {direct} calls took the direct route");
        for id in calc_catalogue::operators::comparison::ENTRIES.iter().map(|entry| entry.id) {
            let target = crate::catalogue::catalogue().resolve(id).expect("a comparison");
            let near = numbers.iter().flat_map(|a| [(*a, a * (1.0 + 1e-14)), (*a, a * (1.0 + 1e-13)), (*a, a.next_up())]);
            for (a, b) in numbers.iter().flat_map(|a| numbers.iter().map(move |b| (*a, *b))).chain(near) {
                let Some(answer) = target.compares_ordinary_numbers(a, b, &mode) else { continue };
                let called = target.invoke(
                    &mut Given(vec![CalcValue::number(a), CalcValue::number(b)]),
                    &mut EvalServices::new(&mode),
                    &mut FunctionCallScratch::new(),
                );
                assert_eq!(called.unwrap(), CalcValue::logical(answer), "{a:e} {} {b:e}", target.spelling());
            }
        }
    }

    fn a_reference() -> CalcValue {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = sheets.issue().unwrap();
        CalcValue::reference(ReferenceLike::cell(CellKey::new(sheet, 1, 1).unwrap()))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_reference_only_parameter_admits_only_references() {
        let reference_only = entry(ParameterClass::Reference, returns_empty);
        // #REF! there is the call's result (see prepare_eager).
        assert_eq!(
            call(
                &reference_only,
                CalcValue::error(crate::value::WorksheetErrorCode::Ref)
            ),
            Ok(CalcValue::error(crate::value::WorksheetErrorCode::Ref))
        );
        // A computed value there is #VALUE!, an error the result (Excel 16.0.20625, 2026-12-16:
        // SUMIF(IF(TRUE,5),1) is #VALUE!, SUMIF(IF(TRUE,#N/A),1) #N/A).
        assert_eq!(
            call(&reference_only, CalcValue::number(1.0)),
            Ok(CalcValue::error(crate::value::WorksheetErrorCode::Value))
        );
        assert_eq!(
            call(
                &reference_only,
                CalcValue::error(crate::value::WorksheetErrorCode::NA)
            ),
            Ok(CalcValue::error(crate::value::WorksheetErrorCode::NA))
        );
        // A blank or omitted value a formula computed is #VALUE! too (Excel 16.0.20625,
        // 2026-12-16: `=SUMIF(CHOOSE(1,,A1:A3),1)` and `=OFFSET(LAMBDA([x],x)(),0,0)` are #VALUE!).
        for blank in [CalcValue::empty(), CalcValue::missing()] {
            assert_eq!(
                call(&reference_only, blank),
                Ok(CalcValue::error(crate::value::WorksheetErrorCode::Value))
            );
        }
        assert_eq!(call(&reference_only, a_reference()), Ok(CalcValue::empty()));
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn resumable_entries_attach_a_single_start_kernel() {
        let catalogue = crate::catalogue();
        for name in [
            "SEQUENCE", "MAP", "REDUCE", "SCAN", "BYROW", "BYCOL", "MAKEARRAY", "GROUPBY", "PIVOTBY",
        ] {
            let target = catalogue.resolve_surface(Notation::Call, name).unwrap();
            assert!(target.is_resumable(), "{name}");
            let Kernel::Resumable(_start) = target.entry.kernel else {
                panic!("{name} must attach one continuation");
            };
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_kernel_continuation_keeps_its_arguments_and_cannot_be_repurposed() {
        let catalogue = crate::catalogue();
        let sequence = catalogue
            .resolve_surface(Notation::Call, "SEQUENCE")
            .unwrap();
        let sum = catalogue.resolve_surface(Notation::Call, "SUM").unwrap();
        let mut scratch = FunctionCallScratch::new();
        let mode = NumericMode::Fast;
        let mut services = EvalServices::new(&mode);
        assert_eq!(
            invoke_slice(
                sequence,
                &mut Given(vec![CalcValue::number(5.0)]),
                &mut services,
                &mut scratch,
                2
            ),
            Ok(None)
        );
        assert_eq!(scratch.completed_elements(), 2);
        assert_eq!(
            invoke(
                sum,
                &mut Given(vec![CalcValue::number(99.0)]),
                &mut services,
                &mut scratch
            ),
            Err(FunctionFault::ContinuationTarget {
                expected: sequence.id(),
                received: sum.id()
            })
        );
        assert_eq!(scratch.completed_elements(), 2);
        // Resuming uses the admitted arguments, even if a caller's source now has another value.
        let value = invoke(
            sequence,
            &mut Given(vec![CalcValue::number(100.0)]),
            &mut services,
            &mut scratch,
        )
        .unwrap();
        let array = value.as_array().unwrap();
        assert_eq!(array.shape().rows, 5);
        assert_eq!(array.get(4, 0), Some(&CalcValue::number(5.0)));
    }
}

/// The cells of `area`, row by row.
pub fn area_cells(area: GridArea) -> impl Iterator<Item = CellKey> {
    let (top, left) = (area.first().row(), area.first().column());
    (0..area.row_count()).flat_map(move |r| {
        (0..area.column_count()).map(move |c| {
            CellKey::new(area.sheet(), top + r, left + c).expect("a cell inside the area")
        })
    })
}
