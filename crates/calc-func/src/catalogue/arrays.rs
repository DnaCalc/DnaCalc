//! The dynamic-array family fragment ported from OxFunc (functions/ at 6fca3518):
//! dynamic_array_reshape_family.rs (FILTER, SORT, SORTBY, UNIQUE, TAKE, DROP, CHOOSEROWS,
//! CHOOSECOLS, VSTACK, TOCOL, TOROW, WRAPROWS, WRAPCOLS, EXPAND), sequence.rs (SEQUENCE) and
//! hstack.rs (HSTACK). The shaping kernels are OxFunc's ([`crate::ported::dynamic_array_reshape_family`]);
//! each returns an array, which a formula spills (calc-engine owns the spill).
//!
//! An array argument is a value-or-reference parameter: a reference reaches the kernel as the
//! array of its cells' values (a blank cell as an empty value), an array as itself and a single
//! value as a one-by-one array. Counts, flags and pads are value parameters, so a formula lifts
//! them over an array, except EXPAND's pad: an array pad reaches its scalar-pad validation whole.
//! CHOOSEROWS' and CHOOSECOLS' selectors may be arrays, read in row-major
//! order. A result with no cell is #CALC!.
//!
//! SORT and SORTBY compare as the catalogue's comparison operators do ([`super::comparison`]),
//! except that numbers are ordered by their exact binary64 values: text ignoring case under Excel's collation, FALSE before
//! TRUE; UNIQUE takes text equal under the same collation and numbers equal as binary64. Kinds are ordered numbers, text,
//! logicals, errors (two errors as XMATCH orders them), reversed by a descending sort, and a blank key comes last in
//! either direction (sweep280 lookup r9 Q1: over 3, blank, x, 1, #N/A, `=SORT(A1:A5)` spills 1, 3, x, #N/A, 0 and
//! `=SORT(A1:A5,,-1)` #N/A, x, 3, 1, 0). A comparison the operators refuse is refused here too.

use super::aggregate;
use super::comparison::{self, Want};
use super::information::error_type_number;
use super::lookup;
use super::kit::{self, fail, grid, opt_flag, scalar_error};
use crate::call::{EvalServices, FunctionFault};
use crate::kernel::{Exit, Site, Step};
use crate::ported::dynamic_array_reshape_family::{
    self as k, CoercionError, DynamicArrayReshapeEvalError as E,
};
use crate::ported::text_kernels::date_integer_floor;
use crate::value::{
    ArrayShape, CalcArray, CalcValue, CellKey, CoreRef, GridArea, ReferenceLike, WorksheetErrorCode,
};
use std::cmp::Ordering;
use std::collections::HashMap;

use calc_catalogue::ported::arrays::{CODE, ENTRIES as DECLARATIONS};

/// W111 typed array-function controls distinguish a direct scalar source error from an error
/// held in an actual array or reference.
/// An array left out is #VALUE! (Excel 16.0.20625, sweep280 omit2: `=TAKE(,1)`, `=TOCOL(,1)`,
/// `=CHOOSEROWS(,1)`, `=HSTACK(1,)` and `=LAMBDA([x],VSTACK(x,1))()`).
fn source_error(arguments: &[CalcValue]) -> Step<()> {
    source_given(&arguments[0])
}

fn source_given(argument: &CalcValue) -> Step<()> {
    if argument.is_missing() {
        return fail(WorksheetErrorCode::Value);
    }
    scalar_error(argument)
}

/// SORT's, SORTBY's and UNIQUE's arguments, read left to right as OxFunc's kernels take them: a
/// reference of several areas is #VALUE!, and an error given as one value or held in a
/// one-cell reference is the result, whichever argument comes first (Excel 16.0.20625,
/// 2026-12-16: `=SORT(#N/A,(A1,B1))` is #N/A and `=SORT((A1,B1),#N/A)` #VALUE!,
/// `=SORT(A1:A4,1,#N/A,(A1,B1))` #N/A, `=SORTBY(A1:A4,(A1,B1),#N/A)` #VALUE!,
/// `=SORTBY(A1:A4,C1)` over #N/A #N/A, `=UNIQUE(A1:A4,#N/A,(A1,B1))` #N/A,
/// `=UNIQUE(#DIV/0!,"bad")` #DIV/0!, while an error held in an array or a larger reference stays
/// held). The other checks of the arguments' values come after.
fn read_in_order(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
) -> Step<Vec<CalcValue>> {
    (0..a.len()).map(|index| read_one(site, a, index, sv)).collect()
}

/// Argument `index` read as [`read_in_order`] reads each.
fn read_one(site: &Site<'_>, a: &[CalcValue], index: usize, sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    if a[index].as_reference().is_some_and(|r| r.areas().len() > 1) {
        return fail(WorksheetErrorCode::Value);
    }
    let prepared = prepared_one(site, a, index, sv)?;
    let one = match prepared.as_array() {
        Some(array) if a[index].as_reference().is_some() && array.cell_count() == 1 => {
            array.get(0, 0).expect("the only cell in the reference")
        }
        _ => &prepared,
    };
    scalar_error(one)?;
    Ok(prepared)
}

/// The arguments as OxFunc's kernels take them: each reference read as the array of its values.
fn prepared(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<Vec<CalcValue>> {
    let mut out = Vec::with_capacity(a.len());
    for index in 0..a.len() {
        out.push(prepared_one(site, a, index, sv)?);
    }
    Ok(out)
}

fn prepared_one(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    if !matches!(a[index].core_ref(), CoreRef::Reference(_)) {
        return Ok(a[index].clone());
    }
    let g = grid(site, a, index, sv)?;
    let shape = ArrayShape {
        rows: g.rows,
        cols: g.cols,
    };
    CalcArray::new(shape, g.cells)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(Some(index)))
}

/// TAKE and DROP of a reference of several areas: the counts are read first, as numbers, and their
/// first error is the result; then the call is #VALUE!, before any count is checked (Excel
/// 16.0.20625, sweep280 lookup r12 A13, B-union and C-sel: `=DROP((D1:D2,C1:C2),1/0)` and
/// `=TAKE((D1:D2,C1:C2),5,1/0)` are #DIV/0!, `=TAKE((D1:D2,E3:E4),#N/A)` #N/A,
/// `=TAKE((D1:D2,C1:C2),0)` and `=TAKE((D1:D2,E3:E4),"R1")` #VALUE!).
fn several_areas(site: &Site<'_>, a: &[CalcValue]) -> Step<()> {
    if !a[0].as_reference().is_some_and(|r| r.areas().len() > 1) {
        return Ok(());
    }
    for (index, value) in a.iter().enumerate().skip(1) {
        if !value.is_missing() {
            site.whole_number_argument(index, value)?;
        }
    }
    fail(WorksheetErrorCode::Value)
}

/// A stacking function's arguments with each reference of several areas (a union or a 3-D
/// reference) given as its areas, one argument each, in the reference's order (Excel 16.0.20625,
/// sweep280 lookup r12 A13 and B-union: `=HSTACK((D1:D2,C1:C2),1)` is 1|v2|1 over 2|10|#N/A,
/// `=VSTACK((D1:D2,B1:C1),9)` 1;2;v1|v2;9, `=HSTACK((D1:D2,(C1:C2,B1)))` 1|v2|v1 over 2|10|#N/A).
fn areas_apart(a: &[CalcValue]) -> Vec<CalcValue> {
    let mut out = Vec::with_capacity(a.len());
    for value in a {
        match value.as_reference() {
            Some(reference) if reference.areas().len() > 1 => {
                out.extend(reference.areas().iter().map(|&area| CalcValue::reference(ReferenceLike::area(area))));
            }
            _ => out.push(value.clone()),
        }
    }
    out
}

