//! The dynamic-array shaping kernels ported from OxFunc (functions/ at 6fca3518):
//! dynamic_array_reshape_family.rs's prepared evaluators, sequence.rs and hstack.rs, with the
//! surface layer removed. Each takes its arguments prepared: a reference already read as the array
//! of its values. OxFunc's coercion is read through calc-func's ([`crate::coerce`]).

use crate::coerce::{self, Numeric, Stop};
use crate::value::CalcValue;
use crate::value::{ArrayShape, CalcArray, CoreRef, CoreValue, WorksheetErrorCode};

/// Why a prepared argument did not read as a number or a logical.
#[derive(Debug, Clone, PartialEq)]
pub enum CoercionError {
    /// The argument is, or reads as, this worksheet error.
    WorksheetError(WorksheetErrorCode),
    /// A kind of value the parameter does not take: #VALUE!.
    UnsupportedValueKind(&'static str),
    /// calc-func's coercion does not model Excel's reading of the value.
    NotModelled,
}

impl From<Stop> for CoercionError {
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::Error(code) => CoercionError::WorksheetError(code),
            Stop::NotModelled => CoercionError::NotModelled,
        }
    }
}

/// A prepared scalar as a number, by worksheet number coercion (a blank is 0).
pub(crate) fn coerce_prepared_to_number(value: &CalcValue) -> Result<f64, CoercionError> {
    match coerce::number(value)? {
        Numeric::Number(n) => Ok(n),
        Numeric::Decimal(decimal) => Ok(decimal.nearest()?),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DynamicArrayReshapeEvalError {
    ArityMismatch {
        expected_min: usize,
        expected_max: usize,
        actual: usize,
    },
    Preparation(CoercionError),
    InvalidSelector,
    InvalidCount,
    EmptyArrayResult,
    DimensionTooSmall,
    InvalidIgnoreMode,
    InvalidSortOrder,
    InvalidSortIndex,
    InvalidIncludeShape,
}

/// A value as one cell of an array: itself, with what it is (a LAMBDA stays one, a qualified
/// overflow stays qualified; Excel 16.0.20625, 2026-12-16: `=INDEX(FILTER(LAMBDA(x,x+1),TRUE),1)(5)`
/// is 6, `=INDEX(VSTACK(SUM,MAX),2,1)({1,5})` 5), a blank or omitted value as a blank cell, and
/// an array or a reference, which no cell holds, as #VALUE!.
fn scalar_cell(arg: &CalcValue) -> CalcValue {
    match arg.core_ref() {
        CoreRef::Reference(_) | CoreRef::Array(_) => CalcValue::error(WorksheetErrorCode::Value),
        CoreRef::Missing | CoreRef::Empty => CalcValue::empty(),
        _ => arg.clone(),
    }
}

fn materialize_array_arg(arg: &CalcValue) -> CalcArray {
    match arg.core_ref() {
        CoreRef::Array(array) => array.clone(),
        _ => CalcArray::from_scalar(scalar_cell(arg)),
    }
}

enum StackArgSource<'a> {
    Array(&'a CalcArray),
    Scalar(CalcValue),
}

impl<'a> StackArgSource<'a> {
    fn new(arg: &'a CalcValue) -> Self {
        match arg.core_ref() {
            CoreRef::Array(array) => Self::Array(array),
            _ => Self::Scalar(scalar_cell(arg)),
        }
    }

    fn shape(&self) -> ArrayShape {
        match self {
            Self::Array(array) => array.shape(),
            Self::Scalar(_) => ArrayShape { rows: 1, cols: 1 },
        }
    }

    fn get(&self, row: usize, col: usize) -> Option<&CalcValue> {
        match self {
            Self::Array(array) => array.get(row, col),
            Self::Scalar(cell) if row == 0 && col == 0 => Some(cell),
            Self::Scalar(_) => None,
        }
    }
}

/// A prepared scalar where a whole number is wanted (a count, a size, a selector, a mode): as
/// [`coerce_prepared_to_number`] reads it, a number past Excel's largest the most negative whole
/// number ([`coerce::whole_number`]).
pub(crate) fn coerce_prepared_to_whole(value: &CalcValue) -> Result<f64, CoercionError> {
    match coerce::whole_number(value)? {
        Numeric::Number(n) => Ok(n),
        Numeric::Decimal(decimal) => Ok(decimal.nearest()?),
    }
}

pub(crate) fn truncated_integer(
    arg: Option<&CalcValue>,
    default: isize,
) -> Result<isize, DynamicArrayReshapeEvalError> {
    let Some(value) = arg.filter(|value| !value.is_missing()) else {
        return Ok(default);
    };
    let raw =
        coerce_prepared_to_whole(value).map_err(DynamicArrayReshapeEvalError::Preparation)?;
    if !raw.is_finite() {
        return Err(DynamicArrayReshapeEvalError::InvalidCount);
    }
    Ok(raw as isize)
}

fn resolve_selector(index: isize, len: usize) -> Result<usize, DynamicArrayReshapeEvalError> {
    if index == 0 {
        return Err(DynamicArrayReshapeEvalError::InvalidSelector);
    }
    let resolved = if index > 0 {
        (index - 1) as usize
    } else {
        let offset = len as isize + index;
        if offset < 0 {
            return Err(DynamicArrayReshapeEvalError::InvalidSelector);
        }
        offset as usize
    };
    if resolved >= len {
        return Err(DynamicArrayReshapeEvalError::InvalidSelector);
    }
    Ok(resolved)
}

fn build_array(
    rows: usize,
    cols: usize,
    cells: Vec<CalcValue>,
) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    build_calc_array(rows, cols, cells).map(CalcValue::array)
}

/// An array these functions make has at most [`GRID_ROWS`] rows and as many columns; a larger one
/// is #NUM!, while a wider one than the sheet is still an array (Excel 16.0.20625, cfr2
/// fx-fn-82e-3 and rel-B06-10, A1:B600000 blank: `=ROWS(TOCOL(A1:B600000))`,
/// `=COLUMNS(TOROW(A1:B600000))`, `=ROWS(VSTACK(A1:A600000,A1:A600000))`,
/// `=ROWS(VSTACK(SEQUENCE(524289),SEQUENCE(524288)))` and `=ROWS(EXPAND({1},1048577,1))` are
/// #NUM!, `=COLUMNS(WRAPCOLS(SEQUENCE(32770),2))` 16385).
fn made_extent(rows: usize, cols: usize) -> Result<(), DynamicArrayReshapeEvalError> {
    if rows > GRID_ROWS || cols > GRID_ROWS {
        return Err(DynamicArrayReshapeEvalError::Preparation(CoercionError::WorksheetError(
            WorksheetErrorCode::Num,
        )));
    }
    Ok(())
}

fn build_calc_array(
    rows: usize,
    cols: usize,
    cells: Vec<CalcValue>,
) -> Result<CalcArray, DynamicArrayReshapeEvalError> {
    made_extent(rows, cols)?;
    CalcArray::new(ArrayShape { rows, cols }, cells)
        .ok_or(DynamicArrayReshapeEvalError::EmptyArrayResult)
}

/// The array's cells row by row, or column by column when `by_col`.
fn flatten_cells(array: &CalcArray, by_col: bool) -> Vec<CalcValue> {
    if !by_col {
        return array.iter_row_major().cloned().collect();
    }

    let mut cells = Vec::with_capacity(array.shape().rows * array.shape().cols);
    for col in 0..array.shape().cols {
        for row in 0..array.shape().rows {
            cells.push(array.get(row, col).expect("validated cell").clone());
        }
    }
    cells
}

/// CHOOSEROWS/CHOOSECOLS selectors, each one value or a row or column of them. Every selector given
/// as one value is read first, left to right (truncated toward zero; an error or text in any one
/// is the result); then the selectors are taken in order, each checked against the length, an
/// array of several rows and several columns #VALUE! before its cells, and any other array's cells
/// read and checked one by one as they come (Excel 16.0.20625, dc-j9k.534-.537:
/// `CHOOSEROWS(a, 126, #NAME?)` is #NAME?, `CHOOSEROWS(a, 1.9)` is row 1; cfr2 fx-fn-82e-5, B1:B5
/// and C1:D2: `=CHOOSEROWS(B1:B5,HSTACK(9,LAMBDA(x,x)))` is #VALUE!,
/// `=CHOOSEROWS(B1:B5,HSTACK(LAMBDA(x,x),"a"))` #CALC!, `=CHOOSECOLS(C1:D2,HSTACK(1,LAMBDA(x,x)),#N/A)`
/// #N/A).
fn resolve_selectors(
    selectors: &[CalcValue],
    len: usize,
) -> Result<Vec<usize>, DynamicArrayReshapeEvalError> {
    let read = |value: &CalcValue| -> Result<isize, DynamicArrayReshapeEvalError> {
        let raw = coerce_prepared_to_whole(value)
            .map_err(DynamicArrayReshapeEvalError::Preparation)?;
        if !raw.is_finite() {
            return Err(DynamicArrayReshapeEvalError::InvalidCount);
        }
        Ok(raw.trunc() as isize)
    };
    let ones: Vec<isize> = selectors
        .iter()
        .filter(|selector| selector.as_array().is_none())
        .map(read)
        .collect::<Result<_, _>>()?;
    let mut ones = ones.into_iter();
    let mut indices = Vec::with_capacity(selectors.len());
    for selector in selectors {
        match selector.as_array() {
            Some(array) if array.shape().rows > 1 && array.shape().cols > 1 => {
                return Err(DynamicArrayReshapeEvalError::InvalidSelector);
            }
            Some(array) => {
                for cell in array.iter_row_major() {
                    indices.push(resolve_selector(read(cell)?, len)?);
                }
            }
            None => indices.push(resolve_selector(ones.next().expect("read above"), len)?),
        }
    }
    Ok(indices)
}

pub fn eval_choosecols_prepared(
    args: &[CalcValue],
) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let array = materialize_array_arg(&args[0]);
    let cols = resolve_selectors(&args[1..], array.shape().cols)?;
    check_generated_shape(array.shape().rows, cols.len())?;
    let mut cells = Vec::with_capacity(array.shape().rows * cols.len());
    for row in 0..array.shape().rows {
        for col in &cols {
            cells.push(array.get(row, *col).expect("validated selector").clone());
        }
    }
    build_array(array.shape().rows, cols.len(), cells)
}

