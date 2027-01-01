//! The financial family fragment ported from OxFunc (functions/ at 6fca3518):
//! financial_time_value_family.rs (PV, FV, PMT, NPER, RATE, NPV, IPMT, PPMT, ISPMT, MIRR,
//! FVSCHEDULE, PDURATION, RRI, NOMINAL, EFFECT), cumulative_finance_family.rs (CUMIPMT,
//! CUMPRINC), cashflow_rate_family.rs (IRR, XNPV, XIRR), depreciation_family.rs (SLN, SYD, DB,
//! DDB, VDB), amor_depreciation_family.rs (AMORLINC, AMORDEGRC) and dollar_fraction_family.rs
//! (DOLLARDE, DOLLARFR). The numeric kernels are OxFunc's ([`crate::ported`]); this fragment reads
//! the arguments as OxFunc's surfaces read them.
//!
//! Single-value parameters are value parameters, so a formula lifts them over an array (calc-fml).
//! Most omitted arguments read as0; required CUMIPMT/CUMPRINC slots give #N/A,
//! and those entries reject logicals (unchanged R24 and fn8 live controls). NPV reads its values
//! by the aggregate rule ([`super::aggregate`]); IRR, XNPV and XIRR read theirs by OxFunc's
//! collectors. AMORLINC and AMORDEGRC count their dates in the date system of the call's
//! environment ([`crate::locale::CalcEnvironment`]); a call without one is refused as not
//! modelled.

use super::aggregate::Held;
use super::kit::{Read, fail, given, grid, num, num_as_stored, numbers, opt_flag, out, out_flushing_subnormal, out_with_subnormal, read, read_each, read_opt, reject_logical, value_as_stored, within_range};
use crate::call::{EvalServices, FunctionFault};
use crate::kernel::{Exit, Site, Step};
use crate::locale::DateSystem;
use crate::ported::amor_depreciation_family as amor;
use crate::ported::cashflow_rate_family as cash;
use crate::ported::cumulative_finance_family as cumulative;
use crate::ported::depreciation_family as dep;
use crate::ported::dollar_fraction_family as dollar;
use crate::ported::financial_time_value_family::{self as tv, FinancialError, PaymentTiming};
use crate::ported::real_policy::beyond_every_number;
use crate::value::{CalcArray, CalcValue, CoreRef, ReferenceLike, WorksheetErrorCode};

type W = WorksheetErrorCode;

use calc_catalogue::ported::financial::{CODE, ENTRIES as DECLARATIONS};

/// The days from 1 January 1900 (serial 1 of the 1900 system, which counts a 29 February 1900)
/// to 1 January 1904 (serial 0 of the 1904 system).
pub(super) const OFFSET_1904: f64 = 1462.0;

/// Required scalar financial slots distinguish a Missing placeholder from a
/// blank cell. The latter still reaches the existing numeric coercion as zero.
pub(super) fn required_number(value: &CalcValue) -> Step<()> {
    if value.is_missing() {
        return fail(W::NA);
    }
    reject_logical(value)
}

/// The first `N` arguments under [`required_number`], read in turn (sweep280, Excel 16.0.20625:
/// `=DOLLARDE(#DIV/0!,)` is #DIV/0! and `=DOLLARDE("x",)` #VALUE!, while `=DOLLARDE(,#DIV/0!)` is
/// #N/A).
fn required<const N: usize>(site: &Site<'_>, a: &[CalcValue]) -> Step<Read<N>> {
    read_each(site, a, required_number)
}

pub(super) fn required_num(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    required_number(&a[index])?;
    num(site, a, index)
}

/// A time-value kernel's result: its number, or the worksheet error its failure maps to.
fn tv_out(site: &Site<'_>, result: Result<f64, FinancialError>) -> Step<CalcValue> {
    out(site, result.map_err(tv_error))
}

fn tv_error(error: FinancialError) -> W {
    match error {
        FinancialError::Num | FinancialError::NoConvergence => W::Num,
        FinancialError::Div0 => W::Div0,
        FinancialError::Value => W::Value,
    }
}

fn timing(beginning: bool) -> PaymentTiming {
    if beginning {
        PaymentTiming::BeginningOfPeriod
    } else {
        PaymentTiming::EndOfPeriod
    }
}

/// The time-value functions read their arguments left to right, so the first error stands
/// (Excel 16.0.20625, sweep280: `=PMT(#DIV/0!,10,1000,0,#N/A)` is #DIV/0!, `=RATE(10,-100,1000,#N/A,1,
/// #DIV/0!)` #N/A). These are the three required numbers and the optional fourth (0 when left out).
fn annuity_arguments(site: &Site<'_>, a: &[CalcValue]) -> Step<Read<4>> {
    read_opt(site, a, 0, [0.0; 4])
}

/// NPER reads type (argument 5) as a number, judges it with the others and then tests its logical
/// value, as FV and PV do ([`growth_arguments`]).
fn balance_arguments(site: &Site<'_>, a: &[CalcValue]) -> Step<([f64; 4], PaymentTiming)> {
    let (numbers, kind) = (annuity_arguments(site, a)?, read_opt(site, a, 4, [0.0])?);
    let (numbers, [kind]) = (numbers.judged()?, kind.judged()?);
    Ok((numbers, timing(crate::coerce::number_is_true(kind))))
}

/// FV's and PV's arguments, as [`balance_arguments`] reads them, with a period count past the double
/// range handed on as it is stored.
fn growth_arguments(site: &Site<'_>, a: &[CalcValue]) -> Step<([f64; 4], PaymentTiming)> {
    let numbers = annuity_arguments(site, a)?.stored();
    let [kind] = read_opt(site, a, 4, [0.0])?.stored();
    let [rate, _, payment, balance] = numbers;
    within_range(&[rate, payment, balance, kind], W::Num)?;
    Ok((numbers, timing(crate::coerce::number_is_true(kind))))
}

