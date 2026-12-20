//! The worksheet value model.
//!
//! A [`CalcValue`] is a [`CoreValue`] plus, for a callable, its [`CallableValue`]. Every shared
//! payload (text code units, array cells, the areas of a multi-area reference, a callable and its
//! handle) is immutable behind `std::sync::Arc`, so cloning a value shares its payload and every
//! type here is `Send + Sync`.

use crate::grid::{CellKey, GridArea};
use crate::id::SheetId;
use std::any::Any;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The longest text Excel holds in a cell, in UTF-16 code units. Text assigned through
/// [`ExcelText::from_interop_assignment`] is truncated to it.
pub const EXCEL_TEXT_MAX_UTF16_CODE_UNITS: usize = 32_767;

/// The worksheet error values this model represents. Whether an Excel build shows others is not
/// established here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorksheetErrorCode {
    /// The worksheet error `#NULL!`.
    Null,
    /// The worksheet error `#DIV/0!`.
    Div0,
    /// The worksheet error `#VALUE!`.
    Value,
    /// The worksheet error `#REF!`.
    Ref,
    /// The worksheet error `#NAME?`.
    Name,
    /// The worksheet error `#NUM!`.
    Num,
    /// The worksheet error `#N/A`.
    NA,
    /// The worksheet error `#BUSY!`.
    Busy,
    /// The worksheet error `#GETTING_DATA`.
    GettingData,
    /// The worksheet error `#SPILL!`.
    Spill,
    /// The worksheet error `#CALC!`.
    Calc,
    /// The worksheet error `#FIELD!`.
    Field,
    /// The worksheet error `#BLOCKED!`.
    Blocked,
    /// The worksheet error `#CONNECT!`.
    Connect,
}

impl WorksheetErrorCode {
    /// The invariant spelling used in authored worksheet entries and formula text.
    pub const fn excel_spelling(self) -> &'static str {
        match self {
            Self::Null => "#NULL!",
            Self::Div0 => "#DIV/0!",
            Self::Value => "#VALUE!",
            Self::Ref => "#REF!",
            Self::Name => "#NAME?",
            Self::Num => "#NUM!",
            Self::NA => "#N/A",
            Self::Busy => "#BUSY!",
            Self::GettingData => "#GETTING_DATA",
            Self::Spill => "#SPILL!",
            Self::Calc => "#CALC!",
            Self::Field => "#FIELD!",
            Self::Blocked => "#BLOCKED!",
            Self::Connect => "#CONNECT!",
        }
    }

    /// Every worksheet error code, in declaration order.
    pub const fn all() -> [WorksheetErrorCode; 14] {
        [
            Self::Null,
            Self::Div0,
            Self::Value,
            Self::Ref,
            Self::Name,
            Self::Num,
            Self::NA,
            Self::Busy,
            Self::GettingData,
            Self::Spill,
            Self::Calc,
            Self::Field,
            Self::Blocked,
            Self::Connect,
        ]
    }
}

/// Excel text: UTF-16 code units, which need not form valid UTF-16 (a truncation can leave a
/// dangling high surrogate, as Excel's can).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExcelText {
    units: Arc<[u16]>,
}

impl ExcelText {
    /// Text of exactly these code units, without truncation.
    pub fn from_utf16_code_units(units: Vec<u16>) -> Self {
        ExcelText {
            units: units.into(),
        }
    }

    /// Text as Excel stores a string assigned through its interop surface: the UTF-16 encoding of
    /// `input`, truncated to [`EXCEL_TEXT_MAX_UTF16_CODE_UNITS`] code units.
    pub fn from_interop_assignment(input: &str) -> Self {
        let units: Vec<u16> = input
            .encode_utf16()
            .take(EXCEL_TEXT_MAX_UTF16_CODE_UNITS)
            .collect();
        Self::from_utf16_code_units(units)
    }

    /// The length in UTF-16 code units.
    pub fn len_utf16_code_units(&self) -> usize {
        self.units.len()
    }

    /// The original code units, including any unpaired surrogates.
    pub fn utf16_code_units(&self) -> &[u16] {
        &self.units
    }

    /// The text as a Rust string, with each unpaired surrogate replaced by U+FFFD.
    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(&self.units)
    }

    /// Whether the last code unit is a high surrogate with no low surrogate after it.
    pub fn has_dangling_high_surrogate_tail(&self) -> bool {
        self.units
            .last()
            .is_some_and(|unit| (0xD800..=0xDBFF).contains(unit))
    }
}

/// The rows and columns of an array value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArrayShape {
    /// The number of rows.
    pub rows: usize,
    /// The number of columns.
    pub cols: usize,
}

impl ArrayShape {
    /// `rows * cols`, or `None` when the product overflows `usize`.
    pub const fn cell_count(self) -> Option<usize> {
        self.rows.checked_mul(self.cols)
    }
}

/// A non-empty rectangular array of values in row-major order. Its cells are shared, immutable,
/// behind an `Arc`. A cell may itself hold an array: GROUPBY and PIVOTBY keep a LAMBDA's array
/// result in its cell (dc-h9u).
///
/// # One value standing for a whole array: the model
///
/// Excel has arrays that stand in one place for one value: an array taken out of a group's cell,
/// and what TRANSPOSE or FILTER's fallback give on from one. Each such array has two faces, its
/// whole (the cells) and its one value (its first element unless [`Self::seen_as_one_value`] or
/// [`Self::box_one_value`] says otherwise). Every mark below says which face is shown and which a
/// place reads; none says anything else. One rule covers every call given such an array where it
/// takes one value: the call is worked out over both faces, over the one values and over the
/// wholes, and keeps both answers (calc-fml run.rs `Run::over_whole_and_one_value`,
/// `Run::over_both_faces`, `Run::lambda_over_one_value` and the lazy calls' `Run::lazy_face`):
/// an array answer becomes a one-value array whose one value is the answer over the one values,
/// and a single answer is the answer over the one values carrying the whole's
/// ([`CalcValue::with_whole`]). A function that returns an array, or whose answer may be a
/// reference or a LAMBDA, shows the whole's answer; any other the one value's (Excel 16.0.20625,
/// sweep280 whole r15 tj1, tj2, sw1, t standing for 4;9;2;5: `=SUM(t)` 4, `=VSTACK(SUM(t),0)`
/// 20;0, `=TEXTSPLIT(TEXTJOIN(",",,t),",")` 4|9|2|5, `=COLUMNS(..)` of it 1, `=IFS(TRUE,SUM(t))`
/// 20).
///
/// The marks, who sets each and who reads them:
/// - A **box** ([`Self::boxed`]): INDEX of a group's cell holding an array (calc-func lookup,
///   [`Self::indexed_from_cell`]), and the values of a reference such a cell holds where TRANSPOSE
///   takes it, whose one value is the reference's intersection with the formula's cell
///   ([`Self::boxed_as`], calc-fml `Run::admit`). It is read as a reference to its cells: it shows
///   its one value and is one value where one value is taken, and an array place takes it whole
///   (Excel 16.0.20527, 2026-10-30: `=INDEX(g,1,2)*10` is 10, `=ROWS(INDEX(g,1,2))` the array's).
/// - A **one-value array** ([`Self::given_as_one_value`]): TRANSPOSE or FILTER's fallback over a box
///   (calc-func host_facts, arrays). The opposite: it spills whole, an operator and a parameter the
///   call runs once per element take the whole, and a function reading it takes the one value
///   (sweep280 money r9 FB3, GB3, with b the box {7,8}: `=ROWS(FILTER({1;2},{0;0},b))` 1,
///   `=SUM(TRANSPOSE(b))` 7, `=FILTER({1;2},{0;0},b)*2` spills 14, 16, `=TRANSPOSE(b)` spills 7, 8).
/// - What is worked out element by element over one of these flips which face an aggregate place
///   (SUM, COUNT, CONCAT, MATCH) reads, and keeps the rest: over a box an operator or a function
///   reading one value gives a **value box** ([`Self::value_boxed`], aggregate places read its one
///   value), N, T, MATCH's match_type and the ToolPak functions give an array with **no one value**
///   ([`Self::over_box`], #VALUE! where one value is taken, every array place reads the whole);
///   over a one-value array IFERROR, IFNA and a place that takes only a reference give a one-value
///   array **worked out** ([`Self::worked_out_as_one_value`], aggregate places and TYPE read the
///   whole). Set by calc-fml run.rs (`over_box_marked`, `Run::over_one_value`,
///   `Run::over_whole_and_one_value`); read by `value_box_admitted` and `one_value_admitted`
///   (sweep280 whole r11 ie6, ie7, r14 fg1, fg2, op1, op2).
/// - **How a one-value array was given on** ([`Self::given_on_by`]), one order: as made, through a
///   call that may give a reference (TAKE, DROP, XLOOKUP, SWITCH, IFS), or handed on as a
///   reference operand gives it (IF, CHOOSE, INDEX, a LET name, a LAMBDA's call), which every
///   call that hands on also may give. Set by calc-fml `given_on` and `handed_on` from the call's
///   declared result form. Read where a call reads its argument itself: N, T, ISEVEN, MATCH's
///   match_type and the ToolPak functions work out both faces only through a reference; IFERROR,
///   IFNA and the places that read an array whole but intersect a reference in a legacy formula
///   (TRANSPOSE's, TYPE's) take one handed on whole (sweep280 whole r14 nm1, vf1-vf3, r15 ix2).
/// - **The reference whose cells a one-value array shows** ([`Self::showing_cells_of`]): INDIRECT
///   or OFFSET worked out over both faces, giving an area over the whole (calc-fml
///   `Run::over_both_faces`). A place that takes one reference (ROW's, CELL's, OFFSET's) reads it
///   over the whole (calc-fml `whole_read_where`; Excel 16.0.20625, fx-fn-178-1).
/// - **When a one-value array was made** ([`Self::made_since`]), its place in the order of the
///   evaluation that made it ([`OneValueOrder`]): one worked out over another keeps the other's
///   ([`Self::made_as`]). REDUCE reads it: it gives on as one value only an array made before it
///   ran (sweep280 whole r15 rd1-rd3).
/// - **Worked out element by element** ([`Self::computed_for_group_index`]): by an operator or a
///   lifted call (calc-fml `new_array`, `passed_on`). What IFERROR or IFNA give back over an array
///   that was not ([`Self::given_back`]) is so only where the place that takes it takes no array
///   ([`Self::taken_where`]; sweep280 whole r16 fc1, fc2). A group's cell holds it marked
///   ([`Self::held_in_group_cell`]) and INDEX of that cell spills it instead of boxing it; beside
///   it a one-value array is read whole (calc-fml `worked_out`; sweep280 money r9 GB2-GB4, whole
///   r10 vs6, vs7).
///
/// Excel 16.0.20625 throughout unless said; the detailed evidence is at each mark's method and in
/// calc-fml run.rs.
#[derive(Clone, Debug)]
pub struct CalcArray {
    shape: ArrayShape,
    cells: Arc<[CalcValue]>,
    exposure: ArrayExposure,
    /// The one value, when it is not the first element: what a function reads from an array given
    /// on as one value ([`CalcArray::seen_as_one_value`]), or a box's ([`CalcArray::boxed_as`]).
    seen: Option<Arc<CalcValue>>,
    /// The reference whose cells an array given on as one value shows
    /// ([`CalcArray::showing_cells_of`]).
    cells_of: Option<Arc<CalcValue>>,
    /// How an array given on as one value was given on ([`CalcArray::given_on_by`]).
    marks: GivenOn,
    /// When the array was given on as one value ([`CalcArray::made_since`]); 0 for any other.
    made: u64,
}