/// TOCOL (`column`) or TOROW of a reference of several areas (a 3-D reference): each area flattened
/// by the call's own ignore and scan arguments, in the reference's order (sheet by sheet), the
/// results joined into one column or row; `None` for any other first argument. Excel 16.0.20430
/// (2026-10-25, dc-6au), sheets Ja, Fe and Ma holding 1, 10 / 100 at A1, B1 / A2 (times 1, 2, 3):
/// `=TOCOL(Ja:Ma!A1:B1)` and `=TOROW(..)` give 1,10,2,20,3,30, and `=TOCOL(Ja:Ma!A1:B2,1)`, blanks
/// ignored, 1,10,100,2,20,200,3,30,300 (9 rows). An area whose cells are all left out adds
/// nothing; when every area does, the result is the kernel's own for an empty one.
fn by_area(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    kernel: fn(&[CalcValue]) -> Result<CalcValue, E>,
    column: bool,
) -> Step<Option<CalcValue>> {
    let Some(reference) = a[0].as_reference() else {
        return Ok(None);
    };
    if reference.areas().len() < 2 {
        return Ok(None);
    }
    let mut cells = Vec::new();
    let mut empty = None;
    for &area in reference.areas() {
        let mut args = a.to_vec();
        args[0] = CalcValue::reference(ReferenceLike::area(area));
        args[0] = prepared_one(site, &args, 0, sv)?;
        match result(site, kernel(&args)) {
            Ok(value) => match value.as_array() {
                Some(array) => cells.extend(array.iter_row_major().cloned()),
                None => cells.push(value),
            },
            // An area whose every cell is left out (#CALC!, an empty array).
            Err(Exit::Error(WorksheetErrorCode::Calc)) => {
                empty.get_or_insert(WorksheetErrorCode::Calc);
            }
            Err(other) => return Err(other),
        }
    }
    if cells.is_empty() {
        return match empty {
            Some(code) => fail(code),
            None => Ok(None),
        };
    }
    let count = cells.len();
    let (rows, cols) = if column { (count, 1) } else { (1, count) };
    result(site, k::made_array(rows, cols, cells)).map(Some)
}

/// A kernel's result: its array, or its failure as a worksheet error (a coercion calc-func does
/// not model is refused).
fn result<T>(site: &Site<'_>, r: Result<T, E>) -> Step<T> {
    match r {
        Ok(value) => Ok(value),
        Err(E::Preparation(CoercionError::NotModelled)) => Err(site.not_modelled(None)),
        Err(error) => fail(k::map_dynamic_array_reshape_error_to_ws(&error)),
    }
}

/// Runs `kernel` on the prepared arguments.
fn run(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    kernel: fn(&[CalcValue]) -> Result<CalcValue, E>,
) -> Step<CalcValue> {
    let args = prepared(site, a, sv)?;
    result(site, kernel(&args))
}

/// FILTER(array, include, [if_empty]). The array, then include: omitted it is #VALUE!, an error
/// given directly is the result; then a reference of several areas to either is #REF! (Excel
/// 16.0.20625, 2026-12-16: `=FILTER({1;2;3},)` and `=FILTER(,#DIV/0!)` are #VALUE!,
/// `=FILTER(#DIV/0!,)` #DIV/0!, `=FILTER(A1:B4,#N/A)` #N/A, `=FILTER((A1:A2,B1:B2),#N/A)` and
/// `=FILTER(#N/A,(A1:A2,B1:B2))` #N/A, `=FILTER((A1:A2,B1:B2),{1;1})` #REF!, while
/// `=FILTER(A1:B4,A4)` over an error cell is #VALUE! as a mask of the wrong shape). if_empty is
/// read only when nothing is kept, and then as a formula's result ([`kit::as_result`]): a whole
/// column there is no cost when rows are kept, a reference of several areas is #VALUE!, a one-cell
/// reference its value and a one-element array an array (`=FILTER(A1:B4,{1;0;0;0},(E1,E2))` keeps
/// the first row, `{0;0;0;0}` gives #VALUE!; lookup r3b, 2026-12-17: `=FILTER(A1:B3,{1;0;0},A:Z)`
/// keeps row 1, `=TYPE(FILTER(A1:B3,{0;0;0},B2))` is 1, `=ISBLANK(FILTER(A1:B3,{0;0;0},VSTACK(D1)))`
/// TRUE, `=FILTER(A1:B3,{0;0;0},)` and `=FILTER(A1:B3,{0;0;0},IF(TRUE,))` #CALC!). A one-cell
/// fallback's blank shows as 0 and a larger one's blank cells stay blank (2026-12-16:
/// `=FILTER(A1:B4,{0;0;0;0},E1)` over a blank E1 is 0, `E1:E3` over 7, blank, 9 keeps its blank,
/// `=ISBLANK(INDEX(FILTER(A1:B4,{0;0;0;0},A3:B3),1,1))` is TRUE).
fn filter(site: &Site<'_>, args: &[CalcValue], services: &mut EvalServices<'_>) -> Step<CalcValue> {
    let several_areas = |arg: &CalcValue| arg.as_reference().is_some_and(|r| r.areas().len() > 1);
    for arg in &args[..2] {
        if arg.is_missing() {
            return fail(WorksheetErrorCode::Value);
        }
        scalar_error(arg)?;
    }
    if args[..2].iter().any(several_areas) {
        return fail(WorksheetErrorCode::Ref);
    }
    // A range is read after include has chosen its rows: =FILTER(A:E,A:A=3) holds only those.
    let source = single_area(&args[0]);
    let held = as_array(&args[0]);
    let shape = source.map_or(held.shape(), |area| ArrayShape {
        rows: area.row_count() as usize,
        cols: area.column_count() as usize,
    });
    let include = prepared_one(site, args, 1, services)?;
    let mut stopped = false;
    let kept = k::filter_kept(shape, &include, |columns, mask| {
        let (Some(observer), Some(source)) =
            (services.conditional_observer(), source)
        else {
            return;
        };
        let first = source.first();
        let last = source.last();
        let last = if columns {
            CellKey::new(source.sheet(), first.row(), last.column())
        } else {
            CellKey::new(source.sheet(), last.row(), first.column())
        }
        .expect("an endpoint in the source");
        let axis = GridArea::new(first, last).expect("an axis of the source");
        let include = single_area(&args[1]).unwrap_or(axis);
        stopped = !observer.begin(site.id(), &[include], Some(axis))
            || mask.iter().enumerate().any(|(offset, &keep)| {
                let verdict = if keep {
                    crate::CriterionVerdict::Yes
                } else {
                    crate::CriterionVerdict::No
                };
                !observer.observe(offset as u64, &[verdict])
            });
    });
    if stopped {
        return Err(site.not_modelled(None));
    }
    match result(site, kept)? {
        Some((rows, cols)) => {
            let cells = if source.is_some() {
                chosen_cells(site, args, &rows, &cols, services)?
            } else {
                rows.iter()
                    .flat_map(|&r| cols.iter().map(move |&c| (r, c)))
                    .map(|(r, c)| held.get(r, c).expect("a kept cell").clone())
                    .collect()
            };
            result(site, k::made_array(rows.len(), cols.len(), cells))
        }
        None if args.get(2).is_none_or(CalcValue::is_missing) => fail(WorksheetErrorCode::Calc),
        // The fallback is given back as it came, but in an ordinary formula an array taken out of a
        // group's cell gives the one value it is read as ([`CalcArray::boxed`]; Excel 16.0.20625,
        // sweep280 money r9 FB3, b standing for the box {7,8}: `=SUM(FILTER({1;2},{0;0},b))` is 7,
        // its ROWS and COLUMNS 1, while `=FILTER({1;2},{0;0},b)`, an array formula, spills 7, 8),
        // and so does a reference a group's cell holds ([`CalcValue::group_cell_reference`]; GB2:
        // with g = GROUPBY({"a";"b"},{1;3},LAMBDA(x,A1:A2),0,0),
        // `=LET(f,FILTER({1;2},{0;0},INDEX(g,1,2)),ROWS(f)&"x"&COLUMNS(f)&"s"&SUM(f))` is "1x1s7").
        None => {
            let group_reference = args[2].is_group_cell_reference() && !services.whole_arrays();
            let fallback = kit::as_result(site, args, 2, services)?;
            Ok(match fallback.core_ref() {
                CoreRef::Array(array)
                    if (array.is_boxed() || group_reference) && fallback.callable_value().is_none() =>
                {
                    array.get(0, 0).expect("a non-empty array").clone()
                }
                _ => fallback,
            })
        }
    }
}

