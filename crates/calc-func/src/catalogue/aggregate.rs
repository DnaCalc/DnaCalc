//! The aggregate family fragment: the sums, products, counts, averages and extremes of their
//! arguments, and their kernels.
//!
//! Every kernel reads its arguments in one order: argument by argument; a reference's areas in
//! order, each area's cells in row-major order through the services' cell reader, which visits
//! the cells that hold a value and may also visit blank cells as Empty, so a kernel's work and
//! memory follow the cells the reader visits and not the area's size; an array's elements in
//! row-major order. The arithmetic is a sequential left fold in that order from the operation's
//! identity, with SUM, AVERAGE and AVERAGEA adjusting the final addition by
//! [`crate::adjust_final_sum`]. Each operation is an arithmetic site that rounds under the call's numeric mode, so
//! under Exact, which has no implementation, a call that reaches one is refused with
//! ExactUnavailable. The first error met in that order is the result, except that SUM returns an
//! error of its direct arguments first (see [`sum`]); the counts return none.
//!
//! A direct argument and a value that a reference or an array holds follow different rules. For
//! the sums, products, averages and extremes, a direct argument is read through worksheet number
//! coercion: text that reads as a number and logicals count, other text is #VALUE!, and an
//! omitted argument is 0. A held value counts only as a number: text, logicals and blank cells
//! are skipped. The A-suffixed functions (AVERAGEA, MINA and MAXA) read held text as 0 and held
//! logicals as 1 and 0, and still skip blank cells. COUNT, COUNTA, COUNTBLANK and SUMPRODUCT
//! follow their own rules, which their kernels' docs state: the counts never return an error of
//! their arguments, and SUMPRODUCT reads direct text as 0 and an omitted argument as #VALUE!.
//!
//! An array held inside an array (a GROUPBY result's cell, dc-h9u) is read through by SUM, COUNT
//! and COUNTA, each of its elements as an element of the outer array, and makes PRODUCT, SUMSQ,
//! AVERAGE, AVERAGEA, MIN, MAX, MINA, MAXA and every other function reading numbers by
//! [`each_number`] #N/A once every value is read without an error (Excel 16.0.20527, 2026-10-30:
//! SUM of `GROUPBY(k,v,LAMBDA(x,x))` adds every group's values, MAX of it is #N/A;
//! [`held_arrays_last`]); SUMPRODUCT takes it as no number. A reference
//! held inside an array (OFFSET or INDIRECT lifted over an array, dc-b1l) is read at its first
//! cell by SUM, AVERAGE and MAX, is no number to COUNT and a value to COUNTA, and is refused by
//! the others ([`HeldReference`]). A product below
//! binary64's normal range is 0, as Excel gives it (dc-bd5: PRODUCT(1E-200,1E-200),
//! SUMSQ(1E-200) and SUMPRODUCT(1E-200,1E-200) are 0 in Excel 16.0.20430).

use super::FunctionId;
use crate::call::{CellReader, EvalServices, FunctionFault, RunningSum, Unreadable};
use crate::coerce::{self, Numeric, Stop};
use crate::kernel::{Exit, Site, Step};
use crate::value::{
    CalcArray, CalcValue, CellKey, CoreRef, GridArea, MAX_COLUMNS, MAX_ROWS, ReferenceLike,
    WorksheetErrorCode,
};
use std::ops::ControlFlow;

use calc_catalogue::aggregate::{
    AVERAGE, AVERAGEA, CODE, COUNT, COUNTA, COUNTBLANK, ENTRIES as DECLARATIONS, MAX, MAXA, MIN,
    MINA, PRODUCT, SUM, SUMPRODUCT, SUMSQ,
};

attach_eager_family! {
    code: CODE; declarations: DECLARATIONS;
    SUM => sum;
    PRODUCT => product;
    SUMSQ => sumsq;
    SUMPRODUCT => sumproduct;
    COUNT => count;
    COUNTA => counta;
    COUNTBLANK => countblank;
    AVERAGE => average;
    AVERAGEA => averagea;
    MIN => min;
    MAX => max;
    MINA => mina;
    MAXA => maxa;
}

/// The arguments of SUM, PRODUCT, COUNT, AVERAGE, MIN and MAX on a sheet with the Lotus evaluation option, a
/// direct text argument (a literal, a function result or an array element, numeric text included) read as 0
/// (dc-4oy5). Excel 16.0.20625 (en-ZA, ww35 `tev1-matrix-live.tsv`): `SUM("5",5)` is 5, `PRODUCT("abc",2)` 0,
/// `MAX("abc",1)` 1, `COUNT("abc")` 1 and `AVERAGE("abc",3)` 1.5. Text that a reference holds keeps its
/// reading except in PRODUCT, where it is 0 (`PRODUCT(A1,2)` and `PRODUCT(A1:A5)` are 0), and SUM reads a logical that a
/// reference holds as 1 or 0 ([`Held::NumbersAndLogicals`]: `SUM(A4,5)` over TRUE is 6).
/// `None` when the option is off or no direct argument is text.
fn lotus_direct(arguments: &[CalcValue], services: &EvalServices<'_>) -> Option<Vec<CalcValue>> {
    let text = |a: &CalcValue| matches!(a.core_ref(), CoreRef::Text(_));
    if !(services.lotus_evaluation() && arguments.iter().any(text)) {
        return None;
    }
    Some(arguments.iter().map(|a| if text(a) { CalcValue::number(0.0) } else { a.clone() }).collect())
}

/// SUM: the numbers added from 0, in the reading order, then the last addition
/// adjusted by [`crate::adjust_final_sum`]. The error is the first among the direct
/// arguments, in argument order, a coercion's #VALUE! included, before any error that a reference
/// or an array holds; among those, the first in the reading order. A total that overflows is
/// #NUM!, even when a later number would bring it back, and an error read after the overflow is
/// the result. The error_order rows of cfunc-m1.2's oracle workbook measure each of these orders
/// (with #N/A in B1, #DIV/0! in A2 and numbers in A1 and B2): =SUM(A1:B2,#NULL!) is #NULL!,
/// =SUM(B1,"a") and =SUM({1,#REF!},"a") are #VALUE!, =SUM({1,#REF!},#N/A) and
/// =SUM(#N/A,{1,#REF!}) are #N/A, =SUM({1,#REF!},A1:B2) is #REF! and =SUM(A1:B2,{1,#REF!}) #N/A,
/// and =SUM(9.99999999999999E+307,9.99999999999999E+307,B1) is #N/A.
fn sum(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let lotus = lotus_direct(arguments, services);
    let arguments = lotus.as_deref().unwrap_or(arguments);
    let site = Site::new(SUM, services);
    let held_values = if services.lotus_evaluation() { Held::NumbersAndLogicals } else { Held::Numbers };
    // A total that holds logicals too is no other sheet's.
    let shared = if matches!(held_values, Held::Numbers) { one_area(arguments) } else { None };
    if let Some(area) = shared
        && let Some(sum) = services.cells().and_then(|cells| cells.shared_sum(area))
    {
        let sum = crate::adjust_final_sum(sum.last_left, sum.total);
        return Site::finish(super::kit::out_with_subnormal(&site, Ok(sum)));
    }
    // What TEXTSPLIT and EXPAND pad with when the comma has nothing after it is #N/A to SUM, while COUNT and SUMPRODUCT
    // pass it over (Excel 16.0.20729, engine cases ms-delimgrid-reduce, -nested and -grow).
    let omitted = |value: &CalcValue| value.as_array().is_some_and(|array| array.iter_row_major().any(CalcValue::is_missing));
    if arguments.iter().any(omitted) {
        return Site::finish(super::kit::fail(calc_value::WorksheetErrorCode::NA));
    }
    let mut total = 0.0;
    let mut last_left = 0.0;
    let mut numbers = 0;
    let read_through = read_through_held_arrays(arguments);
    let arguments: &[CalcValue] = read_through.as_deref().unwrap_or(arguments);
    let held = match read_held_references(&site, services, arguments, HeldReference::FirstCell) {
        Ok(held) => held,
        Err(exit) => return Site::finish(Err(exit)),
    };
    let arguments: &[CalcValue] = held.as_deref().unwrap_or(arguments);
    let read = direct_first(&site, arguments).and_then(|()| {
        each_number(
            &site,
            arguments,
            services,
            held_values,
            &mut |n| {
                numbers += 1;
                last_left = total;
                total = site.add(total, n)?;
                Ok(())
            },
        )
    });
    if let (Some(area), true) = (shared, read.is_ok())
        && let Some(cells) = services.cells()
    {
        cells.keep_sum(area, RunningSum { total, last_left, numbers });
    }
    Site::finish(read.and_then(|()| {
        super::kit::out_with_subnormal(&site, Ok(crate::adjust_final_sum(last_left, total)))
    }))
}

