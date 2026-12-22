//! The LAMBDA helper family fragment ported from OxFunc (functions/callable_helpers.rs at
//! 6fca3518): MAP, REDUCE, SCAN, BYROW, BYCOL and MAKEARRAY. Each calls the LAMBDA it is given
//! through the services' [`CallableInvoker`] (calc-fml's evaluator); a call without one is refused
//! as not modelled, and a LAMBDA call that stops with a fault stops the helper, whose caller
//! reports that fault.
//!
//! The items are taken in row-major order. Excel hands the LAMBDA references into a reference
//! argument of one area, not values (Excel 16.0.20527 env 145016f4397d, 2026-11-16, Touchstone
//! sheet cases): MAP, REDUCE and SCAN pass each cell as a one-cell reference
//! (`=MAP(B1:B2,LAMBDA(x,ISREF(x)))` is {TRUE;TRUE}, `=SCAN(0,B1:B3,LAMBDA(a,v,ROW(v)))` {1;2;3},
//! and `=REDUCE(0,D1:D5,LAMBDA(a,v,MAX(a,v)))` over text cells 0, since MAX skips text it reads
//! through a reference), BYROW and BYCOL each row or column as a reference
//! (`=BYCOL(B1:C3,LAMBDA(c,ROW(c)))` is #CALC!, ROW giving an array); an array argument passes
//! its elements as values (`=MAP({1,2},LAMBDA(x,ISREF(x)))` is {FALSE,FALSE}). A LAMBDA result
//! that is a one-cell reference is published as the cell's value (`=MAP(C1:C3,LAMBDA(x,x))`);
//! REDUCE's accumulator and result keep a reference the LAMBDA gives
//! (`=ISREF(REDUCE(0,B1:B3,LAMBDA(a,v,v)))` is TRUE); a larger reference is an array result.
//! REDUCE's and SCAN's initial value is passed as given (`=SCAN(B1,B1:B3,LAMBDA(a,v,ISREF(a)))`
//! is {TRUE;FALSE;FALSE}); an omitted one starts the calls at the second item and the
//! accumulator at the first: REDUCE passes that item as it is, a reference into a range
//! (`=REDUCE(,B1:B2,LAMBDA(a,v,ISREF(a)))` is TRUE), SCAN its value, which it shows first
//! (`=SCAN(,B1:B3,LAMBDA(a,v,ISREF(a)))` is {1;FALSE;FALSE}); `=REDUCE(,B1:B5,LAMBDA(a,v,a*v))`
//! is the product of B1:B5 and `=SCAN(,{5,6},LAMBDA(a,v,a+v))` {5,11}. MAP lines its arrays up by row and column: the
//! result is as tall as the tallest and as wide as the widest, and a position some array lacks
//! is #N/A without a call (`=MAP(B1:B3,C1:C2,LAMBDA(x,y,IFERROR(y,"pad")))` ends in #N/A).
//!
//! OxFunc's other rules are kept.
//! The last argument must be a LAMBDA: any other value, an error included, is #VALUE! (Excel
//! 16.0.20430, 2026-10-25, dc-6au: `=BYCOL(1,#REF!)`, `=MAP(1,1,#REF!)`, `=MAKEARRAY(1,1,#REF!)`,
//! `=REDUCE(1,1,#REF!)` and `=BYCOL(1,#DIV/0!)` are #VALUE!, where OxFunc gave the error), and a
//! LAMBDA that does not take the number of arguments the helper passes is #VALUE!. An error among
//! the other arguments is the result (`=BYCOL(#REF!,LAMBDA(x,x))` is #REF!), and an array left out
//! is #VALUE! (Excel 16.0.20625, sweep280 lookup r12 A14: `=BYCOL(,LAMBDA(c,1))`, `=BYROW(,SUM)`,
//! `=MAP(,LAMBDA(x,ISOMITTED(x)))`, `=REDUCE(0,,LAMBDA(a,v,ISOMITTED(v)))` and `=SCAN(0,,..)`).
//! REDUCE and SCAN read their array first: its error is the result before the LAMBDA is checked
//! (`=REDUCE(0,#REF!,99)` and `=SCAN(0,#REF!,LAMBDA(a,v,1))` are #REF!), while the initial value
//! is passed as it is (`=REDUCE(#DIV/0!,{1,2},LAMBDA(a,v,1))` is 1, `..,99)` #VALUE!). MAP, SCAN, BYROW,
//! BYCOL and MAKEARRAY admit a one-cell result array and give #CALC! for larger ones.
//! REDUCE's accumulator may be an array. MAKEARRAY's dimensions are
//! positive integers, anything else #VALUE!.