pub fn eval_chooserows_prepared(
    args: &[CalcValue],
) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let array = materialize_array_arg(&args[0]);
    let rows = resolve_selectors(&args[1..], array.shape().rows)?;
    check_generated_shape(rows.len(), array.shape().cols)?;
    let mut cells = Vec::with_capacity(rows.len() * array.shape().cols);
    for row in &rows {
        cells.extend(
            array
                .row_slice(*row)
                .expect("validated selector")
                .iter()
                .cloned(),
        );
    }
    build_array(rows.len(), array.shape().cols, cells)
}

pub(crate) fn take_span(
    len: usize,
    count: isize,
) -> Result<(usize, usize), DynamicArrayReshapeEvalError> {
    if count == 0 {
        return Err(DynamicArrayReshapeEvalError::EmptyArrayResult);
    }
    if count > 0 {
        let take = usize::min(count as usize, len);
        Ok((0, take))
    } else {
        let take = usize::min(count.unsigned_abs(), len);
        Ok((len - take, len))
    }
}

pub(crate) fn drop_span(
    len: usize,
    count: isize,
) -> Result<(usize, usize), DynamicArrayReshapeEvalError> {
    let (start, end) = if count >= 0 {
        (usize::min(count as usize, len), len)
    } else {
        (0, len.saturating_sub(count.unsigned_abs()))
    };
    if start >= end {
        return Err(DynamicArrayReshapeEvalError::EmptyArrayResult);
    }
    Ok((start, end))
}

