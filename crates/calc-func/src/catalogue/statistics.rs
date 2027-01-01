//! The descriptive statistics family fragment ported from OxFunc (functions/ at 6fca3518):
//! deviations and means, the order statistics (MEDIAN, MODE, LARGE, SMALL, RANK, PERCENTILE,
//! QUARTILE, PERCENTRANK), variances and standard deviations, the paired statistics (COVAR,
//! CORREL, SLOPE, INTERCEPT, STEYX, FORECAST and the like), the moments, TRIMMEAN, STANDARDIZE,
//! FISHER, PROB, FREQUENCY, and LINEST, LOGEST, TREND and GROWTH. The numeric kernels are OxFunc's ([`crate::ported`]).
//!
//! The lists are read by the aggregate family's rule ([`super::aggregate`]): a direct argument
//! through number coercion, a held value (a cell of a reference, an element of an array) as a
//! number only, text, logicals and blank cells skipped; the A-suffixed functions read held text
//! as 0 and held logicals as 1 and 0. MODE also skips direct text and logicals.
//! The paired statistics skip a position where either list
//! holds no number, and lists of different sizes are #N/A.

use super::aggregate::{Held, direct_first};
use super::kit::{
    fail, flag, given, grid, held_cells, num, num_as_stored, numbers, out, out_chosen, out_matrix, out_with_subnormal, pairs, read, read_given, arrays_first, values,
};
use crate::call::EvalServices;
use crate::kernel::{Exit, Site, Step};
use crate::ported::paired_stats_common::{self as paired, CovarianceDivisor};
use crate::ported::percentrank_common::{PercentRankMode, percentrank};
use crate::ported::real_policy::beyond_every_number;
use crate::ported::rank_common::{RankOrder, chosen_place, order_statistic_index, rank_avg, rank_eq};
use crate::ported::variance_common::{VarianceDivisor, stdev_from_values, variance_from_values};
use crate::ported::{self as k};
use crate::value::{CalcArray, CalcValue, CoreRef, ReferenceLike, WorksheetErrorCode};
use std::collections::BTreeMap;

use calc_catalogue::ported::statistics::{CODE, ENTRIES as DECLARATIONS};

mod c_sort;
mod ets;

/// Every argument's numbers by the aggregate rule `held`.
fn all(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>, held: Held) -> Step<Vec<f64>> {
    numbers(site, a, 0, a.len(), sv, held)
}