/// The cells at `rows` and `cols` of the range `args[0]`, row by row.
fn chosen_cells(
    site: &Site<'_>,
    args: &[CalcValue],
    rows: &[usize],
    cols: &[usize],
    services: &mut EvalServices<'_>,
) -> Step<Vec<CalcValue>> {
    let reference = args[0].as_reference().expect("a range");
    let first = reference.areas()[0].first();
    if rows.len() as u64 * cols.len() as u64 > kit::GRID_LIMIT {
        return Err(site.not_modelled(Some(0)));
    }
    let mut cells = vec![CalcValue::empty(); rows.len() * cols.len()];
    let reader = aggregate::reader(site, services, 0)?;
    aggregate::read_reference(site, reader, reference, 0, &mut |_, key, value| {
        let row = rows.binary_search(&((key.row() - first.row()) as usize));
        let col = cols.binary_search(&((key.column() - first.column()) as usize));
        if let (Ok(row), Ok(col)) = (row, col) {
            cells[row * cols.len() + col] = value.clone();
        }
        Ok(())
    })?;
    Ok(cells)
}

fn single_area(value: &CalcValue) -> Option<GridArea> {
    let [area] = value.as_reference()?.areas() else {
        return None;
    };
    Some(*area)
}

/// WRAPROWS and WRAPCOLS read the vector, then the count. A vector that is an error, given or in
/// a one-cell reference, is the result, and a blank one is #VALUE!, both before the count (Excel
/// 16.0.20625, Touchstone sheet cases, dc-shqi1; sweep280 cfr2 N11 and whole r7 arr1:
/// `=WRAPROWS(#N/A,0)` #N/A, `=WRAPCOLS(D1,#DIV/0!)` over a blank cell #VALUE!, while
/// `=WRAPCOLS({#DIV/0!},#NAME?)` is #NAME?: an array holding an error is a vector). A LAMBDA is a
/// value like any other, so the count decides (`=WRAPROWS(LAMBDA(x,x),0)` #NUM!,
/// `=WRAPROWS(LAMBDA(x,x),"x")` #VALUE!, with a count of 1 the one cell holds it, #CALC!). The
/// count is read as a whole number, text as the worksheet reads it (`"200%"` is 2, `"1 000"`
/// 1000, `"50%"` 0.5, below 1 and so #NUM!). Any other vector, a single value too, is a vector of
/// its cells, so the result is always an array (`=TYPE(WRAPCOLS(5,1))` is 64).
fn run_wrap(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    kernel: fn(&[CalcValue]) -> Result<CalcValue, E>,
) -> Step<CalcValue> {
    let mut args = prepared(site, a, sv)?;
    // A one-cell reference is its cell, which the kernel reads as any single value.
    if let Some(array) = args[0].as_array()
        && a[0].as_reference().is_some()
        && array.cell_count() == 1
    {
        args[0] = array.get(0, 0).expect("one cell").clone();
    }
    // A text count is read here and any error it gives is left in its place, so an error or
    // blank vector, which the kernel reads first, still decides the call.
    read_numbers(site, &mut args, &[1], &[])?;
    result(site, kernel(&args))
}

/// TAKE (`take`) or DROP of a reference to one area: the reference to the rows and columns kept,
/// or `None` for an array argument. Excel returns a reference here: `=_xlfn.DROP(Data!A1:A3,1)`
/// entered as a legacy formula outside rows 1 to 3 is #VALUE!, the implicit intersection of the
/// reference A2:A3 (the catalogue oracle's capture), not 5, the first of the values.
fn sub_area(site: &Site<'_>, a: &[CalcValue], take: bool) -> Step<Option<CalcValue>> {
    let Some(reference) = a[0].as_reference() else {
        return Ok(None);
    };
    let [area] = reference.areas() else {
        return Ok(None);
    };
    let (rows, cols) = (area.row_count() as usize, area.column_count() as usize);
    let (row_full, col_full) = if take {
        (rows as isize, cols as isize)
    } else {
        (0, 0)
    };
    let row_count = result(site, k::truncated_integer(a.get(1), row_full))?;
    let col_count = result(site, k::truncated_integer(a.get(2), col_full))?;
    let span = |len: usize, n: isize| {
        if take {
            k::take_span(len, n)
        } else {
            k::drop_span(len, n)
        }
    };
    let ((r0, r1), (c0, c1)) = match (span(rows, row_count), span(cols, col_count)) {
        (Ok(r), Ok(c)) => (r, c),
        (Err(error), _) | (_, Err(error)) => {
            return result::<CalcValue>(site, Err(error)).map(|_| None);
        }
    };
    let first = area.first();
    let corner = |row: usize, col: usize| {
        CellKey::new(
            area.sheet(),
            first.row() + row as u32,
            first.column() + col as u32,
        )
    };
    match (corner(r0, c0), corner(r1 - 1, c1 - 1)) {
        (Ok(top_left), Ok(bottom_right)) => match GridArea::new(top_left, bottom_right) {
            Ok(kept) => Ok(Some(CalcValue::reference(ReferenceLike::area(kept)))),
            Err(_) => Err(site.not_modelled(Some(0))),
        },
        _ => Err(site.not_modelled(Some(0))),
    }
}

/// CHOOSEROWS and CHOOSECOLS: the selectors after the first argument. A selector given as one
/// value, or in a one-cell reference, is read as a count is ([`read_numbers`]), and all of these are
/// read before any array's cells ([`k::eval_chooserows_prepared`]); among the cells of an array or a
/// larger range, read in row-major order, only numbers and errors are selectors, text and logicals
/// #VALUE!, and a LAMBDA is read as the cell shows it, #CALC! (Excel 16.0.20625, sweep280 lookup r12
/// B-num and C-sel: `=CHOOSEROWS(D1:D5,E1,E2)` over "R2" and "400%" is rows 2 and 4,
/// `=CHOOSEROWS(D1:D5,TRUE)` row 1, while `=CHOOSEROWS(D1:D5,E1:E2)`, `=CHOOSEROWS(D1:D5,{"2"})`,
/// `=CHOOSECOLS({1,2,3},{TRUE,2})` and `{"2",#N/A}` are #VALUE! and `{#N/A,"x"}` #N/A; cfr2
/// B15-arrays and fx-fn-82e-5: `=CHOOSEROWS(B1:B5,LAMBDA(x,x))`, `=CHOOSEROWS(B1:B5,HSTACK(1,LAMBDA(x,x)))`
/// and `=CHOOSECOLS(C1:D2,LAMBDA(x,x))` are #CALC!). A LAMBDA given as a selector is no one
/// value: it is read where it stands, as an array's cell is (cfr2 fx-fn-82e-6, B1:B5 holding 1..5:
/// `=CHOOSEROWS(B1:B5,LAMBDA(x,x),#N/A)` is #N/A, `=CHOOSEROWS(B1:B5,{1},LAMBDA(x,x))` #CALC!,
/// `=CHOOSEROWS(B1:B5,{9},LAMBDA(x,x))` and `=CHOOSEROWS(B1:B5,9,LAMBDA(x,x))` #VALUE!). A selector
/// of several rows and several columns is #VALUE! where it stands, before its cells are read, as
/// an out-of-range selector is ([`k::eval_chooserows_prepared`]; `=CHOOSEROWS(D1:D5,{1,#N/A;3,4})`
/// and `=CHOOSECOLS({1,2,3},H1:I2)` are #VALUE!, `=CHOOSECOLS({1,2,3},{1,2;3,1},#N/A)` #N/A; cfr2
/// B21-arrays, A1:B3: `=CHOOSECOLS(A1:B3,{1,2;2,1},{#N/A})` and
/// `=CHOOSEROWS(A1:B3,{1,2;2,1},HSTACK(LAMBDA(x,x),1))` #VALUE!, `=CHOOSECOLS(A1:B3,{#N/A},{1,2;2,1})`
/// #N/A). A first argument of several areas is #REF! once the
/// selectors given as one value are read, no array's cells read (`=CHOOSEROWS((D1:D2,C1:C2),1/0)`
/// is #DIV/0!, `=CHOOSECOLS((D1:D2,C1:C2),9)` and `=CHOOSEROWS((D1:D2,E3:E4),{1,2;1,2})` #REF!;
/// fx-fn-82e-6: `=CHOOSEROWS((B1:B2,C1:C2),{#N/A},#DIV/0!)` #DIV/0!,
/// `=CHOOSEROWS((B1:B2,C1:C2),{"a"},#N/A)` #N/A, `=CHOOSEROWS((B1:B2,C1:C2),HSTACK(LAMBDA(x,x),1))`
/// #REF!).
fn choose(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    kernel: fn(&[CalcValue]) -> Result<CalcValue, E>,
) -> Step<CalcValue> {
    source_error(a)?;
    let union = a[0].as_reference().is_some_and(|r| r.areas().len() > 1);
    let mut args = vec![if union { CalcValue::empty() } else { prepared_one(site, a, 0, sv)? }];
    // A selector's value as the cell shows it: an error, and a LAMBDA by its face #CALC!.
    let shown = |value: &CalcValue| match value.core_ref() {
        CoreRef::Error(code) => CalcValue::error(code),
        _ => value.clone(),
    };
    for index in 1..a.len() {
        let arg = prepared_one(site, a, index, sv)?;
        let one = a[index].as_reference().is_some_and(|r| r.areas().len() == 1 && r.areas()[0].cell_count() == 1);
        match arg.as_array() {
            Some(array) if one => args.push(shown(array.get(0, 0).expect("one cell"))),
            Some(array) => {
                let cells = array.iter_row_major().map(|cell| match cell.core_ref() {
                    CoreRef::Text(_) | CoreRef::Logical(_) => CalcValue::error(WorksheetErrorCode::Value),
                    _ => shown(cell),
                });
                let cells = CalcArray::new(array.shape(), cells.collect()).ok_or_else(|| site.not_modelled(Some(index)))?;
                args.push(CalcValue::array(cells));
            }
            // A LAMBDA is no one value: it is read where it stands, as an array's cell is.
            None if arg.callable_value().is_some() => args.push(CalcValue::array(CalcArray::from_scalar(shown(&arg)))),
            None => args.push(shown(&arg)),
        }
    }
    let ones: Vec<usize> = (1..args.len()).filter(|&index| args[index].as_array().is_none()).collect();
    read_numbers(site, &mut args, &ones, &[])?;
    if union {
        args[1..].iter().filter(|selector| selector.as_array().is_none()).try_for_each(scalar_error)?;
        return fail(WorksheetErrorCode::Ref);
    }
    result(site, kernel(&args))
}

