//! The arithmetic family fragment: the arithmetic operators and their kernels.
//!
//! Each operand is a scalar value (the caller dereferences a reference first) read through
//! worksheet number coercion, the left operand before the right, so the left operand's error or
//! coercion error is the result when both have one. The result follows the number publication
//! rule: an overflow is #NUM! and a zero is +0.
//!
//! A product or quotient below the normal range is +0 (dc-b1l, measured in Excel 16.0.20430 on
//! 2026-10-25: `=2.2250738585073E-308/2`, `=POWER(2,-1022)*0.5`, `=POWER(2,-1000)*POWER(2,-52)`,
//! `=-POWER(2,-1022)/2` and `=(POWER(2,-1022)*1.5)/2` are all 0, and
//! `=POWER(2,-1022)-POWER(2,-1022)*0.75` is 2^-1022, its product having been 0). A sum or
//! difference below it is not: `=POWER(2,-1022)*(1+POWER(2,-52))-POWER(2,-1022)` is 2^-1074 in
//! Excel. The computed-subnormal probes in dc-1943 confirm that + and - retain such values,
//! while * and / flush a subnormal result, and ^ flushes the probed subnormal results.

use super::FunctionId;
use crate::call::{EvalServices, FunctionFault};
use crate::coerce;
use crate::kernel::{Exit, Site, Step};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};

use calc_catalogue::aggregate::{MAX, MIN};
use calc_catalogue::operators::arithmetic::{
    CODE, DIVIDE, ENTRIES as DECLARATIONS, MINUS, NEGATE, PERCENT, PLUS, POWER, TIMES, UNARY_PLUS,
};

attach_eager_family! {
    code: CODE; declarations: DECLARATIONS;
    PLUS => plus;
    MINUS => minus;
    TIMES => times;
    DIVIDE => divide;
    POWER => power;
    NEGATE => negate;
    UNARY_PLUS => unary_plus;
    PERCENT => percent;
}

fn plus(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    if let Some(zeroed) = lotus_zeroed(arguments, services) {
        return binary(PLUS, &zeroed, services, Site::add);
    }
    binary(PLUS, arguments, services, Site::add)
}

/// Whether [`of_ordinary_numbers`] can answer the entry `id` given `count` arguments.
pub(crate) fn takes_ordinary_numbers(id: FunctionId, count: usize) -> bool {
    match id {
        PLUS | MINUS | TIMES | DIVIDE => count == 2,
        NEGATE | PERCENT => count == 1,
        MAX | MIN => count > 0,
        _ => false,
    }
}

/// The answer of an arithmetic operator other than `^`, of MAX or of MIN (the entry `id`) over
/// ordinary numbers, by the sites its kernel uses and without a call's preparation: most of a
/// workbook's operations are these. `None` for any other entry, and wherever the kernel has a rule
/// beyond that one site: a number below the normal range or not finite, a divisor of 0, an answer
/// that is either. The kernel then answers, as it does in every call.
pub(crate) fn of_ordinary_numbers(id: FunctionId, arguments: &[f64]) -> Option<f64> {
    use crate::ported::excel_numeric as x87;
    let ordinary = |number: f64| number == 0.0 || number.is_normal();
    if !arguments.iter().all(|&number| ordinary(number)) {
        return None;
    }
    let answer = match (id, arguments) {
        (PLUS, &[a, b]) => x87::excel_x87_add(a, b),
        (MINUS, &[a, b]) => x87::excel_x87_sub(a, b),
        (TIMES, &[a, b]) => x87::excel_x87_mul(a, b),
        (DIVIDE, &[a, b]) if b != 0.0 => x87::excel_x87_div(a, b),
        (PERCENT, &[a]) => x87::excel_x87_div(a, 100.0),
        (NEGATE, &[a]) => -a,
        // The first of equal ones, which are the same number.
        (MAX, _) => arguments.iter().copied().reduce(|best, number| if number > best { number } else { best })?,
        (MIN, _) => arguments.iter().copied().reduce(|best, number| if number < best { number } else { best })?,
        _ => return None,
    };
    // A zero is +0, and so is the sum of it and +0.
    ordinary(answer).then_some(answer + 0.0)
}

fn is_text(value: &CalcValue) -> bool {
    matches!(value.core_ref(), CoreRef::Text(_))
}