/// Argument `index`'s numbers by the aggregate rule for numbers.
fn list(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<Vec<f64>> {
    numbers(site, a, index, index + 1, sv, Held::Numbers)
}

fn sorted(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    values
}

/// Argument `index`'s numeric values preserving qualified overflow encodings (for LARGE, SMALL,
/// RANK, RANK.EQ and RANK.AVG). Unqualified nonfinite numbers stay refused.
fn order_values(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<Vec<CalcValue>> {
    let mut found = Vec::new();
    let mut held_array = false;
    values(site, a, index, index + 1, sv, &mut |held, value| {
        if !held {
            if value.is_excel_overflow() {
                found.push(value.clone());
            } else {
                found.push(CalcValue::number(site.number_argument(index, value)?));
            }
            return Ok(());
        }
        match value.core_ref() {
            CoreRef::Number(_) if value.is_excel_overflow() => found.push(value.clone()),
            CoreRef::Number(n) => {
                found.push(CalcValue::number(
                    site.argument(index, crate::coerce::operand(n))?,
                ));
            }
            CoreRef::Error(code) => return fail(code),
            // An array an array holds (a GROUPBY result's cell) is no number: #N/A once every value
            // is read, an error read after it first, as the other readers give it
            // ([`super::aggregate::held_arrays_last`]; Excel 16.0.20625, sweep280 stats r6 nested2, G =
            // GROUPBY(F1:F4,G1:G4,LAMBDA(x,x),0,0): `=LARGE(G,1)`, `=LARGE(HSTACK(G,{1;2}),1)` and
            // `=LARGE(G,0)` are #N/A, `=SMALL(VSTACK(G,HSTACK(1/0,1)),1)` #DIV/0!).
            CoreRef::Array(_) => held_array = true,
            CoreRef::Reference(_) => return Err(site.not_modelled(Some(index))),
            CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Missing => {}
        }
        Ok(())
    })?;
    super::aggregate::held_arrays_last(held_array)?;
    Ok(found)
}

/// The k-th largest (`largest`) or smallest number of argument 0. k is read before the array's
/// values, as every selector of an order statistic is, and its domain checked after them (Excel
/// 16.0.20625, sweep280 stats r3 order2, order3, 2026-12-17: `=LARGE({1,#DIV/0!,3},NA())`,
/// `=SMALL(A1:A3,NA())` over 1, #DIV/0!, 3 and `=PERCENTILE.EXC({1,#DIV/0!,3},NA())` are #N/A; with
/// #N/A in B2 and 4 in D2, `=LARGE(D2:E2,B2)` in E2 is #N/A without reading E2). A k past the
/// double range is out of the domain, which comes after the values' errors, as QUARTILE's does
/// (sweep280 stats overflow: `=LARGE(VSTACK(1,NA()),B1)` is #N/A).
fn nth(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    largest: bool,
) -> Step<CalcValue> {
    // The direct arguments are read first, in order, as QUARTILE's are (Excel 16.0.20625,
    // sweep280 stats r11 s17: `=LARGE(#DIV/0!,#N/A)` is #DIV/0!, `=SMALL("bad",#N/A)` #VALUE!).
    direct_first(site, a)?;
    let k = num_as_stored(site, a, 1)?;
    let mut values = order_values(site, a, 0, sv)?;
    let index = order_statistic_index(values.len(), k, largest).map_err(Exit::Error)?;
    values.sort_by(|x, y| {
        x.as_number()
            .expect("numeric order value")
            .total_cmp(&y.as_number().expect("numeric order value"))
    });
    let sorted: Vec<f64> = values.iter().map(|v| v.as_number().expect("numeric order value")).collect();
    chosen_place(&sorted, index).map_err(Exit::Error)?;
    // The chosen number is published as it was read, a subnormal and a number past the double
    // range included, as MEDIAN's (Excel 16.0.20625, sweep280 stats r8 item4a, C1 =
    // 1.5*2^-1022-2^-1022: `=SMALL(C1:C2,1)` and `=LARGE(VSTACK(C1,-C1,1),2)` are C1).
    out_chosen(site, sorted[index])
}

fn rank(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    average: bool,
) -> Step<CalcValue> {
    let number = num_as_stored(site, a, 0)?;
    let ascending = if !given(a, 2) {
        false
    } else if let CoreRef::Text(text) = a[2].core_ref() {
        crate::coerce::spelled_logical(text).ok_or(Exit::Error(WorksheetErrorCode::Value))?
    } else {
        // The order is read as a logical: a number past Excel's largest is FALSE, so descending
        // (Excel 16.0.20625, sweep280 whole/w2-probe: `=RANK(9,{1;5;9},E1)` is 1 and with
        // -1E+300 3).
        flag(site, a, 2)?
    };
    let order = if ascending {
        RankOrder::Ascending
    } else {
        RankOrder::Descending
    };
    let vals = order_values(site, a, 1, sv)?;
    if !number.is_nan() && vals.iter().all(|v| !v.is_excel_overflow()) {
        let plain: Vec<f64> = vals.iter().map(|v| v.as_number().unwrap()).collect();
        let r = if average {
            rank_avg(number, &plain, order)
        } else {
            rank_eq(number, &plain, order)
        };
        return out(site, r);
    }
    let unsigned_zero = |x: f64| if x == 0.0 { 0.0 } else { x };
    let target = unsigned_zero(number);
    let (mut before, mut equal) = (0usize, 0usize);
    for value in &vals {
        let item = unsigned_zero(value.as_number().expect("numeric order value"));
        match item.total_cmp(&target) {
            std::cmp::Ordering::Equal => equal += 1,
            std::cmp::Ordering::Greater if matches!(order, RankOrder::Descending) => before += 1,
            std::cmp::Ordering::Less if matches!(order, RankOrder::Ascending) => before += 1,
            _ => {}
        }
    }
    if equal == 0 {
        return fail(WorksheetErrorCode::NA);
    }
    let result = if average {
        (before + 1) as f64 + (equal - 1) as f64 / 2.0
    } else {
        (before + 1) as f64
    };
    site.number(result)
}

fn percentile(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    exclusive: bool,
) -> Step<CalcValue> {
    // The direct arguments are read first (`=PERCENTILE(#DIV/0!,#N/A)` is #DIV/0!,
    // `=PERCENTILE.EXC("bad",#N/A)` #VALUE!, sweep280 stats r11 s17); p is read before the values,
    // and its domain checked after them, as LARGE's k is ([`nth`]).
    direct_first(site, a)?;
    let p = num_as_stored(site, a, 1)?;
    let mut values = list(site, a, 0, sv)?;
    if p.is_nan() {
        return fail(WorksheetErrorCode::Num);
    }
    // A subnormal interpolated value is published (Excel 16.0.20625, lane fxd1 2026-12-11).
    order_statistic(
        site,
        if exclusive {
            k::percentile_common::percentile_exc_kernel(&mut values, p)
        } else {
            k::percentile_common::percentile_inc_kernel(&mut values, p)
        },
    )
}

/// An order statistic's result: a value chosen at its rank as it was read, a number past the
/// double range included ([`out_chosen`]; the kernels refuse to interpolate one), an interpolated
/// one published with its subnormal kept.
fn order_statistic(site: &Site<'_>, result: Result<f64, WorksheetErrorCode>) -> Step<CalcValue> {
    out_chosen(site, result.map_err(Exit::Error)?)
}

fn quartile(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    exclusive: bool,
) -> Step<CalcValue> {
    // The direct arguments are read first, in order (Excel 16.0.20625, sweep280 stats r11 s17
    // and s17b: `=QUARTILE(#DIV/0!,#N/A)`, `=QUARTILE.INC(#DIV/0!,#N/A)` and
    // `=QUARTILE.EXC(#DIV/0!,#N/A)` are #DIV/0!, `=QUARTILE("bad",#N/A)` and
    // `=QUARTILE.EXC("bad",#N/A)` #VALUE!, `=QUARTILE({1;2;3},#N/A)` #N/A). Selector coercion
    // precedes sample errors, but domain validation follows them. Excel rejects negative
    // fractions before truncating the selector.
    direct_first(site, a)?;
    let raw_q = num_as_stored(site, a, 1)?;
    let mut values = list(site, a, 0, sv)?;
    if raw_q < 0.0 {
        return fail(WorksheetErrorCode::Num);
    }
    let q = raw_q.trunc();
    let admitted = if exclusive { 1.0..=3.0 } else { 0.0..=4.0 };
    if !admitted.contains(&q) {
        return fail(WorksheetErrorCode::Num);
    }
    order_statistic(
        site,
        if exclusive {
            k::percentile_common::percentile_exc_kernel(&mut values, q / 4.0)
        } else {
            k::percentile_common::percentile_inc_kernel(&mut values, q / 4.0)
        },
    )
}

/// PERCENTRANK and its siblings read the arguments given directly first, in order, through
/// number coercion (the array, x, the significance), then the values a range or an array holds,
/// as TRIMMEAN does; a significance left out is 3 (Excel 16.0.20625, lane cf-stats: `=PERCENTRANK(#N/A,#DIV/0!)` is #N/A,
/// `=PERCENTRANK(#REF!,"bad")` #REF!, `=PERCENTRANK("bad",#N/A)` #VALUE!,
/// `=PERCENTRANK(B1:B2,"x")` with errors in B1:B2 #VALUE!, `=PERCENTRANK(A1:A5,3,)` over 1..5 0.5
/// and `=PERCENTRANK(A1:A5,3.3,Z1)` with Z1 blank #NUM!).
fn percent_rank(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    mode: PercentRankMode,
) -> Step<CalcValue> {
    direct_first(site, a)?;
    let x = num_as_stored(site, a, 1)?;
    let significance = if given(a, 2) { num_as_stored(site, a, 2)? } else { 3.0 }.trunc() as i64;
    let values = list(site, a, 0, sv)?;
    out(site, percentrank(&values, x, significance, mode))
}

fn variance(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    held: Held,
    divisor: VarianceDivisor,
    root: bool,
) -> Step<CalcValue> {
    direct_first(site, a)?;
    let values = all(site, a, sv, held)?;
    out(
        site,
        if root {
            stdev_from_values(&values, divisor)
        } else {
            variance_from_values(&values, divisor)
        },
    )
}

/// The most frequent numbers, each with its count, in order of first appearance.
fn modes(values: &[f64]) -> Vec<f64> {
    let mut counts: BTreeMap<u64, (usize, usize)> = BTreeMap::new();
    for (position, value) in values.iter().enumerate() {
        let key = (if *value == 0.0 { 0.0 } else { *value }).to_bits();
        counts.entry(key).or_insert((position, 0)).1 += 1;
    }
    let best = counts.values().map(|(_, c)| *c).max().unwrap_or(0);
    if best < 2 {
        return Vec::new();
    }
    let mut found: Vec<(usize, f64)> = counts
        .iter()
        .filter(|(_, (_, c))| *c == best)
        .map(|(key, (first, _))| (*first, f64::from_bits(*key)))
        .collect();
    found.sort_by_key(|(first, _)| *first);
    found.into_iter().map(|(_, v)| v).collect()
}

/// MODE and MODE.SNGL (`all` false: the first) and MODE.MULT (`all`: a column of them): the most
/// frequent numbers, in order of first appearance; #N/A when no number repeats. A mode is one of
/// the values, published as it is, a subnormal one included (Excel 16.0.20625, lane cf-stats:
/// MODE of two cells holding 1.5*2^-1022-2^-1022 is 0x0008000000000000, MODE.MULT of
/// {s,s,t,t,0} and 0 spills s, t and 0), a number past the double range too.
fn most_frequent(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>, all_of_them: bool) -> Step<CalcValue> {
    super::aggregate::mode_direct_first(site, a, sv)?;
    let found = modes(&all(site, a, sv, Held::ModeNumbers)?);
    let Some(&first) = found.first() else {
        return fail(WorksheetErrorCode::NA);
    };
    // A mode past the double range is published as the value it was (its NaN payload).
    let publish = |m: f64| match CalcValue::excel_overflow_number(m) {
        Some(overflow) => Ok(overflow),
        None => out_with_subnormal(site, Ok(m)),
    };
    if !all_of_them {
        return publish(first);
    }
    let mut rows = Vec::with_capacity(found.len());
    for m in found {
        rows.push(vec![publish(m)?]);
    }
    CalcArray::from_rows(rows).map(CalcValue::array).ok_or_else(|| site.not_modelled(None))
}

/// The pairs of the paired statistics: their array arguments read first in formula order
/// ([`arrays_first`]), then the positions where both hold a number, a direct value that is not
/// one skipped as a held one is.
fn statistical_pairs(site: &Site<'_>, a: &[CalcValue], x: usize, y: usize, sv: &mut EvalServices<'_>) -> Step<Vec<(f64, f64)>> {
    arrays_first(site, a, &[x.min(y), x.max(y)], sv)?;
    pairs(site, a, x, y, sv).map_err(super::kit::paired_cell_error)
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 avedev |s, a, sv| {
        direct_first(s, a)?;
        let values = all(s, a, sv, Held::Numbers)?;
        let Some(avedev) = k::avedev_fn::avedev_kernel(&values) else {
            return fail(WorksheetErrorCode::Num);
        };
        s.number(avedev)
    }
    2 devsq |s, a, sv| {
        direct_first(s, a)?;
        let values = all(s, a, sv, Held::Numbers)?;
        if values.is_empty() {
            return fail(WorksheetErrorCode::Num);
        }
        use k::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub};
        // Excel stores each running total and each difference from the mean to binary64
        // after x87 rounding. Adjacent inputs and tie probes distinguish these stores. The mean
        // is AVERAGE's, its last addition adjusted as in SUM (Excel 16.0.20625, lane fxd1
        // 2026-12-11: {3, 2^53 - 1, -2^53} centres on 0; 1,500 cancellation-rich rows, 1,496
        // with the plain mean).
        let (mut sum, mut last_left) = (0.0, 0.0);
        for &value in &values {
            last_left = sum;
            sum = excel_x87_add(sum, value);
        }
        let mean = excel_x87_div(crate::adjust_final_sum(last_left, sum), values.len() as f64);
        let devsq = values
            .iter()
            .map(|&v| {
                let delta = excel_x87_sub(v, mean);
                let square = excel_x87_mul(delta, delta);
                if square < f64::MIN_POSITIVE { 0.0 } else { square }
            })
            .fold(0.0, excel_x87_add);
        s.number(devsq)
    }
    3 geomean |s, a, sv| {
        direct_first(s, a)?;
        let values = all(s, a, sv, Held::Numbers)?;
        // A value not above zero is #NUM!, compared by its high 16 bits as HARMEAN compares, so a
        // positive one below 2^-1026 is zero (sweep280 stats: `=GEOMEAN((1+2^-40)*2^-1022-2^-1022,1)`
        // is #NUM!).
        // So is one past the double range, which no product takes (Excel 16.0.20625, dc-6tn5f, A1 =
        // ROUND(8E+307*2,-308): GEOMEAN(A1), GEOMEAN(1E-300,A1) and GEOMEAN(VSTACK(A1,2,3))).
        if values.is_empty() || values.iter().any(|v| !v.is_finite() || *v <= 0.0 || super::kit::excel_hi16_zero(*v)) {
            return fail(WorksheetErrorCode::Num);
        }
        // Values all equal give that value, bit for bit and a subnormal too, with no log/exp
        // round trip (Excel 16.0.20625, sweep280 stats review: `=GEOMEAN(C3)` over
        // 1.5*2^-1022-2^-1022 is 0x0008000000000000; s17 again, bare: `=GEOMEAN(0.7,0.7,0.7,0.7,0.7)`
        // is 0x3fe6666666666666, `=GEOMEAN(1E+300,1E+300)` 1E+300, `=GEOMEAN(G3,G3)` G3).
        if values.iter().all(|value| *value == values[0]) {
            return out_with_subnormal(s, Ok(values[0]));
        }
        // One route for every product (excel_numeric::excel_geomean): the significands' product
        // with the exponents summed apart, rooted by the exponent's quotient. A root below the
        // normal range is published as the route writes it, a subnormal too (sweep280 stats:
        // `=GEOMEAN(C1:C3)` over 0.25, 0.5 and 0.75 times 2^-1022 is 0x0007c69379f4605c), and an
        // infinite one as the number Excel holds in its cell (r14 geo3: GEOMEAN of 1,061
        // quarters, a half and 38 ones is +inf).
        match k::excel_numeric::excel_geomean(&values) {
            None => fail(WorksheetErrorCode::Num),
            Some(root) if root.is_infinite() => Ok(CalcValue::number(root)),
            Some(root) => out_with_subnormal(s, Ok(root)),
        }
    }
    4 harmean |s, a, sv| {
        direct_first(s, a)?;
        let values = all(s, a, sv, Held::Numbers)?;
        // Both divisions can underflow independently. A zero reciprocal
        // still contributes to the sample count (dc-o0ydn).
        //
        // Every value is visited, and each one that fails replaces the failure before it, so the
        // last one decides: a value that is not above zero (compared by its high 16 bits, so a
        // positive one below 2^-1026 is zero) is #NUM!, a subnormal divisor #DIV/0! (as `=1/x`
        // is), and a sum of reciprocals that overflows #NUM!, the sum starting again from 0
        // (Excel 16.0.20625, sweep280 stats r3 review3/fu3/refarr4, s = 2^-1023, t = 2^-1062,
        // u = 2^-1022: `=HARMEAN(s)`, `=HARMEAN(0,s)`, `=HARMEAN(-1,2,s,3)`,
        // `=HARMEAN(u,u,u,u,s)` and `=HARMEAN(u,u,u,u,s,u)` are #DIV/0!; `=HARMEAN(s,0)`,
        // `=HARMEAN(s,2,-1,3)`, `=HARMEAN(t)`, `=HARMEAN(s,u,u,u,u)` and
        // `=HARMEAN(u,u,u,u,s,u,u,u,u)` #NUM!).
        let flush = k::real_policy::excel_underflow_to_zero;
        let mut reciprocal_sum = 0.0;
        let mut failure = None;
        for &v in &values {
            if v <= 0.0 || super::kit::excel_hi16_zero(v) {
                failure = Some(WorksheetErrorCode::Num);
            } else if v.is_subnormal() {
                failure = Some(WorksheetErrorCode::Div0);
            } else {
                reciprocal_sum = k::excel_numeric::excel_x87_add(
                    reciprocal_sum,
                    flush(k::excel_numeric::excel_x87_recip(v)),
                );
                if !reciprocal_sum.is_finite() {
                    failure = Some(WorksheetErrorCode::Num);
                    reciprocal_sum = 0.0;
                }
            }
        }
        if let Some(code) = failure {
            return fail(code);
        }
        if values.is_empty() {
            return fail(WorksheetErrorCode::NA);
        }
        let average = flush(k::excel_numeric::excel_x87_div(reciprocal_sum, values.len() as f64));
        if average == 0.0 {
            return fail(WorksheetErrorCode::Div0);
        }
        s.number(k::excel_numeric::excel_x87_recip(average))
    }
    5 median |s, a, sv| {
        direct_first(s, a)?;
        let values = sorted(all(s, a, sv, Held::Numbers)?);
        if values.is_empty() {
            return fail(WorksheetErrorCode::Num);
        }
        // The middle number, or the mean of the middle two; two equal ones are that number, one
        // past the double range too, which is no number to average (Excel 16.0.20625, sweep280
        // stats overflow and review3, B1 = E3 = ROUND(8E+307*2,-308): `=MEDIAN(VSTACK(B1,1,2))` is
        // 2, `=MEDIAN(E3,E3)` and `=MEDIAN(B1,B1,1)` are B1, `=MEDIAN(B1,1)` and
        // `=MEDIAN(1,B1,B1,2)` #NUM!).
        let mid = values.len() / 2;
        k::rank_common::chosen_place(&values, (values.len() - 1) / 2).map_err(Exit::Error)?;
        let (lower, upper) = (values[(values.len() - 1) / 2], values[mid]);
        if k::real_policy::value_order(lower, upper).is_eq() {
            return out_chosen(s, upper);
        }
        let mean = k::subtotal_aggregate_family::middle_pair_mean(lower, upper);
        if mean.is_nan() {
            return fail(WorksheetErrorCode::Num);
        }
        // W111's cancellation pairs have normal inputs and retain subnormal
        // results. Their input coercion and middle-value arithmetic stay the same.
        out_with_subnormal(s, Ok(mean))
    }
    6 mode |s, a, sv| { most_frequent(s, a, sv, false) }
    7 mode_sngl |s, a, sv| { most_frequent(s, a, sv, false) }
    8 mode_mult |s, a, sv| { most_frequent(s, a, sv, true) }
    9 large |s, a, sv| { nth(s, a, sv, true) }
    10 small |s, a, sv| { nth(s, a, sv, false) }
    // The ref of RANK, RANK.EQ and RANK.AVG takes only an operand that may give a reference
    // (dc-mx3x, Excel 16.0.20527, 2026-11-07, Formula2 and Formula alike): `=RANK(1,2)`,
    // `=RANK(1,{1,2})` and `=RANK(1,1+1)` are refused, `=RANK(1,B1:B3)` and
    // `=RANK(1,INDEX(B1:B3,0))` enter.
    11 rank_legacy |s, a, sv| { rank(s, a, sv, false) }
    12 rank_eq_fn |s, a, sv| { rank(s, a, sv, false) }
    13 rank_avg_fn |s, a, sv| { rank(s, a, sv, true) }
    14 percentile_legacy |s, a, sv| { percentile(s, a, sv, false) }
    15 percentile_inc |s, a, sv| { percentile(s, a, sv, false) }
    16 percentile_exc |s, a, sv| { percentile(s, a, sv, true) }
    17 quartile_legacy |s, a, sv| { quartile(s, a, sv, false) }
    18 quartile_inc |s, a, sv| { quartile(s, a, sv, false) }
    19 quartile_exc |s, a, sv| { quartile(s, a, sv, true) }
    20 percentrank_legacy |s, a, sv| {
        percent_rank(s, a, sv, PercentRankMode::Inclusive)
    }
    21 percentrank_inc |s, a, sv| {
        percent_rank(s, a, sv, PercentRankMode::Inclusive)
    }
    22 percentrank_exc |s, a, sv| {
        percent_rank(s, a, sv, PercentRankMode::Exclusive)
    }
    23 stdev |s, a, sv| {
        variance(s, a, sv, Held::Numbers, VarianceDivisor::Sample, true)
    }
    24 stdev_s |s, a, sv| {
        variance(s, a, sv, Held::Numbers, VarianceDivisor::Sample, true)
    }
    25 stdev_p |s, a, sv| {
        variance(s, a, sv, Held::Numbers, VarianceDivisor::Population, true)
    }
    26 stdeva |s, a, sv| {
        variance(s, a, sv, Held::Values, VarianceDivisor::Sample, true)
    }
    27 stdevp |s, a, sv| {
        variance(s, a, sv, Held::Numbers, VarianceDivisor::Population, true)
    }
    28 stdevpa |s, a, sv| {
        variance(s, a, sv, Held::Values, VarianceDivisor::Population, true)
    }
    29 var |s, a, sv| {
        variance(s, a, sv, Held::Numbers, VarianceDivisor::Sample, false)
    }
    30 var_s |s, a, sv| {
        variance(s, a, sv, Held::Numbers, VarianceDivisor::Sample, false)
    }
    31 var_p |s, a, sv| {
        variance(s, a, sv, Held::Numbers, VarianceDivisor::Population, false)
    }
    32 vara |s, a, sv| {
        variance(s, a, sv, Held::Values, VarianceDivisor::Sample, false)
    }
    33 varp |s, a, sv| {
        variance(s, a, sv, Held::Numbers, VarianceDivisor::Population, false)
    }
    34 varpa |s, a, sv| {
        variance(s, a, sv, Held::Values, VarianceDivisor::Population, false)
    }
    35 covar |s, a, sv| {
        out(s, paired::covariance_from_pairs(&statistical_pairs(s, a, 0, 1, sv)?, CovarianceDivisor::Population))
    }
    36 covariance_p |s, a, sv| {
        out(s, paired::covariance_from_pairs(&statistical_pairs(s, a, 0, 1, sv)?, CovarianceDivisor::Population))
    }
    37 covariance_s |s, a, sv| {
        out(s, paired::covariance_from_pairs(&statistical_pairs(s, a, 0, 1, sv)?, CovarianceDivisor::Sample))
    }
    38 correl |s, a, sv| {
        out(s, paired::correlation_from_pairs(&statistical_pairs(s, a, 0, 1, sv)?))
    }
    39 pearson |s, a, sv| {
        out(s, paired::correlation_from_pairs(&statistical_pairs(s, a, 0, 1, sv)?))
    }
    40 rsq |s, a, sv| {
        out(s, paired::rsq_from_pairs(&statistical_pairs(s, a, 0, 1, sv)?))
    }
    41 slope |s, a, sv| {
        out(s, paired::slope_from_pairs(&statistical_pairs(s, a, 1, 0, sv)?))
    }
    // INTERCEPT and FORECAST end in an addition, which keeps a subnormal result (Excel 16.0.20625,
    // lane cf-stats: INTERCEPT({1.5,4.5}*2^-1022,{1,4}) and FORECAST(0,..) are 0x0008000000000000).
    42 intercept |s, a, sv| {
        out_with_subnormal(s, paired::intercept_from_pairs(&statistical_pairs(s, a, 1, 0, sv)?))
    }
    43 steyx |s, a, sv| {
        out(s, k::moment_stats_family::steyx_kernel(&statistical_pairs(s, a, 1, 0, sv)?))
    }
    // FORECAST skips text given directly as the other paired statistics do (Excel 16.0.20625,
    // lane cf-stats: FORECAST(1,"hello",2) and FORECAST(1,"",2) are #DIV/0!). x is read first,
    // a number past the double range as the number it is, so that the pairs and the line decide
    // before x is used (sweep280 stats r11 s06 and s06b, A1 = ROUND(8E+307*2,-308):
    // `=FORECAST("a",{1;2},{1;2;3})` is #VALUE!, `=FORECAST(A1,#N/A,{1;2})` and
    // `=FORECAST(A1,{1;2},{1;2;3})` #N/A, `=FORECAST(A1,{1;#DIV/0!;3},{1;2;3})` and
    // `=FORECAST(A1,{1;2;3},{1;1;1})` #DIV/0!, `=FORECAST(A1,{1;2;3},{1;2;4})` #NUM!; FORECAST.LINEAR
    // the same).
    44 forecast_legacy |s, a, sv| {
        let x = num_as_stored(s, a, 0)?;
        out_with_subnormal(s, paired::forecast_from_pairs(&statistical_pairs(s, a, 2, 1, sv)?, x))
    }
    45 forecast_linear |s, a, sv| {
        let x = num_as_stored(s, a, 0)?;
        out_with_subnormal(s, paired::forecast_from_pairs(&statistical_pairs(s, a, 2, 1, sv)?, x))
    }
    46 kurt |s, a, sv| {
        direct_first(s, a)?;
        out(s, k::moment_stats_family::kurt_kernel(&all(s, a, sv, Held::Numbers)?))
    }
    47 skew |s, a, sv| {
        direct_first(s, a)?;
        out(s, k::moment_stats_family::skew_kernel(&all(s, a, sv, Held::Numbers)?))
    }
    48 skew_p |s, a, sv| {
        direct_first(s, a)?;
        out(s, k::moment_stats_family::skew_p_kernel(&all(s, a, sv, Held::Numbers)?))
    }
    // The arguments given directly are read first, in order, the values a range or an array holds
    // after them, and the percent's range is checked last, as PERCENTRANK reads (Excel
    // 16.0.20625, lane cf-stats: `=TRIMMEAN(#N/A,#DIV/0!)` is #N/A, `=TRIMMEAN({1,#N/A},"x")` and
    // `=TRIMMEAN(D1:D3,LAMBDA(x,x))` with #DIV/0! in D2 #VALUE!, `=TRIMMEAN(E1:E2,2)` with #N/A in
    // E1 #N/A).
    49 trimmean |s, a, sv| {
        direct_first(s, a)?;
        let percent = num_as_stored(s, a, 1)?;
        let mut values = list(s, a, 0, sv)?;
        out(s, k::moment_stats_family::trimmean_kernel(&mut values, percent))
    }
    50 standardize |s, a, sv| {
        let [x, mean, sd] = read(s, a)?.judged()?;
        out(s, k::standardize_fn::standardize_kernel(x, mean, sd))
    }
    51 fisher |s, a, sv| {
        out(s, k::fisher_fn::fisher_kernel(num(s, a, 0)?))
    }
    52 fisherinv |s, a, sv| {
        // Excel's number past the largest double is handed on as the value past every finite one
        // with its sign ([`crate::ported::real_policy::beyond_every_number`]), whose limits the
        // kernel gives: FISHERINV(E1) is 1, FISHERINV(E2) #NUM! (Excel 16.0.20625, sweep280 money r5
        // OVR-DIST and whole r4 hyp1, E1 = ROUND(8E+307*2,-308), E2 its negative).
        out(s, k::fisherinv_fn::fisherinv_kernel(crate::ported::real_policy::beyond_every_number(num_as_stored(s, a, 0)?)))
    }
    53 prob |s, a, sv| {
        prob_of_bounds(s, a, sv)
    }
    54 frequency |s, a, sv| {
        // Both arguments are taken, in order, before a cell of either is read: one left out is
        // #VALUE!, an error given directly is the answer, and bins that are an array of references,
        // which the data may be, are #VALUE! however few they are (Excel 16.0.20625, work-FREQUENCY-1:
        // `=FREQUENCY(,1/0)`, `=FREQUENCY(A1:A4,)`, `..,OFFSET(B1,{0;1},0))`, `..,OFFSET(B1,{1},0))` and
        // `..,INDIRECT({"B1";"B2"}))` are #VALUE!, `..,OFFSET(B1,1,0))` and `..,(B1,B2))` count; eval1 q1,
        // q2 and q4: `=FREQUENCY({1;#N/A},)` and `=FREQUENCY({1;#N/A},OFFSET(C1,{0;1},0))` are #VALUE!,
        // `=FREQUENCY(1/0,)` and `=FREQUENCY(A3,1/0)`, A3 holding #N/A, #DIV/0!).
        for (index, argument) in a.iter().enumerate() {
            match argument.core_ref() {
                CoreRef::Missing => return fail(WorksheetErrorCode::Value),
                CoreRef::Error(code) if argument.callable_value().is_none() => return fail(code),
                CoreRef::Array(array)
                    if index == 1 && array.iter_row_major().any(|cell| cell.as_reference().is_some()) =>
                {
                    return fail(WorksheetErrorCode::Value);
                }
                _ => {}
            }
        }
        let mut data = Vec::new();
        let mut held_array = false;
        values(s, a, 0, 1, sv, &mut |_, value| {
            match value.core_ref() {
                CoreRef::Number(n) => data.push(n),
                CoreRef::Error(code) => return fail(code),
                // An array the data holds is #N/A once the data is read, an error first; the bins
                // pass one over (Excel 16.0.20625, sweep280 stats r6 nested2, G =
                // GROUPBY(F1:F4,G1:G4,LAMBDA(x,x),0,0): `=FREQUENCY(G,{1;2})` and
                // `=FREQUENCY(HSTACK(G,{1;2}),2)` are #N/A, `=FREQUENCY(VSTACK(G,HSTACK(1/0,1)),2)`
                // #DIV/0!, `=FREQUENCY(HSTACK(1,2),G)` {0;2}).
                CoreRef::Array(_) => held_array = true,
                _ => {},
            }
            Ok(())
        })?;
        super::aggregate::held_arrays_last(held_array)?;
        // FREQUENCY ignores nonnumeric data even when supplied directly. Its bins reader passes
        // over what the bins hold that is no number, an error included, but bins that are an
        // error given directly are the answer; the bins end at the first array they hold, and an
        // empty numeric list supplies the zero bin rather than removing the first bucket (Excel
        // 16.0.20625, sweep280 stats r6 freqbins, nested4, nested5, C1:C2 = 2, =1/0, G =
        // GROUPBY(H1:H3,J1:J3,LAMBDA(x,x),0,0): `=FREQUENCY({1;2;3},C1:C2)`, `..,{2;#DIV/0!})` and
        // `..,IF({1;0},2,1/0))` are {2;1}, `..,C2)` {0;3}, `..,1/0)` #DIV/0! and `..,#N/A)` #N/A;
        // `..,VSTACK(-1,G,5))` is {0;3}, `..,HSTACK({2;7},G))` {2;1} and `..,VSTACK(G,2))` {0;3}).
        let mut bins = Vec::new();
        let mut ended = false;
        values(s, a, 1, 2, sv, &mut |held, value| {
            match value.core_ref() {
                CoreRef::Error(code) if !held => return fail(code),
                CoreRef::Array(_) => ended = true,
                _ if ended => {}
                _ => bins.extend(value.as_number()),
            }
            Ok(())
        })?;
        if bins.is_empty() {
            bins.push(0.0);
        }
        out_matrix(s, &frequency_counts(&data, &bins))
    }
    55 trend |s, a, sv| {
        regression(s, a, sv, k::regression_forecast_family::eval_trend_surface, true, false)
    }
    56 growth |s, a, sv| {
        regression(s, a, sv, k::regression_forecast_family::eval_growth_surface, true, true)
    }
    // R25 legacy INDEX captures retain both predictor columns below LINEST and LOGEST.
    57 linest |s, a, sv| {
        regression(s, a, sv, k::regression_forecast_family::eval_linest_surface, false, false)
    }
    58 logest |s, a, sv| {
        regression(s, a, sv, k::regression_forecast_family::eval_logest_surface, false, true)
    }
    59 forecast_ets |s, a, sv| {
        ets::evaluate(s, a, sv, ets::Output::Forecast)
    }
    60 forecast_ets_confint |s, a, sv| {
        ets::evaluate(s, a, sv, ets::Output::Confidence)
    }
    61 forecast_ets_seasonality |s, a, sv| {
        ets::evaluate(s, a, sv, ets::Output::Seasonality)
    }
    62 forecast_ets_stat |s, a, sv| {
        ets::evaluate(s, a, sv, ets::Output::Statistic)
    }
}


/// LINEST, LOGEST, TREND and GROWTH: OxFunc's evaluation over the arguments with each reference
/// read into an array (a blank cell is Empty, which those functions refuse with #VALUE!), its
/// number results published by the number rule. They read in three steps (Excel 16.0.20625,
/// lane cf-stats): an error given directly, in any argument, is the result, the first in argument
/// order, where known_ys left out, and text that spells no logical or a LAMBDA as const or stats,
/// are #VALUE! (`=LINEST({1;2;3},{1;2},"x",#N/A)`, sweep280 regr3; `=LINEST(,#N/A)`,
/// `=LINEST({1;2;3},{1;2},LAMBDA(x,x),#N/A)` and `=TREND({1;2;3},{1;2},{3},LAMBDA(x,x))`, stats r3
/// review3; `=LINEST(A1:A4,B1:B4,NA())` and `=GROWTH({3,9,27},{1,2,3},#N/A)` are #N/A,
/// `=TREND({1,2;3,4},1/0)` #DIV/0!, `=LINEST((A1:A2,B1:B3),#N/A)` #N/A); then shapes that do not
/// agree are #REF!, a reference of several areas among them (`=LINEST((A1,A2))`,
/// `=LINEST(D1,{1,2;3,4})` with #DIV/0! in D1); then a value that a range or an array holds and
/// that is not a number is #VALUE!, an error included (`=LINEST(D1,{1;2;3})`,
/// `=LINEST(A1:A4,B1:B4,C3)` with #N/A in C3). A LAMBDA is the array holding it, whose element is
/// #VALUE! ([`grid`]: `=LINEST({1;2;4},LAMBDA(x,x))` is #REF!, `=LINEST(LAMBDA(x,x),{1;2})`
/// #VALUE!).
fn regression(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    evaluate: fn(&[CalcValue]) -> Result<CalcValue, WorksheetErrorCode>,
    // TREND and GROWTH, whose third argument is new_xs, not const.
    forecast: bool,
    // LOGEST and GROWTH.
    exponential: bool,
) -> Step<CalcValue> {
    let flag = |index: usize| index == 3 || index == 2 && !forecast;
    // The arguments are all taken, in order, before any of them decides the result, and const and
    // stats are tested as they are taken, as IF tests a condition: one past the double range given
    // as a value (an array's first element), read FALSE, raises the floating-point status, whatever
    // comes of the call after it; the call passes the status over, and a checked operation after it
    // is #NUM! (Excel 16.0.20625, sweep280 stats r4 constov2 and constov3, A1:A3 = 1, 2, 5:
    // `=GROWTH(A1:A3,{1;2;3},4,ROUND(8E+307*2,-308))/1`, `..)^1` and
    // `=INDEX(LOGEST(A1:A3,{1;2;3},ROUND(8E+307*2,-308)),1,1)/1` are #NUM!, while `..)+0`, `..)*1`
    // and `..)+0*0` are the fit without a constant; fx-fn-z9l-2: `..)*0+ROUND(5,0)` is #NUM! for
    // GROWTH, TREND, LINEST's const and stats, LOGEST's, VSTACK(ROUND(..)) and HSTACK(ROUND(..),TRUE),
    // and so are `=IFERROR(GROWTH({1;2},{1;2;3},4,ROUND(8E+307*2,-308)),0)*0+ROUND(5,0)`, whose
    // shapes do not agree, and `IFERROR(GROWTH({"a";2;3},..))`, while const B1 holding that number,
    // read from the cell, raises nothing: `=TREND(A1:A3,{1;2;3},4,B1)*0+ROUND(5,0)` is 5).
    // An error, a left-out known_ys, text as const or a LAMBDA before it does not stop the taking,
    // and a LAMBDA as const or stats is #VALUE! in its turn, as text that spells no logical is
    // (fx-fn-z9l-4 and -6, each inside
    // `=IFERROR(..,0)*0+ROUND(5,0)`: GROWTH(#N/A,{1;2;3},4,ROUND(..)), GROWTH(A1:A3,#N/A,4,..),
    // GROWTH(A1:A3,{1;2;3},#N/A,..), LINEST(#N/A,{1;2;3},ROUND(..)), LOGEST(,{1;2;3},ROUND(..)) and
    // LINEST(A1:A3,{1;2;3},"x",ROUND(..)), LINEST(A1:A3,{1;2;3},LAMBDA(x,x),ROUND(..)),
    // LINEST(LAMBDA(x,x),{1;2;3},ROUND(..)) and TREND(A1:A3,{1;2;3},LAMBDA(x,x),ROUND(..)) are #NUM!).
    let mut first_code = None;
    for (index, argument) in a.iter().enumerate() {
        // A LAMBDA is no error given directly: as known_ys, known_xs or new_xs it is the array
        // holding it, read with the others.
        if argument.callable_value().is_some() {
            first_code = first_code.or(flag(index).then_some(WorksheetErrorCode::Value));
            continue;
        }
        if flag(index) && argument.as_reference().is_none() {
            let first = argument.as_array().and_then(|array| array.get(0, 0)).unwrap_or(argument);
            crate::float_status::tested(sv, first);
        }
        let code = match argument.core_ref() {
            CoreRef::Missing if index == 0 => Some(WorksheetErrorCode::Value),
            // A LAMBDA, which is #CALC! in a cell, is no error here.
            CoreRef::Error(code) if argument.callable_value().is_none() => Some(code),
            // const and stats: text given directly that spells no logical.
            CoreRef::Text(text) if flag(index) => {
                crate::coerce::spelled_logical(text).is_none().then_some(WorksheetErrorCode::Value)
            }
            _ => None,
        };
        first_code = first_code.or(code);
    }
    if let Some(code) = first_code {
        return fail(code);
    }
    // A reference of several areas as the known values is #REF!, after known_ys left out; as new_xs
    // it is #REF!, which new_xs, read once the line is fitted, gives then; as const or stats #VALUE!
    // (sweep280 misc1: `=LINEST(,(A2,B1))` #VALUE!, `=GROWTH({-1;2;3},{1;2;3},(A2,B1))` #NUM!,
    // `=TREND({1;2;3},{1;2;3},,(A2,B1))` #VALUE!).
    let several = |index: usize| a.get(index).and_then(CalcValue::as_reference).is_some_and(|r| r.areas().len() > 1);
    if several(0) || several(1) {
        return fail(WorksheetErrorCode::Ref);
    }
    let mut read = Vec::with_capacity(a.len());
    let mut overflowed = false;
    for (index, argument) in a.iter().enumerate() {
        read.push(match argument.core_ref() {
            _ if index == 2 && forecast && several(2) => CalcValue::error(WorksheetErrorCode::Ref),
            _ if argument.callable_value().is_some() || several(index) => {
                CalcValue::array(CalcArray::from_rows(vec![vec![CalcValue::error(WorksheetErrorCode::Value)]]).expect("one element"))
            }
            // const and stats read the first cell of a range, whatever its size (LINEST(y,x,F:J)
            // over blank cells fits without a constant; Excel 16.0.20625, 2026-12-17). LOGEST and
            // GROWTH read that cell as a number, as SUM reads one, where a number past the double
            // range is #NUM!; LINEST and TREND, and every value that is no reference, as a logical
            // (the ported `flag`), where it is FALSE as in IF (Excel 16.0.20625, sweep280 stats r4
            // constcell, B1 = ROUND(8E+307*2,-308), E3 = ROUND(-8E+307*2,-308): LOGEST's const or
            // stats B1, B1:B2, E3, INDEX(B1:B2,1), IF(TRUE,B1), OFFSET(B1,0,0) and GROWTH's const B1
            // and E3 are #NUM!; LINEST's and TREND's const or stats B1 and E3, and LOGEST's and
            // GROWTH's VSTACK(B1) and HSTACK(B1,TRUE), FALSE. The number given directly has no steady
            // answer in LOGEST and GROWTH: the same formula is #NUM! in one calculation, a fit in another).
            // That #NUM! comes once the inputs pass the checks before a fit, below.
            CoreRef::Reference(reference) if flag(index) => {
                let first = [CalcValue::reference(ReferenceLike::cell(reference.areas()[0].first()))];
                let cell = grid(site, &first, 0, sv)?.cells.swap_remove(0);
                overflowed |= exponential && cell.is_excel_overflow();
                cell
            }
            CoreRef::Reference(_) => {
                let g = grid(site, a, index, sv)?;
                let rows: Vec<Vec<CalcValue>> =
                    g.cells.chunks(g.cols).map(<[CalcValue]>::to_vec).collect();
                CalcValue::array(
                    CalcArray::from_rows(rows).ok_or_else(|| site.not_modelled(Some(index)))?,
                )
            }
            _ => argument.clone(),
        });
    }
    // LOGEST and GROWTH read a const or stats cell as a number after the shapes, both logicals,
    // the column count, known_x and known_y's first cell are checked, and before the rest of
    // known_y, the fit and new_xs (Excel
    // 16.0.20625, sweep280 stats r11 s06 and s06b, A1 = ROUND(8E+307*2,-308), "x" in B1:
    // `=LOGEST({1;2},{1;2;3},A1)` and `=LOGEST({1;2},{1;2;3},,A1)` are #REF!,
    // `=LOGEST({"a";2;3},{1;2;3},A1)`, `=LOGEST({1;2;3},{1;2;3},A1,B1)` and
    // `=LOGEST({1;2;3},{1;2;3},B1,A1)` #VALUE!, `=GROWTH({1;2;3},{1;2;3},{1,2},A1)` and
    // `=GROWTH({1;2;3},{1;2;3},{"a"},A1)` #NUM!).
    if overflowed {
        k::regression_forecast_family::checked_before_numbers(&read, if forecast { 3 } else { 2 }).map_err(Exit::Error)?;
        return fail(WorksheetErrorCode::Num);
    }
    let result = evaluate(&read).map_err(Exit::Error)?;
    // The fit stores products and quotients itself. Keep subnormal
    // differences in the intercept, SSreg and TREND's final addition
    // (dc-f41n9, dc-zis2b). GROWTH finishes with a stored product.
    let number = |n: f64| out_with_subnormal(site, Ok(n));
    match result.core_ref() {
        CoreRef::Number(n) => number(n),
        CoreRef::Array(array) => {
            let mut rows = Vec::with_capacity(array.shape().rows);
            for r in 0..array.shape().rows {
                let mut row = Vec::with_capacity(array.shape().cols);
                for cell in array.row_slice(r).unwrap_or(&[]) {
                    row.push(match cell.core_ref() {
                        CoreRef::Number(n) => match number(n) {
                            Ok(v) => v,
                            Err(Exit::Error(code)) => CalcValue::error(code),
                            Err(fault) => return Err(fault),
                        },
                        _ => cell.clone(),
                    });
                }
                rows.push(row);
            }
            CalcArray::from_rows(rows)
                .map(CalcValue::array)
                .ok_or_else(|| site.not_modelled(None))
        }
        _ => Ok(result),
    }
}

/// PROB: the two lists are admitted first ([`arrays_first`]: a direct error, a list left out or
/// of several areas, and a reference to one blank or error cell decide, the x list's before the
/// probability list's), then the bounds are read (upper, when left out, is lower); the lists must
/// hold as many cells as each other in any shapes (#N/A); then the cells are read, the x list's
/// and after them the probability list's, and the first that holds an error ([`paired_cell_error`]:
/// #NULL! is #NUM!), a reference or an array (#NUM!) is the answer. A position where either list
/// holds no number (blank, text, a logical) takes no part. With no position left the answer is
/// #DIV/0! when a list holds no number, and #NUM! when both do (`=PROB({"";0},{1;""},0)`, Excel 16.0.20729,
/// 1 January 2027); the probabilities of the positions left, added in order, must equal 1 as `=` compares
/// numbers ([`super::comparison::numbers`], 15 digits), or the answer is #NUM!; then the answer is
/// those of them whose x lies between the bounds, added in order. Every addition is Excel's
/// ([`Site::add`]). A list given as an array, a LAMBDA among them, is read as its cells, however
/// few; a range is read through the cells it holds ([`held_cells`]), however large. Excel 16.0.20625 (sweep280 stats r7 prob1 to prob5, cfr2 N04): x 1, 2, 3 and
/// probabilities 0.2, 0.3, 0.5: `=PROB(A1:A3,B1:B3,"x")` is #VALUE! with an error in either list,
/// `=PROB(A1:A2,B1:B3,1)` #N/A with an error in either; x 7, "x", #DIV/0! beside 0.1, #N/A, "q" is
/// #DIV/0!, and x 7, "x" beside 0.1, #N/A is #N/A; a blank, text, TRUE or "2" beside a probability
/// drops it from the sum (x 1, blank, 3, 4 beside 0.4, 0.1, 0.2, 0.3 is #NUM!); the sums
/// 1-2^-51 and 1+22*2^-52 pass, 1-5*2^-53 and 1+23*2^-52 do not, and 0.75 is
/// `=PROB(A1:A3,{0.25;2^-54+2^-65;0.75},2,3)` where a single rounding gives 0.75+2^-53;
/// `=PROB(I1,1,7)` with I1 blank is #VALUE!, `=PROB(I1:I2,B1:B2,7)` #DIV/0!, `=PROB(G2,1,7)` with
/// G2 = "x" #DIV/0!; `=PROB(D1,B1:B2,"x")` is #DIV/0! with D1 = 1/0, `=PROB(A1:A2,D2,"x")` #N/A
/// with D2 = NA(), `=PROB(M1,D2,1)` #VALUE! with M1 blank and `=PROB(D2,M1,1)` #N/A. Sweep280 dist
/// r13 S21 and PROB1, K2 = #NULL!, g a GROUPBY whose cells hold arrays: `=PROB({#DIV/0!},{0.5,0.5},1)`,
/// `=PROB({""},{0.5,0.5},1)` and `=PROB(LAMBDA(x,x),{0.5,0.5},1)` are #N/A,
/// `=PROB({#DIV/0!},{1},"x")` #VALUE!, `=PROB(LAMBDA(x,x),{1},1)` #VALUE!, `=PROB({""},{1},1)`
/// #DIV/0!; `=PROB({1,#NULL!},{0.5,0.5},1)` and `=PROB(K1:K2,{0.5;0.5},1)` are #NUM!, while
/// `=PROB(K2,{1},1)` and `=PROB(#NULL!,{1},1)` are #NULL!; `=PROB({1,#NULL!},{0.5,#DIV/0!},1)` is
/// #NUM! and `=PROB({1,#DIV/0!},{0.5,#NULL!},1)` #DIV/0!; `=PROB(VSTACK(g,{#N/A,20}),..)` is #NUM!
/// and `=PROB(VSTACK({#N/A,20},g),..)` #N/A, `=PROB({1,2;3,#DIV/0!;5,6},VSTACK(g,{0.5,0.5}),1)`
/// #DIV/0!.
fn prob_of_bounds(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    arrays_first(site, a, &[0, 1], sv)?;
    // Only the cells a range holds are read (a blank place takes no part), so a list of whole
    // columns costs what it holds.
    let xs = held_cells(site, a, 0, sv)?;
    let ps = held_cells(site, a, 1, sv)?;
    let bounds = read_given(site, a, 2, [0.0])?;
    let upper = given(a, 3).then(|| read_given(site, a, 3, [0.0])).transpose()?;
    // A bound or an x past the double range lies past every number, with its sign (dc-6tn5f, A1 =
    // ROUND(8E+307*2,-308), A2 its negative: over {1;2;3} with {0.2;0.3;0.5}, PROB(..,2,A1) is 0.8,
    // PROB(..,A2,A1) 1, PROB(..,A1) 0, and PROB(VSTACK(A1,2,3),..,A1) 0.2).
    let [lower] = bounds.stored().map(beyond_every_number);
    let upper = upper.map_or(lower, |upper| beyond_every_number(upper.stored()[0]));
    if xs.count != ps.count {
        return fail(WorksheetErrorCode::NA);
    }
    for (_, value) in xs.cells.iter().chain(&ps.cells) {
        match value.core_ref() {
            CoreRef::Error(code) => return fail(code).map_err(super::kit::paired_cell_error),
            CoreRef::Reference(_) | CoreRef::Array(_) => return fail(WorksheetErrorCode::Num),
            _ => {}
        }
    }
    let number = |value: &CalcValue| match value.core_ref() {
        CoreRef::Number(n) => Some(beyond_every_number(n)),
        _ => None,
    };
    // The places where both lists hold a number, in order (both are held in place order).
    let mut probabilities = ps.cells.iter().filter_map(|(at, p)| number(p).map(|p| (*at, p))).peekable();
    let both = xs.cells.iter().filter_map(|(at, x)| number(x).map(|x| (*at, x))).filter_map(|(at, x)| {
        while probabilities.next_if(|(place, _)| *place < at).is_some() {}
        probabilities.next_if(|(place, _)| *place == at).map(|(_, p)| (x, p))
    });
    let (mut sum, mut total, mut positions) = (0.0, 0.0, 0usize);
    for (x, p) in both {
        positions += 1;
        sum = site.add(sum, p)?;
        if lower <= x && x <= upper {
            total = site.add(total, p)?;
        }
    }
    if positions == 0 && !(xs.cells.iter().any(|(_, x)| number(x).is_some()) && ps.cells.iter().any(|(_, p)| number(p).is_some())) {
        return fail(WorksheetErrorCode::Div0);
    }
    if !sum.is_finite() || super::comparison::numbers(site, sum, 1.0)? != std::cmp::Ordering::Equal {
        return fail(WorksheetErrorCode::Num);
    }
    // A subnormal total is kept (prob4: 2^-1023 and 1 give 2^-1023 for the first).
    out_with_subnormal(site, Ok(total))
}

/// FREQUENCY's counts, one per bin in the bins' order and one more for the numbers above every
/// bin: a number is counted at the smallest bin it is at most, and a repeated bin counts in its
/// first place and 0 in the others.
///
/// "At most" compares the stored doubles exactly, as a sort orders them
/// ([`k::real_policy::value_order`]), not to 15 digits as the worksheet's `<=` does: a number one
/// unit in the last place past a bin is above it, a subnormal is above the bin 0, and a number past
/// the double range lies past every finite one (Excel 16.0.20625, sweep280 fx-fn-nd2-1, A1 = 1+2^-52,
/// A2 = 1-2^-53, A3 = 1+1E-15, A4 = 1-1E-15: `=FREQUENCY(VSTACK(A1),VSTACK(1,A1))` is {0;1;0},
/// `=FREQUENCY(VSTACK(A3,A4,1),{1})` {2;1}, `=FREQUENCY(VSTACK(A3,A4,1),VSTACK(A3,1,A4))`
/// {1;1;1;0}, `=FREQUENCY(VSTACK(1E+300*(1+2^-52)),{1E+300})` {0;1}; fx-fn-3vw-1, G1 = 2^-1023,
/// G4 = 2^-1062: `=FREQUENCY(VSTACK(1+2^-52,G1,G4),{0;1})` {0;2;1}; sweep280 stats overflow, B1
/// past the double range: `=FREQUENCY({1;2;4},VSTACK(B1,1,2))` {1;1;1;0} and
/// `=FREQUENCY(VSTACK(B1,1,2),{1;2;4})` {1;1;0;1}).
fn frequency_counts(data: &[f64], bins: &[f64]) -> Vec<Vec<f64>> {
    let mut counts = vec![0.0; bins.len() + 1];
    let order = k::real_policy::value_order;
    for &value in data {
        let mut best: Option<usize> = None;
        for (index, &bin) in bins.iter().enumerate() {
            if order(value, bin).is_le() && best.is_none_or(|b| order(bin, bins[b]).is_lt()) {
                best = Some(index);
            }
        }
        counts[best.unwrap_or(bins.len())] += 1.0;
    }
    counts.into_iter().map(|c| vec![c]).collect()
}

#[cfg(test)]
mod frequency_tests {
    use super::frequency_counts;

    fn counts(data: &[f64], bins: &[f64]) -> Vec<f64> {
        frequency_counts(data, bins).into_iter().map(|row| row[0]).collect()
    }

    /// Excel 16.0.20625 (sweep280 fx-fn-nd2-1, fx-fn-3vw-1): the bins compare the stored doubles.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn frequency_compares_exact_doubles() {
        let above_one = 1.0 + f64::EPSILON;
        let below_one = 1.0 - f64::EPSILON / 2.0;
        // `=FREQUENCY(VSTACK(A1),VSTACK(1,A1))` is {0;1;0}; `..,VSTACK(A1,1))` {1;0;0}.
        assert_eq!(counts(&[above_one], &[1.0, above_one]), [0.0, 1.0, 0.0]);
        assert_eq!(counts(&[above_one], &[above_one, 1.0]), [1.0, 0.0, 0.0]);
        // `=FREQUENCY(VSTACK(1+2^-52,1-2^-53),{1;0})` is {1;0;1}.
        assert_eq!(counts(&[above_one, below_one], &[1.0, 0.0]), [1.0, 0.0, 1.0]);
        // `=FREQUENCY(VSTACK(1+2^-52,G1,G4),{0;1})` with G1 = 2^-1023, G4 = 2^-1062 is {0;2;1}.
        let g1 = f64::MIN_POSITIVE / 2.0;
        let g4 = f64::MIN_POSITIVE * 2f64.powi(-40);
        assert_eq!(counts(&[above_one, g1, g4], &[0.0, 1.0]), [0.0, 2.0, 1.0]);
        // `=FREQUENCY(VSTACK(1E+300*(1+2^-52)),{1E+300})` is {0;1}.
        assert_eq!(counts(&[1e300 * above_one], &[1e300]), [0.0, 1.0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FloatStatus;
    use crate::catalogue::FunctionId;
    use crate::value::NumericMode;

    /// GROWTH's status after `GROWTH({1;2;5},{1;2;3},4,constant)`, with its result.
    fn growth_with(known_y: Vec<f64>, constant: CalcValue) -> (Step<CalcValue>, bool) {
        growth_given(column(known_y), constant)
    }

    fn column(values: Vec<f64>) -> CalcValue {
        CalcValue::array(
            CalcArray::from_rows(values.into_iter().map(|n| vec![CalcValue::number(n)]).collect()).expect("a column"),
        )
    }

    /// GROWTH's status after `GROWTH(known_y,{1;2;3},4,constant)`, with its result.
    fn growth_given(known_y: CalcValue, constant: CalcValue) -> (Step<CalcValue>, bool) {
        let numeric = NumericMode::Fast;
        let status = FloatStatus::formula();
        let mut services = EvalServices::new(&numeric).with_float_status(&status);
        let arguments = [known_y, column(vec![1.0, 2.0, 3.0]), CalcValue::number(4.0), constant];
        let site = Site::new(FunctionId::new(CODE, 56), &services);
        let result = regression(&site, &arguments, &mut services, k::regression_forecast_family::eval_growth_surface, true, true);
        (result, status.is_raised())
    }

    /// const past the double range reads FALSE and, tested as the arguments are taken, raises the
    /// status, also when shapes that do not agree then make the call #REF! (Excel 16.0.20625,
    /// fx-fn-z9l-2: `=IFERROR(GROWTH({1;2},{1;2;3},4,ROUND(8E+307*2,-308)),0)*0+ROUND(5,0)` is
    /// #NUM!); FALSE raises nothing.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn growth_tests_const_past_the_range() {
        let past = CalcValue::excel_overflow_number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)).unwrap();
        let (result, raised) = growth_with(vec![1.0, 2.0, 5.0], past.clone());
        // An array of one element (eval1 q1: `=TYPE(GROWTH(..))` of one is 64).
        let one = result.ok().and_then(|value| value.as_array()?.get(0, 0)?.as_number());
        assert!(one.is_some_and(|n| (n - 5.903836027749966).abs() < 1e-12));
        assert!(raised);
        let (_, raised) = growth_with(vec![1.0, 2.0, 5.0], CalcValue::logical(false));
        assert!(!raised);
        let (result, raised) = growth_with(vec![1.0, 2.0], past.clone());
        assert!(matches!(result, Err(Exit::Error(WorksheetErrorCode::Ref))));
        assert!(raised);
        // An error given before const does not stop the taking (fx-fn-z9l-4:
        // `=IFERROR(GROWTH(#N/A,{1;2;3},4,ROUND(8E+307*2,-308)),0)*0+ROUND(5,0)` is #NUM!).
        let (result, raised) = growth_given(CalcValue::error(WorksheetErrorCode::NA), past);
        assert!(matches!(result, Err(Exit::Error(WorksheetErrorCode::NA))));
        assert!(raised);
    }
}