/// The area of `arguments` when they are one reference of one area: what SUM and AVERAGE add up there
/// is the same, and one leaves it for the next ([`crate::call::CellReader::shared_sum`]).
fn one_area(arguments: &[CalcValue]) -> Option<GridArea> {
    let [only] = arguments else {
        return None;
    };
    match only.core_ref() {
        CoreRef::Reference(reference) => match reference.areas() {
            &[area] => Some(area),
            _ => None,
        },
        _ => None,
    }
}

/// Reads the direct arguments through worksheet number coercion ([`number_of`]), in order, before
/// any value a cell or an array holds, and stops at the first that is an error or that coercion
/// stops on; a subnormal or an overflowed number passes (it is a number). Their numbers are not
/// used: the fold reads them again in the reading order. SUM, PRODUCT, SUMSQ, AVERAGE, AVERAGEA,
/// MIN, MAX, MINA, MAXA, MEDIAN, DEVSQ, HARMEAN, AVEDEV, GEOMEAN, KURT, SKEW, SKEW.P and the STDEV
/// and VAR functions read so: Excel 16.0.20625 (Touchstone, en-ZA, lane pfc1, dc-yzv1r) answers
/// #VALUE! for each given a cell holding #N/A and then the literal "x" or "", and {1,#REF!} then
/// "a" (13 canary requests each, all with that answer).
pub(super) fn direct_first(site: &Site<'_>, arguments: &[CalcValue]) -> Step<()> {
    direct_from(site, arguments, 0)
}

/// [`direct_first`] for the arguments from `from` on.
pub(super) fn direct_from(site: &Site<'_>, arguments: &[CalcValue], from: usize) -> Step<()> {
    for (index, argument) in arguments.iter().enumerate().skip(from) {
        if direct(argument) {
            number_of(site, Held::Numbers, index, Origin::Direct, argument)?;
        }
    }
    Ok(())
}

/// Whether an aggregate reads `argument` as a direct value rather than as the values it holds: a
/// reference and an array hold values, and so does a LAMBDA, the one-element array holding it
/// ([`read_values`]).
fn direct(argument: &CalcValue) -> bool {
    argument.callable_value().is_none()
        && !matches!(argument.core_ref(), CoreRef::Reference(_) | CoreRef::Array(_))
}

/// PRODUCT: the numbers multiplied from 1, or 0 when there is none. An omitted argument is passed
/// over (dc-bd5: PRODUCT(2,) is 2 in Excel 16.0.20430, where SUM and the others read it as 0). The
/// first number is not multiplied, so a product of one number is that number as it is, one past
/// the double range too (Excel 16.0.20625, sweep280 stats: `=PRODUCT(B1)` and
/// `=PRODUCT(VSTACK(B1))` are B1 = ROUND(8E+307*2,-308), `=PRODUCT(1,B1)` is #NUM!).
fn product(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let lotus = lotus_direct(arguments, services);
    let arguments = lotus.as_deref().unwrap_or(arguments);
    let held_values = if services.lotus_evaluation() { Held::AverageValues } else { Held::Numbers };
    let site = Site::new(PRODUCT, services);
    let given: Vec<CalcValue> = arguments
        .iter()
        .filter(|argument| !argument.is_missing())
        .cloned()
        .collect();
    let arguments = given.as_slice();
    let mut running: Option<f64> = None;
    let mut factors = 0usize;
    let read = direct_first(&site, arguments).and_then(|()| {
        each_number(
            &site,
            arguments,
            services,
            held_values,
            &mut |n| {
                // Preserve the first incoming factor (including a subnormal) without a spurious `* 1`
                // flush; flush each subsequent multiplication whose product lands in the subnormal
                // range (dc-87edr; Excel 16.0.20625.20142, NUM.SUBNORMAL.PRODUCT-ORDER).
                factors += 1;
                running = Some(match running {
                    None => {
                        site.binary64()?;
                        n
                    }
                    Some(acc) => times(&site, acc, n)?,
                });
                Ok(())
            },
        )
    });
    Site::finish(read.and_then(|()| match (running, factors) {
        (Some(only), 1) => super::kit::out_chosen(&site, only),
        _ => super::kit::out_with_subnormal(&site, Ok(running.unwrap_or(0.0))),
    }))
}

/// SUMSQ: each number squared, the squares added from 0.
fn sumsq(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(SUMSQ, services);
    let mut total = 0.0;
    let read = direct_first(&site, arguments).and_then(|()| {
        each_number(&site, arguments, services, Held::Numbers, &mut |n| {
            total = site.add(total, times(&site, n, n)?)?;
            Ok(())
        })
    });
    Site::finish(read.and_then(|()| site.number(total)))
}

/// AVERAGE: the numbers added from 0, the final addition adjusted as in SUM,
/// and divided by how many there are; #DIV/0! when there is none. Its direct arguments are read
/// first, as SUM's are ([`direct_first`]).
fn average(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let lotus = lotus_direct(arguments, services);
    mean(AVERAGE, Held::Numbers, lotus.as_deref().unwrap_or(arguments), services)
}

/// AVERAGEA: AVERAGE, with held text read as 0 and held logicals as 1 and 0.
fn averagea(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    mean(AVERAGEA, Held::AverageValues, arguments, services)
}