pub fn eval_take_prepared(args: &[CalcValue]) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let array = materialize_array_arg(&args[0]);
    let row_count = truncated_integer(args.get(1), array.shape().rows as isize)?;
    let col_count = truncated_integer(args.get(2), array.shape().cols as isize)?;
    let (row_start, row_end) = take_span(array.shape().rows, row_count)?;
    let (col_start, col_end) = take_span(array.shape().cols, col_count)?;
    let rows = row_end - row_start;
    let cols = col_end - col_start;
    let mut cells = Vec::with_capacity(rows * cols);
    for row in row_start..row_end {
        for col in col_start..col_end {
            cells.push(array.get(row, col).expect("validated slice").clone());
        }
    }
    build_array(rows, cols, cells)
}

pub fn eval_drop_prepared(args: &[CalcValue]) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let array = materialize_array_arg(&args[0]);
    let row_count = truncated_integer(args.get(1), 0)?;
    let col_count = truncated_integer(args.get(2), 0)?;
    let (row_start, row_end) = drop_span(array.shape().rows, row_count)?;
    let (col_start, col_end) = drop_span(array.shape().cols, col_count)?;
    let rows = row_end - row_start;
    let cols = col_end - col_start;
    let mut cells = Vec::with_capacity(rows * cols);
    for row in row_start..row_end {
        for col in col_start..col_end {
            cells.push(array.get(row, col).expect("validated slice").clone());
        }
    }
    build_array(rows, cols, cells)
}

/// The sheet's rows, and the most rows, and the most columns, an array a function builds may
/// have (Excel 16.0.20527, dc-ztvv.26.132).
pub(crate) const GRID_ROWS: usize = 1_048_576;
/// The sheet's columns.
pub(crate) const GRID_COLS: usize = 16_384;
/// Most cells this engine builds for one generated array (matching RANDARRAY_LIMIT = 1,048,576,
/// ~24-32 MiB so wasm32 never OOMs); larger in-grid results are a typed refusal (dc-ztvv.26).
pub(crate) const GENERATED_CELL_LIMIT: usize = 1 << 20;

/// The shape of an array a function builds, checked before any cell of it is made: either side
/// past 1,048,576 is #NUM!. A side past the sheet's 16,384 columns is no fault: inside a formula
/// the array is read as any other, and only a cell spilling it refuses it (calc-engine's spill).
/// Excel 16.0.20625 (cfr2 rel-B06-10): `=COLUMNS(EXPAND({1},1,16385))`,
/// `=COLUMNS(WRAPCOLS(SEQUENCE(32770),2))` and `=COLUMNS(CHOOSECOLS(A1:B2,SEQUENCE(1,16385,1,0)))`
/// are 16385, while `=ROWS(EXPAND({1},1048577,1))` and
/// `=ROWS(VSTACK(SEQUENCE(524289),SEQUENCE(524288)))` are #NUM! (and `EXPAND(1,1,1E+9)`,
/// dc-ztvv.26.132). An array of more cells than [`GENERATED_CELL_LIMIT`] this engine does not
/// build: a typed refusal.
pub(crate) fn check_generated_shape(rows: usize, cols: usize) -> Result<(), DynamicArrayReshapeEvalError> {
    if rows > GRID_ROWS || cols > GRID_ROWS {
        return Err(DynamicArrayReshapeEvalError::Preparation(CoercionError::WorksheetError(
            WorksheetErrorCode::Num,
        )));
    }
    if rows.saturating_mul(cols) > GENERATED_CELL_LIMIT {
        return Err(DynamicArrayReshapeEvalError::Preparation(CoercionError::NotModelled));
    }
    Ok(())
}