use super::kit::{fail, grid, scalar_error};
use crate::call::{CallAbandoned, EvalServices, FunctionFault, KernelTask};
use crate::catalogue::FunctionId;
use crate::kernel::{Site, Step};
use crate::ported::dynamic_array_reshape_family::coerce_prepared_to_whole;
use crate::value::{
    ArrayShape, CalcArray, CalcValue, CellKey, CoreRef, GridArea, ReferenceLike, WorksheetErrorCode,
};

type W = WorksheetErrorCode;

use calc_catalogue::ported::lambda_helpers::{CODE, ENTRIES as DECLARATIONS};

/// Argument `index` as the helper reads it: a reference to one cell as the cell's value, a larger
/// reference as the array of its values, anything else as it is.
fn prepared(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    if !matches!(a[index].core_ref(), CoreRef::Reference(_)) {
        return Ok(a[index].clone());
    }
    let g = grid(site, a, index, sv)?;
    if g.rows == 1 && g.cols == 1 {
        return Ok(g.cells.into_iter().next().unwrap_or_else(CalcValue::empty));
    }
    CalcArray::new(
        ArrayShape {
            rows: g.rows,
            cols: g.cols,
        },
        g.cells,
    )
    .map(CalcValue::array)
    .ok_or_else(|| site.not_modelled(Some(index)))
}

/// An array argument: left out it is #VALUE!, an error given as one value is the result.
fn source_given(value: &CalcValue) -> Step<()> {
    if value.is_missing() {
        return fail(W::Value);
    }
    scalar_error(value)
}

/// The one area of a reference argument, when it is one.
fn one_area(value: &CalcValue) -> Option<GridArea> {
    match value.core_ref() {
        CoreRef::Reference(reference) => match reference.areas() {
            [area] => Some(*area),
            _ => None,
        },
        _ => None,
    }
}

fn reference_to(area: GridArea) -> CalcValue {
    CalcValue::reference(ReferenceLike::area(area))
}

/// The cell at (`r`, `c`) of `area` (0-based) as a one-cell reference.
fn cell_of(area: GridArea, r: usize, c: usize) -> CalcValue {
    let first = area.first();
    let cell = CellKey::new(area.sheet(), first.row() + r as u32, first.column() + c as u32)
        .expect("a cell inside the area");
    reference_to(GridArea::cell(cell))
}

/// The shape and the row-major items of a source as the LAMBDA receives them: a reference of one
/// area as one-cell references, an array as its elements, anything else as itself (1 by 1).
fn source_items(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<(ArrayShape, Vec<CalcValue>)> {
    if let Some(area) = one_area(&a[index]) {
        let (rows, cols) = (area.row_count() as usize, area.column_count() as usize);
        let cells = (0..rows * cols).map(|k| cell_of(area, k / cols, k % cols)).collect();
        return Ok((ArrayShape { rows, cols }, cells));
    }
    let value = prepared(site, a, index, sv)?;
    let list = items(&value);
    let shape = match value.as_array() {
        Some(array) if value.callable_value().is_none() => array.shape(),
        _ => ArrayShape {
            rows: 1,
            cols: list.len().max(1),
        },
    };
    Ok((shape, list))
}

/// A LAMBDA's result read as Excel publishes it in a helper's cell: a one-cell reference as the
/// cell's value.
fn read_one_cell(id: FunctionId, value: CalcValue, sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    match one_area(&value) {
        Some(area) if area.cell_count() == 1 => {
            let site = Site::new(id, sv);
            match grid(&site, std::slice::from_ref(&value), 0, sv) {
                Ok(g) => Ok(g.cells.into_iter().next().unwrap_or_else(CalcValue::empty)),
                Err(crate::kernel::Exit::Error(code)) => Ok(CalcValue::error(code)),
                Err(crate::kernel::Exit::Fault(fault)) => Err(fault),
            }
        }
        _ => Ok(value),
    }
}

/// The LAMBDA at argument `index`: any other value, an error included, is #VALUE!, and so is a
/// LAMBDA or function that does not take `count` arguments, a function's repeating groups asked
/// as its entry asks them (Excel 16.0.20625, sweep280 lookup r13 T-ifs: `=MAP({TRUE},{1},{FALSE},IFS)`
/// and `=MAP({TRUE;FALSE},{1;2},{TRUE;TRUE},IFS)` are one #VALUE!, `=MAP({1},{1},SWITCH)` too, while
/// `=MAP(A1:A3,A1:A3,A1:A3,SUMIFS)` spills and `=MAP({1},{2},{3},SWITCH)` is #N/A).
fn lambda<'v>(a: &'v [CalcValue], index: usize, count: usize) -> Step<&'v CalcValue> {
    let value = &a[index];
    let entry_takes = |name: &str| {
        crate::catalogue::catalogue()
            .resolve_surface(crate::Notation::Call, name)
            .map_or(true, |target| target.argument_groups().is_none() || target.accepts(count))
    };
    match value.callable_value() {
        Some(callable) if callable.arity().accepts(count) && entry_takes(callable.summary()) => Ok(value),
        _ => fail(W::Value),
    }
}