fn mean(
    id: FunctionId,
    held: Held,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(id, services);
    // A count is below 2^53, so it converts to binary64 exactly. Excel stores a subnormal
    // quotient as +0: AVERAGE({-1, 1, 2 DBL_MIN}) is 0 (Excel 16.0.20625, lane fxd1).
    let mean_of = |sum: RunningSum| {
        let mean = site.divide(crate::adjust_final_sum(sum.last_left, sum.total), sum.numbers as f64)?;
        site.number(if mean.is_subnormal() { 0.0 } else { mean })
    };
    // AVERAGEA adds what SUM passes over.
    let shared = if matches!(held, Held::Numbers) { one_area(arguments) } else { None };
    if let Some(area) = shared
        && let Some(sum) = services.cells().and_then(|cells| cells.shared_sum(area))
    {
        return Site::finish(mean_of(sum));
    }
    // A reference an array of references holds is read as its first cell, by AVERAGE and
    // AVERAGEA alike (Excel 16.0.20625, sweep280 stats r7 held1).
    let held_references = match read_held_references(&site, services, arguments, HeldReference::FirstCell) {
        Ok(held) => held,
        Err(exit) => return Site::finish(Err(exit)),
    };
    let arguments: &[CalcValue] = held_references.as_deref().unwrap_or(arguments);
    let (mut total, mut counted) = (0.0, 0u64);
    let mut last_left = 0.0;
    let mut held_array = false;
    // A text or a logical a reference or an array holds (AVERAGEA) is counted, but it is no
    // addition: TRUE adds its 1 and the rest add nothing, so a cancellation before them still
    // gives 0 ([`crate::adjust_final_sum`]). A number is an addition, 0 included, and a direct
    // argument is a number. Excel 16.0.20625 (sweep280 stats r7 avga1, avga2; 1, 2^-50 and -1 in
    // C1:C3): `=AVERAGEA(C1:C3,E1)` is 2^-52 with 0 in E1, 0 with "0", "", "txt" or FALSE in E1,
    // (1+2^-50)/4 with TRUE; `=AVERAGEA(C1:C3,{"a"})` is 0, `=AVERAGEA(C1:C3,0)` and
    // `=AVERAGEA(C1:C3,FALSE)` 2^-52.
    let read = direct_first(&site, arguments)
        .and_then(|()| {
            each_value(&site, arguments, services, &mut |index, origin, value| {
                if is_held_array(origin, value) {
                    held_array = true;
                    return Ok(());
                }
                let Some(n) = number_of(&site, held, index, origin, value)? else {
                    return Ok(());
                };
                counted += 1;
                let addend = match value.core_ref() {
                    _ if origin == Origin::Direct => Some(n),
                    CoreRef::Logical(true) => Some(1.0),
                    CoreRef::Text(_) | CoreRef::Logical(false) => None,
                    _ => Some(n),
                };
                if let Some(n) = addend {
                    last_left = total;
                    total = site.add(total, n)?;
                }
                Ok(())
            })
        })
        .and_then(|()| held_arrays_last(held_array));
    let sum = RunningSum { total, last_left, numbers: counted };
    if let (Some(area), true) = (shared, read.is_ok())
        && let Some(cells) = services.cells()
    {
        cells.keep_sum(area, sum);
    }
    Site::finish(read.and_then(|()| mean_of(sum)))
}

/// MIN: the smallest number, or 0 when there is none. Choosing one number needs no rounding.
fn min(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let lotus = lotus_direct(arguments, services);
    extreme(MIN, Held::Numbers, |n, best| n < best, lotus.as_deref().unwrap_or(arguments), services)
}

/// MAX: the largest number, or 0 when there is none.
fn max(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let lotus = lotus_direct(arguments, services);
    extreme(MAX, Held::Numbers, |n, best| n > best, lotus.as_deref().unwrap_or(arguments), services)
}

/// MINA: MIN, with held text read as 0 and held logicals as 1 and 0.
fn mina(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    extreme(MINA, Held::Values, |n, best| n < best, arguments, services)
}

/// MAXA: MAX, with held text read as 0 and held logicals as 1 and 0.
fn maxa(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    extreme(MAXA, Held::Values, |n, best| n > best, arguments, services)
}

fn extreme(
    id: FunctionId,
    held: Held,
    replaces: fn(f64, f64) -> bool,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(id, services);
    // A reference an array of references holds is read as its first cell, by MIN, MAX, MINA and
    // MAXA alike (Excel 16.0.20625, sweep280 stats r7 held1).
    let held_references = match read_held_references(&site, services, arguments, HeldReference::FirstCell) {
        Ok(held) => held,
        Err(exit) => return Site::finish(Err(exit)),
    };
    let arguments: &[CalcValue] = held_references.as_deref().unwrap_or(arguments);
    let mut best: Option<CalcValue> = None;
    let mut held_array = false;
    let read = direct_first(&site, arguments).and_then(|()| {
        each_value(&site, arguments, services, &mut |index, origin, value| {
            if is_held_array(origin, value) {
                held_array = true;
                return Ok(());
            }
            let Some(n) = number_of(&site, held, index, origin, value)? else {
                return Ok(());
            };
            let replace = if let Some(best) = &best
                && (best.is_excel_overflow() || value.is_excel_overflow())
            {
                let order = super::comparison::overflow_numbers(
                    &site,
                    n,
                    best.as_number().expect("selected number"),
                )?;
                if id == MIN || id == MINA {
                    order.is_lt()
                } else {
                    order.is_gt()
                }
            } else {
                best.as_ref().is_none_or(|best| {
                    let prior = best.as_number().expect("selected number");
                    replaces(n, prior)
                })
            };
            if replace {
                best = Some(if value.is_excel_overflow() {
                    value.clone()
                } else {
                    CalcValue::number(n)
                });
            }
            Ok(())
        })
    });
    Site::finish(read.and_then(|()| held_arrays_last(held_array)).and_then(|()| match best {
        Some(value) if value.is_excel_overflow() => Ok(value),
        Some(value) => super::kit::out_with_subnormal(&site, Ok(value.as_number().expect("selected number"))),
        None => site.number(0.0),
    }))
}

/// COUNT: how many numbers there are. A held number counts; a direct argument counts when it is
/// a number, a logical, text that reads as a number, or omitted (read as 0). Nothing else counts,
/// and an error is not the result. Counting needs no rounding.
fn count(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let lotus = lotus_direct(arguments, services);
    let arguments = lotus.as_deref().unwrap_or(arguments);
    let site = Site::new(COUNT, services);
    let mut counted = 0u64;
    let read_through = read_through_held_arrays(arguments);
    let arguments: &[CalcValue] = read_through.as_deref().unwrap_or(arguments);
    let held = match read_held_references(&site, services, arguments, HeldReference::NoNumber) {
        Ok(held) => held,
        Err(exit) => return Site::finish(Err(exit)),
    };
    let arguments: &[CalcValue] = held.as_deref().unwrap_or(arguments);
    let read = each_value(&site, arguments, services, &mut |index, origin, value| {
        if counts_as_number(&site, index, origin, value)? {
            counted += 1;
        }
        Ok(())
    });
    Site::finish(read.and_then(|()| site.number(counted as f64)))
}

fn counts_as_number(
    site: &Site<'_>,
    index: usize,
    origin: Origin,
    value: &CalcValue,
) -> Step<bool> {
    match (origin, value.core_ref()) {
        (_, CoreRef::Number(_)) => finite(site, index, value).map(|()| true),
        (Origin::Direct, CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Missing) => Ok(true),
        // Whether the text reads as a number decides; its value is not used, so nothing rounds.
        (Origin::Direct, CoreRef::Text(_)) => match site.plain_number(value) {
            Ok(Numeric::Decimal(decimal)) => match decimal.nearest() {
                Ok(_) => Ok(true),
                // Decimal text beyond the range Excel reads is no number, not an error.
                Err(Stop::Error(_)) => Ok(false),
                Err(stop) => Err(site.stop(stop, Some(index))),
            },
            Ok(Numeric::Number(_)) => Ok(true),
            Err(Stop::Error(_)) => Ok(false),
            // Text coercion alone does not read (a date without a year, dc-bd5: COUNT("1/2") is
            // 1): read as VALUE reads it under the call's environment.
            Err(Stop::NotModelled) => match site.coerced_text(index, value) {
                Ok(Some(_)) => Ok(true),
                Ok(None) => Err(site.not_modelled(Some(index))),
                Err(Exit::Error(_)) => Ok(false),
                Err(exit) => Err(exit),
            },
        },
        (_, CoreRef::Array(_) | CoreRef::Reference(_)) => Err(site.not_modelled(Some(index))),
        (_, CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Error(_))
        | (Origin::Held | Origin::Element, CoreRef::Empty | CoreRef::Missing) => Ok(false),
    }
}