/// The numeric arguments at `whole` (counts, sizes, selectors, an ignore mode) and at `numbers`
/// (SEQUENCE's start and step): text given as one value is read as the worksheet reads text,
/// under the call's locale, as every numeric argument is (Excel 16.0.20625, sweep280 lookup r12
/// A13 and B-num, en-ZA, J4 "100%" and J5 "200%": `=TAKE(D1:D3,J5)` keeps 2 rows, `=DROP(D1:D3,J4)`
/// drops 1, `=CHOOSEROWS(D1:D3,J5)` is row 2, `=TOCOL(B1:C2,J4)` leaves blanks out,
/// `=EXPAND(D1:D2,J5,2,0)` pads to 2 columns, `=SEQUENCE(J5,1,"50%","10%")` is 0.5;0.6 and
/// `=TAKE({1,2,3;4,5,6},"R-1","200%")` 4|5).
///
/// The arguments are read left to right, as the kernel reads them, and the first one that is an
/// error stops the call there: text after it is not read, so its reading's refusal never stands
/// in for that error (`SEQUENCE(#DIV/0!,1,"1/2")` is #DIV/0! with no locale known). Text that is
/// no number becomes #VALUE! in its place and stops the reading the same way.
fn read_numbers(site: &Site<'_>, args: &mut [CalcValue], whole: &[usize], numbers: &[usize]) -> Step<()> {
    let mut order: Vec<usize> = whole.iter().chain(numbers).copied().collect();
    order.sort_unstable();
    for index in order {
        let Some(value) = args.get(index) else { continue };
        let read = match value.core_ref() {
            CoreRef::Error(_) => return Ok(()),
            CoreRef::Text(_) if whole.contains(&index) => site.whole_number_argument(index, value),
            CoreRef::Text(_) => site.number_argument(index, value),
            _ => continue,
        };
        match read {
            Ok(n) => args[index] = CalcValue::number(n),
            Err(Exit::Error(code)) => {
                args[index] = CalcValue::error(code);
                return Ok(());
            }
            Err(fault) => return Err(fault),
        }
    }
    Ok(())
}

/// A prepared argument as an array (a single value as one by one).
fn as_array(value: &CalcValue) -> CalcArray {
    match value.as_array() {
        Some(array) => array.clone(),
        None => CalcArray::from_scalar(match value.core_ref() {
            CoreRef::Missing => CalcValue::empty(),
            _ => value.clone(),
        }),
    }
}

/// A numeric argument `index` of SORT and SORTBY, read as worksheet numbers are, text by the
/// locale (Excel 16.0.20625, 2026-12-16, en-ZA: `=SORT({3;1;2},"100%","100%")` ascends and
/// `=SORT({3;1;2},1,"R-1")` descends): a blank or omitted one is `None`.
fn optional_number(site: &Site<'_>, index: usize, value: Option<&CalcValue>) -> Step<Option<f64>> {
    let Some(value) = value else {
        return Ok(None);
    };
    if matches!(value.core_ref(), CoreRef::Missing | CoreRef::Empty) {
        return Ok(None);
    }
    if matches!(value.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_)) {
        return fail(WorksheetErrorCode::Value);
    }
    site.whole_number_argument(index, value).map(Some)
}

/// Excel 16.0.20625 floors sort indices and orders with the same integer tolerance as date
/// arguments. For example, an order of -0.9 descends and -1.5 gives #VALUE!.
fn sort_integer(site: &Site<'_>, index: usize, value: Option<&CalcValue>) -> Step<Option<isize>> {
    Ok(optional_number(site, index, value)?.map(|n| date_integer_floor(n) as isize))
}

/// A sort order, argument `index`: 1 (or omitted) ascending, -1 descending, anything else #VALUE!.
fn descending(site: &Site<'_>, index: usize, value: Option<&CalcValue>) -> Step<bool> {
    match sort_integer(site, index, value)? {
        None | Some(1) => Ok(false),
        Some(-1) => Ok(true),
        Some(_) => fail(WorksheetErrorCode::Value),
    }
}

/// The rank of a value's kind in the sort order: a function value after text and before the
/// logicals, as XMATCH orders it (Excel 16.0.20625, 2026-12-16: `=SORTBY({1;2},VSTACK(LAMBDA(x,x),"a"))`
/// gives 2;1, `VSTACK(TRUE,LAMBDA(x,x))` 2;1, `VSTACK(ABS,FALSE)` 1;2). A reference an array of
/// references holds is of the errors' kind ([`error_kind_key`]).
fn kind(value: &CalcValue) -> u8 {
    if value.callable_value().is_some() {
        return 3;
    }
    match value.core_ref() {
        CoreRef::Empty | CoreRef::Missing => 0,
        CoreRef::Number(_) => 1,
        CoreRef::Text(_) => 2,
        CoreRef::Logical(_) => 4,
        CoreRef::Error(_) | CoreRef::Reference(_) => 5,
        CoreRef::Array(_) => 6,
    }
}