/// EXPAND's target dimension: truncated; below 1 or from 2^31 is #VALUE!. A count above 1,048,576 is #NUM!,
/// but only after both dimensions are valid and not smaller than the array (Excel 16.0.20625, dc-j9k.674/689).
fn expand_dimension(raw: f64) -> Result<usize, DynamicArrayReshapeEvalError> {
    if !raw.is_finite() || raw.trunc() < 1.0 || raw >= 2_147_483_648.0 {
        return Err(DynamicArrayReshapeEvalError::InvalidCount);
    }
    Ok(raw.trunc() as usize)
}

/// EXPAND(array, rows, [columns], [pad_with]). A dimension left out, rows as well as columns, is
/// the array's own (Excel 16.0.20625, sweep280 expand-omit: `=EXPAND({1;2},,2,0)` spills 1, 0 over
/// 2, 0, `=EXPAND({1,2},2,,0)` 1, 2 over 0, 0, `=EXPAND({1,2},,,0)` is {1,2} and
/// `=EXPAND(A1:A3,,VSTACK(E1,1))` #VALUE! over A1:A3's first cell). The pad is read after the
/// dimensions ([`expand_extent`]).
pub fn eval_expand_prepared(args: &[CalcValue]) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let array = materialize_array_arg(&args[0]);
    let (target_rows, target_cols) = expand_extent(array_shape(&args[0]), &args[1..])?;
    let pad_cell = if let Some(arg) = args.get(3) {
        if matches!(arg.core_ref(), CoreRef::Array(_)) {
            return Err(DynamicArrayReshapeEvalError::Preparation(
                CoercionError::UnsupportedValueKind("scalar_pad"),
            ));
        }
        // A comma with nothing after it pads with the omitted argument, as in TEXTSPLIT.
        if arg.is_missing() { CalcValue::missing() } else { scalar_cell(arg) }
    } else {
        CalcValue::error(WorksheetErrorCode::NA)
    };
    let mut cells = Vec::with_capacity(target_rows * target_cols);
    for row in 0..target_rows {
        for col in 0..target_cols {
            let cell = array
                .get(row, col)
                .cloned()
                .unwrap_or_else(|| pad_cell.clone());
            cells.push(cell);
        }
    }
    build_array(target_rows, target_cols, cells)
}

fn array_shape(value: &CalcValue) -> ArrayShape {
    value.as_array().map_or(ArrayShape { rows: 1, cols: 1 }, CalcArray::shape)
}

/// EXPAND's rows and columns for an array of `shape`, read from `dimensions` and checked before a
/// range given as the array, or the pad, is read at all: an error in a
/// dimension, a dimension too small or too large is the result whatever the pad is (Excel
/// 16.0.20625, cfr2 B15-arrays: `=EXPAND({1},#N/A,2,(A1,B1))` and `=EXPAND({1},#N/A,2,B1:B2)` are
/// #N/A, while `=EXPAND({1,2},1,2,{3,4})` is #VALUE! from its array pad).
pub fn expand_extent(
    shape: ArrayShape,
    dimensions: &[CalcValue],
) -> Result<(usize, usize), DynamicArrayReshapeEvalError> {
    let given = |index: usize| {
        dimensions.get(index)
            .filter(|value| !value.is_missing())
            .map(coerce_prepared_to_whole)
            .transpose()
            .map_err(DynamicArrayReshapeEvalError::Preparation)
    };
    let (rows, cols) = (given(0)?, given(1)?);
    let target_rows = rows.map(expand_dimension).transpose()?.unwrap_or(shape.rows);
    let target_cols = cols.map(expand_dimension).transpose()?.unwrap_or(shape.cols);
    if target_rows < shape.rows || target_cols < shape.cols {
        return Err(DynamicArrayReshapeEvalError::DimensionTooSmall);
    }
    check_generated_shape(target_rows, target_cols)?;
    Ok((target_rows, target_cols))
}

fn should_ignore_cell(cell: &CalcValue, ignore_mode: usize) -> bool {
    match ignore_mode {
        0 => false,
        // What EXPAND pads with when the comma has nothing after it is no blank cell (engine case ms-delimgrid-grow).
        1 => matches!(cell.core_ref(), CoreRef::Empty),
        2 => matches!(cell.core_ref(), CoreRef::Error(_)),
        3 => matches!(cell.core_ref(), CoreRef::Empty | CoreRef::Error(_)),
        _ => false,
    }
}