/// The order in which one evaluation gives arrays on as one value ([`CalcArray::made_since`]): each
/// one made takes the next place. It belongs to the evaluation, which starts it afresh
/// ([`Self::restart`]) and keeps it while it is suspended, so that no answer depends on what else
/// the process worked out before or beside it. Places start at 1; 0 is an array made where no
/// evaluation's order runs, which counts as made before any. Like every type here it may cross
/// threads with its evaluation, so its count is atomic; no two evaluations share one.
#[derive(Debug, Default)]
pub struct OneValueOrder {
    /// The place the last array made took.
    last: AtomicU64,
}

impl OneValueOrder {
    /// An order with no array made yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The order as an evaluation starts: no array made yet.
    pub fn restart(&self) {
        self.last.store(0, Ordering::Relaxed);
    }

    /// The next place, which the array given on as one value now takes.
    pub fn next(&self) -> u64 {
        self.last.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// The place the next array made will take: one made from now on is made since it
    /// ([`CalcArray::made_since`]).
    pub fn clock(&self) -> u64 {
        self.last.load(Ordering::Relaxed) + 1
    }
}

/// How an array given on as one value was given on ([`CalcArray::given_on_by`]), in order: a call
/// that hands it on (a reference operand) is one that may give a reference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum GivenOn {
    /// As the call that gave it on as one value made it, or worked out by a call that gives values.
    #[default]
    Made,
    /// By a call that may give a reference.
    ThroughReference,
    /// As a reference operand gives it.
    HandedOn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArrayExposure {
    Ordinary,
    Boxed,
    ValueBoxed,
    OverBox,
    Computed,
    GivenBack,
    SpillWhenIndexed,
    OneValue,
    OneValueWorkedOut,
}

impl PartialEq for CalcArray {
    fn eq(&self, other: &Self) -> bool {
        // The origin of an ordinary array changes its exposure only once GROUPBY or
        // PIVOTBY holds it in a cell.
        let exposure = |array: &Self| match array.exposure {
            ArrayExposure::Computed | ArrayExposure::GivenBack => ArrayExposure::Ordinary,
            exposure => exposure,
        };
        self.shape == other.shape
            && exposure(self) == exposure(other)
            && self.cells == other.cells
            && self.seen == other.seen
            && self.cells_of == other.cells_of
            && self.marks == other.marks
    }
}

impl CalcArray {
    /// The array of `shape` with `cells` in row-major order; `None` when a dimension is 0 or the
    /// cell count does not match the shape.
    pub fn new(shape: ArrayShape, cells: Vec<CalcValue>) -> Option<Self> {
        if shape.rows == 0 || shape.cols == 0 || shape.cell_count() != Some(cells.len()) {
            return None;
        }
        Some(CalcArray {
            shape,
            cells: cells.into(),
            exposure: ArrayExposure::Ordinary,
            seen: None,
            cells_of: None,
            marks: GivenOn::Made,
            made: 0,
        })
    }

    /// The array with `cells` in place of its own, its shape and exposure kept; `None` when the
    /// count differs.
    pub fn with_cells(&self, cells: Vec<CalcValue>) -> Option<Self> {
        (cells.len() == self.cells.len()).then(|| CalcArray {
            shape: self.shape,
            cells: cells.into(),
            exposure: self.exposure,
            seen: self.seen.clone(),
            cells_of: self.cells_of.clone(),
            marks: self.marks,
            made: self.made,
        })
    }

    /// The 1-by-1 array holding `value`.
    pub fn from_scalar(value: CalcValue) -> Self {
        CalcArray {
            shape: ArrayShape { rows: 1, cols: 1 },
            cells: Arc::from([value]),
            exposure: ArrayExposure::Ordinary,
            seen: None,
            cells_of: None,
            marks: GivenOn::Made,
            made: 0,
        }
    }

    /// The array of these rows; `None` when there are no rows, a row is empty, or the rows differ
    /// in length.
    pub fn from_rows(rows: Vec<Vec<CalcValue>>) -> Option<Self> {
        let row_count = rows.len();
        let col_count = rows.first()?.len();
        if col_count == 0 || rows.iter().any(|row| row.len() != col_count) {
            return None;
        }
        let cells: Vec<CalcValue> = rows.into_iter().flatten().collect();
        Self::new(
            ArrayShape {
                rows: row_count,
                cols: col_count,
            },
            cells,
        )
    }

    /// The dimensions of the array.
    pub const fn shape(&self) -> ArrayShape {
        self.shape
    }

    /// The typed cells published by an unblocked worksheet spill, in the same shape.
    pub fn shown_as_spill(&self) -> Self {
        let cells = self
            .iter_row_major()
            .map(CalcValue::shown_as_spill_cell)
            .collect();
        Self::new(self.shape, cells).expect("unchanged array shape")
    }

    /// This array as taken out of an array's cell (see the type's documentation).
    pub fn boxed(mut self) -> Self {
        self.exposure = ArrayExposure::Boxed;
        self
    }

    /// The values of a reference a group's cell holds, as the box it stands for: its one value is
    /// the reference's implicit intersection with the formula's cell, `one`, not its first element
    /// (see the type's documentation).
    pub fn boxed_as(mut self, one: CalcValue) -> Self {
        self.exposure = ArrayExposure::Boxed;
        self.seen = Some(Arc::new(one));
        self
    }

    /// The one value of a box ([`CalcArray::boxed_as`]), when it is not its first element.
    pub fn box_one_value(&self) -> Option<&CalcValue> {
        self.seen.as_deref().filter(|_| matches!(self.exposure, ArrayExposure::Boxed))
    }

    /// Whether this array was taken out of an array's cell, or is a value box worked out over one
    /// (see the type's documentation).
    pub const fn is_boxed(&self) -> bool {
        matches!(self.exposure, ArrayExposure::Boxed | ArrayExposure::ValueBoxed)
    }

    /// This array as an operator or a function reading one value worked it out over a box, a box
    /// itself (see the type's documentation).
    pub fn value_boxed(mut self) -> Self {
        self.exposure = ArrayExposure::ValueBoxed;
        self.seen = None;
        self
    }

    /// Whether [`CalcArray::value_boxed`] marks this array.
    pub const fn is_value_boxed(&self) -> bool {
        matches!(self.exposure, ArrayExposure::ValueBoxed)
    }

    /// This array as N, T, MATCH's match_type or a ToolPak function worked it out over a box: an
    /// array with no one value (see the type's documentation).
    pub fn over_box(mut self) -> Self {
        self.exposure = ArrayExposure::OverBox;
        self.seen = None;
        self
    }

    /// Whether [`CalcArray::over_box`] marks this array.
    pub const fn is_over_box(&self) -> bool {
        matches!(self.exposure, ArrayExposure::OverBox)
    }

    /// This array given on as one value, made at `made`, its place in the evaluation's order
    /// ([`OneValueOrder::next`]; see the type's documentation).
    pub fn given_as_one_value(mut self, made: u64) -> Self {
        self.exposure = ArrayExposure::OneValue;
        self.cells_of = None;
        self.marks = GivenOn::Made;
        self.made = made;
        self
    }

    /// This array given on as one value, as a call gave it on: `through_reference` when the call
    /// may give a reference (IF, CHOOSE, INDEX, TAKE, DROP, XLOOKUP, SWITCH, IFS), a LET name or a
    /// LAMBDA did; `handed_on` when it is what a reference operand gives (IF, CHOOSE, INDEX, a LET
    /// name, LET's result, a LAMBDA's call). N, T, MATCH's match_type and the ToolPak functions work
    /// such an array out over both its faces only through a reference; IFERROR, IFNA and TRANSPOSE,
    /// which build their own array, only when it was not handed on (Excel 16.0.20625, sweep280 whole
    /// r14 nm1, vf1, vf2, vf3, with t standing for 2;7;4 or 6;1;3;8: `=ROWS(N(TRANSPOSE(..)))` 3,
    /// `=ROWS(N(IF(TRUE,t)))` 1, `=ROWS(N(TAKE(t,2)))` 1, `=ROWS(N(SORT(t)))` 3;
    /// `=ROWS(IFERROR(t,0))` 1 written in place, `=ROWS(IFERROR(IF(TRUE,t),0))` 3,
    /// `=ROWS(IFERROR(TAKE(t,2),0))` 1, `=ROWS(IFERROR(INDEX(t,0,1),0))` 4,
    /// `=COLUMNS(TRANSPOSE(LAMBDA(x,x)(t)))` 3). An array that is not given on as one value keeps no
    /// mark.
    pub fn given_on_by(mut self, through_reference: bool, handed_on: bool) -> Self {
        if self.is_one_value() {
            self.marks = if handed_on {
                GivenOn::HandedOn
            } else if through_reference {
                GivenOn::ThroughReference
            } else {
                GivenOn::Made
            };
        }
        self
    }