/// The place of an error or a held reference where SORT and SORTBY compare the two: an error by its
/// code in the XLL SDK (xlcall.h: #NULL! 0, #DIV/0! 7, #VALUE! 15, #REF! 23, #NAME? 29, #NUM! 36,
/// #N/A 42, #GETTING_DATA 43), a reference by its top row counted from 0, so that equal numbers tie
/// and keep their places (Excel 16.0.20625, sweep280 whole r6 ref3 to ref5, 68 orders, and ref6, 32
/// orders predicted before they were asked, all as this key gives: references K1 and L1 tie with
/// #NULL! and K2 sorts between #NULL! and #DIV/0!;
/// `=INDEX(SORTBY({1;2},VSTACK({#DIV/0!},OFFSET(K8,{0},0))),1)` is 1, with K9 2; K16 ties
/// #VALUE!, K43 #N/A, and K50, K1000 and K1048576 sort after #N/A). An error the XLL SDK has no
/// code for (every error after #GETTING_DATA) comes before every reference (sweep280 lookup r12
/// B-sort: #CALC!, #SPILL! and #FIELD! sort before references to A1, A2, A8, A16, A43 to A45,
/// A101 and A1048576, whichever comes first, in both orders).
///
/// Two errors are ordered by their ERROR.TYPE numbers instead ([`order`]), so Excel's order is not
/// transitive: #N/A comes before #CALC! (sorterr.txt), #CALC! before a reference to A1 and that
/// before #N/A. The result then rests on the merge order of [`sorted_indices`], which is Excel's:
/// `=SORT(VSTACK(A5,OFFSET(A1,{0},0),C5))` with #N/A in A5 and #CALC! in C5 gives #CALC!, the
/// reference (#VALUE!), #N/A, and so does `VSTACK(C5,OFFSET(A1,{0},0),A5)` (cfr2 B07-aggregate).
fn error_kind_key(value: &CalcValue) -> Option<i64> {
    use WorksheetErrorCode::*;
    match value.core_ref() {
        CoreRef::Reference(reference) => Some(i64::from(reference.areas()[0].first().row()) - 1),
        CoreRef::Error(code) => Some(match code {
            Null => 0,
            Div0 => 7,
            Value => 15,
            Ref => 23,
            Name => 29,
            Num => 36,
            NA => 42,
            GettingData => 43,
            Spill | Connect | Blocked | Field | Calc | Busy => -1,
        }),
        _ => None,
    }
}

/// The order of two values for SORT and SORTBY; two function values as XMATCH orders them
/// ([`lookup::callable_order`]).
fn order(site: &Site<'_>, x: &CalcValue, y: &CalcValue) -> Step<Ordering> {
    match (lookup::callable_name(x), lookup::callable_name(y)) {
        (Some(a), Some(b)) => return Ok(lookup::callable_order(a, b)),
        (Some(_), None) | (None, Some(_)) => return Ok(kind(x).cmp(&kind(y))),
        (None, None) => {}
    }
    match (x.core_ref(), y.core_ref()) {
        (CoreRef::Number(a), CoreRef::Number(b)) => {
            if x.is_excel_overflow() || y.is_excel_overflow() {
                if (!a.is_finite() && !x.is_excel_overflow())
                    || (!b.is_finite() && !y.is_excel_overflow())
                {
                    return Err(site.not_modelled(None));
                }
                comparison::overflow_numbers(site, a, b)
            } else if a.is_finite() && b.is_finite() {
                // Excel 16.0.20625 orders binary64 keys exactly (probed 1 and 3 ulps apart in
                // both directions): unlike the comparison operators, adjacent doubles never tie.
                site.binary64()?;
                Ok(a.partial_cmp(&b).unwrap_or(Ordering::Equal))
            } else {
                comparison::numbers(site, a, b)
            }
        }
        (CoreRef::Text(a), CoreRef::Text(b)) => {
            comparison::texts(a.utf16_code_units(), b.utf16_code_units(), Want::Order)
                .map_err(|_| site.not_modelled(None))
        }
        (CoreRef::Logical(a), CoreRef::Logical(b)) => Ok(a.cmp(&b)),
        (CoreRef::Error(a), CoreRef::Error(b)) => {
            Ok(error_type_number(a).cmp(&error_type_number(b)))
        }
        (CoreRef::Error(_) | CoreRef::Reference(_), CoreRef::Error(_) | CoreRef::Reference(_)) => {
            Ok(error_kind_key(x).cmp(&error_kind_key(y)))
        }
        (CoreRef::Array(_), _) | (_, CoreRef::Array(_)) => Err(site.not_modelled(None)),
        _ => Ok(kind(x).cmp(&kind(y))),
    }
}

/// A key to sort by: its cells, those of a range `None` until a comparison comes to them.
struct Key {
    cells: Vec<Option<CalcValue>>,
    /// The argument whose range the cells not read yet are in.
    argument: usize,
    descending: bool,
}

impl Key {
    fn read(cells: Vec<CalcValue>, argument: usize, descending: bool) -> Self {
        Self { cells: cells.into_iter().map(Some).collect(), argument, descending }
    }
}

/// Excel 20527 starts with ascending runs and merges adjacent pairs from
/// left to right on each pass. When the two current keys compare equal, take
/// the left row. The comparison order matters when collation has a cycle.
fn sorted_indices(
    site: &Site<'_>,
    len: usize,
    keys: &mut [Key],
    read: &mut dyn FnMut(usize, usize) -> Step<CalcValue>,
) -> Step<Vec<usize>> {
    let mut compare = |i: usize, j: usize| {
        for Key { cells, argument, descending } in keys.iter_mut() {
            for at in [i.min(j), i.max(j)] {
                if cells[at].is_none() {
                    cells[at] = Some(read(*argument, at)?);
                }
            }
            let (Some(left), Some(right)) = (&cells[i], &cells[j]) else { unreachable!("both were read") };
            // A key element not read yet is read when a comparison reaches it, the earlier line's
            // first (dc-n15y2): a later key only where the earlier ones tie.
            let (first, second) = if i < j { (left, right) } else { (right, left) };
            if let Some(cell) = first.unread_cell().or_else(|| second.unread_cell()) {
                return Err(Exit::Fault(FunctionFault::UnreadElement { cell }));
            }
            // Excel places blank keys last for either direction, before comparing values.
            let blank_order = left.is_empty().cmp(&right.is_empty());
            if blank_order != Ordering::Equal {
                return Ok(blank_order);
            }
            let ordering = order(site, left, right)?;
            if ordering != Ordering::Equal {
                return Ok(if *descending { ordering.reverse() } else { ordering });
            }
        }
        Ok(Ordering::Equal)
    };
    let mut indices: Vec<usize> = (0..len).collect();
    let mut run_ends = Vec::new();
    for index in 1..len {
        if compare(index, index - 1)? == Ordering::Less {
            run_ends.push(index);
        }
    }
    if run_ends.is_empty() {
        return Ok(indices);
    }
    run_ends.push(len);

    let mut merged = Vec::with_capacity(len);
    while run_ends.len() > 1 {
        merged.clear();
        let mut start = 0;
        let run_count = run_ends.len().div_ceil(2);
        for run in 0..run_count {
            let middle = run_ends[2 * run];
            let end = run_ends.get(2 * run + 1).copied().unwrap_or(middle);
            let mut left = &indices[start..middle];
            let mut right = &indices[middle..end];
            while let (Some((&i, left_tail)), Some((&j, right_tail))) =
                (left.split_first(), right.split_first())
            {
                if compare(j, i)? == Ordering::Less {
                    merged.push(j);
                    right = right_tail;
                } else {
                    merged.push(i);
                    left = left_tail;
                }
            }
            merged.extend_from_slice(left);
            merged.extend_from_slice(right);
            run_ends[run] = end;
            start = end;
        }
        run_ends.truncate(run_count);
        std::mem::swap(&mut indices, &mut merged);
    }
    Ok(indices)
}

/// `array`'s rows (or, `by_col`, its columns) in the order of `indices`; a blank source cell
/// stays blank.
fn reordered(array: &CalcArray, indices: &[usize], by_col: bool) -> Step<CalcValue> {
    let ArrayShape { rows, cols } = array.shape();
    let mut cells = Vec::with_capacity(rows * cols);
    for row in 0..rows {
        for col in 0..cols {
            let (r, c) = if by_col {
                (row, indices[col])
            } else {
                (indices[row], col)
            };
            cells.push(match array.get(r, c) {
                Some(value) if !value.is_missing() => value.clone(),
                _ => CalcValue::empty(),
            });
        }
    }
    Ok(CalcValue::array(
        CalcArray::new(ArrayShape { rows, cols }, cells).expect("the array's own shape"),
    ))
}