/// TOCOL and TOROW. A blank cell stays blank, as every array of cells keeps it (Excel 16.0.20625,
/// 2026-12-17, over 1, a blank, "x", 2: `=TOCOL(A1:A4)&"|"` is 1|, |, x|, 2|, `=AVERAGE(TOCOL(A1:A4))`
/// 1.5, `=COUNT(TOCOL(A1:A4))` 2 and `=ISBLANK(TOCOL(A2))` TRUE); a cell shows it as 0.
fn eval_flatten_prepared(
    args: &[CalcValue],
    column: bool,
) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let array = materialize_array_arg(&args[0]);
    let ignore_mode = truncated_integer(args.get(1), 0)?;
    let by_col = args
        .get(2)
        .map(coerce::logical)
        .transpose()
        .map_err(|stop| DynamicArrayReshapeEvalError::Preparation(stop.into()))?
        .unwrap_or(false);
    // Excel coerces both optional arguments in order before validating the ignore mode.
    if !(0..=3).contains(&ignore_mode) {
        return Err(DynamicArrayReshapeEvalError::InvalidIgnoreMode);
    }
    let cells: Vec<CalcValue> = flatten_cells(&array, by_col)
        .into_iter()
        .filter(|cell| !should_ignore_cell(cell, ignore_mode as usize))
        .collect();
    if column {
        build_array(cells.len(), 1, cells)
    } else {
        build_array(1, cells.len(), cells)
    }
}

pub fn eval_tocol_prepared(args: &[CalcValue]) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    eval_flatten_prepared(args, true)
}

pub fn eval_torow_prepared(args: &[CalcValue]) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    eval_flatten_prepared(args, false)
}

pub fn eval_vstack_prepared(args: &[CalcValue]) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let sources: Vec<StackArgSource<'_>> = args.iter().map(StackArgSource::new).collect();
    let rows: usize = sources.iter().map(|source| source.shape().rows).sum();
    let cols = sources
        .iter()
        .map(|source| source.shape().cols)
        .max()
        .unwrap_or(1);
    check_generated_shape(rows, cols)?;
    let cells = sources.iter().flat_map(|source| {
        (0..source.shape().rows).flat_map(move |row| {
            (0..cols).map(move |col| {
                source
                    .get(row, col)
                    .cloned()
                    .unwrap_or(CalcValue::error(WorksheetErrorCode::NA))
            })
        })
    });
    build_array(rows, cols, cells.collect())
}

/// Excel (measured): the count is truncated toward zero and must lie in 1..=2147483647, else #NUM!.
/// An error value in the vector argument wins over everything; a blank or two-dimensional vector
/// is #VALUE! even before the count is range-checked; a count that is itself an error or text is
/// reported before the vector's shape.
fn wrap_count_checked(count: f64) -> Result<usize, DynamicArrayReshapeEvalError> {
    let truncated = count.trunc();
    if !(1.0..=f64::from(i32::MAX)).contains(&truncated) {
        return Err(DynamicArrayReshapeEvalError::Preparation(
            CoercionError::WorksheetError(WorksheetErrorCode::Num),
        ));
    }
    Ok(truncated as usize)
}

fn wrap_vector(value: &CalcValue) -> Result<CalcArray, DynamicArrayReshapeEvalError> {
    let source = materialize_array_arg(value);
    if matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing)
        || (source.shape().rows > 1 && source.shape().cols > 1)
    {
        return Err(DynamicArrayReshapeEvalError::Preparation(
            CoercionError::UnsupportedValueKind("wrap vector"),
        ));
    }
    Ok(source)
}

/// The shared front of WRAPROWS and WRAPCOLS: an error vector is the result and a blank one
/// #VALUE!, both before the count; then the count's own error; then a vector of two dimensions
/// #VALUE!, a single value being one cell; then the count's range (the catalogue's `run_wrap`
/// gives the rule).
fn wrap_prepare(args: &[CalcValue]) -> Result<Result<(CalcArray, usize), CalcValue>, DynamicArrayReshapeEvalError> {
    if args[0].callable_value().is_none() {
        match args[0].core_ref() {
            CoreRef::Error(_) => return Ok(Err(args[0].clone())),
            CoreRef::Empty | CoreRef::Missing => {
                return Err(DynamicArrayReshapeEvalError::Preparation(
                    CoercionError::UnsupportedValueKind("wrap vector"),
                ));
            }
            _ => {}
        }
    }
    let count =
        coerce_prepared_to_whole(&args[1]).map_err(DynamicArrayReshapeEvalError::Preparation)?;
    let source = wrap_vector(&args[0])?;
    Ok(Ok((source, wrap_count_checked(count)?)))
}