    /// Whether [`CalcArray::given_on_by`] marked this array as given on through a reference, as
    /// every array handed on is.
    pub fn is_one_value_through_reference(&self) -> bool {
        self.is_one_value() && self.marks >= GivenOn::ThroughReference
    }

    /// Whether [`CalcArray::given_on_by`] marked this array as handed on.
    pub fn is_one_value_handed_on(&self) -> bool {
        self.is_one_value() && self.marks == GivenOn::HandedOn
    }

    /// Whether this array is given on as one value (see the type's documentation).
    pub const fn is_one_value(&self) -> bool {
        matches!(self.exposure, ArrayExposure::OneValue | ArrayExposure::OneValueWorkedOut)
    }

    /// This array given on as one value, marked as what IFERROR or IFNA worked out element by
    /// element over a one-value array: a function that aggregates values reads it whole (see the
    /// type's documentation).
    pub fn worked_out_as_one_value(mut self) -> Self {
        if self.exposure == ArrayExposure::OneValue {
            self.exposure = ArrayExposure::OneValueWorkedOut;
        }
        self.cells_of = None;
        self
    }

    /// Whether [`CalcArray::worked_out_as_one_value`] marks this array.
    pub const fn is_one_value_worked_out(&self) -> bool {
        matches!(self.exposure, ArrayExposure::OneValueWorkedOut)
    }

    /// This array given on as one value, of which a function reads `seen`, made at `made`, its place
    /// in the evaluation's order ([`OneValueOrder::next`]; see the type's documentation).
    pub fn given_as_one_value_seen_as(mut self, seen: CalcValue, made: u64) -> Self {
        self.exposure = ArrayExposure::OneValue;
        self.seen = Some(Arc::new(seen));
        self.cells_of = None;
        self.marks = GivenOn::Made;
        self.made = made;
        self
    }

    /// This array given on as one value, as the cells of `reference`, the reference the call gave
    /// over the whole (INDIRECT's or OFFSET's area; calc-fml `Run::over_both_faces`): a place that
    /// takes one reference reads where it is, as it reads where the one value's reference is
    /// ([`CalcArray::cells_shown_of`]). Not kept once the array is worked out or is no longer one
    /// value.
    pub fn showing_cells_of(mut self, reference: CalcValue) -> Self {
        if self.exposure == ArrayExposure::OneValue {
            self.cells_of = Some(Arc::new(reference));
        }
        self
    }

    /// The reference whose cells this array given on as one value shows
    /// ([`CalcArray::showing_cells_of`]).
    pub fn cells_shown_of(&self) -> Option<&CalcValue> {
        self.cells_of.as_deref().filter(|_| self.exposure == ArrayExposure::OneValue)
    }

    /// Whether this array was given on as one value at or after `clock`, a place in the order of
    /// the evaluation that made it ([`OneValueOrder::clock`]): made then, not worked out over one
    /// made before (see [`CalcArray::made_as`]).
    pub fn made_since(&self, clock: u64) -> bool {
        self.is_one_value() && self.made >= clock
    }

    /// This array, given on as one value, as made when `from` was: what a call works out over an
    /// array given on as one value gives that one value on, not one of its own.
    pub fn made_as(mut self, from: &CalcArray) -> Self {
        if self.is_one_value() && from.is_one_value() {
            self.made = from.made;
        }
        self
    }

    /// When this array was given on as one value, for [`CalcArray::made_as`] the earliest of
    /// several: 0 when it is not one.
    pub const fn made(&self) -> u64 {
        if self.is_one_value() { self.made } else { 0 }
    }

    /// What a function reads from this array given on as one value, when it is not its first
    /// element ([`CalcArray::given_as_one_value_seen_as`]).
    pub fn seen_as_one_value(&self) -> Option<&CalcValue> {
        self.seen.as_deref().filter(|_| self.is_one_value())
    }

    /// This array with no exposure: the array an operator works on.
    pub fn ordinary(mut self) -> Self {
        self.exposure = ArrayExposure::Ordinary;
        self.seen = None;
        self.cells_of = None;
        self.marks = GivenOn::Made;
        self.made = 0;
        self
    }

    /// Record that this array was worked out element by element (a lifted operator or function),
    /// or that a call was given such an array, so that INDEX can spill it out of a group's cell.
    pub fn computed_for_group_index(mut self) -> Self {
        if self.exposure == ArrayExposure::Ordinary {
            self.exposure = ArrayExposure::Computed;
        }
        self
    }

    /// Whether [`CalcArray::computed_for_group_index`] marks this array.
    pub const fn is_computed_for_group_index(&self) -> bool {
        matches!(self.exposure, ArrayExposure::Computed)
    }

    /// This array, worked out element by element ([`Self::computed_for_group_index`]), as IFERROR
    /// or IFNA give back an array they were given that was not worked out (see
    /// [`Self::taken_where`]).
    pub fn given_back(mut self) -> Self {
        if self.exposure == ArrayExposure::Computed {
            self.exposure = ArrayExposure::GivenBack;
        }
        self
    }

    /// Whether [`CalcArray::given_back`] marks this array.
    pub const fn is_given_back(&self) -> bool {
        matches!(self.exposure, ArrayExposure::GivenBack)
    }

    /// This array as a place takes it: what IFERROR or IFNA gave back ([`Self::given_back`]) is
    /// the array they were given where the place takes an array (`takes_array`), and an array
    /// worked out element by element anywhere else, where they ran once per element. Excel
    /// 16.0.20625, sweep280 whole r16 fc1, fc2, t standing for 5;3;9: `=ROWS(FILTER(t,IFERROR(
    /// {1;0;1},0)))`, `=SUMPRODUCT(t,IFNA({1;1;1},0))` and `=ROWS(FILTER(t,TAKE(IFERROR(..),3)))`
    /// read t as its one value (#VALUE!), while `=ROWS(FILTER(t,IF(TRUE,IFERROR({1;0;1},0))))`,
    /// `..LET(z,IFERROR(..),z)..`, `..IFS(TRUE,IFERROR(..))..` and `=SUM(CHOOSEROWS(t,IFERROR(
    /// {2;3},0)))` read it whole (2 and 12).
    pub fn taken_where(mut self, takes_array: bool) -> Self {
        if self.exposure == ArrayExposure::GivenBack {
            self.exposure = if takes_array { ArrayExposure::Ordinary } else { ArrayExposure::Computed };
        }
        self
    }

    /// Store a GROUPBY or PIVOTBY aggregation result as one cell (dc-h9u). A group's LAMBDA gives
    /// its result where no array is taken: what IFERROR or IFNA gave back is worked out there
    /// ([`Self::taken_where`]).
    pub fn held_in_group_cell(mut self) -> Self {
        if matches!(self.exposure, ArrayExposure::Computed | ArrayExposure::GivenBack) {
            self.exposure = ArrayExposure::SpillWhenIndexed;
        }
        self
    }

    /// Extract the array when INDEX selects its enclosing cell.
    pub fn indexed_from_cell(mut self) -> Self {
        self.exposure = match self.exposure {
            ArrayExposure::SpillWhenIndexed => ArrayExposure::Computed,
            _ => ArrayExposure::Boxed,
        };
        self
    }

    /// Whether a cell of this array holds an array (dc-h9u).
    pub fn holds_arrays(&self) -> bool {
        self.cells.iter().any(|cell| {
            matches!(cell.core_ref(), CoreRef::Array(_)) && cell.callable_value().is_none()
        })
    }

    /// The length of the backing cell sequence.
    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// The cell at 0-based `row` and `col`, or `None` outside the shape.
    pub fn get(&self, row: usize, col: usize) -> Option<&CalcValue> {
        if row >= self.shape.rows || col >= self.shape.cols {
            return None;
        }
        let index = row.checked_mul(self.shape.cols)?.checked_add(col)?;
        self.cells.get(index)
    }

    /// The cells of 0-based `row`, or `None` outside the shape.
    pub fn row_slice(&self, row: usize) -> Option<&[CalcValue]> {
        if row >= self.shape.rows {
            return None;
        }
        let start = row.checked_mul(self.shape.cols)?;
        let end = start.checked_add(self.shape.cols)?;
        self.cells.get(start..end)
    }

    /// Visits cells from left to right in each row, starting with the top row.
    pub fn iter_row_major(&self) -> std::slice::Iter<'_, CalcValue> {
        self.cells.iter()
    }

    /// Whether both arrays have the same shape, exposure, computation origin and
    /// representation-equal cells ([`CalcValue::representation_eq`]).
    pub fn representation_eq(&self, other: &Self) -> bool {
        self.shape == other.shape
            && self.exposure == other.exposure
            && self.marks == other.marks
            && match (&self.seen, &other.seen) {
                (None, None) => true,
                (Some(left), Some(right)) => left.representation_eq(right),
                _ => false,
            }
            && self.cells_of == other.cells_of
            && self
                .cells
                .iter()
                .zip(other.cells.iter())
                .all(|(left, right)| left.representation_eq(right))
    }
}

/// Why [`ReferenceLike::from_areas`] refused its areas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReferenceError {
    /// A reference holds at least one area.
    NoAreas,
    /// The areas lie on more than one sheet; Excel's union operator works within one sheet.
    /// `first` is the sheet of the first area and `other` that of the first area on another.
    SheetMismatch {
        /// The sheet of the first area.
        first: SheetId,
        /// The sheet of the first area on a different sheet.
        other: SheetId,
    },
}

impl fmt::Display for ReferenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReferenceError::NoAreas => f.write_str("a reference holds at least one area"),
            ReferenceError::SheetMismatch { first, other } => write!(
                f,
                "a multi-area reference holds areas of one sheet only, not of {first:?} and {other:?}"
            ),
        }
    }
}

impl std::error::Error for ReferenceError {}

/// A reference value: one or more grid areas of one sheet, in order, or a 3-D reference's areas,
/// one per sheet of its span ([`ReferenceLike::three_d`]). A single cell is a one-cell area, held
/// either as a cell or as an area ([`ReferenceLike::is_cell`]): Excel keeps that difference, which
/// only shapes FORMULATEXT's and ISFORMULA's answer at an array place, so two references to the
/// same areas are equal however they hold a cell. The areas of a multi-area (union) reference are
/// shared behind an `Arc`; one area is held inline and allocates nothing. A structured reference is
/// bound to its areas before it becomes a value; a spill anchor and an external workbook reference
/// are not representable here.
#[derive(Clone, Debug)]
pub struct ReferenceLike {
    areas: Areas,
}