/// PMT, IPMT and PPMT compare type exactly with zero instead (dc-4zpv9), as it is stored: the number
/// past the largest double is not zero, PMT(0.05,10,1000,0,E1) is the payment in advance (sweep280
/// money r5 OVR-FIN1, Excel 16.0.20625), where PV and FV stop at it with #NUM!.
fn payment_timing(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<PaymentTiming> {
    let [kind] = read_opt(site, a, index, [0.0])?.stored();
    Ok(timing(kind != 0.0))
}

/// A rate or price the function hands on when it is Excel's number past the largest double, as the
/// value past every finite number with its sign ([`beyond_every_number`]), for a kernel whose bounds
/// and stored steps decide it: the third argument of the TBILL functions, PRICEMAT's rate and yield,
/// YIELDMAT's rate and price, ACCRINTM's rate and par (sweep280 money r5 OVR-FIN and FRESH5, Excel 16.0.20625:
/// TBILLPRICE(45000,45100,E1) is 100, with -E1 #NUM!; cfr2 S09: ACCRINTM(A1,A2,E1,1000,0) is 0). NPV's rate and MIRR's reinvestment rate hand
/// it on as the NaN it is stored as, a number with no value ([`num_as_stored`]). Every other argument
/// of these functions stops at it with #NUM!.
pub(super) fn handed_on(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    Ok(beyond_every_number(num_as_stored(site, a, index)?))
}

/// IPMT and PPMT: rate, per, nper and pv, then fv (0 when left out) and type, read in turn; a
/// subnormal part is +0 (dc-j9k.221).
fn period_part(
    site: &Site<'_>,
    a: &[CalcValue],
    part: fn(f64, f64, f64, f64, f64, PaymentTiming) -> Result<f64, FinancialError>,
) -> Step<CalcValue> {
    let numbers = read_opt(site, a, 0, [0.0; 5])?;
    let timing = payment_timing(site, a, 5)?;
    let [rate, per, nper, pv, fv] = numbers.judged()?;
    out_flushing_subnormal(site, part(rate, per, nper, pv, fv, timing).map_err(tv_error))
}

/// Argument `index` as OxFunc's resolver gave it to the cash-flow collectors: a reference to one
/// cell as the cell's value, a larger reference as the array of its values, anything else as it
/// is.
fn resolved(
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
    let rows: Vec<Vec<CalcValue>> = g.cells.chunks(g.cols).map(<[CalcValue]>::to_vec).collect();
    CalcArray::from_rows(rows)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(Some(index)))
}

/// The cells of a reference of several areas, area after area, each row by row, as one row: IRR
/// reads a union as one list of flows (sweep280 money r16 N07, Excel 16.0.20625:
/// `=IRR((A1:A2,E1:E3))` with -100, 110, 100, blank, 200 is 1.0580726143102486, the IRR of
/// -100, 110, 100, 200).
fn areas_in_turn(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    let mut cells = Vec::new();
    for &area in a[index].as_reference().map(|reference| reference.areas()).unwrap_or_default() {
        let mut one = a.to_vec();
        one[index] = CalcValue::reference(ReferenceLike::area(area));
        cells.extend(grid(site, &one, index, sv)?.cells);
    }
    CalcArray::from_rows(vec![cells])
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(Some(index)))
}

/// A cash-flow collector's or kernel's failure as a worksheet error.
fn cash_err<T>(error: cash::CashflowRateEvalError) -> Step<T> {
    fail(cash::map_cashflow_rate_error_to_ws(&error))
}

/// How a guess argument is read: IRR, a built-in function, takes a logical as its number and an
/// empty argument as 0, as RATE does (sweep280 money r16 N07, Excel 16.0.20625:
/// `=IRR({-90,190,-100},)` is 0, the root found from 0, where the default 0.1 finds 0.1111); XIRR,
/// a ToolPak function, rejects a logical and takes its default for an empty argument
/// (`=XIRR({-100,1},{45000,45365},)` is the default's answer).
#[derive(Clone, Copy, PartialEq)]
enum GuessReading {
    BuiltIn,
    ToolPak,
}

/// Optional IRR/XIRR guess through worksheet scalar coercion, by the call's [`GuessReading`];
/// array guesses retain the existing reader. XIRR hands Excel's overflow number on as its stored
/// NaN so later argument checks still run before the kernel rejects it with `#NUM!` (Excel
/// 16.0.20625, cfr2 flag-186, flag-188..flag-195).
fn guess(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
    reading: GuessReading,
) -> Step<Option<f64>> {
    if index >= a.len() {
        return Ok(None);
    }
    if a[index].is_missing() {
        return Ok(match reading {
            GuessReading::BuiltIn => Some(0.0),
            GuessReading::ToolPak => None,
        });
    }
    let value = resolved(site, a, index, sv)?;
    if matches!(value.core_ref(), CoreRef::Array(_)) {
        return match cash::scalar_number_from_eval(&value) {
            Ok(n) => Ok(Some(n)),
            Err(error) => cash_err(error),
        };
    }
    match reading {
        GuessReading::BuiltIn => value_as_stored(site, index, &value).map(Some),
        GuessReading::ToolPak => {
            reject_logical(&value)?;
            value_as_stored(site, index, &value).map(Some)
        }
    }
}

/// A date argument of AMORLINC or AMORDEGRC as a serial of the 1900 system, counted in the date
/// system of the call's environment.
pub(super) fn date_1900(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &EvalServices<'_>,
) -> Step<f64> {
    let Some(environment) = sv.environment() else {
        return Err(site.not_modelled(None));
    };
    let serial = num(site, a, index)?;
    Ok(match environment.date_system {
        DateSystem::System1904 if serial >= 0.0 => serial + OFFSET_1904,
        _ => serial,
    })
}

/// AMORLINC and AMORDEGRC share the measured scalar and date admission order. A cost, salvage,
/// period or rate past the double range lies past every number, with its sign, in the comparisons
/// here, after which the basis is read, so an error there comes first ([`past_range_amor`]; Excel
/// 16.0.20625, cfr2 S08, E1 = ROUND(8E+307*2,-308): `=AMORDEGRC(E1,40000,40180,0,1,0.15,A9)` with A9
/// #N/A is #N/A; dc-6tn5f: `=AMORLINC(1000,45000,45100,E1,1,0.15,A9)`, a salvage above the cost,
/// #NUM!, and `=AMORLINC(E1,45000,45100,E1,1,0.15,A9)` #N/A).
fn amor_arguments(site: &Site<'_>, a: &[CalcValue], sv: &EvalServices<'_>) -> Step<[f64; 7]> {
    let value = |index: usize| -> Step<f64> {
        required_number(&a[index])?;
        handed_on(site, a, index)
    };
    let cost = value(0)?;
    required_number(&a[1])?;
    let purchased = super::kit::checked_date_serial(date_1900(site, a, 1, sv)?)?;
    required_number(&a[2])?;
    let first = super::kit::checked_date_serial(date_1900(site, a, 2, sv)?)?;
    let (salvage, period, rate) = (value(3)?, value(4)?, value(5)?);
    if cost <= 0.0 || salvage < 0.0 || salvage > cost || period < 0.0 || rate <= 0.0
        || purchased.trunc() > first.trunc()
    {
        return fail(W::Num);
    }
    let basis = if given(a, 6) { super::kit::num_without_logical(site, a, 6)? } else { 0.0 };
    if !salvage.is_finite() {
        return fail(W::Num);
    }
    Ok([cost, purchased, first, salvage, period, rate, basis])
}

/// The charge of AMORLINC or AMORDEGRC for a `[cost, period, rate]`: one of them past the double range
/// passes every check as a very large number does, and its charge, no number, is stored as 0
/// (Excel 16.0.20729, engine cases ms-dep-dated, -period and -rate, B1 = ROUND(8E+307*2,-308):
/// AMORLINC(B1,45000,45200,1,0,0.2,0), AMORLINC(100,45000,45200,1,B1,0.2,0) and
/// AMORLINC(100,45000,45200,1,0,B1,0) are 0, and alike AMORDEGRC but for the rate, whose life is too
/// short: #NUM!).
fn past_range_amor(
    site: &Site<'_>,
    numbers: [f64; 3],
    charge: impl FnOnce([f64; 3]) -> Result<f64, amor::AmorDepreciationEvalError>,
) -> Step<CalcValue> {
    if numbers.iter().all(|n| n.is_finite()) {
        return amor_out(site, charge(numbers));
    }
    let large = numbers.map(|n| if n.is_finite() { n } else { f64::MAX });
    amor_out(site, charge(large).map(|_| 0.0))
}