/// The cells of row (or column, `by_col`) `index` of `array`.
fn line(array: &CalcArray, index: usize, by_col: bool) -> Vec<CalcValue> {
    let ArrayShape { rows, cols } = array.shape();
    if by_col {
        (0..rows)
            .map(|r| {
                array
                    .get(r, index)
                    .cloned()
                    .unwrap_or_else(CalcValue::empty)
            })
            .collect()
    } else {
        (0..cols)
            .map(|c| {
                array
                    .get(index, c)
                    .cloned()
                    .unwrap_or_else(CalcValue::empty)
            })
            .collect()
    }
}

/// SORT: by the sort_index columns (rows, `by_col`), each with its order; an array of indices
/// with an array of orders, or one order for all.
fn sort(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let args = read_in_order(site, a, sv)?;
    let array = as_array(&args[0]);
    let by_col = opt_flag(site, &args, 3, false)?;
    let ArrayShape { rows, cols } = array.shape();
    let (len, width) = if by_col { (cols, rows) } else { (rows, cols) };
    // sort_index and sort_order are each one value, one row or one column (Excel 16.0.20625,
    // 2026-12-16: `=SORT(A1:D4,{1,2;3,4})` and `=SORT(A1:D4,1,{1,-1;1,1})` are #VALUE!, while
    // `=SORT(A1:D4,{1,2},{1;-1})` sorts).
    let list = |value: Option<&CalcValue>| -> Step<Vec<CalcValue>> {
        match value.map(|value| (value, value.as_array())) {
            Some((_, Some(list))) if list.shape().rows > 1 && list.shape().cols > 1 => {
                fail(WorksheetErrorCode::Value)
            }
            Some((_, Some(list))) => Ok(list.iter_row_major().cloned().collect()),
            Some((value, None)) => Ok(vec![value.clone()]),
            None => Ok(vec![CalcValue::missing()]),
        }
    };
    let mut indices = list(args.get(1))?;
    let mut orders = list(args.get(2))?;
    // Excel 16.0.20625 (dc-j9k.232) limits the number of indices to the
    // axis width, even when repeated indices use the same order.
    if indices.len() > width || (orders.len() > 1 && orders.len() != indices.len()) {
        return fail(WorksheetErrorCode::Value);
    }
    // Blank key cells are invalid (Excel 16.0.20527). An error in a key
    // array is also #VALUE!, after the scalar errors checked above.
    for value in indices.iter_mut().chain(orders.iter_mut()) {
        match value.core_ref() {
            CoreRef::Empty => *value = CalcValue::number(0.0),
            CoreRef::Error(_) => return fail(WorksheetErrorCode::Value),
            _ => {}
        }
    }
    let mut keys = Vec::with_capacity(indices.len());
    for (n, index) in indices.iter().enumerate() {
        let at = match sort_integer(site, 1, Some(index))? {
            None => 0,
            Some(i) if i >= 1 && (i as usize) <= width => i as usize - 1,
            Some(_) => return fail(WorksheetErrorCode::Value),
        };
        let down = descending(site, 2, orders.get(if orders.len() == 1 { 0 } else { n }))?;
        let key: Vec<CalcValue> = (0..len)
            .map(|i| {
                let (r, c) = if by_col { (at, i) } else { (i, at) };
                array.get(r, c).cloned().unwrap_or_else(CalcValue::empty)
            })
            .collect();
        keys.push(Key::read(key, 0, down));
    }
    let order = sorted_indices(site, len, &mut keys, &mut |_, _| Err(site.not_modelled(Some(0))))?;
    reordered(&array, &order, by_col)
}

/// SORTBY: by each by_array, a row or column the length of the array's rows (or of its columns,
/// when the array is one row and a key is a row), with its order.
fn sortby(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    // An argument that is one error value is the result (Excel 16.0.20430, 2026-10-25, dc-6au:
    // `=SORTBY(1,#REF!)` #REF!, `=SORTBY(1,#DIV/0!)` #DIV/0!, `=SORTBY({3;1;2},{3;1;2},#REF!)`
    // and `=SORTBY(1,1,#REF!)` #REF!).
    // A range that is a later key is read where the earlier keys tie and nowhere else: a formula stands in its own
    // second key without a circle as long as its row ties with no other, `=INDEX(SORTBY(B1:B2,A1:A2,1,D1:D2,1),1)` in
    // D1 (Excel 16.0.20729, engine cases ms-rankties-*).
    let later = |index: usize| {
        let area = (index > 1 && index % 2 == 1).then(|| a[index].as_reference()).flatten()?.areas();
        let [area] = area else { return None };
        let shape = ArrayShape { rows: area.row_count() as usize, cols: area.column_count() as usize };
        (shape.rows * shape.cols > 1).then_some(shape)
    };
    let args = (0..a.len())
        .map(|index| if later(index).is_some() { Ok(a[index].clone()) } else { read_one(site, a, index, sv) })
        .collect::<Step<Vec<_>>>()?;
    let array = as_array(&args[0]);
    let ArrayShape { rows, cols } = array.shape();
    let mut keys: Vec<Key> = Vec::new();
    let mut by_col = None;
    for (pair, at) in args[1..].chunks(2).zip((2..).step_by(2)) {
        let unread = later(at - 1);
        let order = pair.get(1);
        // A blank order cell supplies zero. Only a missing argument defaults to ascending.
        if order.is_some_and(CalcValue::is_empty) {
            return fail(WorksheetErrorCode::Value);
        }
        let down = descending(site, at, order)?;
        let key = unread.is_none().then(|| as_array(&pair[0]));
        let shape = key.as_ref().map_or_else(|| unread.expect("a range not read"), |key| key.shape());
        let columns = if shape.cols == 1 && shape.rows == rows {
            false
        } else if shape.rows == 1 && shape.cols == cols {
            true
        } else {
            return fail(WorksheetErrorCode::Value);
        };
        if *by_col.get_or_insert(columns) != columns {
            return fail(WorksheetErrorCode::Value);
        }
        keys.push(match key {
            Some(key) => Key::read(key.iter_row_major().cloned().collect(), at - 1, down),
            None => Key { cells: vec![None; shape.rows * shape.cols], argument: at - 1, descending: down },
        });
    }
    let by_col = by_col.unwrap_or(false);
    let len = if by_col { cols } else { rows };
    let order = sorted_indices(site, len, &mut keys, &mut |index, at| kit::cell_at(site, a, index, sv, at as u64))?;
    // A blank source cell stays blank, as in SORT (Excel 16.0.20625, 2026-12-16:
    // `=COUNT(SORTBY(A1:A4,E1:E4))` over 3, 1, blank, 2 is 3 and `&""` gives empty text).
    reordered(&array, &order, by_col)
}

/// Whether two cells are the same for UNIQUE: numbers when equal as binary64 (OxFunc's rule;
/// qualified overflow encodings compare by exact bit identity), text ignoring case under the
/// collation, function values by name (every LAMBDA one; Excel 16.0.20625, 2026-12-16:
/// `=ROWS(UNIQUE(VSTACK(SUM,MAX,SUM)))` is 2, `VSTACK(LAMBDA(x,x),SUM,LAMBDA(y,y+1))` 2), and
/// otherwise equal kinds with equal values.
fn same(site: &Site<'_>, x: &CalcValue, y: &CalcValue) -> Step<bool> {
    if lookup::callable_name(x).is_some() || lookup::callable_name(y).is_some() {
        return Ok(lookup::callable_name(x) == lookup::callable_name(y));
    }
    match (x.core_ref(), y.core_ref()) {
        (CoreRef::Text(a), CoreRef::Text(b)) => {
            comparison::texts(a.utf16_code_units(), b.utf16_code_units(), Want::Equality)
                .map(Ordering::is_eq)
                .map_err(|_| site.not_modelled(None))
        }
        (CoreRef::Number(a), CoreRef::Number(b)) => {
            if x.is_excel_overflow() || y.is_excel_overflow() {
                if (!a.is_finite() && !x.is_excel_overflow())
                    || (!b.is_finite() && !y.is_excel_overflow())
                {
                    return Err(site.not_modelled(None));
                }
                Ok(x.is_excel_overflow() == y.is_excel_overflow() && a.to_bits() == b.to_bits())
            } else if !a.is_finite() || !b.is_finite() {
                Err(site.not_modelled(None))
            } else {
                Ok(a == b)
            }
        }
        _ => order(site, x, y).map(Ordering::is_eq),
    }
}