/// The operands of an arithmetic operator on a sheet with the Lotus evaluation option, a text
/// operand read as 0 (dc-4oy5). Excel 16.0.20625 (en-ZA, ww35 `tev1-matrix-live.tsv`): with the flag
/// every one of + - * / ^, unary -, `--` and % gave the number-0 reading for any text operand, from a
/// cell, a literal, a function result, a name or an array element, numeric text ("5", " 5 ", "1e2",
/// "2020-01-01") and empty text included (default mode reads numeric text as its number and gives
/// #VALUE! for the rest). A later operand's error still wins (`="abc"+#N/A` is #N/A). `None` when
/// the option is off or no operand is text.
pub(super) fn lotus_zeroed(arguments: &[CalcValue], services: &EvalServices<'_>) -> Option<Vec<CalcValue>> {
    if !(services.lotus_evaluation() && arguments.iter().any(is_text)) {
        return None;
    }
    Some(
        arguments
            .iter()
            .map(|a| if is_text(a) { CalcValue::number(0.0) } else { a.clone() })
            .collect(),
    )
}

fn minus(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    if let Some(zeroed) = lotus_zeroed(arguments, services) {
        return binary(MINUS, &zeroed, services, Site::subtract);
    }
    binary(MINUS, arguments, services, Site::subtract)
}

fn times(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let zeroed = lotus_zeroed(arguments, services);
    binary(TIMES, zeroed.as_deref().unwrap_or(arguments), services, |site, a, b| {
        Ok(flushed(site.multiply(a, b)?))
    })
}

fn divide(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let zeroed = lotus_zeroed(arguments, services);
    binary(DIVIDE, zeroed.as_deref().unwrap_or(arguments), services, |site, a, b| {
        // Excel treats any subnormal divisor as zero (#DIV/0!), even when the mathematical
        // quotient would be finite (dc-ftgsr; Excel 16.0.20625.20142, NUM.SUBNORMAL.DIVISOR).
        if b.is_subnormal() {
            return Err(Exit::Error(WorksheetErrorCode::Div0));
        }
        Ok(flushed(site.divide(a, b)?))
    })
}

/// A product or quotient as Excel publishes it: +0 below the normal range (see the module
/// documentation).
fn flushed(x: f64) -> f64 {
    if x.is_subnormal() { 0.0 } else { x }
}

fn power(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let zeroed = lotus_zeroed(arguments, services);
    let arguments = zeroed.as_deref().unwrap_or(arguments);
    let site = Site::new(POWER, services);
    let mut exponent = None;
    let result = Site::finish(site.scalar_operands(arguments).and_then(|()| {
        let x = power_operand(&site, arguments, 0)?;
        let y = power_operand(&site, arguments, 1)?;
        exponent = Some(y);
        if y < 0.0 {
            return crate::float_status::negative_power(services, true, power_value(&site, x, y));
        }
        power_value(&site, x, y)
    }));
    // The operator meets the floating-point status by its exponent ([`crate::float_status`]).
    crate::float_status::raised_to(services, exponent, result)
}

/// The base of POWER and `^`. Excel's overflow number is a base past the double range: a negative
/// power of it is 0, the power 0 is 1 and a positive power overflows (sweep280, Excel 16.0.20625, G2 =
/// ROUND(2^1023*(2-2^-52),-307): POWER(G2,-1), G2^-3, POWER(G2,-1.5) are 0, POWER(G2,0) is 1,
/// POWER(G2,2) and POWER(G2,0.5) #NUM!, POWER(G2,-0.5) #NUM! as SQRT(G2) is). It reaches the kernel as
/// the NaN it is stored as, and so does an exponent (`index` 1; [`crate::ported::power_fn`]).
pub(super) fn power_operand(site: &Site<'_>, arguments: &[CalcValue], index: usize) -> Step<f64> {
    match arguments[index].as_number() {
        Some(n) if arguments[index].is_excel_overflow() => Ok(n),
        _ => super::kit::num_with_subnormal(site, arguments, index),
    }
}

/// POWER's kernel distinguishes flushed integer/reciprocal results from retained fractional
/// subnormals. The operator also retains the recorded fractional results from normal inputs.
pub(super) fn power_value(site: &Site<'_>, x: f64, y: f64) -> Step<CalcValue> {
    super::kit::out_with_subnormal(site, Ok(raise(site, x, y)?))
}

fn binary<'m>(
    id: FunctionId,
    arguments: &[CalcValue],
    services: &EvalServices<'m>,
    operation: fn(&Site<'m>, f64, f64) -> Step<f64>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(id, services);
    Site::finish(operands(&site, arguments).and_then(|(a, b)| {
        let result = operation(&site, a, b)?;
        if id == PLUS || id == MINUS {
            super::kit::out_with_subnormal(&site, Ok(result))
        } else {
            site.number(result)
        }
    }))
}

fn operands(site: &Site<'_>, arguments: &[CalcValue]) -> Step<(f64, f64)> {
    site.scalar_operands(arguments)?;
    let a = super::kit::num_with_subnormal(site, arguments, 0)?;
    let b = super::kit::num_with_subnormal(site, arguments, 1)?;
    Ok((a, b))
}