fn amor_out(
    site: &Site<'_>,
    result: Result<f64, amor::AmorDepreciationEvalError>,
) -> Step<CalcValue> {
    match result {
        // Only ROUND's publication of a charge past the largest double makes a NaN.
        Ok(n) if n.is_nan() => Ok(CalcValue::excel_overflow_number(n).expect("a NaN")),
        Ok(n) => out_with_subnormal(site, Ok(n)),
        Err(amor::AmorDepreciationEvalError::Domain(code)) => fail(code),
        // A period between 0 and 1 reads a leftover of Excel's memory, different from call to
        // call, once every argument check has passed; only cost = salvage is decided before it,
        // 0 at every rate, basis and pair of dates (sweep280 money r4 AMOR4: 72 such calls, all 0).
        // A walk of more than 2^24 changing periods, which Excel takes seconds over.
        Err(amor::AmorDepreciationEvalError::Endless) => Err(site.not_modelled(Some(4))),
        Err(amor::AmorDepreciationEvalError::Leftover) => {
            Err(Exit::Fault(FunctionFault::NotHeld { id: site.id(), owner: "dc-ymjf.2.42" }))
        }
    }
}

fn cumulative_out(
    site: &Site<'_>,
    result: Result<f64, cumulative::CumulativeFinanceEvalError>,
) -> Step<CalcValue> {
    out_with_subnormal(site, result.map_err(|error| cumulative::map_cumulative_finance_error_to_ws(&error)))
}