/// COUNTA: how many values there are. Every direct argument counts, an omitted one included, and
/// every element of an array, a blank one included; a cell of a reference counts unless it is
/// blank, so empty text and an error count. Counting needs no rounding. A blank is no value only
/// as a cell: an array a function built from cells keeps their blanks as elements (Excel
/// 16.0.20625, lane cf-stats, 2026-12-16, A1:A4 holding 3, 1, a blank and 2: `=COUNTA(A1:A4)` is
/// 3 and `=COUNTA(SORT(A1:A4))`, `=COUNTA(FILTER(A1:A4,{1;1;1;1}))` and
/// `=COUNTA(VSTACK(A1:A4))` 4, `=COUNTA(VSTACK(A3,A3))` 2, while `=COUNTA(IF(TRUE,A3:A4))`, a
/// reference, is 1).
fn counta(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(COUNTA, services);
    let mut counted = 0u64;
    let read_through = read_through_held_arrays(arguments);
    let arguments: &[CalcValue] = read_through.as_deref().unwrap_or(arguments);
    let held = match read_held_references(&site, services, arguments, HeldReference::Counted) {
        Ok(held) => held,
        Err(exit) => return Site::finish(Err(exit)),
    };
    let arguments: &[CalcValue] = held.as_deref().unwrap_or(arguments);
    let read = each_value(&site, arguments, services, &mut |index, origin, value| {
        match (origin, value.core_ref()) {
            (_, CoreRef::Number(_)) => finite(&site, index, value)?,
            (Origin::Held, CoreRef::Empty | CoreRef::Missing) => return Ok(()),
            (_, CoreRef::Array(_) | CoreRef::Reference(_)) => {
                return Err(site.not_modelled(Some(index)));
            }
            (_, CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Error(_))
            | (Origin::Direct | Origin::Element, CoreRef::Empty | CoreRef::Missing) => {}
        }
        counted += 1;
        Ok(())
    });
    Site::finish(read.and_then(|()| site.number(counted as f64)))
}