#[derive(Clone, Debug)]
enum Areas {
    /// One cell, held as a cell (`E2`, not `E2:E2`).
    OneCell(GridArea),
    One(GridArea),
    /// Two or more areas.
    Many(Arc<[GridArea]>),
}

impl PartialEq for ReferenceLike {
    fn eq(&self, other: &Self) -> bool {
        self.areas() == other.areas()
    }
}

impl Eq for ReferenceLike {}

impl std::hash::Hash for ReferenceLike {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.areas().hash(state);
    }
}

impl ReferenceLike {
    /// The reference to one cell, held as a cell: what the formula's `E2` gives, and OFFSET's and
    /// INDEX's answer of one cell.
    pub const fn cell(key: CellKey) -> Self {
        ReferenceLike {
            areas: Areas::OneCell(GridArea::cell(key)),
        }
    }

    /// The reference to one area, held as an area even when it covers one cell (`E2:E2`).
    pub const fn area(area: GridArea) -> Self {
        ReferenceLike {
            areas: Areas::One(area),
        }
    }

    /// Whether the reference is one cell held as a cell ([`Self::cell`]), not as an area.
    pub const fn is_cell(&self) -> bool {
        matches!(self.areas, Areas::OneCell(_))
    }

    /// The reference to the cells a function picks out of a reference (INDEX by row and column,
    /// XLOOKUP's match, OFFSET to a given height and width): a cell when it is one, else the area.
    pub const fn picked(area: GridArea) -> Self {
        if area.cell_count() == 1 {
            Self::cell(area.first())
        } else {
            Self::area(area)
        }
    }

    /// The same areas, a cell held as an area of one cell: what a function that gives back one of
    /// its reference arguments as it was given (SWITCH, IFS) answers.
    pub fn as_area(&self) -> Self {
        match self.areas {
            Areas::OneCell(area) => Self::area(area),
            _ => self.clone(),
        }
    }

    /// The reference to these areas, in this order, duplicates kept (as Excel's union keeps
    /// them). One area gives the same value as [`Self::area`]. Refused with the typed error when
    /// there are no areas or when they lie on more than one sheet.
    pub fn from_areas(areas: Vec<GridArea>) -> Result<Self, ReferenceError> {
        let first = areas.first().ok_or(ReferenceError::NoAreas)?.sheet();
        if let Some(other) = areas.iter().map(|area| area.sheet()).find(|s| *s != first) {
            return Err(ReferenceError::SheetMismatch { first, other });
        }
        match areas.as_slice() {
            [one] => Ok(Self::area(*one)),
            _ => Ok(ReferenceLike {
                areas: Areas::Many(areas.into()),
            }),
        }
    }

    /// The reference a 3-D reference (`Sheet1:Sheet3!A1:B2`) names: the same area on each sheet of
    /// the span, in the workbook's sheet order (L3, dc-m3u). Unlike [`Self::from_areas`] the areas
    /// may lie on several sheets; Excel's union, intersection and range operators still refuse
    /// such a reference, and only the functions that take a 3-D reference are given one.
    /// Refused with [`ReferenceError::NoAreas`] when there are no areas.
    pub fn three_d(areas: Vec<GridArea>) -> Result<Self, ReferenceError> {
        match areas.as_slice() {
            [] => Err(ReferenceError::NoAreas),
            [one] => Ok(Self::area(*one)),
            _ => Ok(ReferenceLike {
                areas: Areas::Many(areas.into()),
            }),
        }
    }

    /// The sheet of the reference's first area: the sheet every area lies on, except for a 3-D
    /// reference ([`Self::three_d`]), whose first sheet it is.
    pub fn sheet(&self) -> SheetId {
        self.areas()[0].sheet()
    }

    /// Whether the areas lie on more than one sheet: a 3-D reference ([`Self::three_d`]).
    pub fn spans_sheets(&self) -> bool {
        let first = self.sheet();
        self.areas().iter().any(|area| area.sheet() != first)
    }

    /// The referenced rectangles in their stored order.
    pub fn areas(&self) -> &[GridArea] {
        match &self.areas {
            Areas::OneCell(area) | Areas::One(area) => std::slice::from_ref(area),
            Areas::Many(areas) => areas,
        }
    }

    /// The number of rectangles in the reference.
    pub fn area_count(&self) -> usize {
        self.areas().len()
    }
}

/// The number of arguments a callable accepts, from `min` to `max` inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallableArityShape {
    /// Inclusive minimum argument count.
    pub min: usize,
    /// Inclusive maximum argument count.
    pub max: usize,
}

impl CallableArityShape {
    /// An arity that accepts exactly `n` arguments.
    pub const fn exact(n: usize) -> Self {
        CallableArityShape { min: n, max: n }
    }

    /// An arity with inclusive bounds.
    pub const fn range(min: usize, max: usize) -> Self {
        CallableArityShape { min, max }
    }

    /// Whether the supplied argument count lies within the bounds.
    pub const fn accepts(self, argc: usize) -> bool {
        argc >= self.min && argc <= self.max
    }
}

/// The contract of the identity behind a [`CallableValue`]. The value model never inspects it;
/// the evaluator that owns the callable downcasts it through [`OpaqueCallable::as_any`].
/// Implementers are `Send + Sync`: a callable value carries a token or an immutable binding,
/// never thread-bound evaluation state.
pub trait OpaqueCallable: fmt::Debug + Send + Sync + 'static {
    /// Exposes the token for downcasting by its evaluator.
    fn as_any(&self) -> &dyn Any;
}

/// A callable value (a LAMBDA or a function value): its arity, a summary for display, and the
/// shared handle of its identity. Two callable values are equal when their arities are equal and
/// they share one handle.
#[derive(Clone, Debug)]
pub struct CallableValue {
    arity: CallableArityShape,
    summary: Arc<str>,
    handle: Arc<dyn OpaqueCallable>,
}

impl CallableValue {
    /// Wraps the evaluator's shared handle with the accepted arity and display summary.
    pub fn new(arity: CallableArityShape, summary: &str, handle: Arc<dyn OpaqueCallable>) -> Self {
        CallableValue {
            arity,
            summary: summary.into(),
            handle,
        }
    }

    /// The accepted argument counts.
    pub const fn arity(&self) -> CallableArityShape {
        self.arity
    }

    /// The caller-supplied text for display.
    pub fn summary(&self) -> &str {
        &self.summary
    }

    /// The shared token identifying the callable.
    pub fn handle(&self) -> &Arc<dyn OpaqueCallable> {
        &self.handle
    }
}

impl PartialEq for CallableValue {
    fn eq(&self, other: &Self) -> bool {
        self.arity == other.arity && Arc::ptr_eq(&self.handle, &other.handle)
    }
}

/// The worksheet-visible part of a value.
#[derive(Clone, Debug, PartialEq)]
pub enum CoreValue {
    /// A binary64 number.
    Number(f64),
    /// Worksheet text stored as UTF-16.
    Text(ExcelText),
    /// An Excel logical value, TRUE or FALSE.
    Logical(bool),
    /// A worksheet error value.
    Error(WorksheetErrorCode),
    /// An empty cell.
    Empty,
    /// An omitted argument.
    Missing,
    /// A rectangular array of worksheet values.
    Array(CalcArray),
    /// An address of one or more worksheet areas.
    Reference(ReferenceLike),
}

/// The picture formats a cell's image holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    /// Portable Network Graphics.
    Png,
    /// JPEG image.
    Jpeg,
    /// Graphics Interchange Format.
    Gif,
    /// Windows bitmap.
    Bmp,
    /// Tagged Image File Format.
    Tiff,
    /// Windows icon.
    Ico,
    /// WebP image.
    Webp,
}

impl ImageFormat {
    /// The format `bytes` start with, or `None` when they start no picture.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        let starts = |prefix: &[u8]| bytes.starts_with(prefix);
        if starts(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if starts(&[0xff, 0xd8, 0xff]) {
            Some(Self::Jpeg)
        } else if starts(b"GIF87a") || starts(b"GIF89a") {
            Some(Self::Gif)
        } else if starts(b"BM") {
            Some(Self::Bmp)
        } else if starts(b"II*\0") || starts(b"MM\0*") {
            Some(Self::Tiff)
        } else if starts(&[0, 0, 1, 0]) {
            Some(Self::Ico)
        } else if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else {
            None
        }
    }

    /// The file extension of a media part holding this format.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
            Self::Webp => "webp",
        }
    }

    /// The media type for an image part in this format.
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Bmp => "image/bmp",
            Self::Tiff => "image/tiff",
            Self::Ico => "image/x-icon",
            Self::Webp => "image/webp",
        }
    }
}

/// The members or set a CUBE function's value holds, by unique name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CubeValue {
    /// The workbook connection associated with the member or set.
    pub connection: String,
    /// One tuple for a member; a set's tuples in its order.
    pub tuples: Vec<Vec<String>>,
    /// Whether this value is a set of tuples.
    pub set: bool,
}

/// A picture in a cell, with what IMAGE was given for it.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageValue {
    /// The URL the formula named.
    pub source: String,
    /// The alternative text passed to IMAGE, if supplied.
    pub alt_text: Option<String>,
    /// 0 fit, 1 fill, 2 original size, 3 custom size.
    pub sizing: u8,
    /// The requested custom height in pixels, if supplied.
    pub height: Option<f64>,
    /// The requested custom width in pixels, if supplied.
    pub width: Option<f64>,
    /// The format of the encoded image.
    pub format: ImageFormat,
    /// The shared encoded image data.
    pub bytes: Arc<[u8]>,
}

impl Eq for ImageValue {}

impl std::hash::Hash for ImageValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.source.hash(state);
        self.alt_text.hash(state);
        self.sizing.hash(state);
        self.height.map(f64::to_bits).hash(state);
        self.width.map(f64::to_bits).hash(state);
        self.format.hash(state);
        self.bytes.hash(state);
    }
}

impl ImageValue {
    /// Picture bytes alone, as a fetch delivers them.
    pub fn picture(format: ImageFormat, bytes: Arc<[u8]>) -> Self {
        Self {
            source: String::new(),
            alt_text: None,
            sizing: 0,
            height: None,
            width: None,
            format,
            bytes,
        }
    }
}