#[cfg(test)]
mod frequency_arguments {
    use crate::value::{CalcArray, CalcValue, CellKey, NumericMode, ReferenceLike, SheetId, WorksheetErrorCode};
    use crate::{EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke};

    struct SliceArgs<'a>(&'a [CalcValue]);
    impl PreparedArguments for SliceArgs<'_> {
        fn count(&self) -> usize {
            self.0.len()
        }
        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }

    fn frequency(data: CalcValue, bins: CalcValue) -> CalcValue {
        let target = catalogue().resolve_surface(Notation::Call, "FREQUENCY").unwrap();
        let mut services = EvalServices::new(&NumericMode::Fast);
        let arguments = [data, bins];
        invoke(target, &mut SliceArgs(&arguments), &mut services, &mut FunctionCallScratch::default()).unwrap()
    }

    /// Excel 16.0.20625 (work-FREQUENCY-1): data or bins left out, and bins given as an array of
    /// references, however few, are #VALUE!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_argument_left_out_or_an_array_of_references_as_bins_is_value() {
        let one_row = |cell: CalcValue| CalcValue::array(CalcArray::from_rows(vec![vec![cell]]).unwrap());
        let numbers = one_row(CalcValue::number(3.0));
        let b1 = CalcValue::reference(ReferenceLike::cell(CellKey::new(SheetId::from_parts(1, 0), 1, 2).unwrap()));
        for (data, bins) in [
            (CalcValue::missing(), numbers.clone()),
            (CalcValue::missing(), CalcValue::error(WorksheetErrorCode::Div0)),
            (numbers.clone(), CalcValue::missing()),
            (numbers.clone(), one_row(b1)),
        ] {
            assert_eq!(frequency(data, bins).as_error(), Some(WorksheetErrorCode::Value));
        }
        assert!(frequency(numbers.clone(), numbers).as_array().is_some());
    }
}