/// An item of an array as the LAMBDA receives it. A reference an array of references holds (OFFSET
/// or INDIRECT lifted over an array) is passed as the reference (dc-b1l, Excel 16.0.20527 through
/// Touchstone, 2026-11-16: `=REDUCE(0,OFFSET(A1,{0;1;2},0,2),LAMBDA(a,v,a+v))` spills 6|9 over 1..6
/// in A1:A6, `=MAP(OFFSET(A1,{0;1;2},0),LAMBDA(v,v))` spills 1|2|3 and over two-cell references is
/// #CALC!).
fn item(cell: &CalcValue) -> CalcValue {
    if cell.callable_value().is_some() {
        return cell.clone();
    }
    match cell.core_ref() {
        CoreRef::Empty | CoreRef::Missing => CalcValue::empty(),
        CoreRef::Array(_) => CalcValue::error(W::Value),
        _ => cell.clone(),
    }
}

/// A call's value as one cell of the helper's result, or `None` when it is an array.
fn cell(value: CalcValue) -> Option<CalcValue> {
    let value = match value.core_ref() {
        CoreRef::Array(array)
            if value.callable_value().is_none()
                && array.shape() == (ArrayShape { rows: 1, cols: 1 }) =>
        {
            array.get(0, 0).expect("one cell").clone()
        }
        _ => value,
    };
    if value.callable_value().is_some() {
        return Some(value);
    }
    match value.core_ref() {
        CoreRef::Array(_) | CoreRef::Reference(_) => None,
        CoreRef::Missing => Some(CalcValue::empty()),
        _ => Some(value),
    }
}

/// The items of a prepared value, row-major: an array's cells, or the value itself.
fn items(value: &CalcValue) -> Vec<CalcValue> {
    match value.as_array() {
        Some(array) if value.callable_value().is_none() => {
            array.iter_row_major().map(item).collect()
        }
        _ => vec![value.clone()],
    }
}

fn array(shape: ArrayShape, cells: Vec<CalcValue>) -> CalcValue {
    CalcValue::array(CalcArray::new(shape, cells).expect("one cell per item of the shape"))
}

fn map_task(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<Box<dyn KernelTask>> {
    // Fn2 roots031/034: a direct first-source error precedes even a valid LAMBDA.
    // Root035 keeps invalid-LAMBDA validation ahead of a later scalar source error.
    source_given(&a[0])?;
    let inputs = a.len() - 1;
    let mut sources = Vec::with_capacity(inputs);
    for index in 0..inputs {
        sources.push(source_items(site, a, index, sv)?);
    }
    let f = lambda(a, inputs, inputs)?;
    // Fn5 helper015: later whole-argument errors are invalid MAP sources.
    // Held errors and errors inside arrays still reach the LAMBDA (016/017).
    // A later source must be an array or a reference: a direct scalar is #VALUE! as well, though
    // the first may be one (Excel 16.0.20527, 2026-11-16: `=MAP(B1:B3,5,LAMBDA(x,y,x+y))`,
    // `=MAP(B1:B3,"x",...)` and `=MAP(5,6,...)` are #VALUE!, `=MAP(5,B1:B3,...)` and
    // `=MAP(B1:B3,{5},...)` are {6;#N/A;#N/A}). A function value is one value too (lookup r12 A14:
    // `=MAP(A1:A2,SUM,LAMBDA(x,f,f(x)))` is #VALUE!, `=MAP(SUM,LAMBDA(f,f(3)))` 3).
    for value in &a[1..inputs] {
        if value.callable_value().is_some()
            || !matches!(value.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_))
        {
            return fail(W::Value);
        }
    }
    let shape = ArrayShape {
        rows: sources.iter().map(|(shape, _)| shape.rows).max().unwrap_or(1),
        cols: sources.iter().map(|(shape, _)| shape.cols).max().unwrap_or(1),
    };
    let count = shape.rows * shape.cols;
    let one_value = a[..inputs].iter().any(given_as_one_value);
    // MAP over the one values: a later array given one value is a scalar there, which is #VALUE!,
    // and a position a one value lacks is #N/A ([`HelperTask::over_one_value`]).
    let over_one_value = if a[1..inputs].iter().any(given_as_one_value) {
        None
    } else {
        Some(a[..inputs].iter().zip(&sources).fold(ArrayShape { rows: 1, cols: 1 }, |seen, (value, (shape, _))| {
            let shape = if given_as_one_value(value) { ArrayShape { rows: 1, cols: 1 } } else { *shape };
            ArrayShape { rows: seen.rows.max(shape.rows), cols: seen.cols.max(shape.cols) }
        }))
    };
    let mut task = helper(site, f, HelperInput::Map(sources), shape, count, one_value, sv);
    task.over_one_value = over_one_value;
    Ok(Box::new(task))
}