/// A view of a value's worksheet-visible part, returned by value from [`CalcValue::core_ref`]
/// (dc-dxm, compact value type step 1): a caller that matches on it does not depend on how a
/// value is stored, so the storage can change (a smaller layout, step 2) without touching it.
/// Number, logical, error, empty and missing are copied out; text, array and reference are
/// borrowed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CoreRef<'a> {
    /// A binary64 number.
    Number(f64),
    /// Borrowed worksheet text.
    Text(&'a ExcelText),
    /// An Excel logical value, TRUE or FALSE.
    Logical(bool),
    /// A worksheet error value.
    Error(WorksheetErrorCode),
    /// An empty cell.
    Empty,
    /// An omitted argument.
    Missing,
    /// A borrowed rectangular array.
    Array(&'a CalcArray),
    /// A borrowed address of one or more worksheet areas.
    Reference(&'a ReferenceLike),
}

/// A value: its worksheet-visible [`CoreValue`], and for a callable the [`CallableValue`] behind
/// it (whose worksheet-visible core is `#CALC!`).
#[derive(Clone)]
pub struct CalcValue {
    core: CoreValue,
    metadata: Option<Arc<ValueMetadata>>,
}

// Reuse the optional metadata pointer rather than growing every operand/frame.
// Deep scalar IF evaluations must still fit their existing one-megabyte stack.
enum ValueMetadata {
    Callable(CallableValue),
    ExcelOverflow,
    Image(ImageValue),
    Cube(CubeValue),
    SheetNamedReference,
    GroupCellReference,
    HelperElement,
    Written,
    Unread(CellKey),
    Whole(CalcValue),
}

/// The one mark shared by every written number and reference ([`CalcValue::written`],
/// [`CalcValue::written_reference`]): a literal or a reference is pushed each time its formula runs.
fn written_mark() -> Arc<ValueMetadata> {
    static WRITTEN: std::sync::LazyLock<Arc<ValueMetadata>> =
        std::sync::LazyLock::new(|| Arc::new(ValueMetadata::Written));
    Arc::clone(&WRITTEN)
}

impl fmt::Debug for CalcValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("CalcValue");
        out.field("core", &self.core)
            .field("callable", &self.callable_value());
        if let Some(image) = self.image_value() {
            out.field("image", image);
        }
        if let Some(cube) = self.cube_value() {
            out.field("cube", cube);
        }
        if self.is_excel_overflow() {
            out.field("excel_overflow", &true);
        }
        if self.is_sheet_named_reference() {
            out.field("sheet_named", &true);
        }
        if let Some(cell) = self.unread_cell() {
            out.field("unread", &cell);
        }
        if let Some(whole) = self.whole_face() {
            out.field("whole", whole);
        }
        out.finish()
    }
}

// Four relations between values are kept apart (dc-hsa5.19, Pro B1):
//
// 1. Worksheet comparison: Excel's `=`, `<` and the lookup rules, with coercion and the text
//    collation. It lives in calc-func (`comparison`), never here, and a callable or cube value
//    takes part in it through its worksheet-visible core.
// 2. Runtime identity: two callables are the same callable when they share one handle
//    ([`CalcValue::same_callable`], [`CallableValue`]'s `==`); deep equality of what a closure
//    captured is never asked.
// 3. Representation equality ([`CalcValue::representation_eq`]): the same worksheet-visible core
//    (numbers by bit pattern, so `-0` and `0` differ and a NaN equals itself), the same
//    qualification (callable identity, image, cube members, Excel's overflow number) and, for
//    arrays, the same shape, exposure ([`CalcArray::is_boxed`]) and cells. A caller that decides
//    whether a returned value is the one it already holds (a retransmitted RTD or asynchronous
//    result) asks this.
// 4. Reuse equivalence: whether a result may stand in for another for one observable facet
//    (`ObservableFacets`, calc-fml). No code compares values to decide reuse or an early
//    cutoff: the engine's certificates compare versions and epochs, never values, so there is
//    no value-equality consumer of this kind. `PartialEq` is not that relation.
//
// `PartialEq for CalcValue` is structural equality over every qualification the value carries,
// with plain numbers compared as IEEE numbers (`0.0 == -0.0`, `NaN != NaN`): what a test or a
// derived `PartialEq` of a type that holds values needs. A qualification it left out would make
// two different values equal, so it covers callable identity, image and cube members alike.
impl PartialEq for CalcValue {
    fn eq(&self, other: &Self) -> bool {
        if self.is_excel_overflow() || other.is_excel_overflow() {
            self.is_excel_overflow() == other.is_excel_overflow()
                && self.as_number().map(f64::to_bits) == other.as_number().map(f64::to_bits)
        } else {
            self.core == other.core
                && self.callable_value() == other.callable_value()
                && self.image_value() == other.image_value()
                && self.cube_value() == other.cube_value()
                && self.is_sheet_named_reference() == other.is_sheet_named_reference()
        }
    }
}

impl CalcValue {
    /// Wraps a worksheet core value with no additional metadata.
    pub const fn new(core: CoreValue) -> Self {
        CalcValue {
            core,
            metadata: None,
        }
    }

    /// Wraps the supplied binary64 number.
    pub fn number(value: f64) -> Self {
        Self::new(CoreValue::Number(value))
    }

    /// The measured rounding conversion past DBL_MAX (dc-j9k.19). The exponent carries
    /// into field 2047 while the significand remains intact. Only that conversion may
    /// originate this qualification; copying the value preserves it. Ordinary number
    /// construction, including an identical NaN from another kernel, never grants it.
    pub fn excel_overflow_number(value: f64) -> Option<Self> {
        value.is_nan().then(|| Self {
            core: CoreValue::Number(value),
            metadata: Some(Arc::new(ValueMetadata::ExcelOverflow)),
        })
    }

    /// Whether the value carries the Excel rounding-overflow qualification.
    pub fn is_excel_overflow(&self) -> bool {
        matches!(self.metadata.as_deref(), Some(ValueMetadata::ExcelOverflow))
    }

    /// A reference INDIRECT read from text that names its sheet (`"Sheet1!A1"`, the formula's own
    /// sheet included). It reads as the reference everywhere; UNIQUE keeps such a reference apart
    /// from every other, while two references with no sheet named are the same when their top
    /// rows are (Excel 16.0.20625, CalcFunc-Evidence cell-context reference-arrays, dc-7nl19).
    pub fn sheet_named_reference(reference: ReferenceLike) -> Self {
        Self {
            core: CoreValue::Reference(reference),
            metadata: Some(Arc::new(ValueMetadata::SheetNamedReference)),
        }
    }

    /// Whether the value is a reference read from text naming its sheet
    /// ([`Self::sheet_named_reference`]).
    pub fn is_sheet_named_reference(&self) -> bool {
        matches!(self.metadata.as_deref(), Some(ValueMetadata::SheetNamedReference))
    }

    /// A reference a GROUPBY or PIVOTBY LAMBDA gave, held in the group's cell. It is the reference
    /// where one is taken (ROWS, SUM, ISREF), and where one value is taken, and as a formula's
    /// result, its implicit intersection with the formula's cell (Excel 16.0.20625, sweep280
    /// money r11 GR1, the formula in row 1: with g = GROUPBY({"a";"b"},{1;3},LAMBDA(x,A1:A2),0,0),
    /// `=ROWS(INDEX(g,1,2))` 2, `=ISREF(INDEX(g,1,2))` TRUE, `=SUM(INDEX(g,1,2))` 15,
    /// `=INDEX(g,1,2)*2` 14 and `=INDEX(g,1,2)` 7; over A2:A3 `=INDEX(g,1,2)` is #VALUE!).
    pub fn group_cell_reference(reference: ReferenceLike) -> Self {
        Self {
            core: CoreValue::Reference(reference),
            metadata: Some(Arc::new(ValueMetadata::GroupCellReference)),
        }
    }

    /// Whether the value is a reference held in a group's cell ([`Self::group_cell_reference`]).
    pub fn is_group_cell_reference(&self) -> bool {
        matches!(self.metadata.as_deref(), Some(ValueMetadata::GroupCellReference))
    }

    /// This value as an element MAP, BYROW, BYCOL or SCAN gives its LAMBDA: the evaluator notes
    /// when the LAMBDA reads it where one value is taken, which marks the helper's result as
    /// worked out element by element ([`CalcArray::computed_for_group_index`]). A value that
    /// carries other qualification (a LAMBDA, an image, ...) is left as it is.
    pub fn helper_element(self) -> Self {
        match self.metadata.as_deref() {
            None | Some(ValueMetadata::Written) => Self {
                core: self.core,
                metadata: Some(Arc::new(ValueMetadata::HelperElement)),
            },
            Some(_) => self,
        }
    }

    /// A whole number written in the formula (`1`, `1.0`, `1E0`): Excel holds it as a whole
    /// number apart from a number worked out, which it is equal to everywhere, until a function or
    /// an operator works on it; parentheses and a LET name keep it (the formula's whole-number token,
    /// PtgInt of the published MS-XLS format, from 0 to 65535). OFFSET reads it: a height and width
    /// written as 1 make its answer a cell (Excel 16.0.20625, sweep280 lookup r14 G-one and H-one).
    /// Any other number is an ordinary one.
    pub fn written(value: f64) -> Self {
        if value.fract() == 0.0 && (0.0..=65535.0).contains(&value) {
            Self {
                core: CoreValue::Number(value),
                metadata: Some(written_mark()),
            }
        } else {
            Self::number(value)
        }
    }

    /// A reference written in the formula (`B1:B6`, `(B1:B6)`, `$B$1:$B$6`, `A1`), held apart from
    /// a reference a function, an operator or a LET name gave, which it is equal to everywhere.
    /// XLOOKUP reads it: its match of one cell is a cell only when its lookup and return arrays
    /// are both written (Excel 16.0.20625, sweep280 whole r16 rf2, rf3: `=OFFSET(XLOOKUP(1,B1:B6,
    /// A1:A6),COUNT(U),0)` moves from a cell, `=OFFSET(XLOOKUP(1,{1;2;3;4;5;6},A1:A6),COUNT(U),0)`
    /// from an area, and so `=XLOOKUP(COUNT(U),B1:B6,A1:A6)` shows what it gives over U's one
    /// value, while over `(B1:B6)` and `$B$1:$B$6` too, but over `IF(TRUE,B1:B6)`,
    /// `LET(r,B1:B6,r)`, `CHOOSE(1,B1:B6)`, `OFFSET(B1,0,0,6)`, `INDIRECT("B1:B6")`,
    /// `INDEX(B1:B6,0,1)`, `TAKE(B1:B6,6)`, `B1:B6 B1:C6` or with the return array so given, what it
    /// gives over the whole).
    pub fn written_reference(reference: ReferenceLike) -> Self {
        Self {
            core: CoreValue::Reference(reference),
            metadata: Some(written_mark()),
        }
    }