/// The numbers of the texts a UNIQUE has met: texts that compare as equal have the same one, whose collation sort key
/// is built once for each text.
#[derive(Default)]
struct TextNumbers<'a> {
    texts: HashMap<&'a [u16], u64>,
    keys: HashMap<Vec<u8>, u64>,
}

impl<'a> TextNumbers<'a> {
    /// `None` when the sort key of `text` is not built (dc-zsn.1).
    fn of(&mut self, text: &'a [u16]) -> Option<u64> {
        if let Some(&number) = self.texts.get(text) {
            return Some(number);
        }
        let next = self.keys.len() as u64;
        let number = *self.keys.entry(comparison::text_bucket(text)?).or_insert(next);
        self.texts.insert(text, number);
        Some(number)
    }
}

/// A coarse key under which equal cells always fall together (text by its collation sort key,
/// numbers by their bits), so each line is compared only with the lines that share it; `None`
/// when a text's sort key is not built or a cell holds an unqualified nonfinite number.
fn bucket<'a>(
    cells: &'a [CalcValue],
    references: &[Option<u64>],
    texts: &mut TextNumbers<'a>,
    names: &mut HashMap<String, u64>,
) -> Option<Vec<(u8, u64)>> {
    let key = |(cell, reference): (&'a CalcValue, &Option<u64>)| {
        if let Some(reference) = reference {
            return Some((b'r', *reference));
        }
        if let Some(name) = lookup::callable_name(cell) {
            let next = names.len() as u64;
            return Some((b'c', *names.entry(name.to_string()).or_insert(next)));
        }
        Some(match cell.core_ref() {
            CoreRef::Number(n) if cell.is_excel_overflow() => (b'o', n.to_bits()),
            CoreRef::Number(n) if !n.is_finite() => return None,
            CoreRef::Number(n) => (b'n', (n + 0.0).to_bits()),
            CoreRef::Text(t) => (b't', texts.of(t.utf16_code_units())?),
            CoreRef::Logical(b) => (b'l', u64::from(b)),
            CoreRef::Error(code) => (b'e', code as u64),
            _ => (b'b', 0),
        })
    };
    cells.iter().zip(references).map(key).collect()
}

/// For UNIQUE given an array of references (OFFSET or INDIRECT lifted over an array, dc-b1l): each
/// line's key per cell, `None` for a value. The references stay in the result as references
/// ([`calc_catalogue::HeldReferences::Kept`]; Excel 16.0.20625, sweep280 whole r6 ref2, 1 in K1
/// and K9: `=SUM(UNIQUE(OFFSET(K1,{0;8},0)))` is 2). Excel 16.0.20527 through Touchstone sheet cases (2026-11-17,
/// family reference-arrays): two references on the formula's own sheet are the same when their
/// top rows are (`=UNIQUE(INDIRECT({"A1";"B1"}))`, `{"A1";"A1:B2"}`, `{"A1:A2";"B1:B2"}` and
/// `{"A1";"XFD1"}` keep one, `{"A1";"A2"}` and `{"A1";"B2"}` two, by row and by column alike); a
/// reference to another sheet is the same as no other (`=UNIQUE(OFFSET(Data!A1,{0;0},0))` keeps
/// two), and so is a reference INDIRECT read from text naming a sheet, the formula's own included
/// (`INDIRECT({"Sheet1!A1";"Sheet1!A1"})` keeps two, `{"A1";"Sheet1!B1"}` two;
/// `OFFSET(Sheet1!A1,{0;0},0)` keeps one), which the value marks
/// ([`CalcValue::is_sheet_named_reference`], dc-7nl19).
fn held_reference_keys(
    site: &Site<'_>,
    lines: &[Vec<CalcValue>],
    sv: &mut EvalServices<'_>,
) -> Step<Vec<Vec<Option<u64>>>> {
    let holds = lines
        .iter()
        .flatten()
        .any(|cell| cell.as_reference().is_some());
    if !holds {
        return Ok(lines.iter().map(|line| vec![None; line.len()]).collect());
    }
    let caller = sv
        .host()
        .and_then(|host| host.caller())
        .ok_or_else(|| site.not_modelled(None))?;
    let mut other_sheet = 0u64;
    let mut keys = Vec::with_capacity(lines.len());
    for line in lines {
        let mut line_keys = Vec::with_capacity(line.len());
        for cell in line {
            let Some(reference) = cell.as_reference() else {
                line_keys.push(None);
                continue;
            };
            let first = reference.areas()[0].first();
            line_keys.push(Some(
                if reference.sheet() == caller.sheet()
                    && !reference.spans_sheets()
                    && !cell.is_sheet_named_reference()
                {
                    u64::from(first.row())
                } else {
                    other_sheet += 1;
                    (1 << 40) + other_sheet
                },
            ));
        }
        keys.push(line_keys);
    }
    Ok(keys)
}

fn unique(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    // UNIQUE reads by_col whole, as a logical, before it reads exactly_once, where SORT reads
    // every argument's error first (Excel 16.0.20625, lookup r3, 2026-12-17:
    // `=UNIQUE({1;2},"bad",#REF!)` is #VALUE!, `=SORT({1;2},"bad",#REF!)` #REF!).
    let mut args = Vec::with_capacity(a.len());
    let mut flags = [false; 2];
    // Cells are read once by_col is known.
    let cells = single_area(&a[0]).is_some_and(|area| area.cell_count() > 1);
    for index in 0..a.len() {
        args.push(match index {
            0 if cells => a[0].clone(),
            _ => read_one(site, a, index, sv)?,
        });
        if index > 0 {
            flags[index - 1] = opt_flag(site, &args, index, false)?;
        }
    }
    let [by_col, exactly_once] = flags;
    let array = if cells && !by_col {
        // Every row below the last held one is the same blank row: two of them stand for all.
        let (g, _) = kit::used_grid(site, a, 0, 2, false, sv)?;
        let shape = ArrayShape {
            rows: g.rows,
            cols: g.cols,
        };
        CalcArray::new(shape, g.cells).expect("a shape of its cells")
    } else if cells {
        as_array(&prepared_one(site, a, 0, sv)?)
    } else {
        as_array(&args[0])
    };
    let ArrayShape { rows, cols } = array.shape();
    let len = if by_col { cols } else { rows };
    let lines: Vec<Vec<CalcValue>> = (0..len).map(|i| line(&array, i, by_col)).collect();
    let references = held_reference_keys(site, &lines, sv)?;
    // Each line's group: the first earlier line equal to it, or itself.
    let mut buckets: HashMap<&[(u8, u64)], Vec<usize>> = HashMap::new();
    let mut group = vec![0usize; len];
    // Where one line has no key, every line is compared with every other.
    let (mut texts, mut names) = (TextNumbers::default(), HashMap::new());
    let keys: Option<Vec<_>> =
        lines.iter().zip(&references).map(|(line, held)| bucket(line, held, &mut texts, &mut names)).collect();
    for i in 0..len {
        let key = keys.as_ref().map(|keys| keys[i].as_slice()).unwrap_or_default();
        let members = buckets.entry(key).or_default();
        let mut found = None;
        for &j in members.iter() {
            let mut equal = true;
            for (k, (x, y)) in lines[i].iter().zip(&lines[j]).enumerate() {
                let same = match (references[i][k], references[j][k]) {
                    (None, None) => same(site, x, y)?,
                    (a, b) => a == b,
                };
                if !same {
                    equal = false;
                    break;
                }
            }
            if equal {
                found = Some(j);
                break;
            }
        }
        match found {
            Some(j) => group[i] = j,
            None => {
                group[i] = i;
                members.push(i);
            }
        }
    }
    let mut counts = vec![0usize; len];
    for &g in &group {
        counts[g] += 1;
    }
    let kept: Vec<usize> = (0..len)
        .filter(|&i| group[i] == i && (!exactly_once || counts[i] == 1))
        .collect();
    if kept.is_empty() {
        return fail(WorksheetErrorCode::Calc);
    }
    let (out_rows, out_cols) = if by_col {
        (rows, kept.len())
    } else {
        (kept.len(), cols)
    };
    let mut cells = Vec::with_capacity(out_rows * out_cols);
    for r in 0..out_rows {
        for c in 0..out_cols {
            let value = if by_col {
                &lines[kept[c]][r]
            } else {
                &lines[kept[r]][c]
            };
            cells.push(value.clone());
        }
    }
    Ok(CalcValue::array(
        CalcArray::new(
            ArrayShape {
                rows: out_rows,
                cols: out_cols,
            },
            cells,
        )
        .expect("a shape of its cells"),
    ))
}