pub fn eval_wraprows_prepared(
    args: &[CalcValue],
) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let (source, wrap_count) = match wrap_prepare(args)? {
        Ok(prepared) => prepared,
        Err(scalar) => return Ok(scalar),
    };
    let pad_cell = args
        .get(2)
        .filter(|pad| !pad.is_missing())
        .map(scalar_cell)
        .unwrap_or(CalcValue::error(WorksheetErrorCode::NA));
    let flat = flatten_cells(&source, false);
    // A maximum width does not pad a vector that already fits in a single row.
    let cols = wrap_count.min(flat.len());
    let rows = flat.len().div_ceil(cols);
    check_generated_shape(rows, cols)?;
    let mut cells = Vec::with_capacity(rows * cols);
    let mut iter = flat.into_iter();
    for _row in 0..rows {
        for _col in 0..cols {
            cells.push(iter.next().unwrap_or_else(|| pad_cell.clone()));
        }
    }
    build_array(rows, cols, cells)
}

pub fn eval_wrapcols_prepared(
    args: &[CalcValue],
) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let (source, wrap_count) = match wrap_prepare(args)? {
        Ok(prepared) => prepared,
        Err(scalar) => return Ok(scalar),
    };
    let pad_cell = args
        .get(2)
        .filter(|pad| !pad.is_missing())
        .map(scalar_cell)
        .unwrap_or(CalcValue::error(WorksheetErrorCode::NA));
    let flat = flatten_cells(&source, false);
    let rows = wrap_count.min(flat.len());
    let cols = flat.len().div_ceil(rows);
    check_generated_shape(rows, cols)?;
    let mut grid = vec![pad_cell.clone(); rows * cols];
    for (index, cell) in flat.into_iter().enumerate() {
        let row = index % rows;
        let col = index / rows;
        grid[row * cols + col] = cell;
    }
    build_array(rows, cols, grid)
}