    /// Whether the value is a whole number or a reference written in the formula
    /// ([`Self::written`], [`Self::written_reference`]).
    pub fn is_written(&self) -> bool {
        matches!(self.metadata.as_deref(), Some(ValueMetadata::Written))
    }

    /// This value as a function's answer gives it: a written whole number ([`Self::written`])
    /// becomes an ordinary number, a written reference ([`Self::written_reference`]) an ordinary
    /// reference; any other value is left as it is.
    pub fn worked_out(self) -> Self {
        if self.is_written() {
            Self { core: self.core, metadata: None }
        } else {
            self
        }
    }

    /// Whether the value is an element a helper gave its LAMBDA ([`Self::helper_element`]).
    pub fn is_helper_element(&self) -> bool {
        matches!(self.metadata.as_deref(), Some(ValueMetadata::HelperElement))
    }

    /// This value without the mark of [`Self::helper_element`].
    pub fn without_helper_mark(self) -> Self {
        if self.is_helper_element() {
            Self { core: self.core, metadata: None }
        } else {
            self
        }
    }

    /// An element of a computed array whose cell could not be read yet: its own formula's cell,
    /// one in a circle with it, or one not calculated yet. Excel works out an element only when a
    /// function uses it (dc-n15y2), so the evaluator carries this one until then and reads the
    /// cell only if it is used. Only a function that moves elements without using them (INDEX,
    /// TRANSPOSE, SORT outside its key, ...) is given it, and passes it on; its worksheet-visible
    /// core is `#CALC!` only so that it is no number, text or logical anywhere.
    pub fn unread(cell: CellKey) -> Self {
        CalcValue {
            core: CoreValue::Error(WorksheetErrorCode::Calc),
            metadata: Some(Arc::new(ValueMetadata::Unread(cell))),
        }
    }

    /// This value, what a call worked out over the one value of an array given on as one value
    /// (see [`CalcArray`]), carrying `whole`, what the same call worked out over the whole array.
    /// It is this value wherever it is shown or read; a call given it is worked out over both
    /// again, and a function that returns an array shows what it worked out over the whole (Excel
    /// 16.0.20625, sweep280 whole r15 tj1, tj2, t standing for 4;9;2;5: `=SUM(t)` is 4 and
    /// `=VSTACK(SUM(t),0)` spills 20;0, `=IF(SUM(t)>10,"big","small")` is small and
    /// `=VSTACK(IF(..),0)` spills big;0, `=TEXTJOIN(",",,t)` is "4" and
    /// `=TEXTSPLIT(TEXTJOIN(",",,t),",")` spills 4|9|2|5). A value that carries other qualification
    /// (a LAMBDA, an image, ...), an array or a reference, is left as it is, and so is a whole that
    /// is no plain value.
    pub fn with_whole(self, whole: CalcValue) -> Self {
        let plain = |value: &CalcValue| {
            (value.metadata.is_none() || value.is_written())
                && !matches!(value.core, CoreValue::Array(_) | CoreValue::Reference(_))
        };
        let whole = whole.without_whole();
        if !plain(&self) || !plain(&whole) || whole.representation_eq(&self) {
            return self;
        }
        Self {
            core: self.core,
            metadata: Some(Arc::new(ValueMetadata::Whole(whole))),
        }
    }

    /// What the call that gave this value worked out over the whole array ([`Self::with_whole`]).
    pub fn whole_face(&self) -> Option<&CalcValue> {
        match self.metadata.as_deref() {
            Some(ValueMetadata::Whole(whole)) => Some(whole),
            _ => None,
        }
    }

    /// This value without what [`Self::with_whole`] gave it.
    pub fn without_whole(self) -> Self {
        if self.whole_face().is_some() {
            Self { core: self.core, metadata: None }
        } else {
            self
        }
    }

    /// The cell of an element not read yet ([`Self::unread`]).
    pub fn unread_cell(&self) -> Option<CellKey> {
        match self.metadata.as_deref() {
            Some(ValueMetadata::Unread(cell)) => Some(*cell),
            _ => None,
        }
    }

    /// Wraps the supplied worksheet text without further truncation.
    pub fn text(value: ExcelText) -> Self {
        Self::new(CoreValue::Text(value))
    }

    /// Creates a worksheet TRUE or FALSE value.
    pub fn logical(value: bool) -> Self {
        Self::new(CoreValue::Logical(value))
    }

    /// Creates a value holding a worksheet error.
    pub fn error(code: WorksheetErrorCode) -> Self {
        Self::new(CoreValue::Error(code))
    }

    /// Creates a value representing an empty cell.
    pub fn empty() -> Self {
        Self::new(CoreValue::Empty)
    }

    /// Creates a value representing an omitted argument.
    pub fn missing() -> Self {
        Self::new(CoreValue::Missing)
    }

    /// Wraps a rectangular array as one value.
    pub fn array(array: CalcArray) -> Self {
        Self::new(CoreValue::Array(array))
    }

    /// Wraps a reference without reading the addressed cells.
    pub fn reference(reference: ReferenceLike) -> Self {
        Self::new(CoreValue::Reference(reference))
    }

    /// A callable value. Its worksheet-visible core is `#CALC!`, which is what Excel shows for a
    /// callable that reaches a cell.
    pub fn callable(callable: CallableValue) -> Self {
        CalcValue {
            core: CoreValue::Error(WorksheetErrorCode::Calc),
            metadata: Some(Arc::new(ValueMetadata::Callable(callable))),
        }
    }

    /// Borrows the stored worksheet core. Use [`Self::core_ref`] for pattern matching.
    pub fn core(&self) -> &CoreValue {
        &self.core
    }

    /// The worksheet-visible part as a [`CoreRef`] view: what callers should match on, rather
    /// than on [`CalcValue::core`]'s stored enum.
    pub fn core_ref(&self) -> CoreRef<'_> {
        match &self.core {
            CoreValue::Number(number) => CoreRef::Number(*number),
            CoreValue::Text(text) => CoreRef::Text(text),
            CoreValue::Logical(logical) => CoreRef::Logical(*logical),
            CoreValue::Error(code) => CoreRef::Error(*code),
            CoreValue::Empty => CoreRef::Empty,
            CoreValue::Missing => CoreRef::Missing,
            CoreValue::Array(array) => CoreRef::Array(array),
            CoreValue::Reference(reference) => CoreRef::Reference(reference),
        }
    }

    /// Returns the stored binary64 number if the core is numeric.
    pub fn as_number(&self) -> Option<f64> {
        match self.core {
            CoreValue::Number(value) => Some(value),
            _ => None,
        }
    }

    /// Borrows the stored text if the core is text.
    pub fn as_text(&self) -> Option<&ExcelText> {
        match &self.core {
            CoreValue::Text(value) => Some(value),
            _ => None,
        }
    }

    /// Returns the stored Boolean if the core is logical.
    pub fn as_logical(&self) -> Option<bool> {
        match self.core {
            CoreValue::Logical(value) => Some(value),
            _ => None,
        }
    }

    /// The error code of the core; a callable reports `Calc`.
    pub fn as_error(&self) -> Option<WorksheetErrorCode> {
        match self.core {
            CoreValue::Error(code) => Some(code),
            _ => None,
        }
    }

    /// Borrows the array if this value holds an array.
    pub fn as_array(&self) -> Option<&CalcArray> {
        match &self.core {
            CoreValue::Array(array) => Some(array),
            _ => None,
        }
    }

    /// How a worksheet publishes this value as a cell of a spill.
    /// Blank and missing elements show as 0. Nested arrays and references show #VALUE!.
    /// A callable shows its worksheet core while its identity stays inside the expression.
    pub fn shown_as_spill_cell(&self) -> Self {
        if self.callable_value().is_some() {
            Self::new(self.core().clone())
        } else if self.is_empty() || self.is_missing() {
            Self::number(0.0)
        } else if self.as_array().is_some() || self.as_reference().is_some() {
            // dc-b1l: OFFSET(A1,{0;1;2},0) spills #VALUE! in Excel 16.0.20527.
            Self::error(WorksheetErrorCode::Value)
        } else {
            self.clone()
        }
    }

    /// Borrows the address if this value holds a reference.
    pub fn as_reference(&self) -> Option<&ReferenceLike> {
        match &self.core {
            CoreValue::Reference(reference) => Some(reference),
            _ => None,
        }
    }

    /// Whether this value represents an empty cell.
    pub fn is_empty(&self) -> bool {
        matches!(self.core, CoreValue::Empty)
    }

    /// Whether this value represents an omitted argument.
    pub fn is_missing(&self) -> bool {
        matches!(self.core, CoreValue::Missing)
    }

    /// Returns the callable metadata, if present.
    pub fn callable_value(&self) -> Option<&CallableValue> {
        match self.metadata.as_deref() {
            Some(ValueMetadata::Callable(callable)) => Some(callable),
            Some(
                ValueMetadata::ExcelOverflow
                | ValueMetadata::Image(_)
                | ValueMetadata::Cube(_)
                | ValueMetadata::SheetNamedReference
                | ValueMetadata::GroupCellReference
                | ValueMetadata::HelperElement
                | ValueMetadata::Written
                | ValueMetadata::Unread(_)
                | ValueMetadata::Whole(_),
            )
            | None => None,
        }
    }

    /// A picture in a cell, as IMAGE gives it. Excel reads it as #VALUE! wherever one worksheet
    /// value is taken (`Range.Value2`, a file's `<v>`), so that is its core; TYPE gives 128 and
    /// ISERROR FALSE, and the value keeps its picture when it is copied.
    pub fn image(image: ImageValue) -> Self {
        Self {
            core: CoreValue::Error(WorksheetErrorCode::Value),
            metadata: Some(Arc::new(ValueMetadata::Image(image))),
        }
    }

    /// What a CUBE function gives: text to show, holding its members or set for the functions
    /// that read the cell. Everything else reads the text.
    pub fn cube(text: ExcelText, value: CubeValue) -> Self {
        Self {
            core: CoreValue::Text(text),
            metadata: Some(Arc::new(ValueMetadata::Cube(value))),
        }
    }

    /// Returns the cube member or set metadata, if present.
    pub fn cube_value(&self) -> Option<&CubeValue> {
        match self.metadata.as_deref() {
            Some(ValueMetadata::Cube(value)) => Some(value),
            _ => None,
        }
    }

    /// Returns the encoded image and its display parameters, if present.
    pub fn image_value(&self) -> Option<&ImageValue> {
        match self.metadata.as_deref() {
            Some(ValueMetadata::Image(image)) => Some(image),
            _ => None,
        }
    }

    /// Whether both values are callables sharing one handle: runtime identity, the second of the
    /// relations described above [`CalcValue`]'s `PartialEq`. A value that is not a callable is
    /// never the same callable as anything.
    pub fn same_callable(&self, other: &Self) -> bool {
        matches!(
            (self.callable_value(), other.callable_value()),
            (Some(left), Some(right)) if left == right
        )
    }

    /// Representation equality, the third of the relations described above [`CalcValue`]'s
    /// `PartialEq`: the same worksheet-visible core with numbers equal by bit pattern, the same
    /// callable identity, image, cube members and overflow qualification, and arrays of the same
    /// shape and exposure whose cells are representation-equal in turn.
    pub fn representation_eq(&self, other: &Self) -> bool {
        // A helper's mark on an element, or a number's of being written ([`CalcValue::written`]),
        // is no qualification ([`CalcValue::helper_element`]).
        let same_qualification = match (self.metadata.as_deref(), other.metadata.as_deref()) {
            (
                None | Some(ValueMetadata::HelperElement | ValueMetadata::Written),
                None | Some(ValueMetadata::HelperElement | ValueMetadata::Written),
            )
            | (Some(ValueMetadata::ExcelOverflow), Some(ValueMetadata::ExcelOverflow))
            | (
                Some(ValueMetadata::SheetNamedReference),
                Some(ValueMetadata::SheetNamedReference),
            )
            | (
                Some(ValueMetadata::GroupCellReference),
                Some(ValueMetadata::GroupCellReference),
            ) => true,
            (Some(ValueMetadata::Callable(_)), Some(ValueMetadata::Callable(_))) => {
                self.same_callable(other)
            }
            (Some(ValueMetadata::Image(left)), Some(ValueMetadata::Image(right))) => left == right,
            (Some(ValueMetadata::Cube(left)), Some(ValueMetadata::Cube(right))) => left == right,
            (Some(ValueMetadata::Unread(left)), Some(ValueMetadata::Unread(right))) => left == right,
            (Some(ValueMetadata::Whole(left)), Some(ValueMetadata::Whole(right))) => left.representation_eq(right),
            _ => false,
        };
        same_qualification
            && match (self.core_ref(), other.core_ref()) {
                (CoreRef::Number(left), CoreRef::Number(right)) => {
                    left.to_bits() == right.to_bits()
                }
                (CoreRef::Array(left), CoreRef::Array(right)) => left.representation_eq(right),
                (left, right) => left == right,
            }
    }
}