/// A number a count reads: a finite one, or one past the double range, which counts as the
/// number it is (Excel 16.0.20625, sweep280 stats overflow: `=COUNT(VSTACK(B1,1,2))` and
/// `=COUNTA(C1:C3)` are 3 with B1 and C1 = ROUND(8E+307*2,-308)). Any other NaN or an infinity is
/// no worksheet value and is refused.
fn finite(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<()> {
    if value.as_number().is_some_and(f64::is_finite) || value.is_excel_overflow() {
        Ok(())
    } else {
        Err(site.not_modelled(Some(index)))
    }
}

/// COUNTBLANK: the cells of its reference, a single area, that are blank or hold empty text: the
/// area's size less the cells the reader visits with any other value, so the cost follows the
/// reader's visits and not the area's size, and a blank cell the reader visits as Empty counts
/// as blank. A reader that visits more such cells than the area holds breaks its contract and
/// cannot supply the area. A reference of several areas is #VALUE! (dc-bd5: COUNTBLANK((A5,A6))).
/// A computed scalar is #VALUE!; calc-fml lifts computed arrays over this scalar rule (W111
/// count-family and w089-axis-reference-vs-array-variant readings in OxFunc-Evidence).
fn countblank(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(COUNTBLANK, services);
    Site::finish(blanks(&site, &arguments[0], services))
}

fn blanks(
    site: &Site<'_>,
    argument: &CalcValue,
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    // A LAMBDA is no reference (Excel 16.0.20625, sweep280 stats r12 s23: `=COUNTBLANK(LAMBDA(x,x))`
    // is #VALUE!).
    if argument.callable_value().is_some() {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    let reference = match argument.core_ref() {
        CoreRef::Reference(reference) => reference,
        CoreRef::Error(code) => return Err(Exit::Error(code)),
        // Retained fn2 q187: an omitted optional LAMBDA parameter is #VALUE!.
        CoreRef::Missing => return Err(Exit::Error(WorksheetErrorCode::Value)),
        // Array evaluation belongs to calc-fml.
        CoreRef::Array(_) => {
            return Err(Exit::Fault(FunctionFault::ReferenceRequired {
                id: site.id(),
                index: 0,
            }));
        }
        _ => return Err(Exit::Error(WorksheetErrorCode::Value)),
    };
    let [area] = reference.areas() else {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    };
    // A range of a workbook that is not open is counted on the link's cached values, not #VALUE!
    // (Excel 16.0.20527, calc-host tests/fixtures/dc_ylr: `=COUNTBLANK([1]Sheet1!A1:C3)` with the
    // other book absent is 3).
    let cells = reader(site, services, 0)?;
    let mut held = 0u64;
    read_reference(site, cells, reference, 0, &mut |_, _, value| {
        let blank = match value.core_ref() {
            CoreRef::Empty | CoreRef::Missing => true,
            CoreRef::Text(text) => text.len_utf16_code_units() == 0,
            _ => false,
        };
        held += u64::from(!blank);
        Ok(())
    })?;
    let blank = area.cell_count().checked_sub(held).ok_or(Exit::Fault(
        FunctionFault::ReferenceUnreadable {
            id: site.id(),
            index: 0,
        },
    ))?;
    let blank = blank + countblank_block_overcount(cells, *area);
    // At most 2^34 cells, which binary64 holds exactly.
    site.number(blank as f64)
}

/// Excel's COUNTBLANK counts whole empty 16-row blocks (rows 1-16, 17-32, ...): when the first
/// or last row of the area lies in a block that holds no cell in any column and no hidden row, and the
/// sheet's used range goes on above and below that block and reaches a column of the area, the blank cells of the rest of the block, in the area's columns, are
/// counted too (dc-nvvb9; Excel 16.0.20625.20108, eg2 probes: sheet W with A1 and A5000,
/// =COUNTBLANK(W!A1:C401) is 1247 for 1202 blanks; a sheet with no cell below the block counts
/// exactly). The rest is the rows of the block outside the area. A reader that cannot say
/// (it does not know the area's place, or which rows hold a cell) leaves the count exact: the
/// witness banks and oracle fixtures read whole sheets through such readers, and Excel counts
/// them exactly (refusing there turned 55 pinned witness rows that equal Excel into refusals,
/// sweep280 stats r12).
fn countblank_block_overcount(
    cells: &mut dyn CellReader,
    area: GridArea,
) -> u64 {
    const BLOCK: u32 = 16;
    if !cells.reference_positions_known() {
        return 0;
    }
    let (top, bottom) = (area.first().row(), area.last().row());
    let columns = u64::from(area.column_count());
    let sheet = area.sheet();
    let block_start = |row: u32| (row - 1) / BLOCK * BLOCK + 1;
    let part = |top, left, bottom, right| {
        let cell = |row, column| CellKey::new(sheet, row, column).expect("a cell of the sheet");
        GridArea::new(cell(top, left), cell(bottom, right)).expect("an ordered area")
    };
    let mut extra = 0u64;
    let mut seen: Vec<u32> = Vec::new();
    for edge in [top, bottom] {
        let start = block_start(edge);
        if seen.contains(&start) {
            continue;
        }
        seen.push(start);
        let end = start + BLOCK - 1;
        // The rows of this block outside the area.
        let inside = u64::from(end.min(bottom) - start.max(top) + 1);
        let outside = u64::from(BLOCK) - inside;
        if outside == 0 {
            continue;
        }
        if cells.holds_a_cell(part(start, 1, end, MAX_COLUMNS)) != Some(false) {
            continue;
        }
        let mut holds = |part: GridArea| cells.holds_a_cell(part) == Some(true);
        if start > 1
            && end < MAX_ROWS
            && holds(part(end + 1, 1, MAX_ROWS, MAX_COLUMNS))
            && holds(part(1, 1, start - 1, MAX_COLUMNS))
            && holds(part(1, 1, MAX_ROWS, area.last().column()))
            && holds(part(1, area.first().column(), MAX_ROWS, MAX_COLUMNS))
        {
            extra += outside * columns;
        }
    }
    extra
}

/// SUMPRODUCT: its arguments, all of one shape, multiplied entry by entry and the products added
/// from 0, in row-major order. An entry that is not a number is 0, and an error entry is the
/// result after every argument is admitted. Scalar errors, single-cell reference errors and
/// blank arguments fail admission.
/// A scalar argument is a 1-by-1 array. Arguments of different shapes are #VALUE! after held
/// errors are checked. A reference of several areas is #VALUE! (dc-bd5: SUMPRODUCT((A1,A7))).
///
/// An entry where some argument holds no number is 0 and is not multiplied, so a number past the
/// double range beside text adds nothing (Excel 16.0.20625, sweep280 stats overflow:
/// `=SUMPRODUCT(VSTACK(B1,1,2),{"a";2;4})` is 10 with B1 = ROUND(8E+307*2,-308), while
/// `=SUMPRODUCT(VSTACK(B1,1,2),{1;2;4})` is #NUM!); for other numbers that 0 is the product the
/// multiplication would give (a zero total's sign aside, which the published +0 removes). So only
/// the entries where every argument holds a number are multiplied, and a whole column costs what
/// the reader visits in it.
fn sumproduct(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(SUMPRODUCT, services);
    Site::finish(products(&site, arguments, services))
}

/// One SUMPRODUCT argument as an array: its shape and the numbers it holds by row-major offset,
/// in increasing order. Every other entry is 0.
struct Factor {
    rows: u64,
    columns: u64,
    numbers: Vec<(u64, f64)>,
    held_error: Option<WorksheetErrorCode>,
}

fn products(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    // The arguments are read in turn (CellReading::InTurn): once a range has given an error, which
    // is the answer, no later range is read (Excel 16.0.20625, sweep280 stats r3 order1, 2026-12-17:
    // with 1 and #N/A in B2:C2 and 5 in F2, `=SUMPRODUCT(B2:C2,E2:F2)` in E2 is #N/A, where reading
    // E2 would be circular). A later value given directly is still taken, before that answer.
    let in_turn = super::kit::reading(site) == calc_catalogue::CellReading::InTurn;
    let mut factors: Vec<Factor> = Vec::with_capacity(arguments.len());
    for (index, argument) in arguments.iter().enumerate() {
        let unread = match argument.core_ref() {
            CoreRef::Reference(reference) if in_turn && factors.iter().any(|f| f.held_error.is_some()) => {
                match reference.areas() {
                    [area] if area.cell_count() > 1 => Some(*area),
                    _ => None,
                }
            }
            _ => None,
        };
        factors.push(match unread {
            Some(area) => Factor {
                rows: u64::from(area.row_count()),
                columns: u64::from(area.column_count()),
                numbers: Vec::new(),
                held_error: None,
            },
            None => factor(site, index, argument, services)?,
        });
    }
    if let Some(code) = factors.iter().find_map(|factor| factor.held_error) {
        return Err(Exit::Error(code));
    }
    let shape = (factors[0].rows, factors[0].columns);
    if factors.iter().any(|f| (f.rows, f.columns) != shape) {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    let mut next = vec![0usize; factors.len()];
    let mut total = 0.0;
    while let Some(offset) = factors
        .iter()
        .zip(&next)
        .filter_map(|(f, &at)| f.numbers.get(at).map(|&(offset, _)| offset))
        .min()
    {
        let mut entry: Option<Option<f64>> = None;
        for (f, at) in factors.iter().zip(next.iter_mut()) {
            let value = match f.numbers.get(*at) {
                Some(&(held, value)) if held == offset => {
                    *at += 1;
                    Some(value)
                }
                _ => None,
            };
            entry = Some(match (entry, value) {
                (None, value) => value,
                (Some(Some(running)), Some(value)) => Some(times(site, running, value)?),
                (Some(_), _) => None,
            });
        }
        if let Some(Some(product)) = entry {
            total = site.add(total, product)?;
        }
    }
    // Each product below the normal range is 0 ([`times`]), the sum keeps one (Excel 16.0.20625,
    // sweep280 stats r11 s17 and s17b, G1 = 1.5*2^-1022-2^-1022: `=SUMPRODUCT(G1)` and
    // `=SUMPRODUCT({1;1},VSTACK(1.5*2^-1022,0-2^-1022))` are 2^-1023, `=SUMPRODUCT(G1,1)` 0).
    super::kit::out_with_subnormal(site, Ok(total))
}

fn factor(
    site: &Site<'_>,
    index: usize,
    argument: &CalcValue,
    services: &mut EvalServices<'_>,
) -> Step<Factor> {
    let entry = |value: &CalcValue| number_of(site, Held::Numbers, index, Origin::Held, value);
    match argument.core_ref() {
        CoreRef::Reference(reference) => {
            let [area] = reference.areas() else {
                return Err(Exit::Error(WorksheetErrorCode::Value));
            };
            let (first, columns) = (area.first(), u64::from(area.column_count()));
            let cells = reader(site, services, index)?;
            let mut numbers: Vec<(u64, f64)> = Vec::new();
            let single_cell = area.row_count() == 1 && area.column_count() == 1;
            let mut single_blank = single_cell;
            let read = read_reference(site, cells, reference, index, &mut |_, key, value| {
                if !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
                    single_blank = false;
                }
                let Some(n) = entry(value)? else {
                    return Ok(());
                };
                let offset = u64::from(key.row() - first.row()) * columns
                    + u64::from(key.column() - first.column());
                if numbers.last().is_some_and(|&(last, _)| last >= offset) {
                    // Cells out of row-major order: the reader breaks its contract.
                    return Err(Exit::Fault(FunctionFault::ReferenceUnreadable {
                        id: site.id(),
                        index,
                    }));
                }
                numbers.push((offset, n));
                Ok(())
            });
            let held_error = match read {
                Ok(()) => None,
                Err(Exit::Error(code)) if !single_cell => Some(code),
                Err(exit) => return Err(exit),
            };
            // Excel 16.0.20527: a single empty referenced cell is #VALUE!,
            // while empty entries in a multi-cell reference contribute zero.
            if single_blank {
                return Err(Exit::Error(WorksheetErrorCode::Value));
            }
            Ok(Factor {
                rows: u64::from(area.row_count()),
                columns,
                numbers,
                held_error,
            })
        }
        CoreRef::Array(array) => {
            let mut numbers = Vec::new();
            let mut held_error = None;
            for (offset, element) in array.iter_row_major().enumerate() {
                // An array an element holds (dc-h9u) is no number.
                if element.as_array().is_some() && element.callable_value().is_none() {
                    continue;
                }
                if element.callable_value().is_some() {
                    held_error = Some(WorksheetErrorCode::Value);
                    break;
                }
                match entry(element) {
                    Ok(Some(n)) => numbers.push((offset as u64, n)),
                    Ok(None) => {}
                    Err(Exit::Error(code)) => {
                        held_error = Some(code);
                        break;
                    }
                    Err(exit) => return Err(exit),
                }
            }
            let shape = array.shape();
            Ok(Factor {
                rows: shape.rows as u64,
                columns: shape.cols as u64,
                numbers,
                held_error,
            })
        }
        _ if argument.callable_value().is_some() => Err(Exit::Error(WorksheetErrorCode::Value)),
        CoreRef::Empty | CoreRef::Missing => Err(Exit::Error(WorksheetErrorCode::Value)),
        CoreRef::Number(_) | CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Error(_) => {
            Ok(Factor {
                rows: 1,
                columns: 1,
                numbers: entry(argument)?.map(|n| (0, n)).into_iter().collect(),
                held_error: None,
            })
        }
    }
}

/// `a * b` at an arithmetic site; a product below binary64's normal range is 0, as Excel flushes
/// it (dc-bd5).
pub(super) fn times(site: &Site<'_>, a: f64, b: f64) -> Step<f64> {
    let product = site.multiply(a, b)?;
    if product.is_subnormal() {
        Ok(0.0)
    } else {
        Ok(product)
    }
}

/// Whether an array argument holds an array in a cell (dc-h9u).
fn holds_held_arrays(arguments: &[CalcValue]) -> bool {
    arguments.iter().any(|argument| {
        argument.callable_value().is_none()
            && argument
                .as_array()
                .is_some_and(|array| array.holds_arrays())
    })
}

/// The arguments with each array argument that holds arrays in its cells read through: the held
/// arrays' elements in the place of the cell, in row-major order, as one row (dc-h9u: SUM, COUNT
/// and COUNTA read a held array's elements as the outer array's); `None`, allocating nothing,
/// when no argument holds one.
pub(super) fn read_through_held_arrays(arguments: &[CalcValue]) -> Option<Vec<CalcValue>> {
    if !holds_held_arrays(arguments) {
        return None;
    }
    let read = arguments
        .iter()
        .map(|argument| match argument.as_array() {
            Some(array) if argument.callable_value().is_none() && array.holds_arrays() => {
                let mut flat = Vec::new();
                flatten(array, &mut flat);
                let shape = crate::value::ArrayShape {
                    rows: 1,
                    cols: flat.len(),
                };
                CalcValue::array(CalcArray::new(shape, flat).expect("at least one element"))
            }
            _ => argument.clone(),
        })
        .collect();
    Some(read)
}

fn flatten(array: &CalcArray, out: &mut Vec<CalcValue>) {
    for element in array.iter_row_major() {
        match element.as_array() {
            Some(held) if element.callable_value().is_none() => flatten(held, out),
            _ => out.push(element.clone()),
        }
    }
}

/// How an aggregate reads a reference an array argument holds (dc-b1l: OFFSET or INDIRECT lifted
/// over an array; Excel 16.0.20527, 2026-10-30).
#[derive(Clone, Copy, PartialEq, Eq)]
enum HeldReference {
    /// As the value of its first cell (SUM, AVERAGE, MAX: `=SUM(OFFSET(A1,{0;1;2},0,2))` is 6
    /// over 1..6 in A1:A6).
    FirstCell,
    /// As no number (COUNT: `=COUNT(OFFSET(A1,{0,1,2},0))` is 0).
    NoNumber,
    /// As a value (COUNTA: 3 for the same).
    Counted,
}

/// The arguments with each reference an array argument holds read by `how`; `None`, allocating
/// nothing, when no array argument holds one.
fn read_held_references(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    arguments: &[CalcValue],
    how: HeldReference,
) -> Step<Option<Vec<CalcValue>>> {
    let holds = |argument: &CalcValue| {
        argument.callable_value().is_none()
            && argument.as_array().is_some_and(|array| {
                array
                    .iter_row_major()
                    .any(|element| matches!(element.core_ref(), CoreRef::Reference(_)))
            })
    };
    if !arguments.iter().any(holds) {
        return Ok(None);
    }
    let mut read = Vec::with_capacity(arguments.len());
    for (index, argument) in arguments.iter().enumerate() {
        let Some(array) = argument.as_array().filter(|_| holds(argument)) else {
            read.push(argument.clone());
            continue;
        };
        let mut cells = Vec::with_capacity(array.cell_count());
        for element in array.iter_row_major() {
            let CoreRef::Reference(reference) = element.core_ref() else {
                cells.push(element.clone());
                continue;
            };
            cells.push(match how {
                HeldReference::NoNumber => {
                    CalcValue::text(crate::value::ExcelText::from_utf16_code_units(Vec::new()))
                }
                HeldReference::Counted => CalcValue::logical(true),
                HeldReference::FirstCell => {
                    let first = reference.areas()[0].first();
                    let mut value = CalcValue::empty();
                    let cells_reader = reader(site, services, index)?;
                    cells_reader
                        .read_area(GridArea::cell(first), &mut |_, held| {
                            value = held.clone();
                            ControlFlow::Break(())
                        })
                        .map_err(|Unreadable| {
                            Exit::Fault(FunctionFault::ReferenceUnreadable {
                                id: site.id(),
                                index,
                            })
                        })?;
                    value
                }
            });
        }
        read.push(CalcValue::array(
            CalcArray::new(array.shape(), cells).expect("the array's own shape"),
        ));
    }
    Ok(Some(read))
}

/// Where a value an aggregate reads comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    /// A direct argument.
    Direct,
    /// A cell of a reference argument.
    Held,
    /// An element of an array argument.
    Element,
}

/// How an aggregate reads the values that a reference or an array holds.
#[derive(Clone, Copy)]
pub(super) enum Held {
    /// Numbers only: text, logicals and blank cells are skipped.
    Numbers,
    /// [`Held::Numbers`], except that a logical in a reference is 1 or 0: SUM under the Lotus evaluation option.
    NumbersAndLogicals,
    /// MODE skips text/logicals, but a direct blank or omission is #VALUE!.
    /// A single-cell reference follows that scalar rule; larger ranges skip blanks.
    ModeNumbers,
    /// The A-suffixed rule: in a reference, text is 0, TRUE is 1 and FALSE is 0; blank cells are
    /// skipped. In an array text and logicals are skipped (dc-bd5: Excel 16.0.20527 gives
    /// MAXA({-1,"a"}) -1, MINA({1,TRUE}) 1, STDEVA({1,"a",3}) 1.414... and VARA({1,TRUE,3}) 2).
    Values,
    /// AVERAGEA's rule: [`Held::Values`], except that text in an array is 0 (dc-bd5: Excel
    /// 16.0.20527 gives AVERAGEA({1,"2",TRUE}) and AVERAGEA({1,"a"}) 0.5, AVERAGEA({1,TRUE}) 1).
    AverageValues,
}

/// The number that `value`, of argument `index`, gives an aggregate that reads held values by
/// `held`, or `None` when the value is skipped. A direct argument goes through worksheet number
/// coercion, which converts text that reads as a number at an arithmetic site.
///
/// A number past the double range ([`CalcValue::is_excel_overflow`]) is a number, given directly
/// or held, and is handed on as the NaN it is stored as: reading it is no error, so a text, an
/// error or another number after it still decides, and the function that uses it gives Excel's
/// answer where it does (an arithmetic result that is no number is #NUM! where it is published, an
/// order places it past every number). Excel 16.0.20625 (sweep280 stats overflow, B1 =
/// ROUND(8E+307*2,-308)): `=SUM(B1,"x")` and `=AVERAGE("x",B1)` are #VALUE!,
/// `=SUM(VSTACK(B1,1,NA()))` #N/A, `=SUM(B1,1)` #NUM!, `=COUNT(B1,1)` 2, `=MEDIAN(VSTACK(B1,1,2))`
/// 2 and `=MODE(B1,B1)` B1.
pub(super) fn number_of(
    site: &Site<'_>,
    held: Held,
    index: usize,
    origin: Origin,
    value: &CalcValue,
) -> Step<Option<f64>> {
    if value.is_excel_overflow() {
        return Ok(value.as_number());
    }
    if matches!(held, Held::ModeNumbers)
        && matches!(value.core_ref(), CoreRef::Text(_) | CoreRef::Logical(_))
    {
        return Ok(None);
    }
    if origin == Origin::Direct {
        if matches!(held, Held::ModeNumbers)
            && matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing)
        {
            return Err(Exit::Error(WorksheetErrorCode::Value));
        }
        return site.number_argument(index, value).map(Some);
    }
    match (held, value.core_ref()) {
        (_, CoreRef::Number(n)) => site.argument(index, coerce::operand(n)).map(Some),
        (_, CoreRef::Error(code)) => Err(Exit::Error(code)),
        (Held::AverageValues, CoreRef::Text(_)) => Ok(Some(0.0)),
        (Held::Values, CoreRef::Text(_)) if origin == Origin::Held => Ok(Some(0.0)),
        (Held::Values | Held::AverageValues | Held::NumbersAndLogicals, CoreRef::Logical(b)) if origin == Origin::Held => {
            Ok(Some(if b { 1.0 } else { 0.0 }))
        }
        (Held::Values | Held::AverageValues, CoreRef::Text(_) | CoreRef::Logical(_)) => Ok(None),
        (
            Held::Numbers | Held::NumbersAndLogicals | Held::ModeNumbers,
            CoreRef::Text(_) | CoreRef::Logical(_),
        )
        | (_, CoreRef::Empty | CoreRef::Missing) => Ok(None),
        // An array an array holds: the readers decide it ([`held_arrays_last`]).
        (_, CoreRef::Array(_)) => Err(Exit::Error(WorksheetErrorCode::NA)),
        (_, CoreRef::Reference(_)) => Err(site.not_modelled(Some(index))),
    }
}