/// REDUCE (`scan` false) and SCAN: the accumulator starts as argument 0, given as it is, or, left
/// out, as the first item.
fn reduce_task(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    scan: bool,
) -> Step<Box<dyn KernelTask>> {
    source_given(&a[1])?;
    let (shape, list) = source_items(site, a, 1, sv)?;
    let f = lambda(a, 2, 2)?;
    let count = list.len();
    // An omitted initial value: the calls start at the second item, the accumulator at the first,
    // which REDUCE passes as it is (a reference into a range: `=REDUCE(,B1:B2,LAMBDA(a,v,ROW(a)))`
    // is 1) and SCAN as the value it shows first (`=SCAN(,B1:B3,LAMBDA(a,v,ISREF(a)))` is
    // {1;FALSE;FALSE}).
    let (accumulator, at, cells) = if a[0].is_missing() && count > 0 {
        if scan {
            // SCAN shows the first item as its first cell: one that is no single value, a larger
            // reference an array of references holds, is #CALC! as a LAMBDA's array result is
            // (lookup r12 A14: `=SCAN(,OFFSET(A1,{0;1},0,2),LAMBDA(a,v,SUM(a,v)))` is #CALC!).
            let first = read_one_cell(site.id(), list[0].clone(), sv).map_err(crate::kernel::Exit::Fault)?;
            let Some(shown) = cell(first.clone()) else {
                return fail(W::Calc);
            };
            (first, 1, vec![shown])
        } else {
            (list[0].clone(), 1, Vec::new())
        }
    } else {
        // A reference stays a reference (`=SCAN(B1,B1:B3,LAMBDA(a,v,ISREF(a)))` begins TRUE).
        (a[0].clone(), 0, Vec::new())
    };
    let first = (at == 1).then(|| accumulator.clone());
    let task = HelperTask {
        id: site.id(),
        callee: f.clone(),
        input: HelperInput::Reduce {
            list,
            accumulator,
            scan,
        },
        shape,
        count,
        at,
        arguments: None,
        returned: None,
        cells,
        read: false,
        one_value: given_as_one_value(&a[1]),
        over_one_value: None,
        first,
        clock: sv.one_value_clock(),
    };
    Ok(Box::new(task))
}