/// FVSCHEDULE's rates. A single value, given directly or as a reference to one cell, is read as a
/// worksheet number: blank is 0, numeric text its number, Excel's number past the largest double
/// as it is stored (FVSCHEDULE(2,ROUND(8E+307*2,-308)) is 0, the product with no value), a logical
/// #VALUE! however it is given (Excel 16.0.20625, sweep280: `=FVSCHEDULE(100,TRUE)`,
/// `=FVSCHEDULE(100,{TRUE})` and `=FVSCHEDULE(100,E4)` with E4 TRUE). A larger range or an array
/// holds numbers and blanks only, and its blank cells are no rates (sweep280 money r16 N07: with C1
/// = 2^-1074, `=FVSCHEDULE(C1,Z1:Z3)` over three blank cells is C1, never multiplied, while
/// `=FVSCHEDULE(C1,Z1)` and `=FVSCHEDULE(C1,0)` multiply it by 1 and store +0).
fn schedule(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<Vec<f64>> {
    // An omitted schedule is #N/A and a reference of several areas #VALUE!, as for every ToolPak
    // argument (call::given_as; sweep280).
    // The rates are read in turn, and the first that is no number or blank ends the reading
    // (Excel 16.0.20625, sweep280 money r11 OC33, OC35: `=FVSCHEDULE(1,B1:E1)` in E1 with "x" in
    // B1 is #VALUE!, its own cell never read).
    let rate = |cell: &CalcValue| !matches!(cell.core_ref(), CoreRef::Number(_) | CoreRef::Empty);
    let g = super::kit::grid_until(site, a, index, sv, &mut |cell| rate(cell))?;
    if !g.held {
        required_number(&a[index])?;
        return Ok(vec![num_as_stored(site, a, index)?]);
    }
    let one_cell = matches!(a[index].core_ref(), CoreRef::Reference(reference)
        if matches!(reference.areas(), [area] if area.cell_count() == 1));
    if let (true, [cell]) = (one_cell, g.cells.as_slice()) {
        return match cell.core_ref() {
            CoreRef::Number(n) => Ok(vec![n]),
            CoreRef::Empty => Ok(vec![0.0]),
            CoreRef::Text(_) => Ok(vec![site.number_argument(index, cell)?]),
            CoreRef::Error(code) => fail(code),
            _ => fail(W::Value),
        };
    }
    let mut rates = Vec::with_capacity(g.cells.len());
    for cell in &g.cells {
        match cell.core_ref() {
            CoreRef::Number(n) => rates.push(n),
            CoreRef::Empty => {}
            CoreRef::Error(code) => return fail(code),
            _ => return fail(W::Value),
        }
    }
    Ok(rates)
}

/// A cash-flow argument of XNPV or XIRR: one value (direct, or a reference to one cell), or an
/// array or larger reference whose cells are read in row-major order one at a time, as the walk
/// over the pairs comes to them ([`super::kit::cell_at`]).
enum Flows {
    One(CalcValue),
    Cells { index: usize, count: u64 },
}

impl Flows {
    fn len(&self) -> u64 {
        match self {
            Flows::One(_) => 1,
            Flows::Cells { count, .. } => *count,
        }
    }

    fn cell(&self, site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>, at: u64) -> Step<CalcValue> {
        match self {
            Flows::One(value) => Ok(value.clone()),
            Flows::Cells { index, .. } => super::kit::cell_at(site, a, *index, sv, at),
        }
    }
}

/// XNPV's and XIRR's values or dates. A reference of several areas is #VALUE! before this, as for
/// every ToolPak argument (call::given_as; sweep280 grid: XIRR((A1:A2,B1:B3),C2:C3)).
fn flows(site: &Site<'_>, a: &[CalcValue], index: usize, sv: &mut EvalServices<'_>) -> Step<Flows> {
    let count = super::kit::cell_count(a, index)?;
    Ok(match a[index].core_ref() {
        CoreRef::Reference(_) if count == 1 => Flows::One(super::kit::cell_at(site, a, index, sv, 0)?),
        CoreRef::Reference(_) | CoreRef::Array(_) if a[index].callable_value().is_none() => Flows::Cells { index, count },
        _ => Flows::One(a[index].clone()),
    })
}

/// One value read as a worksheet number: blank is 0, numeric and date text its number, a logical
/// #VALUE! and an omitted argument #N/A (sweep280, Excel 16.0.20625: XNPV(0.1,"100",45000) and
/// XNPV(0.1,E3,F1) with E3 "3" answer; XNPV(0.1,TRUE,45000) is #VALUE!).
fn flow_number(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<f64> {
    required_number(value)?;
    site.number_argument(index, value)
}

/// XNPV converts a single value as it reads the argument.
fn one_number(site: &Site<'_>, index: usize, flows: Flows) -> Step<Flows> {
    Ok(match flows {
        Flows::One(value) => Flows::One(CalcValue::number(flow_number(site, index, &value)?)),
        cells => cells,
    })
}

/// XIRR converts a single value or date as it reads the argument, keeping Excel's overflow number
/// as stored so single-pair `#N/A` and later argument errors still decide first (Excel 16.0.20625,
/// cfr2 flag-202, flag-203).
fn one_number_as_stored(site: &Site<'_>, index: usize, flows: Flows) -> Step<Flows> {
    Ok(match flows {
        Flows::One(value) => {
            required_number(&value)?;
            if value.as_number().is_some() && value.is_excel_overflow() {
                Flows::One(value)
            } else {
                Flows::One(CalcValue::number(site.number_argument(index, &value)?))
            }
        }
        cells => cells,
    })
}

/// XIRR walks the pairs: it reads both cells of a pair, then judges the date before the value,
/// every cell read as a number the same way, a blank cell as 0 (sweep280: {"-100",110},
/// {45000,"2024-03-01"} and a range holding "45000" answer; "x", "" and TRUE are #VALUE!). Excel's
/// overflow number is handed on as its stored NaN: a date fails [`cash::serial_from_number`] with
/// `#NUM!`, while a value lets later pairs' errors decide before the kernel returns `#NUM!` (cfr2
/// flag-187, flag-196..flag-201). The first pair that fails ends the walk, and no cell after it is
/// read (money r12 RO2: `=XIRR(D3:E3,B3:C3)` in E3 with C3 #N/A reads its own cell E3 and keeps
/// its earlier #NUM!).
fn xirr_pairs(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    values: Flows,
    dates: Flows,
) -> Step<(Vec<f64>, Vec<i64>)> {
    let read = |index: usize, cell: &CalcValue| match cell.core_ref() {
        CoreRef::Empty => Ok(0.0),
        CoreRef::Logical(_) => fail(W::Value),
        _ => value_as_stored(site, index, cell),
    };
    let count = values.len().min(dates.len());
    let mut pairs = (Vec::with_capacity(count as usize), Vec::with_capacity(count as usize));
    for at in 0..count {
        let (value, date) = (values.cell(site, a, sv, at)?, dates.cell(site, a, sv, at)?);
        match cash::serial_from_number(read(1, &date)?) {
            Ok(serial) => pairs.1.push(serial),
            Err(error) => return cash_err(error),
        }
        pairs.0.push(read(0, &value)?);
    }
    Ok(pairs)
}

/// XNPV compares the counts, then reads the pairs in turn for [`cash::xnpv_walk`]: the first, its
/// date (the anchor, a number (#VALUE!) and a serial (#NUM!)) before its value (a number, #VALUE!;
/// sweep280, Excel 16.0.20625: XNPV(0.1,{#N/A,5},{-5,45365}) and XNPV(0.1,{"x",5},{-5,45365}) are
/// #NUM!, XNPV(0.1,{#N/A,5},{"x",45365}) #VALUE!); every later one an error in the
/// value, then in the date, as the answer, and a value or date that is no number, or no serial,
/// #NUM! (sweep280, Excel 16.0.20625: XNPV(0.1,{#N/A,5},{#DIV/0!,45365}) is #DIV/0!,
/// XNPV(0.1,{-100,#N/A},{45000,#DIV/0!}) #N/A, XNPV(0.1,{-100,"x"},{45000,#N/A}) #N/A,
/// XNPV(0.1,{-100,"x",#DIV/0!},{45000,45100,45365}) #NUM!, XNPV(0.1,{-100,110,#N/A},{45000,#DIV/0!,
/// 45365}) #DIV/0!, XNPV(0.1,{-100,5,6},{45000,44000,#N/A}) #NUM!). The cells are read as the walk
/// comes to them: the first date, the first value only once that date is a serial, then both cells
/// of each later pair before either is judged, and none past the pair that ends the walk (money
/// r11 OC34: `=XNPV(0.1,E30:F30,B30:C30)` in E30 with B30 #N/A is #N/A, E30 not read; r12 RO1:
/// `=XNPV(0.1,B3:C3,D3:E3)` in E3 with C3 #N/A reads its own cell E3, and keeps its earlier #NUM!).
/// A single value is read as a worksheet number before. The walk takes each pair from here when it
/// comes to it, so a date before the first or a term past the double range ends the reading as a
/// pair that cannot be read does; a fault met in reading ends it too and is the answer.
fn xnpv_by_pairs(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    rate: f64,
    values: Flows,
    dates: Flows,
) -> Step<Result<f64, W>> {
    if values.len() != dates.len() {
        return fail(W::Num);
    }
    let serial = |n: f64| cash::xnpv_serial_from_number(n).map_err(|error| cash::map_cashflow_rate_error_to_ws(&error));
    let first = |cell: &CalcValue| match cell.core_ref() {
        CoreRef::Number(n) => Ok(n),
        CoreRef::Error(code) => Err(code),
        _ => Err(W::Value),
    };
    let error = |cell: &CalcValue| match cell.core_ref() {
        CoreRef::Error(code) => Err(code),
        _ => Ok(()),
    };
    let mut pair_at = |at: u64| -> Step<Result<(f64, f64), W>> {
        Ok(if at == 0 {
            match first(&dates.cell(site, a, sv, 0)?).and_then(serial) {
                Ok(anchor) => first(&values.cell(site, a, sv, 0)?).map(|value| (value, anchor)),
                Err(code) => Err(code),
            }
        } else {
            let (value, date) = (values.cell(site, a, sv, at)?, dates.cell(site, a, sv, at)?);
            error(&value).and_then(|()| error(&date)).and_then(|()| match (value.core_ref(), date.core_ref()) {
                (CoreRef::Number(value), CoreRef::Number(date)) => Ok((value, serial(date)?)),
                _ => Err(W::Num),
            })
        })
    };
    let count = values.len();
    let mut fault = None;
    let pairs = (0..count).map_while(|at| match pair_at(at) {
        Ok(pair) => Some(pair),
        Err(exit) => {
            fault = Some(exit);
            None
        }
    });
    let total = cash::xnpv_walk(rate, pairs);
    match fault {
        Some(exit) => Err(exit),
        None => Ok(total),
    }
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 pv_fn |s, a, sv| {
        let ([rate, nper, pmt, fv], timing) = growth_arguments(s, a)?;
        let value = tv::pv(rate, nper, pmt, fv, timing);
        out_with_subnormal(s, value.map_err(tv_error))
    }
    2 fv_fn |s, a, sv| {
        let ([rate, nper, pmt, pv], timing) = growth_arguments(s, a)?;
        let value = tv::fv(rate, nper, pmt, pv, timing);
        out_with_subnormal(s, value.map_err(tv_error))
    }
    3 pmt_fn |s, a, sv| {
        // `PMT("",12,100)` is `PMT(0,12,100)` on a sheet with the Lotus evaluation option (Excel
        // 16.0.20625.20232, 2026-12-24). The other functions of money were not asked.
        let zeroed = super::arithmetic::lotus_zeroed(a, sv);
        let a = zeroed.as_deref().unwrap_or(a);
        let numbers = annuity_arguments(s, a)?;
        let timing = payment_timing(s, a, 4)?;
        let [rate, nper, pv, fv] = numbers.judged()?;
        // A subnormal payment is +0 (dc-j9k.221), as are IPMT's, PPMT's and CUMPRINC's.
        out_flushing_subnormal(s, tv::pmt(rate, nper, pv, fv, timing).map_err(tv_error))
    }
    4 nper_fn |s, a, sv| {
        let ([rate, pmt, pv, fv], timing) = balance_arguments(s, a)?;
        tv_out(s, tv::nper(rate, pmt, pv, fv, timing))
    }
    5 rate_fn |s, a, sv| {
        let (required, optional) = (read(s, a)?, read_opt(s, a, 3, [0.0, 0.0])?);
        // The guess is handed to the kernel as stored: Excel's number past the largest double is no
        // number above -1, so it is #VALUE! as a guess of -1 is (cfr2 S07, Excel 16.0.20625, C6 =
        // ROUND(8E+307*2,-308): `=RATE(10,-100,1000,0,0,C6)` is #VALUE!).
        let g = if a.len() > 5 { Some(num_as_stored(s, a, 5)?) } else { None };
        // Every argument is read, then the guess is tested, and only then is an overflow number in
        // nper, pmt, pv, fv or type #NUM! (cfr2 flag-233 and flag-307, Excel 16.0.20625, A5 =
        // ROUND(8E+307*2,-308): `=RATE(10,A5,1000,NA())` is #N/A, `=RATE(10,A5,1000,0,0,-2)` and
        // `=RATE(10,-100,1000,0,A5,A5)` #VALUE!).
        let guess = tv::rate_guess(g).map_err(|error| Exit::Error(tv_error(error)))?;
        let ([nper, pmt, pv], [fv, type_number]) = (required.judged()?, optional.judged()?);
        let t = timing(crate::coerce::number_is_true(type_number));
        let value = tv::rate(nper, pmt, pv, fv, t, Some(guess));
        out_with_subnormal(s, value.map_err(tv_error))
    }
    6 npv_fn |s, a, sv| {
        // The rate, then the values given directly, then the cells of arrays and references, as
        // SUM reads them (sweep280 money r16 N07, Excel 16.0.20625: `=NPV(0.1,{1,#REF!},"abc")` is
        // #VALUE!, while `=NPV(0.1,F1:F3,D2)` with #DIV/0! in F2 and #N/A in D2 is #DIV/0!).
        let rate = num_as_stored(s, a, 0)?;
        super::aggregate::direct_from(s, a, 1)?;
        let values = numbers(s, a, 1, a.len(), sv, Held::Numbers)?;
        tv_out(s, tv::npv(rate, &values))
    }
    7 ipmt_fn |s, a, sv| {
        period_part(s, a, tv::ipmt)
    }
    8 ppmt_fn |s, a, sv| {
        period_part(s, a, tv::ppmt)
    }
    9 ispmt_fn |s, a, sv| {
        let [rate, per, nper, pv] = read(s, a)?.judged()?;
        tv_out(s, tv::ispmt(rate, per, nper, pv))
    }
    10 mirr_fn |s, a, sv| {
        // Direct text is skipped as in an array, leaving no flow; an omitted argument is #VALUE!
        // (sweep280, Excel 16.0.20625: MIRR("abc",0.1,0.1) and MIRR("",0.1,0.1) are #DIV/0!).
        // A direct error is the answer at once; the cells of an array or reference are read after
        // the two rates (sweep280, Excel 16.0.20625: MIRR(#DIV/0!,#N/A,0.1) is #DIV/0!,
        // MIRR({-100,#DIV/0!},0.1,#N/A) and MIRR(A3,0.1,#N/A) with A3 =1/0 are #N/A).
        // A LAMBDA (whose own value reads as #CALC!) is read with the cells, as #VALUE!
        // (MIRR(LAMBDA(x,x),#N/A,0.1) is #N/A).
        let direct = match a[0].core_ref() {
            _ if a[0].callable_value().is_some() => None,
            CoreRef::Missing => return fail(W::Value),
            CoreRef::Error(code) => return fail(code),
            CoreRef::Text(_) => Some(Vec::new()),
            _ => None,
        };
        let (finance, [reinvest_rate]) = (read_opt(s, a, 1, [0.0])?, read_opt(s, a, 2, [0.0])?.stored());
        let values = match direct {
            Some(values) => values,
            None => numbers(s, a, 0, 1, sv, Held::Numbers)?,
        };
        let [finance_rate] = finance.judged()?;
        tv_out(s, tv::mirr(&values, finance_rate, reinvest_rate))
    }
    11 fvschedule_fn |s, a, sv| {
        required_number(&a[0])?;
        let principal = num_as_stored(s, a, 0)?;
        let rates = schedule(s, a, 1, sv)?;
        // With no rate the principal is the answer as it was given, a subnormal one too.
        out_with_subnormal(s, tv::fvschedule(principal, &rates).map_err(tv_error))
    }
    12 pduration_fn |s, a, sv| {
        let [rate, pv, fv] = read(s, a)?.judged()?;
        tv_out(s, tv::pduration(rate, pv, fv))
    }
    13 rri_fn |s, a, sv| {
        let [nper, pv, fv] = read(s, a)?.judged()?;
        tv_out(s, tv::rri(nper, pv, fv))
    }
    14 nominal_fn |s, a, sv| {
        let [rate, periods] = required(s, a)?.judged()?;
        tv_out(s, tv::nominal(rate, periods))
    }
    15 effect_fn |s, a, sv| {
        let [rate, periods] = required(s, a)?.judged()?;
        tv_out(s, tv::effect(rate, periods))
    }
    16 cumipmt_fn |s, a, sv| {
        let [rate, nper, pv, start, end, kind] = required(s, a)?.judged()?;
        cumulative_out(s, cumulative::cumipmt_kernel(rate, nper, pv, start, end, kind))
    }
    17 cumprinc_fn |s, a, sv| {
        let [rate, nper, pv, start, end, kind] = required(s, a)?.judged()?;
        let value = cumulative::cumprinc_kernel(rate, nper, pv, start, end, kind);
        out_flushing_subnormal(s, value.map_err(|error| cumulative::map_cumulative_finance_error_to_ws(&error)))
    }
    18 irr_fn |s, a, sv| {
        // An error given as the values is the answer; then the guess is read, and only then the
        // cells of the values, so the guess's error comes before any error or sign test of the
        // values' cells (sweep280 money r9 IRR1, Excel 16.0.20625: IRR(#DIV/0!,NA()) is #DIV/0!,
        // IRR({-1,#DIV/0!,3},NA()), IRR(A40:A42,NA()) with A41 =1/0 and IRR({1,2,3},NA()) #N/A,
        // IRR({-1,#DIV/0!,#N/A},#NULL!) #NULL!, IRR({-1,#DIV/0!,3},"0.2") #VALUE!), and a range of
        // values holding the formula's own cell is not read when the guess is an error (money r11
        // OC1: `=IRR(D39:E39,B39)` in E39 with B39 #N/A is #N/A). Held cells keep the collector's
        // held-value rule, even when the range is one cell, and direct text and logicals are
        // ignored (fn7 IRR readings).
        if let CoreRef::Error(code) = a[0].core_ref()
            && a[0].callable_value().is_none()
        {
            return fail(code);
        }
        let g = guess(s, a, 1, sv, GuessReading::BuiltIn)?;
        let mut values = match a[0].as_reference() {
            Some(reference) if reference.areas().len() > 1 => areas_in_turn(s, a, 0, sv)?,
            _ => resolved(s, a, 0, sv)?,
        };
        if values.callable_value().is_none()
            && (matches!(a[0].core_ref(), CoreRef::Reference(_))
                && !matches!(values.core_ref(), CoreRef::Array(_))
                || matches!(values.core_ref(), CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Empty))
        {
            values = CalcValue::array(CalcArray::from_scalar(values));
        }
        let cashflows = match cash::collect_irr_values_from_eval(&values) {
            Ok(cashflows) => cashflows,
            Err(error) => return cash_err(error),
        };
        // A guess past the double range is #NUM! after an error in the values (Excel 16.0.20625,
        // dc-6tn5f, A1 = ROUND(8E+307*2,-308): IRR({1,#N/A},A1) is #VALUE!, IRR("x",A1) #NUM!).
        if g.is_some_and(f64::is_nan) {
            return fail(W::Num);
        }
        out(s, cash::irr_kernel(&cashflows, g))
    }
    19 xnpv_fn |s, a, sv| {
        // The rate, then each single value or date as a number, then the rate's domain, before the
        // flows are walked (sweep280, Excel 16.0.20625: XNPV(0,#DIV/0!,45000) is #DIV/0!,
        // XNPV(0,100,"x") #VALUE!, XNPV(0,{"a",2},{45000,45001}) and XNPV(0,B2:B3,C2:C3) #NUM!).
        required_number(&a[0])?;
        // A rate past the double range lies above or below every rate: below, it is #NUM! with the
        // rate's domain, above, the walk decides it ([`cash::xnpv_walk`]).
        let rate = handed_on(s, a, 0)?;
        let values = one_number(s, 1, flows(s, a, 1, sv)?)?;
        let dates = one_number(s, 2, flows(s, a, 2, sv)?)?;
        if rate <= 0.0 { return fail(W::Num); }
        // The discounted flows are stored as +0 below the normal range, but their sum keeps a
        // subnormal (XNPV(0.1,{3E-308,-2.5E-308},{45000,45000}) is 5.000000000000004e-309).
        let total = xnpv_by_pairs(s, a, sv, rate, values, dates)?;
        out_with_subnormal(s, total)
    }
    20 xirr_fn |s, a, sv| {
        // XIRR reads its optional scalar guess, then converts a single value or date as it reads
        // it (an error or text in either is the answer before any range check). Only after the
        // guess's domain, the single pair (#N/A even at a negative date) and the counts does it
        // walk the pairs, each date (read and checked as a serial) before its value (sweep280, Excel
        // 16.0.20625: XIRR({-100,#N/A},{45000,-5}) is #NUM!, XIRR({-100,"x"},{45000,#DIV/0!})
        // #DIV/0!, XIRR({-100,#N/A,50},{45000,45100,-5}) #N/A).
        // Logical guesses are VALUE; IRR's separate call admits them.
        // Excel's overflow number is handed on as stored NaN wherever XIRR reads a number (cfr2
        // flag-186..flag-204): the guess misses `<= -1.0` and fails in the kernel, a single value
        // or date reaches the single-pair `#N/A` check, and a pair's value lets later pairs fail
        // before the kernel returns `#NUM!`.
        let g = guess(s, a, 2, sv, GuessReading::ToolPak)?;
        let values = one_number_as_stored(s, 0, flows(s, a, 0, sv)?)?;
        let dates = one_number_as_stored(s, 1, flows(s, a, 1, sv)?)?;
        if g.is_some_and(|value| value <= -1.0) { return fail(W::Num); }
        if values.len() == 1 && dates.len() == 1 { return fail(W::NA); }
        if values.len() != dates.len() { return fail(W::Num); }
        let (values, dates) = xirr_pairs(s, a, sv, values, dates)?;
        // A rate below the normal range is +0 (sweep280, Excel 16.0.20625: from the guess 3E-308
        // the first midpoint, 1.5E-308, answers XIRR({-100,100},{45000,45365},3E-308) with 0; from
        // 4.5E-308 it is 2.25E-308).
        out_flushing_subnormal(s, cash::xirr_kernel(&values, &dates, g))
    }
    21 sln_fn |s, a, sv| {
        // Each argument is read as a value; one past the double range is handed on as its NaN, an
        // operand of the kernel, after every argument is read (Excel 16.0.20625, cfr2 fx-fn-nu0-6,
        // B3 = ROUND(8E+307*2,-308): =SLN(B3,100,"bad") is #VALUE!, =SLN(B3,100,0) #DIV/0!).
        let [cost, salvage, life] = read(s, a)?.stored();
        out(s, dep::sln_kernel(cost, salvage, life))
    }
    22 syd_fn |s, a, sv| {
        // Each argument is read as a value, as DB reads them: one past the double range is handed
        // on as its NaN, an operand of the kernel, after every argument is read (Excel 16.0.20625,
        // fx-fn-nu0-6, B3 = ROUND(8E+307*2,-308): =SYD(B3,100,5,"bad") is #VALUE!; cfr2 B21:
        // =SYD(B3,100,1E+200,1) is #DIV/0!, its denominator overflowing).
        let [cost, salvage, life, per] = read(s, a)?.stored();
        out(s, dep::syd_kernel(cost, salvage, life, per))
    }
    23 db_fn |s, a, sv| {
        // W111 independent error-order controls: earlier required arguments precede month. Each
        // argument is read as a value; one past the double range is handed on and the kernel's
        // finiteness check makes it #NUM!, after every argument is read (Excel 16.0.20625, cfr2
        // flag-174, B3 = ROUND(8E+307*2,-308): =DB(B3,100,5,1,"bad") is #VALUE!).
        let [cost, salvage, life, period] = read(s, a)?.stored();
        let [month] = read_opt(s, a, 4, [12.0])?.stored();
        out(s, dep::db_kernel(cost, salvage, life, period, month))
    }
    24 ddb_fn |s, a, sv| {
        // Each argument is read as a value; one past the double range is handed on and the kernel's
        // finiteness check makes it #NUM!, after every argument is read (Excel 16.0.20625, cfr2
        // fx-fn-nu0-6, B3 = ROUND(8E+307*2,-308): =DDB(B3,100,5,1,"bad") and
        // =DDB(1000,B3,5,"bad") are #VALUE!).
        let [cost, salvage, life, period] = read(s, a)?.stored();
        let [factor] = read_opt(s, a, 4, [2.0])?.stored();
        out_with_subnormal(s, dep::ddb_kernel(cost, salvage, life, period, factor))
    }
    25 vdb_fn |s, a, sv| {
        // W111 typed and padding controls read the required arguments, then factor,
        // then no_switch. An explicit empty factor slot coerces to zero; only an
        // absent trailing factor takes the default of two.
        let (numbers, factor) = (read(s, a)?, read_opt(s, a, 5, [2.0])?);
        let no_switch = opt_flag(s, a, 6, false)?;
        // A life past the double range (ROUND(8E+307*2,-308) is B1) makes the rate no number. The
        // first year's charge is then #NUM!, with a switch every other interval #DIV/0!, and without
        // one a later year's charge 0 (Excel 16.0.20729, engine case ms-dep-life: VDB(100,1,B1,0,0) is
        // #NUM! and over 0 to 1, 1 to 1 and 1 to 2 #DIV/0!; with TRUE #NUM!, #NUM!, 0 and 0).
        let [cost, salvage, life, start, end] = numbers.stored();
        if life.is_nan() && life.is_sign_positive() {
            super::kit::within_range(&[cost, salvage, start, end], W::Num)?;
            let [factor] = factor.judged()?;
            return if cost < 0.0 || salvage < 0.0 || factor < 0.0 || start < 0.0 || end < start {
                fail(W::Num)
            } else if no_switch && start >= 1.0 {
                Ok(CalcValue::number(0.0))
            } else if no_switch || end == 0.0 {
                fail(W::Num)
            } else {
                fail(W::Div0)
            };
        }
        let ([cost, salvage, life, start, end], [factor]) = (numbers.judged()?, factor.judged()?);
        match dep::vdb_kernel(cost, salvage, life, start, end, factor, no_switch) {
            // A walk Excel does not finish either (dc-y4ahp).
            Err(dep::VdbStop::Endless { argument }) => Err(s.not_modelled(Some(argument))),
            Err(dep::VdbStop::Error(code)) => out_with_subnormal(s, Err(code)),
            Ok(value) => out_with_subnormal(s, Ok(value)),
        }
    }
    26 amorlinc_fn |s, a, sv| {
        let [cost, purchased, first, salvage, period, rate, basis] = amor_arguments(s, a, sv)?;
        // Counted a day later in a workbook with 1904 dates (super::bonds::day_later), as AMORDEGRC.
        let later = super::bonds::day_later(sv);
        let (purchased, first) = (purchased + later, first + later);
        past_range_amor(s, [cost, period, rate], |[cost, period, rate]| {
            amor::amorlinc_kernel(cost, purchased, first, salvage, period, rate, Some(basis))
        })
    }
    27 amordegrc_fn |s, a, sv| {
        let [cost, purchased, first, salvage, period, rate, basis] = amor_arguments(s, a, sv)?;
        // Counted a day later in a workbook with 1904 dates (super::bonds::day_later).
        let later = super::bonds::day_later(sv);
        let (purchased, first) = (purchased + later, first + later);
        past_range_amor(s, [cost, period, rate], |[cost, period, rate]| {
            amor::amordegrc_kernel(cost, purchased, first, salvage, period, rate, Some(basis))
        })
    }
    28 dollarde_fn |s, a, sv| {
        let [price, fraction] = required(s, a)?.judged()?;
        // A subnormal result is +0 (na5 sweep1).
        out_flushing_subnormal(s, dollar::dollarde_kernel(price, fraction))
    }
    29 dollarfr_fn |s, a, sv| {
        let [price, fraction] = required(s, a)?.judged()?;
        // A subnormal result is +0 (na5 sweep1).
        out_flushing_subnormal(s, dollar::dollarfr_kernel(price, fraction))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ExcelText, NumericMode};

    /// Excel 16.0.20625 (cfr2 fx-fn-nu0-6, B3 = ROUND(8E+307*2,-308)): SLN reads all three
    /// arguments before rejecting an overflowed number, so `=SLN(B3,100,"bad")` is #VALUE! while
    /// `=SLN(B3,100,10)` is #NUM!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sln_reads_all_arguments_before_rejecting_overflow() {
        let overflow = || CalcValue::excel_overflow_number(f64::NAN).expect("a NaN");
        let text = |s: &str| CalcValue::text(ExcelText::from_interop_assignment(s));
        let call = |args: &[CalcValue]| {
            let numeric = NumericMode::Fast;
            let mut services = EvalServices::new(&numeric);
            sln_fn(args, &mut services)
        };
        assert_eq!(call(&[overflow(), CalcValue::number(100.0), text("bad")]).unwrap(), CalcValue::error(W::Value));
        assert_eq!(call(&[overflow(), CalcValue::number(100.0), CalcValue::number(10.0)]).unwrap(), CalcValue::error(W::Num));
        assert_eq!(call(&[CalcValue::number(100.0), CalcValue::number(10.0), overflow()]).unwrap(), CalcValue::error(W::Num));
        // Excel 16.0.20625, cfr2 B21: =SLN(C2,100,0) is #DIV/0!, the life judged before the cost.
        assert_eq!(call(&[overflow(), CalcValue::number(100.0), CalcValue::number(0.0)]).unwrap(), CalcValue::error(W::Div0));
    }

    /// Excel 16.0.20625 (cfr2 fx-fn-nu0-6, B3 = ROUND(8E+307*2,-308)): DDB reads all arguments
    /// before rejecting an overflowed number, so `=DDB(B3,100,5,1,"bad")` and
    /// `=DDB(1000,B3,5,"bad")` are #VALUE! while an overflowed argument with valid siblings is
    /// #NUM!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ddb_reads_all_arguments_before_rejecting_overflow() {
        let overflow = || CalcValue::excel_overflow_number(f64::NAN).expect("a NaN");
        let text = |s: &str| CalcValue::text(ExcelText::from_interop_assignment(s));
        let call = |args: &[CalcValue]| {
            let numeric = NumericMode::Fast;
            let mut services = EvalServices::new(&numeric);
            ddb_fn(args, &mut services)
        };
        assert_eq!(
            call(&[overflow(), CalcValue::number(100.0), CalcValue::number(5.0), CalcValue::number(1.0), text("bad")]).unwrap(),
            CalcValue::error(W::Value)
        );
        assert_eq!(
            call(&[CalcValue::number(1000.0), overflow(), CalcValue::number(5.0), text("bad")]).unwrap(),
            CalcValue::error(W::Value)
        );
        assert_eq!(
            call(&[overflow(), CalcValue::number(100.0), CalcValue::number(5.0), CalcValue::number(1.0), CalcValue::number(2.0)]).unwrap(),
            CalcValue::error(W::Num)
        );
        assert_eq!(
            call(&[CalcValue::number(1000.0), overflow(), CalcValue::number(5.0), CalcValue::number(1.0)]).unwrap(),
            CalcValue::error(W::Num)
        );
    }

    /// Excel 16.0.20625 (cfr2 flag-221..flag-234, A5 = ROUND(8E+307*2,-308), A7 = -A5): RATE reads
    /// every argument before rejecting an overflow number in nper, pmt, pv, fv or type as #NUM!,
    /// so `=RATE(10,A5,1000,NA())` is #N/A, while an overflow guess is handed on and fails
    /// `!(guess > -1)` as #VALUE!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rate_reads_all_arguments_before_rejecting_overflow() {
        let pos_overflow = || CalcValue::excel_overflow_number(f64::NAN).expect("a NaN");
        let neg_overflow = || CalcValue::excel_overflow_number(-f64::NAN).expect("a NaN");
        let call = |args: &[CalcValue]| {
            let numeric = NumericMode::Fast;
            let mut services = EvalServices::new(&numeric);
            rate_fn(args, &mut services)
        };
        assert_eq!(call(&[CalcValue::number(10.0), pos_overflow(), CalcValue::number(1000.0), CalcValue::error(W::NA)]).unwrap(), CalcValue::error(W::NA));
        assert_eq!(call(&[CalcValue::number(10.0), CalcValue::number(-100.0), CalcValue::number(1000.0), CalcValue::error(W::NA), CalcValue::number(0.0), pos_overflow()]).unwrap(), CalcValue::error(W::NA));
        assert_eq!(call(&[CalcValue::number(10.0), pos_overflow(), CalcValue::number(1000.0)]).unwrap(), CalcValue::error(W::Num));
        assert_eq!(call(&[CalcValue::number(10.0), neg_overflow(), CalcValue::number(1000.0)]).unwrap(), CalcValue::error(W::Num));
        assert_eq!(call(&[CalcValue::number(10.0), CalcValue::number(-100.0), pos_overflow()]).unwrap(), CalcValue::error(W::Num));
        assert_eq!(call(&[CalcValue::number(10.0), CalcValue::number(-100.0), CalcValue::number(1000.0), neg_overflow()]).unwrap(), CalcValue::error(W::Num));
        assert_eq!(call(&[neg_overflow(), CalcValue::number(-100.0), CalcValue::number(1000.0)]).unwrap(), CalcValue::error(W::Num));
        assert_eq!(call(&[CalcValue::number(10.0), CalcValue::number(-100.0), CalcValue::number(1000.0), CalcValue::number(0.0), neg_overflow()]).unwrap(), CalcValue::error(W::Num));
        assert_eq!(call(&[CalcValue::number(10.0), CalcValue::number(-100.0), CalcValue::number(1000.0), CalcValue::number(0.0), CalcValue::number(0.0), pos_overflow()]).unwrap(), CalcValue::error(W::Value));
        assert_eq!(call(&[CalcValue::number(10.0), CalcValue::number(-100.0), CalcValue::number(1000.0), CalcValue::number(0.0), CalcValue::number(0.0), neg_overflow()]).unwrap(), CalcValue::error(W::Value));
        // The guess is tested before an overflow nper..type is #NUM! (cfr2 flag-307, Excel
        // 16.0.20625: `=RATE(10,A5,1000,0,0,A5)`, `=RATE(10,A5,1000,0,0,-2)`,
        // `=RATE(10,-100,1000,0,A5,-2)` and `=RATE(10,-100,1000,0,A5,A5)` are #VALUE!).
        let n = CalcValue::number;
        assert_eq!(call(&[n(10.0), pos_overflow(), n(1000.0), n(0.0), n(0.0), pos_overflow()]).unwrap(), CalcValue::error(W::Value));
        assert_eq!(call(&[n(10.0), pos_overflow(), n(1000.0), n(0.0), n(0.0), n(-2.0)]).unwrap(), CalcValue::error(W::Value));
        assert_eq!(call(&[n(10.0), n(-100.0), n(1000.0), n(0.0), pos_overflow(), n(-2.0)]).unwrap(), CalcValue::error(W::Value));
        assert_eq!(call(&[n(10.0), n(-100.0), n(1000.0), n(0.0), pos_overflow(), pos_overflow()]).unwrap(), CalcValue::error(W::Value));
    }

    /// Excel 16.0.20625 (cfr2 flag-186..flag-204, A5 = ROUND(8E+307*2,-308), A7 = -A5): XIRR hands
    /// Excel's overflow number on as its stored NaN wherever it reads a number (guess, single
    /// values/dates, and pair cells), so earlier/later argument errors and single-pair `#N/A`
    /// still decide before the kernel returns `#NUM!`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn xirr_reads_overflow_numbers_as_stored() {
        let pos_overflow = || CalcValue::excel_overflow_number(f64::NAN).expect("a NaN");
        let neg_overflow = || CalcValue::excel_overflow_number(-f64::NAN).expect("a NaN");
        let n = CalcValue::number;
        let err = CalcValue::error;
        let text = |s: &str| CalcValue::text(ExcelText::from_interop_assignment(s));
        let col = |cells: Vec<CalcValue>| {
            CalcValue::array(CalcArray::from_rows(cells.into_iter().map(|c| vec![c]).collect()).unwrap())
        };
        let c_vals = || col(vec![n(-100.0), n(55.0), n(65.0)]);
        let d_vals = || col(vec![n(45000.0), n(45180.0), n(45365.0)]);
        let call = |args: &[CalcValue]| {
            let numeric = NumericMode::Fast;
            let mut services = EvalServices::new(&numeric);
            xirr_fn(args, &mut services)
        };
        assert_eq!(call(&[c_vals(), d_vals(), pos_overflow()]).unwrap(), err(W::Num));
        assert_eq!(call(&[col(vec![pos_overflow(), n(55.0), n(65.0)]), d_vals()]).unwrap(), err(W::Num));
        assert_eq!(call(&[c_vals(), d_vals(), neg_overflow()]).unwrap(), err(W::Num));
        assert_eq!(call(&[col(vec![n(-100.0), n(110.0)]), col(vec![n(45000.0), err(W::Div0)]), pos_overflow()]).unwrap(), err(W::Div0));
        assert_eq!(call(&[err(W::NA), d_vals(), pos_overflow()]).unwrap(), err(W::NA));
        assert_eq!(call(&[text("x"), d_vals(), pos_overflow()]).unwrap(), err(W::Value));
        assert_eq!(call(&[c_vals(), col(vec![n(45000.0), text("x"), n(45365.0)]), pos_overflow()]).unwrap(), err(W::Value));
        assert!(cash::scalar_number_from_eval(&col(vec![pos_overflow()])).unwrap().is_nan());
        assert_eq!(call(&[c_vals(), col(vec![pos_overflow(), n(45180.0), n(45365.0)])]).unwrap(), err(W::Num));
        assert_eq!(call(&[c_vals(), col(vec![n(45000.0), pos_overflow(), n(45365.0)])]).unwrap(), err(W::Num));
        assert_eq!(call(&[col(vec![n(-100.0), pos_overflow(), n(65.0)]), d_vals()]).unwrap(), err(W::Num));
        assert_eq!(call(&[col(vec![n(-100.0), pos_overflow(), n(65.0)]), col(vec![n(45000.0), err(W::NA), n(45365.0)])]).unwrap(), err(W::NA));
        assert_eq!(call(&[col(vec![n(-100.0), n(55.0), pos_overflow()]), col(vec![n(45000.0), text("x"), n(45365.0)])]).unwrap(), err(W::Value));
        assert_eq!(call(&[col(vec![n(-100.0), pos_overflow(), err(W::NA)]), d_vals()]).unwrap(), err(W::NA));
        assert_eq!(call(&[pos_overflow(), n(45000.0)]).unwrap(), err(W::NA));
        assert_eq!(call(&[n(-100.0), pos_overflow()]).unwrap(), err(W::NA));
        assert_eq!(call(&[pos_overflow(), d_vals()]).unwrap(), err(W::Num));
    }
}