/// `x ^ y`: Excel's power kernel (ported/power_fn.rs, OxFunc 6fca3518) for every pair: 0 to a
/// negative power #DIV/0!, 0 to the power 0 and a positive subnormal below 2^-1026 to it #NUM!,
/// binary exponentiation with stored x87 products for a whole exponent below 2^32 (a square too:
/// sweep280 whole r4 pow2, 14 numbers whose binary64 square differs from the stored x87 one, x^2
/// and POWER(x,2) the x87 one in all 28), a decimal scale for a base of 10, `exp(y ln x)` on the x87
/// backend for a fractional exponent, and Excel's real-root rule for a negative base. A power whose
/// kernel path rounds nothing (an exponent of 0 or 1, a base of 0 or 1, and -1 to a whole power)
/// is decided under every numeric mode; any other is an arithmetic site.
pub(super) fn raise(site: &Site<'_>, x: f64, y: f64) -> Step<f64> {
    let rounds_nothing =
        y == 0.0 || y == 1.0 || x == 0.0 || x == 1.0 || x == -1.0 && y.fract() == 0.0;
    if !rounds_nothing {
        site.binary64()?;
    }
    crate::ported::power_fn::power_kernel(x, y).map_err(Exit::Error)
}

/// `-x`: changes the sign bit, except positive subnormals below `2^-1026`
/// (`0x0000_0000_0000_0001..=0x0000_ffff_ffff_ffff`), which Excel preserves with their positive
/// bits unchanged (dc-ddpgx; Excel 16.0.20625.20142, NUM.SUBNORMAL.NEGATE). Positive subnormals at
/// or above `2^-1026` and all negative subnormals negate normally; zero of either sign publishes +0.
fn negate(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    // Excel keeps the entire stored overflow encoding, including its sign bit. The negation raises
    // the floating-point status ([`crate::float_status`]; sweep280 lookup r10 SC:
    // `=IF(A2=1,ISERROR(-$Z$1),ISERROR(ROUND(5,0)))` over two records is 3, r10 P2:
    // `=(-$Z$1=0)*0+ROUND(5,0)` is #NUM!).
    if arguments[0].is_excel_overflow() {
        crate::float_status::tested(services, &arguments[0]);
        return Ok(arguments[0].clone());
    }
    let zeroed = lotus_zeroed(arguments, services);
    let arguments = zeroed.as_deref().unwrap_or(arguments);
    let site = Site::new(NEGATE, services);
    Site::finish(
        site.scalar_operands(arguments)
            .and_then(|()| super::kit::num_with_subnormal(&site, arguments, 0))
            .and_then(|x| {
                let result = if x == 0.0 {
                    0.0
                } else if super::kit::excel_hi16_zero(x) {
                    x
                } else {
                    -x
                };
                super::kit::out_with_subnormal(&site, Ok(result))
            }),
    )
}

/// `+x`: Excel's unary plus leaves its operand's value as it is, including a computed subnormal;
/// a zero is +0, a blank stays blank and a LAMBDA's parameter left out stays left out (Excel
/// 16.0.20625, sweep280 omit3 and omit4: `=ISBLANK(+A9)` and `=LAMBDA([x],ISOMITTED(+x))()` are
/// TRUE, `=(+A9)&"a"` is a).
fn unary_plus(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(UNARY_PLUS, services);
    Site::finish(site.scalar_operands(arguments).and_then(|()| {
        let operand = &arguments[0];
        if operand.is_excel_overflow() {
            return Ok(operand.clone());
        }
        match operand.core_ref() {
            CoreRef::Number(n) if n.is_subnormal() => Ok(CalcValue::number(n)),
            CoreRef::Number(n) => site.number(site.argument(0, coerce::operand(n))?),
            CoreRef::Empty | CoreRef::Missing | CoreRef::Text(_) | CoreRef::Logical(_) => {
                Ok(operand.clone())
            }
            CoreRef::Error(code) => Err(Exit::Error(code)),
            CoreRef::Array(_) | CoreRef::Reference(_) => Err(site.not_modelled(Some(0))),
        }
    }))
}

/// `x%` is `x / 100`. Computed subnormal operands are accepted and subnormal results flush to +0
/// (dc-2lipd; Excel 16.0.20625.20142, NUM.SUBNORMAL.PRODUCT-ORDER).
fn percent(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let zeroed = lotus_zeroed(arguments, services);
    let arguments = zeroed.as_deref().unwrap_or(arguments);
    let site = Site::new(PERCENT, services);
    Site::finish(
        site.scalar_operands(arguments)
            .and_then(|()| super::kit::num_with_subnormal(&site, arguments, 0))
            .and_then(|x| site.divide(x, 100.0))
            .and_then(|x| site.number(flushed(x))),
    )
}