/// FILTER's include mask: one column as tall as the array keeps rows, one row as wide keeps
/// columns, any other shape is #VALUE!. Each cell is read as a logical, as IF reads its condition:
/// a number by its sign, text TRUE or FALSE as spelled (other text #VALUE!), a blank FALSE, an
/// error the result (Excel 16.0.20625, 2026-12-16: `{1;"TRUE";0;0}` keeps the first two rows,
/// `{1;"1";0;0}` and `{1;"";0;0}` are #VALUE!, `{1,#N/A}` over two columns #N/A).
fn build_filter_mask(
    include: &CalcArray,
    target_shape: ArrayShape,
) -> Result<(bool, Vec<bool>), DynamicArrayReshapeEvalError> {
    let shape = include.shape();
    let by_columns = if shape.cols == 1 && shape.rows == target_shape.rows {
        false
    } else if shape.rows == 1 && shape.cols == target_shape.cols {
        true
    } else {
        return Err(DynamicArrayReshapeEvalError::InvalidIncludeShape);
    };
    // A LAMBDA there is read as its worksheet face, #CALC! (Excel 16.0.20625, 2026-12-16:
    // `=FILTER({1;2;3},LAMBDA(x,x))`, `=FILTER({1;2},VSTACK(TRUE,LAMBDA(x,x)))` and
    // `=FILTER({1;2},VSTACK(1,LAMBDA(x,x)))` are #CALC!).
    let mask = include
        .iter_row_major()
        .map(|cell| match coerce::logical(cell) {
            _ if cell.callable_value().is_some() => Err(DynamicArrayReshapeEvalError::Preparation(
                CoercionError::WorksheetError(WorksheetErrorCode::Calc),
            )),
            Ok(keep) => Ok(keep),
            Err(Stop::Error(code)) => Err(DynamicArrayReshapeEvalError::Preparation(
                CoercionError::WorksheetError(code),
            )),
            Err(_) => Err(DynamicArrayReshapeEvalError::InvalidIncludeShape),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((by_columns, mask))
}

/// The rows and the columns that `include` keeps of an array of `shape`, `None` when it keeps none.
pub fn filter_kept(
    shape: ArrayShape,
    include: &CalcValue,
    observe_mask: impl FnOnce(bool, &[bool]),
) -> Result<Option<(Vec<usize>, Vec<usize>)>, DynamicArrayReshapeEvalError> {
    let (filter_cols, mask) = build_filter_mask(&materialize_array_arg(include), shape)?;
    observe_mask(filter_cols, &mask);
    let (rows, cols): (Vec<usize>, Vec<usize>) = if filter_cols {
        ((0..shape.rows).collect(), (0..shape.cols).filter(|&c| mask[c]).collect())
    } else {
        ((0..shape.rows).filter(|&r| mask[r]).collect(), (0..shape.cols).collect())
    };
    Ok((!rows.is_empty() && !cols.is_empty()).then_some((rows, cols)))
}

/// An array these functions make of `cells`, row by row ([`made_extent`]).
pub fn made_array(
    rows: usize,
    cols: usize,
    cells: Vec<CalcValue>,
) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    build_calc_array(rows, cols, cells).map(CalcValue::array)
}

pub fn map_dynamic_array_reshape_error_to_ws(
    error: &DynamicArrayReshapeEvalError,
) -> WorksheetErrorCode {
    match error {
        DynamicArrayReshapeEvalError::ArityMismatch { .. }
        | DynamicArrayReshapeEvalError::InvalidSelector
        | DynamicArrayReshapeEvalError::InvalidCount
        | DynamicArrayReshapeEvalError::InvalidIgnoreMode
        | DynamicArrayReshapeEvalError::InvalidSortOrder
        | DynamicArrayReshapeEvalError::InvalidSortIndex
        | DynamicArrayReshapeEvalError::InvalidIncludeShape
        | DynamicArrayReshapeEvalError::Preparation(CoercionError::UnsupportedValueKind(_))
        | DynamicArrayReshapeEvalError::Preparation(CoercionError::NotModelled) => {
            WorksheetErrorCode::Value
        }
        DynamicArrayReshapeEvalError::Preparation(CoercionError::WorksheetError(code)) => *code,
        DynamicArrayReshapeEvalError::EmptyArrayResult => WorksheetErrorCode::Calc,
        DynamicArrayReshapeEvalError::DimensionTooSmall => WorksheetErrorCode::Value,
    }
}

/// SEQUENCE (sequence.rs): `rows` by `columns` numbers from `start` by `step`, row by row. A
/// dimension which floors to 0 is #CALC!; a negative one is #VALUE!; an omitted argument takes
/// its default and a blank cell reads as zero.
#[derive(Debug)]
pub(crate) struct SequenceWork {
    rows: usize,
    cols: usize,
    step: f64,
    count: usize,
    cells: Vec<CalcValue>,
    next: f64,
}

impl SequenceWork {
    pub(crate) fn new(args: &[CalcValue]) -> Result<Self, DynamicArrayReshapeEvalError> {
        type Read = fn(&CalcValue) -> Result<f64, CoercionError>;
        fn scalar(arg: Option<&CalcValue>, read: Read) -> Result<f64, DynamicArrayReshapeEvalError> {
            match arg {
                None => Ok(1.0),
                Some(value) if value.is_missing() => Ok(1.0),
                Some(value) => read(value).map_err(DynamicArrayReshapeEvalError::Preparation),
            }
        }
        // The start and the step are numbers, a number past Excel's largest kept as it is
        // stored: the first cell holds the start as given, a later cell whose sum is no number
        // #NUM! (Excel 16.0.20625, sweep280 over-int3: `=SEQUENCE(2,1,E2)` gives that number over
        // #NUM!, `=SEQUENCE(2,1,1,E2)` 1 over #NUM!).
        fn as_stored(value: &CalcValue) -> Result<f64, CoercionError> {
            match value.as_number() {
                Some(n) if value.is_excel_overflow() => Ok(n),
                _ => coerce_prepared_to_number(value),
            }
        }

        // Excel coerces each argument in order, then checks the dimensions.
        let raw_rows = scalar(args.first(), coerce_prepared_to_whole)?;
        let raw_cols = scalar(args.get(1), coerce_prepared_to_whole)?;
        let start = scalar(args.get(2), as_stored)?;
        let step = scalar(args.get(3), as_stored)?;
        if !raw_rows.is_finite() || !raw_cols.is_finite() {
            return Err(DynamicArrayReshapeEvalError::InvalidCount);
        }
        // Excel checks each floored dimension against the sheet's rows before the empty case; a
        // negative dimension within 2^-23 + 2^-34 (0xbe80020000000000) of zero floors to zero (#CALC!).
        let floor_rows = super::text_kernels::date_integer_floor(raw_rows);
        let floor_cols = super::text_kernels::date_integer_floor(raw_cols);
        if floor_rows < 0.0 || floor_cols < 0.0 {
            return Err(DynamicArrayReshapeEvalError::InvalidCount);
        }
        if floor_rows > GRID_ROWS as f64 || floor_cols > GRID_ROWS as f64 {
            return Err(DynamicArrayReshapeEvalError::InvalidCount);
        }
        let rows = floor_rows as usize;
        let cols = floor_cols as usize;
        if rows == 0 || cols == 0 {
            return Err(DynamicArrayReshapeEvalError::EmptyArrayResult);
        }
        check_generated_shape(rows, cols)?;
        let count = rows * cols;
        Ok(Self {
            rows,
            cols,
            step,
            count,
            cells: Vec::new(),
            next: start,
        })
    }

    pub(crate) fn completed_elements(&self) -> usize {
        self.cells.len()
    }

    pub(crate) fn advance(
        &mut self,
        elements: usize,
    ) -> Option<Result<CalcValue, DynamicArrayReshapeEvalError>> {
        let end = self.cells.len().saturating_add(elements).min(self.count);
        for _ in self.cells.len()..end {
            // Each cell is the previous cell plus the step, the worksheet `+`'s x87 sum rounded
            // to 64 bits and then stored as binary64, subnormals included (Excel 16.0.20625,
            // B05-arrays: `=SEQUENCE(2,1,1+2^-52,2^-53-2^-64)` is 1+2^-52 over 1+2^-51, where one
            // binary64 rounding gives 1+2^-52 twice). A cell whose result overflows is #NUM!, and
            // the array keeps the earlier finite results.
            let value = match (self.cells.is_empty(), CalcValue::excel_overflow_number(self.next)) {
                _ if self.next.is_finite() => CalcValue::number(self.next),
                (true, Some(start)) => start,
                _ => CalcValue::error(WorksheetErrorCode::Num),
            };
            self.cells.push(value);
            // Excel adjusts each addition as a final sum (dc-j9k.772): a result 50 binades or more
            // below the running value is zero, and the next cell continues from it.
            let sum = super::excel_numeric::excel_x87_add(self.next, self.step);
            self.next = if sum.is_finite() { crate::adjust_final_sum(self.next, sum) } else { sum };
        }
        (end == self.count)
            .then(|| build_array(self.rows, self.cols, std::mem::take(&mut self.cells)))
    }
}

/// HSTACK (hstack.rs): the arguments side by side, each padded with #N/A below to the tallest.
pub fn eval_hstack_prepared(args: &[CalcValue]) -> Result<CalcValue, DynamicArrayReshapeEvalError> {
    let sources: Vec<StackArgSource<'_>> = args.iter().map(StackArgSource::new).collect();
    let rows = sources
        .iter()
        .map(|source| source.shape().rows)
        .max()
        .unwrap_or(1);
    let cols: usize = sources.iter().map(|source| source.shape().cols).sum();
    check_generated_shape(rows, cols)?;
    let mut cells = Vec::with_capacity(rows * cols);
    for row in 0..rows {
        for source in &sources {
            for col in 0..source.shape().cols {
                cells.push(
                    source
                        .get(row, col)
                        .cloned()
                        .unwrap_or(CalcValue::error(WorksheetErrorCode::NA)),
                );
            }
        }
    }
    build_array(rows, cols, cells)
}

#[cfg(test)]
mod shape_tests {
    use super::{CoercionError, DynamicArrayReshapeEvalError as E, check_generated_shape};
    use crate::value::WorksheetErrorCode;

    /// An array a function builds may be wider than the sheet, and no side may pass 1,048,576
    /// (Excel 16.0.20625, cfr2 rel-B06-10: `=COLUMNS(EXPAND({1},1,16385))` 16385,
    /// `=ROWS(VSTACK(SEQUENCE(524289),SEQUENCE(524288)))` #NUM!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_built_array_may_be_wider_than_the_sheet_and_no_taller() {
        let num = Err(E::Preparation(CoercionError::WorksheetError(WorksheetErrorCode::Num)));
        assert_eq!(check_generated_shape(1, 16_385), Ok(()));
        assert_eq!(check_generated_shape(1_048_576, 1), Ok(()));
        assert_eq!(check_generated_shape(1_048_577, 1), num);
        assert_eq!(check_generated_shape(1, 1_048_577), num);
        assert_eq!(check_generated_shape(1_048_576, 2), Err(E::Preparation(CoercionError::NotModelled)));
    }
}