/// The value model's unit tests. Each test runs natively and, as a wasm-bindgen test, in Chrome
/// and Firefox.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::CellKey;
    use crate::id::{IdAllocator, SheetId};

    #[derive(Debug)]
    struct TestCallable;

    impl OpaqueCallable for TestCallable {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// dc-gev3i: an array given on as one value is made at its place in one evaluation's order: a
    /// second order, or the same order started afresh, does not see what another made, and an
    /// array made where no order runs (place 0) counts as made before any.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_gev3i__one_value_order_belongs_to_one_evaluation() {
        let one = |made: u64| {
            CalcArray::from_rows(vec![vec![CalcValue::number(4.0)], vec![CalcValue::number(9.0)]])
                .expect("a column")
                .given_as_one_value(made)
        };
        let order = OneValueOrder::new();
        let before = one(order.next());
        let clock = order.clock();
        let during = one(order.next());
        assert!(!before.made_since(clock));
        assert!(during.made_since(clock));
        assert!(!one(0).made_since(clock));
        // Another evaluation's order, however far it went, starts at the first place.
        let other = OneValueOrder::new();
        for _ in 0..1000 {
            other.next();
        }
        order.restart();
        assert_eq!(order.clock(), 1);
        assert_eq!(OneValueOrder::new().next(), 1);
        // A value worked out over an array keeps when that array was made.
        let worked = one(order.next()).made_as(&before);
        assert_eq!(worked.made(), before.made());
        // An array that is not given on as one value has no place.
        assert!(!CalcArray::from_scalar(CalcValue::number(1.0)).made_since(0));
    }

    /// dc-dxm: [`CalcValue::core_ref`] gives each variant of the stored core, copying the
    /// small ones and borrowing the rest.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_dxm__core_ref_views_each_kind_of_value() {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = sheets.issue().expect("a sheet");
        let cell = CellKey::new(sheet, 2, 3).expect("a cell");
        let text = ExcelText::from_interop_assignment("abc");
        let array = CalcArray::new(
            ArrayShape { rows: 1, cols: 2 },
            vec![CalcValue::number(1.0), CalcValue::number(2.0)],
        )
        .expect("an array");
        let reference = ReferenceLike::cell(cell);
        let values = [
            CalcValue::number(1.5),
            CalcValue::text(text.clone()),
            CalcValue::logical(true),
            CalcValue::error(WorksheetErrorCode::Div0),
            CalcValue::empty(),
            CalcValue::missing(),
            CalcValue::array(array.clone()),
            CalcValue::reference(reference.clone()),
        ];
        let views = [
            CoreRef::Number(1.5),
            CoreRef::Text(&text),
            CoreRef::Logical(true),
            CoreRef::Error(WorksheetErrorCode::Div0),
            CoreRef::Empty,
            CoreRef::Missing,
            CoreRef::Array(&array),
            CoreRef::Reference(&reference),
        ];
        for (value, view) in values.iter().zip(views) {
            assert_eq!(value.core_ref(), view, "{value:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn interop_assignment_truncates_ascii_to_32767_utf16_units() {
        let text = ExcelText::from_interop_assignment(&"x".repeat(40_000));
        assert_eq!(text.len_utf16_code_units(), EXCEL_TEXT_MAX_UTF16_CODE_UNITS);
        assert!(!text.has_dangling_high_surrogate_tail());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn interop_assignment_can_leave_dangling_surrogate_tail() {
        let text = ExcelText::from_interop_assignment(&"\u{1F600}".repeat(40_000));
        assert_eq!(text.len_utf16_code_units(), EXCEL_TEXT_MAX_UTF16_CODE_UNITS);
        assert!(text.has_dangling_high_surrogate_tail());
        assert!(text.to_string_lossy().ends_with('\u{FFFD}'));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn calc_array_preserves_shape_and_row_major_access() {
        let array = CalcArray::from_rows(vec![
            vec![
                CalcValue::number(1.0),
                CalcValue::text(ExcelText::from_utf16_code_units(
                    "x".encode_utf16().collect(),
                )),
            ],
            vec![CalcValue::logical(true), CalcValue::empty()],
        ])
        .unwrap();

        assert_eq!(array.shape(), ArrayShape { rows: 2, cols: 2 });
        assert_eq!(
            array.get(0, 0),
            Some(&CalcValue::new(CoreValue::Number(1.0)))
        );
        assert_eq!(array.get(1, 1), Some(&CalcValue::empty()));
        assert_eq!(array.get(2, 0), None);
        assert_eq!(array.row_slice(1).map(<[CalcValue]>::len), Some(2));
        assert_eq!(array.iter_row_major().count(), 4);
        assert_eq!(
            array
                .iter_row_major()
                .nth(2)
                .and_then(CalcValue::as_logical),
            Some(true)
        );
        assert!(CalcArray::from_rows(vec![vec![CalcValue::empty()], vec![]]).is_none());
        assert!(
            CalcArray::new(ArrayShape { rows: 2, cols: 1 }, vec![CalcValue::empty()]).is_none()
        );
        assert_eq!(
            ArrayShape {
                rows: usize::MAX,
                cols: 2
            }
            .cell_count(),
            None
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn calc_array_admits_nested_arrays_and_missing_elements() {
        let nested = CalcValue::array(CalcArray::from_scalar(CalcValue::number(1.0)));
        assert_eq!(CalcArray::from_scalar(nested).cell_count(), 1);
        assert!(
            CalcArray::from_scalar(CalcValue::missing())
                .get(0, 0)
                .unwrap()
                .is_missing()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn calc_value_scalar_projection_helpers_are_core_explicit() {
        let number = CalcValue::number(12.5);
        let text = CalcValue::text(ExcelText::from_interop_assignment("x"));
        let logical = CalcValue::logical(true);
        let error = CalcValue::error(WorksheetErrorCode::NA);

        assert_eq!(number.core(), &CoreValue::Number(12.5));
        assert_eq!(number.as_number(), Some(12.5));
        assert_eq!(
            text.as_text().map(ExcelText::to_string_lossy),
            Some("x".to_string())
        );
        assert_eq!(logical.as_logical(), Some(true));
        assert_eq!(error.as_error(), Some(WorksheetErrorCode::NA));
        assert!(CalcValue::empty().is_empty());
        assert!(CalcValue::missing().is_missing());
        assert_eq!(number.as_text(), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn calc_value_reference_and_array_projection_helpers_are_typed() {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = sheets.issue().unwrap();
        let reference = ReferenceLike::cell(CellKey::new(sheet, 1, 1).unwrap());
        let reference_value = CalcValue::reference(reference.clone());
        assert_eq!(reference_value.as_reference(), Some(&reference));

        let array = CalcArray::from_scalar(CalcValue::number(1.0));
        let array_value = CalcValue::array(array.clone());
        assert_eq!(array_value.as_array(), Some(&array));
        assert_eq!(array_value.as_reference(), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn union_reference_keeps_typed_areas_in_order() {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let sheet = sheets.issue().unwrap();
        let key = |row, column| CellKey::new(sheet, row, column).unwrap();
        let left = GridArea::new(key(1, 1), key(2, 1)).unwrap();
        let right = GridArea::new(key(1, 3), key(2, 3)).unwrap();

        let union = ReferenceLike::from_areas(vec![left, right, left]).unwrap();
        assert_eq!(union.areas(), [left, right, left]);
        assert_eq!(union.area_count(), 3);
        assert_eq!(union.sheet(), sheet);
        assert_eq!(
            ReferenceLike::from_areas(vec![left]),
            Ok(ReferenceLike::area(left))
        );
        assert_eq!(
            ReferenceLike::from_areas(Vec::new()),
            Err(ReferenceError::NoAreas)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_union_reference_holds_areas_of_one_sheet_only() {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let first = sheets.issue().unwrap();
        let second = sheets.issue().unwrap();
        let on = |sheet, row, column| GridArea::cell(CellKey::new(sheet, row, column).unwrap());

        // Areas on two live sheets, wherever the other sheet's area comes in the list.
        assert_eq!(
            ReferenceLike::from_areas(vec![on(first, 1, 1), on(second, 1, 1)]),
            Err(ReferenceError::SheetMismatch {
                first,
                other: second
            })
        );
        assert_eq!(
            ReferenceLike::from_areas(vec![on(second, 2, 2), on(second, 3, 3), on(first, 2, 2)]),
            Err(ReferenceError::SheetMismatch {
                first: second,
                other: first
            })
        );

        // A released slot reissued under a new generation is another sheet.
        sheets.release(first).unwrap();
        let reissued = sheets.issue().unwrap();
        assert_eq!(reissued.slot(), first.slot());
        assert_eq!(
            ReferenceLike::from_areas(vec![on(first, 1, 1), on(reissued, 1, 1)]),
            Err(ReferenceError::SheetMismatch {
                first,
                other: reissued
            })
        );

        // Areas of one sheet are accepted, in order.
        let union = ReferenceLike::from_areas(vec![on(second, 1, 1), on(second, 5, 5)]).unwrap();
        assert_eq!((union.sheet(), union.area_count()), (second, 2));
        assert_eq!(
            ReferenceLike::cell(CellKey::new(second, 1, 1).unwrap()).sheet(),
            second
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn calc_value_callable_constructor_and_projection() {
        let value = CalcValue::callable(CallableValue::new(
            CallableArityShape::exact(1),
            "test.callable",
            Arc::new(TestCallable),
        ));
        assert_eq!(value.core(), &CoreValue::Error(WorksheetErrorCode::Calc));
        assert_eq!(value.as_error(), Some(WorksheetErrorCode::Calc));
        assert_eq!(
            value.callable_value().map(CallableValue::arity),
            Some(CallableArityShape::exact(1))
        );
        assert_eq!(
            value.callable_value().map(CallableValue::summary),
            Some("test.callable")
        );
        assert!(
            CalcValue::error(WorksheetErrorCode::Calc)
                .callable_value()
                .is_none()
        );
        assert_ne!(CalcValue::error(WorksheetErrorCode::Calc), value);
    }

    /// A reference read from text naming its sheet reads as the reference and keeps its mark when
    /// copied; it is not equal, by either relation, to the same reference without the mark
    /// (dc-7nl19).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_sheet_named_reference_reads_as_its_reference() {
        let mut sheets: IdAllocator<SheetId> = IdAllocator::new();
        let area = GridArea::cell(CellKey::new(sheets.issue().unwrap(), 1, 1).unwrap());
        let named = CalcValue::sheet_named_reference(ReferenceLike::area(area));
        let plain = CalcValue::reference(ReferenceLike::area(area));
        assert_eq!(named.as_reference(), plain.as_reference());
        assert!(named.is_sheet_named_reference() && named.clone().is_sheet_named_reference());
        assert!(!plain.is_sheet_named_reference() && named.callable_value().is_none());
        assert_eq!(named, named.clone());
        assert!(named.representation_eq(&named.clone()));
        assert_ne!(named, plain);
        assert!(!named.representation_eq(&plain) && !plain.representation_eq(&named));
    }

    /// dc-hsa5.19 (Pro B1): `CalcValue::eq` once left cube metadata out, so two different cube
    /// members with one caption, and a cube value and plain text of that caption, compared equal.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cube_members_with_one_caption_are_not_equal() {
        let caption = ExcelText::from_interop_assignment("Europe");
        let member = |unique: &str| {
            CalcValue::cube(
                caption.clone(),
                CubeValue {
                    connection: "Model".into(),
                    tuples: vec![vec![unique.into()]],
                    set: false,
                },
            )
        };
        let (a, b) = (member("[Geo].[Region].&[1]"), member("[Geo].[Region].&[2]"));
        assert_ne!(a, b);
        assert_eq!(a, member("[Geo].[Region].&[1]"));
        let text = CalcValue::text(caption.clone());
        assert_ne!(a, text);
        assert_ne!(text, a);
        // A set and a member of the same tuples differ too.
        let set = CalcValue::cube(
            caption.clone(),
            CubeValue {
                connection: "Model".into(),
                tuples: vec![vec!["[Geo].[Region].&[1]".into()]],
                set: true,
            },
        );
        assert_ne!(a, set);
        // The same holds inside an array and under representation equality.
        let one = |value: CalcValue| CalcArray::from_scalar(value);
        assert_ne!(
            CalcValue::array(one(a.clone())),
            CalcValue::array(one(b.clone()))
        );
        assert!(!a.representation_eq(&b));
        assert!(!a.representation_eq(&text));
        assert!(a.representation_eq(&member("[Geo].[Region].&[1]")));
    }

    /// The relations of the note above `PartialEq for CalcValue`: runtime identity, and
    /// representation equality, which separates what `==` lets coincide.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn representation_equality_is_stricter_than_partial_eq() {
        // Numbers: IEEE equality for `==`, bit patterns for representation equality.
        let (zero, negative) = (CalcValue::number(0.0), CalcValue::number(-0.0));
        assert_eq!(zero, negative);
        assert!(!zero.representation_eq(&negative));
        let nan = CalcValue::number(f64::NAN);
        assert_ne!(nan, nan);
        assert!(nan.representation_eq(&nan.clone()));
        // The overflow number is qualified: an unqualified NaN of the same bits is another value.
        let bits = f64::from_bits(0x7ff8_0000_0000_0001);
        let overflow = CalcValue::excel_overflow_number(bits).expect("a NaN");
        assert!(overflow.representation_eq(&overflow.clone()));
        assert!(!overflow.representation_eq(&CalcValue::number(bits)));
        // Callables: the same handle is the same callable, an equal-looking handle is not.
        let handle: Arc<dyn OpaqueCallable> = Arc::new(TestCallable);
        let make = |handle: &Arc<dyn OpaqueCallable>| {
            CalcValue::callable(CallableValue::new(
                CallableArityShape::exact(1),
                "LAMBDA(x, x)",
                handle.clone(),
            ))
        };
        let (one, same) = (make(&handle), make(&handle));
        let other = make(&(Arc::new(TestCallable) as Arc<dyn OpaqueCallable>));
        assert!(one.same_callable(&same) && one.representation_eq(&same));
        assert!(!one.same_callable(&other) && !one.representation_eq(&other));
        assert!(
            !CalcValue::error(WorksheetErrorCode::Calc)
                .same_callable(&CalcValue::error(WorksheetErrorCode::Calc))
        );
        assert!(!one.representation_eq(&CalcValue::error(WorksheetErrorCode::Calc)));
        // Arrays: shape, exposure and every cell count.
        let cells = || vec![CalcValue::number(1.0), CalcValue::number(0.0)];
        let row = CalcArray::new(ArrayShape { rows: 1, cols: 2 }, cells()).expect("a row");
        let column = CalcArray::new(ArrayShape { rows: 2, cols: 1 }, cells()).expect("a column");
        assert!(CalcValue::array(row.clone()).representation_eq(&CalcValue::array(row.clone())));
        assert!(!CalcValue::array(row.clone()).representation_eq(&CalcValue::array(column)));
        assert!(
            !CalcValue::array(row.clone())
                .representation_eq(&CalcValue::array(row.clone().boxed()))
        );
        let negated = CalcArray::new(
            ArrayShape { rows: 1, cols: 2 },
            vec![CalcValue::number(1.0), CalcValue::number(-0.0)],
        )
        .expect("a row");
        assert_eq!(
            CalcValue::array(row.clone()),
            CalcValue::array(negated.clone())
        );
        assert!(!CalcValue::array(row).representation_eq(&CalcValue::array(negated)));
        // A picture is a value with its own qualification.
        let picture =
            |bytes: &[u8]| CalcValue::image(ImageValue::picture(ImageFormat::Png, bytes.into()));
        assert!(picture(b"a").representation_eq(&picture(b"a")));
        assert!(!picture(b"a").representation_eq(&picture(b"b")));
        assert!(!picture(b"a").representation_eq(&CalcValue::error(WorksheetErrorCode::Value)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn callable_values_are_equal_only_when_they_share_a_handle() {
        let handle: Arc<dyn OpaqueCallable> = Arc::new(TestCallable);
        let one = CallableValue::new(CallableArityShape::exact(1), "LAMBDA(x, x)", handle.clone());
        let same = CallableValue::new(CallableArityShape::exact(1), "another summary", handle);
        let other = CallableValue::new(
            CallableArityShape::exact(1),
            "LAMBDA(x, x)",
            Arc::new(TestCallable),
        );
        assert_eq!(one, same);
        assert_ne!(one, other);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn callable_arity_shape_exact_accepts_only_matching_arity() {
        let arity = CallableArityShape::exact(2);
        assert!(!arity.accepts(1));
        assert!(arity.accepts(2));
        assert!(!arity.accepts(3));
        assert!(CallableArityShape::range(1, 3).accepts(3));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn there_are_fourteen_distinct_worksheet_error_codes() {
        let all = WorksheetErrorCode::all();
        for (index, code) in all.iter().enumerate() {
            assert!(!all[..index].contains(code), "{code:?} repeats");
        }
        assert_eq!(all.len(), 14);
    }
}