#[derive(Debug)]
struct SequenceTask(k::SequenceWork);
impl crate::call::KernelTask for SequenceTask {
    fn advance(
        &mut self,
        elements: usize,
        _: &mut EvalServices<'_>,
    ) -> Result<Option<CalcValue>, crate::call::FunctionFault> {
        match self.0.advance(elements) {
            None => Ok(None),
            Some(Ok(value)) => Ok(Some(value)),
            Some(Err(error)) => Ok(Some(CalcValue::error(
                k::map_dynamic_array_reshape_error_to_ws(&error),
            ))),
        }
    }
    fn completed_elements(&self) -> usize {
        self.0.completed_elements()
    }
}

fn sequence_task(
    site: &Site<'_>,
    args: &[CalcValue],
    _: &mut EvalServices<'_>,
) -> Step<Box<dyn crate::call::KernelTask>> {
    let mut args = args.to_vec();
    read_numbers(site, &mut args, &[0, 1], &[2, 3])?;
    Ok(Box::new(SequenceTask(result(site, k::SequenceWork::new(&args))?)))
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 sequence_resume => sequence_task;
    2 filter_fn |s, a, sv| { filter(s, a, sv) }
    3 sort_fn |s, a, sv| {
        sort(s, a, sv)
    }
    // The arrays to sort by and their orders come in pairs (dc-mx3x, Excel 16.0.20527,
    // 2026-11-07, Formula2 and Formula alike): SORTBY takes 2, 3, 5 and 7 arguments of 1 to 8,
    // the first pair without its order but no later one (`=SORTBY(B1,B1,B1,B1)` is refused).
    4 sortby_fn |s, a, sv| {
        sortby(s, a, sv)
    }
    5 unique_fn |s, a, sv| {
        unique(s, a, sv)
    }
    // A call of TAKE or DROP may give a reference (dc-mx3x): `=COUNTBLANK(TAKE(B1,B1))` and
    // `=TAKE(B1,B1)(3)` enter, and so do DROP's.
    6 take_fn |s, a, sv| {
        source_error(a)?;
        let mut a = a.to_vec();
        read_numbers(s, &mut a, &[1, 2], &[])?;
        several_areas(s, &a)?;
        match sub_area(s, &a, true)? {
            Some(reference) => Ok(reference),
            None => run(s, &a, sv, k::eval_take_prepared),
        }
    }
    7 drop_fn |s, a, sv| {
        source_error(a)?;
        let mut a = a.to_vec();
        read_numbers(s, &mut a, &[1, 2], &[])?;
        several_areas(s, &a)?;
        match sub_area(s, &a, false)? {
            Some(reference) => Ok(reference),
            None => run(s, &a, sv, k::eval_drop_prepared),
        }
    }
    8 chooserows_fn |s, a, sv| {
        choose(s, a, sv, k::eval_chooserows_prepared)
    }
    9 choosecols_fn |s, a, sv| {
        choose(s, a, sv, k::eval_choosecols_prepared)
    }
    10 vstack_fn |s, a, sv| {
        // Fn2: a direct error in any source precedes stacking; reference/array cells remain cells.
        for source in a { source_given(source)?; }
        run(s, &areas_apart(a), sv, k::eval_vstack_prepared)
    }
    11 hstack_fn |s, a, sv| {
        // Fn2: a direct error in any source precedes stacking; reference/array cells remain cells.
        for source in a { source_given(source)?; }
        run(s, &areas_apart(a), sv, k::eval_hstack_prepared)
    }
    12 tocol_fn |s, a, sv| {
        source_error(a)?;
        let mut a = a.to_vec();
        read_numbers(s, &mut a, &[1], &[])?;
        match by_area(s, &a, sv, k::eval_tocol_prepared, true)? {
            Some(value) => Ok(value),
            None => run(s, &a, sv, k::eval_tocol_prepared),
        }
    }
    13 torow_fn |s, a, sv| {
        source_error(a)?;
        let mut a = a.to_vec();
        read_numbers(s, &mut a, &[1], &[])?;
        match by_area(s, &a, sv, k::eval_torow_prepared, false)? {
            Some(value) => Ok(value),
            None => run(s, &a, sv, k::eval_torow_prepared),
        }
    }
    14 wraprows_fn |s, a, sv| {
        run_wrap(s, a, sv, k::eval_wraprows_prepared)
    }
    15 wrapcols_fn |s, a, sv| {
        run_wrap(s, a, sv, k::eval_wrapcols_prepared)
    }
    16 expand_fn |s, a, sv| {
        scalar_error(&a[0])?;
        // A range of several cells is read only once the dimensions have been checked against its
        // size (Excel 16.0.20625, eval1 q3: `=EXPAND(A:Q,1,1)` is #VALUE! and `=EXPAND(A:Q,1/0,1)`
        // #DIV/0!).
        let area = match a[0].as_reference().map(|reference| reference.areas()) {
            Some([area]) if area.cell_count() > 1 => Some(*area),
            _ => None,
        };
        let mut args = Vec::with_capacity(a.len());
        args.push(if area.is_some() { a[0].clone() } else { prepared_one(s, a, 0, sv)? });
        // Fn2 EXPAND reads a one-cell reference's scalar error before padding. An actual
        // one-cell array keeps its array origin; HSTACK/VSTACK retain reference errors as cells.
        if a[0].as_reference().is_some()
            && let Some(array) = args[0].as_array()
            && array.shape() == (ArrayShape { rows: 1, cols: 1 })
        {
            scalar_error(array.get(0, 0).expect("one cell"))?;
        }
        for index in 1..a.len().min(3) { args.push(prepared_one(s, a, index, sv)?); }
        read_numbers(s, &mut args, &[1, 2], &[])?;
        // The dimensions are checked before the pad is read (`=EXPAND({1},#N/A,2,B1:B2)` and
        // `=EXPAND({1,2},1,#DIV/0!,(A1,B1))` are their dimension's error).
        let shape = match (area, args[0].as_array()) {
            (Some(area), _) => ArrayShape { rows: area.row_count() as usize, cols: area.column_count() as usize },
            (None, Some(array)) => array.shape(),
            (None, None) => ArrayShape { rows: 1, cols: 1 },
        };
        result(s, k::expand_extent(shape, &args[1..]))?;
        if a.len() > 3 {
            // The pad is read as one value: a one-cell reference is its cell, a range of several
            // cells #VALUE!, unread (eval1 q3: `=EXPAND({1},2,2,A:Q)` and `=EXPAND({1},1,1,A1:A2)`),
            // and a reference of several areas #VALUE! in the cells it pads (cfr2 fx-fn-82e-5:
            // `=EXPAND({1},2,2,(A1,B1))` spills 1, #VALUE! over #VALUE!, #VALUE!, and
            // `=EXPAND({1},1,1,(A1,B1))` is 1); a computed array reaches the kernel whole
            // (w090-successor-00071-expand-arg4).
            args.push(match a[3].as_reference().map(|reference| reference.areas()) {
                Some([area]) if area.cell_count() > 1 => return fail(WorksheetErrorCode::Value),
                Some([_]) => match prepared_one(s, a, 3, sv)?.as_array() {
                    Some(array) => array.get(0, 0).expect("one cell").clone(),
                    None => return Err(s.not_modelled(Some(3))),
                },
                Some(_) => CalcValue::error(WorksheetErrorCode::Value),
                None => a[3].clone(),
            });
        }
        if area.is_some() {
            args[0] = prepared_one(s, a, 0, sv)?;
        }
        result(s, k::eval_expand_prepared(&args))
    }
}