/// Calls `take` with every number the arguments give, in the reading order. An array an array
/// holds (a GROUPBY result's cell, dc-h9u) gives no number and makes the result #N/A once every
/// value is read without an error, an error read after it included ([`held_arrays_last`]).
pub(super) fn each_number(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    held: Held,
    take: &mut dyn FnMut(f64) -> Step<()>,
) -> Step<()> {
    let mut held_array = false;
    read_values(
        site,
        arguments,
        services,
        matches!(held, Held::ModeNumbers),
        &mut |index, origin, value| {
            if is_held_array(origin, value) {
                held_array = true;
                return Ok(());
            }
            match number_of(site, held, index, origin, value)? {
                Some(n) => take(n),
                None => Ok(()),
            }
        },
    )?;
    held_arrays_last(held_array)
}

/// Whether `value` is an array that an array argument holds in a cell (dc-h9u).
fn is_held_array(origin: Origin, value: &CalcValue) -> bool {
    origin != Origin::Direct && value.as_array().is_some() && value.callable_value().is_none()
}

/// The #N/A of an array an array holds, decided after every value is read: an error any argument
/// holds comes first, before it or after it (Excel 16.0.20625, sweep280 stats, G =
/// GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0): `=MIN(G,VSTACK(1,1/0))`,
/// `=MIN(VSTACK(1,1/0),G)`, `=PRODUCT(1/0,G)`, `=MAX(G,1/0)`, `=AVERAGE(1/0,G)` and
/// `=VAR(G,VSTACK(1,1/0))` are #DIV/0!, `=AVERAGEA(G,"x")` #VALUE!; `=KURT(G)`, `=NPV(0.1,G)`,
/// `=Z.TEST(G,1)`, `=STDEVP(G)` and `=MODE(G)` #N/A).
pub(super) fn held_arrays_last(held_array: bool) -> Step<()> {
    if held_array {
        Err(Exit::Error(WorksheetErrorCode::NA))
    } else {
        Ok(())
    }
}