fn reduce_start(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<Box<dyn KernelTask>> {
    reduce_task(site, a, sv, false)
}

fn scan_start(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<Box<dyn KernelTask>> {
    reduce_task(site, a, sv, true)
}

/// BYROW (`columns` false) and BYCOL: the LAMBDA applied to each row (a one-row array) or column.
fn by_task(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    columns: bool,
) -> Step<Box<dyn KernelTask>> {
    // unswept-00087/00093: direct scalar errors precede an invalid final argument. A reference
    // held error still follows the existing preparation and LAMBDA validation order below.
    scalar_error(&a[0])?;
    // No LAMBDA at all: #CALC! (dc-mx3x: `=BYROW(B1:B3)`), as an omitted one is #VALUE!
    // (`=BYROW(B1:B3,)`).
    if a.len() < 2 {
        return fail(W::Calc);
    }
    source_given(&a[0])?;
    // A reference of one area: each row or column as a reference into it.
    if let Some(area) = one_area(&a[0]) {
        let f = lambda(a, 1, 1)?;
        let (rows, cols) = (area.row_count() as usize, area.column_count() as usize);
        let count = if columns { cols } else { rows };
        let shape = if columns { ArrayShape { rows: 1, cols: count } } else { ArrayShape { rows: count, cols: 1 } };
        return Ok(Box::new(helper(site, f, HelperInput::ByArea { area, columns }, shape, count, false, sv)));
    }
    let source = prepared(site, a, 0, sv)?;
    let one_value = given_as_one_value(&source);
    let f = lambda(a, 1, 1)?;
    // Direct errors were handled above. Fn5 helper018/019 keep held errors
    // inside the row/column argument so the LAMBDA can handle them.
    let source = match source.as_array() {
        Some(array) if source.callable_value().is_none() => array.clone(),
        _ => CalcArray::from_scalar(item(&source)),
    };
    let ArrayShape { rows, cols } = source.shape();
    // Over one value standing for a whole array, one call more: the LAMBDA over that one value,
    // which a function reading the result sees ([`HelperTask::first`]).
    let count = if columns { cols } else { rows } + usize::from(one_value);
    let shape = if columns {
        ArrayShape {
            rows: 1,
            cols,
        }
    } else {
        ArrayShape {
            rows,
            cols: 1,
        }
    };
    Ok(Box::new(helper(
        site,
        f,
        HelperInput::By { source, columns },
        shape,
        count,
        one_value,
        sv,
    )))
}

fn byrow_start(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<Box<dyn KernelTask>> {
    by_task(site, a, sv, false)
}

fn bycol_start(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<Box<dyn KernelTask>> {
    by_task(site, a, sv, true)
}

/// A MAKEARRAY dimension, argument `index`: a positive integer, anything else #VALUE!. Text is read
/// as the worksheet reads it, under the call's locale (Excel 16.0.20625, sweep280 lookup r12 A13,
/// en-ZA: `=MAKEARRAY(J5,1,LAMBDA(r,c,r+c))` over "200%" spills 2;3).
fn dimension(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<usize> {
    use crate::ported::dynamic_array_reshape_family::CoercionError;
    let read = match value.core_ref() {
        CoreRef::Text(_) => Ok(site.whole_number_argument(index, value)?),
        _ => coerce_prepared_to_whole(value),
    };
    let raw = match read {
        Ok(raw) => raw,
        Err(CoercionError::WorksheetError(code)) => return fail(code),
        Err(CoercionError::NotModelled) => return Err(site.not_modelled(None)),
        Err(CoercionError::UnsupportedValueKind(_)) => return fail(W::Value),
    };
    if !raw.is_finite() || raw < 1.0 || raw.trunc() != raw {
        return fail(W::Value);
    }
    Ok(raw as usize)
}

fn makearray_task(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<Box<dyn KernelTask>> {
    let rows = dimension(site, 0, &a[0])?;
    let cols = dimension(site, 1, &a[1])?;
    let f = lambda(a, 2, 2)?;
    // Excel 16.0.20625 (Touchstone, dc-shqi1): rows > 1,048,576 or cols > 16,384 return #SPILL!
    // without evaluating; larger in-grid arrays refuse as not modelled (dc-ztvv.26).
    use crate::ported::dynamic_array_reshape_family::{GENERATED_CELL_LIMIT, GRID_COLS, GRID_ROWS};
    if rows > GRID_ROWS || cols > GRID_COLS {
        return fail(W::Spill);
    }
    let count = rows
        .checked_mul(cols)
        .filter(|count| *count <= GENERATED_CELL_LIMIT)
        .ok_or_else(|| site.not_modelled(None))?;
    Ok(Box::new(helper(
        site,
        f,
        HelperInput::MakeArray,
        ArrayShape { rows, cols },
        count,
        false,
        sv,
    )))
}

#[derive(Debug)]
enum HelperInput {
    /// Each source's shape and row-major items.
    Map(Vec<(ArrayShape, Vec<CalcValue>)>),
    Reduce {
        list: Vec<CalcValue>,
        accumulator: CalcValue,
        scan: bool,
    },
    By {
        source: CalcArray,
        columns: bool,
    },
    ByArea {
        area: GridArea,
        columns: bool,
    },
    MakeArray,
}

/// One kernel for synchronous calls and retained calls. Completed items and the current
/// arguments survive a yield or provider wait; no completed LAMBDA is entered again.
#[derive(Debug)]
struct HelperTask {
    id: FunctionId,
    callee: CalcValue,
    input: HelperInput,
    shape: ArrayShape,
    count: usize,
    at: usize,
    arguments: Option<Vec<CalcValue>>,
    /// What the current call gave, a reference to a cell that could not be read yet.
    returned: Option<CalcValue>,
    cells: Vec<CalcValue>,
    /// A call read an element where one value is taken ([`crate::call::CallableInvoker::took_element_value`]).
    read: bool,
    /// The array the LAMBDA runs over was given on as one value ([`given_as_one_value`]).
    one_value: bool,
    /// MAP over the one values: the shape it has, or `None` when a later array is given one value.
    over_one_value: Option<ArrayShape>,
    /// What the helper gives over the one value: REDUCE's accumulator after its first item, and
    /// BYROW's and BYCOL's LAMBDA over the first element (sweep280 whole r10 fr2, w standing for
    /// 3,5;8,1: `=SUM(BYCOL(w,LAMBDA(c,SUM(c))))` and `=SUM(BYROW(w,LAMBDA(r,MAX(r))))` are 3).
    first: Option<CalcValue>,
    /// Where the evaluation's order of arrays given on as one value stood before the first call
    /// ([`CalcArray::made_since`], [`EvalServices::one_value_clock`]).
    clock: u64,
}

/// Whether `value` is an array given on as one value ([`CalcArray::given_as_one_value`]: TRANSPOSE or
/// FILTER's fallback of an array taken out of a group's cell). MAP, BYROW, BYCOL, SCAN and REDUCE
/// run their LAMBDA over the whole of it; what they give is again given on as one value unless the
/// LAMBDA read its element where one value is taken, which works the result out element by
/// element: a function reading it sees it whole then (Excel 16.0.20625, sweep280 stats r9 grp2,
/// grp3, whole r10 lv1, money r11 OV2: with t standing for 5;3;8, `=MAP(t,LAMBDA(v,v))` spills 5;3;8
/// while `=ROWS(..)` of it is 1 and `=SUM(..)` 5, `=ROWS(MAP(t,LAMBDA(v,v+1)))` is 3 and
/// `=SUM(MAP(t,LAMBDA(v,v*1)))` 16; `=REDUCE(0,t,LAMBDA(a,v,a+v))` is 16, `=SCAN(0,t,..)` spills
/// 5;8;16 and `=BYROW(u,LAMBDA(r,SUM(r)))` spills a row sum for each row of u).
fn given_as_one_value(value: &CalcValue) -> bool {
    value.callable_value().is_none() && value.as_array().is_some_and(CalcArray::is_one_value)
}

fn helper(
    site: &Site<'_>,
    f: &CalcValue,
    input: HelperInput,
    shape: ArrayShape,
    count: usize,
    one_value: bool,
    sv: &EvalServices<'_>,
) -> HelperTask {
    HelperTask {
        id: site.id(),
        callee: f.clone(),
        input,
        shape,
        count,
        at: 0,
        arguments: None,
        returned: None,
        cells: Vec::new(),
        read: false,
        one_value,
        over_one_value: None,
        first: None,
        clock: sv.one_value_clock(),
    }
}

impl KernelTask for HelperTask {
    fn advance(
        &mut self,
        elements: usize,
        sv: &mut EvalServices<'_>,
    ) -> Result<Option<CalcValue>, FunctionFault> {
        let refused = || FunctionFault::NotImplemented {
            id: self.id,
            argument: None,
        };
        for _ in 0..elements {
            if self.at == self.count {
                break;
            }
            // MAP: a position one of the arrays lacks is #N/A, with no call.
            if let HelperInput::Map(sources) = &self.input {
                let (r, c) = (self.at / self.shape.cols, self.at % self.shape.cols);
                if sources.iter().any(|(shape, _)| r >= shape.rows || c >= shape.cols) {
                    self.cells.push(CalcValue::error(W::NA));
                    self.at += 1;
                    continue;
                }
            }
            let (shape_cols, at) = (self.shape.cols, self.at);
            // A new call: what was read before it is not this call's.
            if self.arguments.is_none() {
                sv.callables().ok_or_else(refused)?.took_element_value();
            }
            let args = self.arguments.get_or_insert_with(|| match &self.input {
                HelperInput::Map(sources) => sources
                    .iter()
                    .map(|(shape, list)| {
                        let (r, c) = (at / shape_cols, at % shape_cols);
                        list.get(r * shape.cols + c).cloned().unwrap_or_else(|| CalcValue::error(W::NA))
                    })
                    .collect(),
                HelperInput::ByArea { area, columns } => {
                    let first = area.first();
                    let (rows, cols) = (area.row_count(), area.column_count());
                    let (top, left, height, width) = if *columns {
                        (first.row(), first.column() + at as u32, rows, 1)
                    } else {
                        (first.row() + at as u32, first.column(), 1, cols)
                    };
                    let start = CellKey::new(area.sheet(), top, left).expect("inside the area");
                    let end = CellKey::new(area.sheet(), top + height - 1, left + width - 1).expect("inside the area");
                    vec![reference_to(GridArea::new(start, end).expect("one sheet"))]
                }
                HelperInput::Reduce {
                    list, accumulator, ..
                } => vec![accumulator.clone(), list[self.at].clone()],
                HelperInput::By { source, .. } if self.one_value && self.at + 1 == self.count => {
                    let one = source.get(0, 0).cloned().unwrap_or_else(CalcValue::empty);
                    vec![array(ArrayShape { rows: 1, cols: 1 }, vec![one])]
                }
                HelperInput::By { source, columns } => {
                    let ArrayShape { rows, cols } = source.shape();
                    let (shape, line) = if *columns {
                        (
                            ArrayShape { rows, cols: 1 },
                            (0..rows)
                                .map(|r| {
                                    source
                                        .get(r, self.at)
                                        .cloned()
                                        .unwrap_or_else(CalcValue::empty)
                                })
                                .collect(),
                        )
                    } else {
                        (
                            ArrayShape { rows: 1, cols },
                            source.row_slice(self.at).unwrap_or_default().to_vec(),
                        )
                    };
                    vec![array(shape, line)]
                }
                HelperInput::MakeArray => vec![
                    CalcValue::number((self.at / self.shape.cols + 1) as f64),
                    CalcValue::number((self.at % self.shape.cols + 1) as f64),
                ],
            });
            // The elements MAP, BYROW, BYCOL and SCAN give are marked, so that the evaluator notes
            // a LAMBDA reading one where one value is taken ([`Self::read`]).
            if !matches!(self.input, HelperInput::MakeArray) {
                let element = usize::from(matches!(self.input, HelperInput::Reduce { .. }));
                for argument in args.iter_mut().skip(element) {
                    *argument = std::mem::replace(argument, CalcValue::empty()).helper_element();
                }
            }
            // What the LAMBDA gave waits here while the cell it refers to is still to be read.
            let returned = if let Some(returned) = self.returned.take() {
                returned
            } else {
                let invoker = sv.callables().ok_or_else(refused)?;
                let returned = match invoker.call_slice_keeping_reference(&self.callee, args) {
                    Ok(Some(value)) => value.without_helper_mark(),
                    Ok(None) => return Ok(None),
                    Err(CallAbandoned) => return Err(refused()),
                };
                self.read |= invoker.took_element_value();
                returned
            };
            let keep = !matches!(self.input, HelperInput::Reduce { scan: false, .. });
            let shown = if keep {
                match read_one_cell(self.id, returned.clone(), sv) {
                    Ok(value) => Some(value),
                    Err(fault) => {
                        self.returned = Some(returned);
                        return Err(fault);
                    }
                }
            } else {
                None
            };
            if let HelperInput::Reduce { accumulator, .. } = &mut self.input {
                *accumulator = returned.clone();
                if self.first.is_none() {
                    self.first = Some(returned);
                }
            }
            if let Some(value) = shown {
                let Some(value) = cell(value) else {
                    return Ok(Some(CalcValue::error(W::Calc)));
                };
                if matches!(self.input, HelperInput::By { .. }) && self.one_value && self.at + 1 == self.count {
                    self.first = Some(value.without_helper_mark());
                } else {
                    self.cells.push(value.without_helper_mark());
                }
            }
            self.arguments = None;
            self.at += 1;
        }
        if self.at != self.count {
            return Ok(None);
        }
        Ok(Some(match &self.input {
            // Over one value standing for a whole array, a LAMBDA that read no element where one
            // value is taken gives two answers: the whole array's, which shows, and its first
            // item's, which a function reading it sees (sweep280 whole r10 fr1, t standing for
            // 6;2;9;4: `=SUM(REDUCE(0,t,LAMBDA(a,v,MAX(a,v))))` is 6).
            HelperInput::Reduce {
                accumulator,
                scan: false,
                ..
            } => match &self.first {
                Some(first) if self.one_value && !self.read && accumulator.callable_value().is_none() => {
                    CalcValue::array(CalcArray::from_scalar(accumulator.clone()).given_as_one_value_seen_as(first.clone(), sv.one_value_made()))
                }
                // Over an ordinary array it gives an array its LAMBDA gave on as one value whole, unless
                // that array was made before REDUCE ran and no call read an element where one value
                // is taken (Excel 16.0.20625, sweep280 whole r14 vf5, r15 vf6, fr1, rd1-rd3, T
                // written in place and t a LET name, each standing for a column such as 2;7;4;9:
                // `=ROWS(REDUCE(0,{1},LAMBDA(a,v,T)))`, `..TAKE(T,2)..`, `..IF(TRUE,T)..`,
                // `..TRANSPOSE(b)..` with b a group's cell named outside, and `..FILTER({1;2},{0;0},b)..`
                // give the whole; `=LET(t,..,ROWS(REDUCE(0,{1;2},LAMBDA(a,v,t))))`, `..TAKE(t,2)..`,
                // `..SORT(t)..`, `..IF(ISREF(v),0,t)..` and `=ROWS(REDUCE(T,{1;2},LAMBDA(a,v,TAKE(a,3))))`
                // the one value, 1; `..IF(v>0,t,t)..`, `..IF(ISNUMBER(v),t)..`, `..LET(z,v+1,t)..` the
                // whole again).
                _ if !self.one_value
                    && given_as_one_value(accumulator)
                    && (self.read
                        || accumulator.as_array().is_some_and(|array| array.made_since(self.clock))) =>
                {
                    CalcValue::array(accumulator.as_array().expect("an array given on as one value").clone().ordinary())
                }
                _ => accumulator.clone(),
            },
            // A LAMBDA that read an element where one value is taken worked its result out element
            // by element: INDEX spills it out of a group's cell (Excel 16.0.20625, sweep280 money
            // r10 X7-X9, r11 X10: in a GROUPBY LAMBDA, `MAP({5;6},LAMBDA(v,v+0))`, `ISNUMBER(v)`,
            // `LEN(v)`, `T(v)`, `TYPE(v)`, `TRANSPOSE(v)`, `IF(v,v,v)` and `MATCH(v,{5;6},0)` spill,
            // while `v`, `SUM(v)`, `COUNT(v)`, `INDEX(v,1)`, `VSTACK(v)`, `CHOOSE(1,v)` and
            // `LAMBDA(a,a)(v)` show the first element).
            _ if self.read => CalcValue::array(
                CalcArray::new(self.shape, std::mem::take(&mut self.cells))
                    .expect("one cell per item of the shape")
                    .computed_for_group_index(),
            ),
            _ if self.one_value => {
                let whole = CalcArray::new(self.shape, std::mem::take(&mut self.cells))
                    .expect("one cell per item of the shape");
                // MAP over the one values gives its first cell where every array has one and
                // #N/A elsewhere (sweep280 whole r10 fr2, fr3: with t standing for 6;2;9;4,
                // `=SUM(MAP(t,{1;1;1;1},LAMBDA(a,b,a)))` is #N/A and `=ROWS(MAP(t,t,LAMBDA(a,b,a)))`
                // #VALUE!).
                let seen = match (&self.input, self.over_one_value) {
                    (HelperInput::Map(_), None) => Some(CalcValue::error(W::Value)),
                    (HelperInput::Map(_), Some(shape)) if shape.rows * shape.cols > 1 => {
                        let mut cells = vec![CalcValue::error(W::NA); shape.rows * shape.cols];
                        cells[0] = whole.get(0, 0).cloned().unwrap_or_else(CalcValue::empty);
                        Some(array(shape, cells))
                    }
                    _ => self.first.take(),
                };
                CalcValue::array(match seen {
                    Some(seen) => whole.given_as_one_value_seen_as(seen, sv.one_value_made()),
                    None => whole.given_as_one_value(sv.one_value_made()),
                })
            }
            _ => array(self.shape, std::mem::take(&mut self.cells)),
        }))
    }

    fn reads_again(&self) -> bool {
        self.returned.is_some()
    }
    fn completed_elements(&self) -> usize {
        self.at
    }
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 map_resume => map_task;
    // A call of REDUCE gives what its LAMBDA gives, which may be a reference or a LAMBDA
    // (dc-mx3x, Excel 16.0.20527, 2026-11-07): `=COUNTBLANK(REDUCE(B1,B1,B1))` and
    // `=REDUCE(B1,B1,B1)(3)` enter; MAP's, SCAN's, BYROW's, BYCOL's and MAKEARRAY's do not.
    2 reduce_resume => reduce_start;
    3 scan_resume => scan_start;
    // BYROW and BYCOL take 1 or 2 arguments (dc-mx3x, Excel 16.0.20527, 2026-11-07, Formula2 and
    // Formula alike): `=BYROW(B1:B3)` and `=BYCOL(B1:B3)` enter and give #CALC!, while
    // `=MAP({1})`, `=REDUCE(0,{1})`, `=SCAN(0,{1})` and `=MAKEARRAY(1,1)` are refused.
    4 byrow_resume => byrow_start;
    5 bycol_resume => bycol_start;
    6 makearray_resume => makearray_task;
}