#[cfg(test)]
mod sequence_tests {
    use super::SequenceWork;
    use crate::value::CalcValue;

    /// Excel 16.0.20625 (B05-arrays): `=SEQUENCE(2,1,1+2^-52,2^-53-2^-64)` spills
    /// 1.0000000000000002 over 1.0000000000000004: the step is added as the worksheet `+` adds,
    /// rounded to 64 bits before the binary64 store.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sequence_steps_by_the_worksheet_sum() {
        let start = 1.0 + 2f64.powi(-52);
        let step = 2f64.powi(-53) - 2f64.powi(-64);
        let args = [
            CalcValue::number(2.0),
            CalcValue::number(1.0),
            CalcValue::number(start),
            CalcValue::number(step),
        ];
        let mut work = SequenceWork::new(&args).expect("a 2 by 1 sequence");
        let value = work.advance(2).expect("finished").expect("an array");
        let cells: Vec<f64> = value
            .as_array()
            .expect("an array")
            .iter_row_major()
            .map(|cell| cell.as_number().expect("a number"))
            .collect();
        assert_eq!(cells, [start, 1.0 + 2f64.powi(-51)]);
    }
}

#[cfg(test)]
mod extent_tests {
    use super::*;

    /// Excel 16.0.20625 (cfr2 fx-fn-82e-3, rel-B06-10): a made array of 1,048,577 rows or columns
    /// is #NUM! (`=ROWS(VSTACK(SEQUENCE(524289),SEQUENCE(524288)))`, `=COLUMNS(TOROW(A1:B600000))`),
    /// one of 16,385 columns is an array (`=COLUMNS(WRAPCOLS(SEQUENCE(32770),2))` 16385).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_made_array_has_at_most_a_sheets_rows_each_way() {
        let num = Err(DynamicArrayReshapeEvalError::Preparation(CoercionError::WorksheetError(
            WorksheetErrorCode::Num,
        )));
        assert_eq!(made_extent(GRID_ROWS + 1, 1), num);
        assert_eq!(made_extent(1, GRID_ROWS + 1), num);
        assert_eq!(made_extent(GRID_ROWS, 1), Ok(()));
        assert_eq!(made_extent(2, GRID_COLS + 1), Ok(()));
    }
}