/// Calls `visit` with every value of the arguments in the reading order: a direct argument as
/// itself, and each value a reference or an array holds. Stops at the first step that is not
/// `Ok`.
pub(super) fn each_value(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    visit: &mut dyn FnMut(usize, Origin, &CalcValue) -> Step<()>,
) -> Step<()> {
    read_values(site, arguments, services, false, visit)
}

/// MODE's direct arguments read before any range cell (dc-nmuis, Excel 16.0.20625.20174 through
/// Touchstone, lane fxo3, 2026-12-12): a scalar or a single cell that is an error is the answer,
/// and a blank single cell is #VALUE!, in the order given, before an error inside a range
/// (MODE(C1:C5,G1) with #NAME? in C4 and #N/A in G1 is #N/A, MODE(C1:C5,B1) with B1 blank
/// #VALUE!; MODE, MODE.SNGL and MODE.MULT alike, 81 of 81 probes). MODE takes arrays, so a
/// reference of several areas is #VALUE! in that order too (Excel 16.0.20625, lane cf-stats:
/// `=MODE((A1,A1))`, `=MODE((A1:A2,B1:B3),#N/A)` and `=MODE(D1:D3,(A1,A1))` with #DIV/0! in D2
/// are #VALUE!, `=MODE(#N/A,(A1:A2,B1:B3))` is #N/A).
pub(super) fn mode_direct_first(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Step<()> {
    for (index, argument) in arguments.iter().enumerate() {
        match argument.core_ref() {
            _ if argument.callable_value().is_some() => {}
            CoreRef::Array(_) => {}
            CoreRef::Reference(reference) if reference.areas().len() > 1 => {
                return Err(Exit::Error(WorksheetErrorCode::Value));
            }
            CoreRef::Reference(reference) => {
                if let Some(value) = single_cell(site, services, index, reference)? {
                    number_of(site, Held::ModeNumbers, index, Origin::Direct, &value)?;
                }
            }
            _ => {
                number_of(site, Held::ModeNumbers, index, Origin::Direct, argument)?;
            }
        }
    }
    Ok(())
}

/// The value of a reference that is one cell, or `None` for a larger one. A sparse reader need
/// not visit a blank cell, so the value is Empty until one is visited.
fn single_cell(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    index: usize,
    reference: &ReferenceLike,
) -> Step<Option<CalcValue>> {
    if !matches!(reference.areas(), [area] if area.row_count() == 1 && area.column_count() == 1) {
        return Ok(None);
    }
    let cells = reader(site, services, index)?;
    let mut value = CalcValue::empty();
    read_reference(site, cells, reference, index, &mut |_, _, held| {
        value = held.clone();
        Ok(())
    })?;
    Ok(Some(value))
}

/// MODE's scalar-cell rule uses the same reader and argument order.
fn read_values(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    scalar_references: bool,
    visit: &mut dyn FnMut(usize, Origin, &CalcValue) -> Step<()>,
) -> Step<()> {
    for (index, argument) in arguments.iter().enumerate() {
        match argument.core_ref() {
            CoreRef::Reference(reference) => {
                if scalar_references && let Some(value) = single_cell(site, services, index, reference)? {
                    visit(index, Origin::Direct, &value)?;
                } else {
                    let cells = reader(site, services, index)?;
                    for &area in reference.areas() {
                        read_values_of(site, cells, area, index, &mut |value| visit(index, Origin::Held, value))?;
                    }
                }
            }
            CoreRef::Array(array) => {
                for element in array.iter_row_major() {
                    if element.callable_value().is_some() {
                        visit(index, Origin::Element, &CalcValue::error(WorksheetErrorCode::Value))?;
                    } else {
                        visit(index, Origin::Element, element)?;
                    }
                }
            }
            // A LAMBDA is the one-element array holding it, and its element, as any LAMBDA an
            // array holds, is #VALUE! read as a number (`=SUM(HSTACK(LAMBDA(x,x),1))`; Excel 16.0.20625, lane cf-stats: `=SUM(D1:D3,LAMBDA(x,x))` with #DIV/0! in
            // D2 is #DIV/0!, as are STDEV, VAR, SKEW, MEDIAN and MODE of the same, while
            // `=SUM({1,#N/A},"x")` is #VALUE!; `=COUNT(LAMBDA(x,x))` is 0, `=COUNTA(..)` 1).
            _ if argument.callable_value().is_some() => {
                visit(index, Origin::Element, &CalcValue::error(WorksheetErrorCode::Value))?;
            }
            _ => visit(index, Origin::Direct, argument)?,
        }
    }
    Ok(())
}

/// Calls `visit` with each value the cells of `area` hold, in reading order: from an earlier read of all of
/// it where the reader kept one, and leaving this one where another call asked for the same cells before.
fn read_values_of(
    site: &Site<'_>,
    cells: &mut dyn CellReader,
    area: GridArea,
    index: usize,
    visit: &mut dyn FnMut(&CalcValue) -> Step<()>,
) -> Step<()> {
    let reference = ReferenceLike::area(area);
    if area.cell_count() < 2 {
        return read_reference(site, cells, &reference, index, &mut |_, _, value| visit(value));
    }
    if let Some(held) = cells.shared_cells(area, true) {
        return held.cells().iter().try_for_each(|(_, value)| visit(value));
    }
    if !cells.wants_cells(area) {
        return read_reference(site, cells, &reference, index, &mut |_, _, value| visit(value));
    }
    let (first, width) = (area.first(), u64::from(area.column_count()));
    let mut held = Vec::new();
    read_reference(site, cells, &reference, index, &mut |_, key, value| {
        if !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
            let at = u64::from(key.row() - first.row()) * width + u64::from(key.column() - first.column());
            held.push((at, value.clone()));
        }
        visit(value)
    })?;
    cells.keep_cells(area, std::sync::Arc::new(crate::call::HeldCells::new(held)));
    Ok(())
}

/// The services' cell reader, which a kernel needs to read the reference at argument `index`.
pub(super) fn reader<'a, 's>(
    site: &Site<'_>,
    services: &'a mut EvalServices<'s>,
    index: usize,
) -> Step<&'a mut (dyn CellReader + 's)> {
    services
        .cells()
        .ok_or(Exit::Fault(FunctionFault::ReferenceUnreadable {
            id: site.id(),
            index,
        }))
}

/// Reads the held cells of every area of `reference`, the argument at `index`, in its order:
/// `visit` receives each cell's area, key and value. A reader that refuses an area, or visits a
/// cell outside it, cannot supply the area, and the call ends in ReferenceUnreadable.
pub(super) fn read_reference(
    site: &Site<'_>,
    cells: &mut dyn CellReader,
    reference: &ReferenceLike,
    index: usize,
    visit: &mut dyn FnMut(GridArea, CellKey, &CalcValue) -> Step<()>,
) -> Step<()> {
    read_reference_by(site, cells, reference, index, false, visit)
}

/// [`read_reference`], by [`CellReader::read_ready_area`] with `ready`.
pub(super) fn read_reference_by(
    site: &Site<'_>,
    cells: &mut dyn CellReader,
    reference: &ReferenceLike,
    index: usize,
    ready: bool,
    visit: &mut dyn FnMut(GridArea, CellKey, &CalcValue) -> Step<()>,
) -> Step<()> {
    let unreadable = || {
        Exit::Fault(FunctionFault::ReferenceUnreadable {
            id: site.id(),
            index,
        })
    };
    for &area in reference.areas() {
        let mut stopped = Ok(());
        let mut each = |key: CellKey, value: &CalcValue| {
            let step = if area.contains(key) {
                visit(area, key, value)
            } else {
                Err(unreadable())
            };
            match step {
                Ok(()) => ControlFlow::Continue(()),
                Err(exit) => {
                    stopped = Err(exit);
                    ControlFlow::Break(())
                }
            }
        };
        let read = if ready { cells.read_ready_area(area, &mut each) } else { cells.read_area(area, &mut each) };
        read.map_err(|Unreadable| unreadable())?;
        stopped?;
    }
    Ok(())
}

#[cfg(test)]
mod countblank_block_tests {
    use super::*;
    use crate::call::Unreadable;
    use crate::value::IdAllocator;
    use crate::value::SheetId;

    /// A sheet that holds the cells at these (row, column) positions, as numbers.
    struct Held(Vec<(u32, u32)>, SheetId);

    impl CellReader for Held {
        fn read_area(
            &mut self,
            area: GridArea,
            visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
        ) -> Result<(), Unreadable> {
            for &(row, column) in &self.0 {
                let key = CellKey::new(self.1, row, column).unwrap();
                if area.contains(key) && visit(key, &CalcValue::number(1.0)).is_break() {
                    break;
                }
            }
            Ok(())
        }

        fn holds_a_cell(&mut self, area: GridArea) -> Option<bool> {
            Some(self.0.iter().any(|&(row, column)| CellKey::new(self.1, row, column).is_ok_and(|at| area.contains(at))))
        }

        fn subtotal_exclusions(&mut self, _: GridArea) -> Option<crate::call::SubtotalExclusions> {
            None
        }
    }

    fn over(held: &[(u32, u32)], first: &str, last: u32, columns: u32) -> u64 {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let first: u32 = first.parse().unwrap();
        let area = GridArea::new(
            CellKey::new(sheet, first, 1).unwrap(),
            CellKey::new(sheet, last, columns).unwrap(),
        )
        .unwrap();
        let mut reader = Held(held.to_vec(), sheet);
        countblank_block_overcount(&mut reader, area)
    }

    // Excel 16.0.20625.20108 (eg2 probes, dc-nvvb9): sheet W holds only A1 and A5000.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn countblank_counts_empty_sixteen_row_blocks_as_excel_does() {
        let w = [(1, 1), (5000, 1)];
        // Measured over-counts by last row of W!A1:C<row>: 15..32: 0; 33: 45; 100: 36;
        // 400: 0; 401: 45; 403: 39; 415: 3; 416: 0; 417: 45; 4990: 6; 4999: 0.
        let measured = [
            (15, 0),
            (16, 0),
            (17, 45),
            (32, 0),
            (33, 45),
            (100, 36),
            (400, 0),
            (401, 45),
            (403, 39),
            (415, 3),
            (416, 0),
            (417, 45),
            (4990, 6),
            (4999, 0),
        ];
        for (last, expected) in measured {
            // 17 and 20 and 31 are inside a block holding other cells in that book; here the
            // block 17-32 is empty, so only rows measured with an empty block are asserted.
            if matches!(last, 17) {
                continue;
            }
            assert_eq!(over(&w, "1", last, 3), expected, "A1:C{last}");
        }
        // A single column: =COUNTBLANK(W!A2:A33) is 47 for 32 blanks.
        assert_eq!(over(&w, "2", 33, 1), 15);
        // Both ends: =COUNTBLANK(W!A401:C417) is 96 for 51 cells.
        assert_eq!(over(&w, "401", 417, 3), 45);
        // No cell below: exact.
        assert_eq!(over(&[(1, 1)], "1", 401, 3), 0);
        // A cell in the block makes it exact, even in another column.
        assert_eq!(over(&[(1, 1), (5000, 1), (402, 2)], "1", 403, 3), 0);
    }
}
