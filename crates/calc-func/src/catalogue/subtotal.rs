//! SUBTOTAL and AGGREGATE, after OxFunc's functions/subtotal_aggregate_family.rs (6fca3518).
//!
//! Both leave out of a reference the cells Excel leaves out: SUBTOTAL every cell holding a
//! SUBTOTAL or AGGREGATE formula and every row a filter hides, and with function numbers 101 to
//! 111 also the rows hidden by hand; AGGREGATE what its options say. Only the cell reader knows
//! which cells those are ([`crate::CellReader::subtotal_exclusions`]); when it cannot say, a call
//! that must leave such cells out is refused as not modelled, unless all held cells are neutral
//! to the selected statistic regardless of which are excluded.
//! AGGREGATE's options 4 and 6, which leave nothing out, need no such knowledge.
//!
//! The values a reference holds are read as the aggregate family reads held values (numbers
//! only; COUNTA counts every cell that is not blank); SUM's total is the same sequential sum.

use super::aggregate::{self, read_reference};
use super::kit::{fail, scalar_error};
use crate::call::{EvalServices, SubtotalExclusions};
use crate::kernel::{Exit, Site, Step};
use crate::ported::percentile_common::{percentile_exc_kernel, percentile_inc_kernel};
use crate::ported::rank_common::order_statistic_index;
use crate::ported::variance_common::{VarianceDivisor, stdev_from_values, variance_from_values};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};
use std::collections::BTreeSet;

use calc_catalogue::ported::subtotal::{CODE, ENTRIES as DECLARATIONS};

/// What a call leaves out of its references.
#[derive(Clone, Copy)]
struct Rule {
    nested: bool,
    hidden: bool,
    filtered: bool,
    errors: bool,
}

/// The values of the reference arguments `from..`, with the cells `rule` leaves out removed.
///
/// With `first_error`, the call's answer is the first error among them (a LAMBDA a cell holds is
/// #VALUE!, as [`numbers_of`] reads it), and the reading ends there: no later cell or argument is
/// read, so none decides the answer (Excel 16.0.20625, sweep280 engine-faults c1, c4, c5 and stats
/// r3 order1, order2, 2026-12-17: with #N/A in B2 and 3 in C2, `=SUBTOTAL(9,B2:E2)`,
/// `=SUBTOTAL(1,B2:E2)`, `=SUBTOTAL(9,B2:C2,D2:E2)`, `=AGGREGATE(9,4,B2:E2)` and
/// `=AGGREGATE(14,4,B2:E2,1)` in E2 are #N/A, where `=SUBTOTAL(2,B2:E2)`, `=AGGREGATE(9,6,B2:E2)`
/// and `=AGGREGATE(3,4,B2:E2)`, which read every cell, are circular).
fn held_values(
    site: &Site<'_>,
    a: &[CalcValue],
    from: usize,
    sv: &mut EvalServices<'_>,
    rule: Rule,
    neutral_without_exclusions: bool,
    first_error: bool,
) -> Step<Vec<CalcValue>> {
    let mut found = Vec::new();
    for (index, argument) in a.iter().enumerate().skip(from) {
        match argument.core_ref() {
            CoreRef::Reference(reference) => {
                let needs_knowledge = rule.nested || rule.hidden || rule.filtered;
                let mut excluded_cells = BTreeSet::new();
                let mut excluded_rows = BTreeSet::new();
                if needs_knowledge {
                    let reader = aggregate::reader(site, sv, index)?;
                    let mut unknown = false;
                    for &area in reference.areas() {
                        let Some(SubtotalExclusions {
                            nested_subtotals,
                            hidden_rows,
                            filtered_rows,
                        }) = reader.subtotal_exclusions(area)
                        else {
                            unknown = true;
                            break;
                        };
                        if rule.nested {
                            excluded_cells
                                .extend(nested_subtotals.iter().map(|k| (k.row(), k.column())));
                        }
                        if rule.hidden {
                            excluded_rows.extend(hidden_rows);
                        }
                        if rule.filtered {
                            excluded_rows.extend(filtered_rows);
                        }
                    }
                    if unknown {
                        // Text, logical and blank cells contribute nothing to these
                        // selectors, whichever of them Excel excludes. COUNTA must
                        // still know which cells are included.
                        if neutral_without_exclusions {
                            let mut neutral = true;
                            let read = read_reference(
                                site,
                                reader,
                                reference,
                                index,
                                &mut |_, _, value| {
                                    neutral &= value.callable_value().is_none()
                                        && matches!(
                                            value.core_ref(),
                                            CoreRef::Empty
                                                | CoreRef::Missing
                                                | CoreRef::Logical(_)
                                                | CoreRef::Text(_)
                                        );
                                    Ok(())
                                },
                            );
                            if read.is_ok() && neutral {
                                continue;
                            }
                        }
                        return Err(site.not_modelled(Some(index)));
                    }
                }
                let reader = aggregate::reader(site, sv, index)?;
                read_reference(site, reader, reference, index, &mut |_, key, value| {
                    if excluded_rows.contains(&key.row())
                        || excluded_cells.contains(&(key.row(), key.column()))
                    {
                        return Ok(());
                    }
                    if rule.errors && matches!(value.core_ref(), CoreRef::Error(_)) {
                        return Ok(());
                    }
                    if first_error {
                        match value.core_ref() {
                            _ if value.callable_value().is_some() => return fail(WorksheetErrorCode::Value),
                            CoreRef::Error(code) => return fail(code),
                            _ => {}
                        }
                    }
                    found.push(value.clone());
                    Ok(())
                })?;
            }
            CoreRef::Array(_) => {
                return Err(Exit::Error(WorksheetErrorCode::Value));
            }
            // A value given directly, an error included: the options leave out only the errors
            // cells hold (dc-b1l, Excel 16.0.20527 through Touchstone, 2026-11-17, family
            // reference-arrays: `=AGGREGATE(9,6,A1:A2,#N/A)` and `=AGGREGATE(9,6,#N/A)` #N/A,
            // `=AGGREGATE(9,6,A1:A2,1/0)` #DIV/0!, while `=AGGREGATE(9,6,A1:A2,B5)` over #N/A
            // in B5 is 3).
            _ => found.push(argument.clone()),
        }
    }
    Ok(found)
}

/// The numbers among held values; the first error is the result.
fn numbers_of(values: &[CalcValue]) -> Step<Vec<f64>> {
    let mut found = Vec::new();
    let mut held_array = false;
    for value in values {
        match value.core_ref() {
            // A LAMBDA an array holds (Excel 16.0.20625, sweep280 heldlam: AGGREGATE(14,0,..)).
            _ if value.callable_value().is_some() => return fail(WorksheetErrorCode::Value),
            CoreRef::Number(n) => found.push(n),
            CoreRef::Error(code) => return fail(code),
            // An array an array holds is #N/A after the values, an error first, also where the
            // options pass errors over (Excel 16.0.20625, sweep280 stats r6 nested2, G =
            // GROUPBY(F1:F4,G1:G4,LAMBDA(x,x),0,0): `=AGGREGATE(14,6,G,1)`, `=AGGREGATE(15,4,G,1)` and
            // `=AGGREGATE(16,6,G,0.5)` are #N/A, `=AGGREGATE(14,4,VSTACK(G,HSTACK(1/0,1)),1)` #DIV/0!).
            CoreRef::Array(_) => held_array = true,
            _ => {}
        }
    }
    super::aggregate::held_arrays_last(held_array)?;
    Ok(found)
}

/// A number a function chose among the values (MAX, MIN, MODE.SNGL, MEDIAN, LARGE, SMALL, PERCENTILE
/// and QUARTILE at a rank, PRODUCT's only factor) is published as it is, as the standalone functions
/// publish it: Excel's overflow number comes back as itself, a subnormal too (sweep280, Excel
/// 16.0.20625, G2 = ROUND(2^1023*(2-2^-52),-307), G3 = 5: SUBTOTAL(4,G2:G3), AGGREGATE(4,0,G2) and
/// AGGREGATE(14,6,G2:G3,1) are G2, SUBTOTAL(5,G2:G3) 5; whole r12 s11 and g1, B1 =
/// ROUND(8E+307*2,-308), J1:J3 = B1, B1, 7: AGGREGATE(12,4,B1), AGGREGATE(12,4,J1:J3),
/// AGGREGATE(16,4,J1:J3,0.5), AGGREGATE(17,4,J1:J3,3), AGGREGATE(19,4,J1:J3,3), AGGREGATE(6,4,B1)
/// and SUBTOTAL(106,B1) are B1). One the function had to work out from it is #NUM!: the mean of
/// two middle values or an interpolation with it, a product, a sum, a mean (AGGREGATE(12,4,H1:H2)
/// over B1 and 1, AGGREGATE(16,4,J1:J3,0.25), AGGREGATE(6,4,H1:H2), AGGREGATE(9,4,B1)).
use super::kit::out_chosen as selected;

/// SUBTOTAL's function_num and AGGREGATE's function_num and options: the integer of a number, read
/// as dates are; Excel's overflow number is the least whole number, out of range as -3 is and
/// #VALUE! where -3 is (sweep280, Excel 16.0.20625: SUBTOTAL(G2,G3), AGGREGATE(G2,0,G3) and
/// AGGREGATE(9,G2,G3) are #VALUE!; dc-6tn5f: AGGREGATE(G2,#DIV/0!,G3,1) and
/// AGGREGATE(-3,#DIV/0!,G3,1) are #DIV/0!).
fn selector(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<i64> {
    // Excel 20527's selectors have the same inclusive integer boundary as date/count arguments
    // (measured at 1, 2, 4, 11, 12, 101, 102, 111 and 112).
    Ok(crate::ported::text_kernels::date_integer_floor(site.whole_number_argument(index, &a[index])?) as i64)
}

/// Whether function `number` counts its values (COUNT, COUNTA), so that an error is no answer.
fn counts(number: i64) -> bool {
    matches!(number, 2 | 3)
}

/// Function `number` (1 to 13, SUBTOTAL's numbering for 1 to 11) over the held values.
fn compute(site: &Site<'_>, number: i64, values: &[CalcValue]) -> Step<CalcValue> {
    if number == 3 {
        let counted = values
            .iter()
            .filter(|v| !matches!(v.core_ref(), CoreRef::Empty | CoreRef::Missing))
            .count();
        return site.number(counted as f64);
    }
    if number == 2 {
        let counted = values
            .iter()
            .filter(|v| matches!(v.core_ref(), CoreRef::Number(_)))
            .count();
        return site.number(counted as f64);
    }
    let numbers = numbers_of(values)?;
    let result = match number {
        // The sum and the mean adjust the final addition as SUM and AVERAGE do (dc-mr3nf, Excel
        // 16.0.20625.20174: SUBTOTAL 1 and 109 and AGGREGATE 1 and 9 over cells whose sum
        // cancels are 0, 8 of 8 confirmed), and a subnormal mean is +0 as AVERAGE's is.
        1 => {
            let (mut total, mut last_left) = (0.0, 0.0);
            for n in &numbers {
                last_left = total;
                total = site.add(total, *n)?;
            }
            let mean = site.divide(crate::adjust_final_sum(last_left, total), numbers.len() as f64)?;
            if mean.is_subnormal() { 0.0 } else { mean }
        }
        // Excel's overflow number, a NaN, is above every other number, as MAX takes it.
        4 => return selected(site, numbers.iter().copied().max_by(f64::total_cmp).unwrap_or(0.0)),
        5 => return selected(site, numbers.iter().copied().min_by(f64::total_cmp).unwrap_or(0.0)),
        6 => {
            // PRODUCT's order: the first number as it is, then each product below the normal
            // range +0 before the next factor (Excel 16.0.20625.20174, dc-j9k.836: SUBTOTAL 6
            // and 106 and AGGREGATE 6 answer PRODUCT's bits); one number is published as chosen, as
            // PRODUCT publishes it ([`selected`]).
            let mut product: Option<f64> = None;
            for n in &numbers {
                product = Some(match product {
                    None => {
                        site.binary64()?;
                        *n
                    }
                    Some(acc) => super::aggregate::times(site, acc, *n)?,
                });
            }
            if let [only] = numbers[..] {
                return selected(site, only);
            }
            product.unwrap_or(0.0)
        }
        7 => stdev_from_values(&numbers, VarianceDivisor::Sample).map_err(Exit::Error)?,
        8 => stdev_from_values(&numbers, VarianceDivisor::Population).map_err(Exit::Error)?,
        9 => {
            let (mut total, mut last_left) = (0.0, 0.0);
            for n in &numbers {
                last_left = total;
                total = site.add(total, *n)?;
            }
            crate::adjust_final_sum(last_left, total)
        }
        10 => variance_from_values(&numbers, VarianceDivisor::Sample).map_err(Exit::Error)?,
        11 => variance_from_values(&numbers, VarianceDivisor::Population).map_err(Exit::Error)?,
        12 => {
            let mut sorted = numbers.clone();
            sorted.sort_by(f64::total_cmp);
            if sorted.is_empty() {
                return fail(WorksheetErrorCode::Num);
            }
            // The middle number, or the mean of the middle two, two equal ones being that number, as
            // MEDIAN's ([`selected`]).
            let (lower, upper) = (sorted[(sorted.len() - 1) / 2], sorted[sorted.len() / 2]);
            crate::ported::rank_common::chosen_place(&sorted, (sorted.len() - 1) / 2).map_err(Exit::Error)?;
            if crate::ported::real_policy::value_order(lower, upper).is_eq() {
                return selected(site, upper);
            }
            crate::ported::subtotal_aggregate_family::middle_pair_mean(lower, upper)
        }
        13 => {
            // MODE.SNGL: the first most frequent number, in reading order, chosen as it is. Two
            // numbers past the double range are equal when they hold the same number (Excel
            // 16.0.20625, cfr2 10-elementary: `=AGGREGATE(13,4,G1:G2)` over two cells holding
            // ROUND(2^1023*(2-2^-52),-307) is that number, and over its negative that one).
            let same = |m: &f64, n: &f64| m == n || m.is_nan() && m.total_cmp(n).is_eq();
            let mut best: Option<(usize, f64)> = None;
            for (i, n) in numbers.iter().enumerate() {
                let count = numbers.iter().filter(|m| same(m, n)).count();
                if count >= 2
                    && best.is_none_or(|(c, _)| count > c)
                    && numbers[..i].iter().all(|m| !same(m, n))
                {
                    best = Some((count, *n));
                }
            }
            match best {
                Some((_, n)) => return selected(site, n),
                None => return fail(WorksheetErrorCode::NA),
            }
        }
        _ => return fail(WorksheetErrorCode::Value),
    };
    // Each function above has made its own result: a subnormal one is published as it is (sweep280,
    // Excel 16.0.20625: SUBTOTAL and AGGREGATE 4, 5, 9 and 12 over cells holding 2^-1074 to 2^-1072
    // are those subnormals), the mean's and the product's having been flushed above.
    super::kit::out_with_subnormal(site, Ok(result))
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    // Formula entry (dc-mx3x, Excel 16.0.20527, 2026-11-07, Formula2 and Formula alike): each
    // ref takes only an operand that may give a reference: `=SUBTOTAL(9,2)`, `=SUBTOTAL(9,{1,2})`,
    // `=SUBTOTAL(9,1+1)` and `=SUBTOTAL(9,B1,2)` are refused, `=SUBTOTAL(9,B1:B3)` and
    // `=SUBTOTAL(9,INDEX(B1:B3,0))` enter.
    1 subtotal |s, a, sv| {
        let number = selector(s, a, 0)?;
        let (function, hidden) = match number {
            1..=11 => (number, false),
            101..=111 => (number - 100, true),
            _ => return fail(WorksheetErrorCode::Value),
        };
        let rule = Rule { nested: true, hidden, filtered: true, errors: false };
        let values = held_values(s, a, 1, sv, rule, function != 3, !counts(function))?;
        compute(s, function, &values)
    }
    // AGGREGATE's third and fourth arguments take any operand, being the array form's array and
    // k as well as the reference form's ref1 and ref2, and every later one only an operand that
    // may give a reference (dc-mx3x, both forms): `=AGGREGATE(9,0,2)`,
    // `=AGGREGATE(9,0,{1,2},2)` and `=AGGREGATE(9,0,B1,2)` enter; `=AGGREGATE(9,0,B1,B1,2)`,
    // `=AGGREGATE(9,0,B1,B1,{1,2})` and `=AGGREGATE(9,0,B1,B1,B1,2)` are refused.
    2 aggregate_fn |s, a, sv| {
        let function = selector(s, a, 0)?;
        let options = if a[1].is_missing() { 0 } else { selector(s, a, 1)? };
        if !(0..=7).contains(&options) || !(1..=19).contains(&function) {
            // An error among the later arguments comes before a number out of range (Excel
            // 16.0.20625: `=AGGREGATE(99,0,IF(TRUE,#N/A))`, `=AGGREGATE(9,99,IF(TRUE,#N/A))` and
            // `=AGGREGATE(14,99,A1:A2,IF(TRUE,#N/A))` #N/A; `=AGGREGATE(99,0,C1)`, C1 =1/0, #VALUE!).
            for argument in a[2..].iter().take_while(|argument| !argument.is_missing()) {
                scalar_error(argument)?;
            }
            return fail(WorksheetErrorCode::Value);
        }
        let rule = Rule {
            nested: options <= 3,
            hidden: matches!(options, 1 | 3 | 5 | 7),
            filtered: matches!(options, 1 | 3 | 5 | 7),
            errors: matches!(options, 2 | 3 | 6 | 7),
        };
        if function <= 13 {
            // The reference form reads references only. Its arguments are taken in order: the first
            // left-out one is #VALUE! and the first error is that error, whatever the option; only
            // then is a value (a number, text, a logical, an array, a LAMBDA) #VALUE!, and only then
            // are the referenced cells read (Excel 16.0.20430, dc-6au: `=AGGREGATE(1,1,{1,2})`,
            // `=AGGREGATE(9,0,1)` and `=AGGREGATE(1,1,A1:A3*1)` are #VALUE!; sweep280, Excel
            // 16.0.20625, G3 holding #DIV/0!: `=AGGREGATE(9,6,)`, `=AGGREGATE(9,6,G1:G2,)` and
            // `=AGGREGATE(9,4,,#N/A)` #VALUE!, `=AGGREGATE(9,4,#N/A,)`, `=AGGREGATE(9,4,1,#N/A)`,
            // `=AGGREGATE(9,4,LAMBDA(x,x),#N/A)` and `=AGGREGATE(9,4,G1:G4,#N/A)` #N/A,
            // `=AGGREGATE(9,4,G1:G2,G3)` #DIV/0!).
            for argument in &a[2..] {
                if argument.is_missing() {
                    return fail(WorksheetErrorCode::Value);
                }
                scalar_error(argument)?;
            }
            if a[2..].iter().any(|argument| !matches!(argument.core_ref(), CoreRef::Reference(_))) {
                return fail(WorksheetErrorCode::Value);
            }
            let values = held_values(s, a, 2, sv, rule, function != 3, !counts(function) && !rule.errors)?;
            return compute(s, function, &values);
        }
        // The array form: AGGREGATE(function_num, options, array, k). The array is read before k: a
        // left-out array is #VALUE!, and its own error comes before k's (sweep280, Excel 16.0.20625:
        // `=AGGREGATE(14,6,,1)` #VALUE!, `=AGGREGATE(14,4,#N/A,#DIV/0!)` #N/A); a left-out k is 0.
        if a.len() != 4 || a[2].is_missing() {
            return fail(WorksheetErrorCode::Value);
        }
        scalar_error(&a[2])?;
        // k given by a reference is the cell implicit intersection reads: its only cell, or the one in
        // the formula's row or column; a reference that meets neither, or of several areas, is #VALUE!,
        // and so is an error in that cell, while an error typed as k propagates (below) (Excel
        // 16.0.20527 serial recaptures, admit2-more-AGGREGATE-0433; Excel 16.0.20625, dc-j9k.531;
        // sweep280, formula at AC1: k G1:G2 and G:G read G1, H1:H2 reads H1, G2:G3, H1:I1, G1:H2 and
        // (G1,H1) are #VALUE!). A k past the double range is read as the number it is, out of every
        // domain only after the array's errors, as LARGE's k is (whole r12 s11 and g1, B1 =
        // ROUND(8E+307*2,-308): `=AGGREGATE(14,4,VSTACK(1,NA()),B1)` and
        // `=AGGREGATE(14,4,VSTACK(1,NA()),MAX(B1))` #N/A, `=AGGREGATE(15,4,VSTACK(1,1/0),B1)` #DIV/0!,
        // `=AGGREGATE(14,4,H2:H4,B1)` #NUM!).
        let k = match a[3].core_ref() {
            CoreRef::Reference(reference) => {
                let [area] = reference.areas() else {
                    return fail(WorksheetErrorCode::Value);
                };
                // An array formula reads the first cell (Excel 16.0.20729, engine cases ms-rankcut-*).
                let at = if area.cell_count() == 1 || sv.whole_arrays() {
                    area.first()
                } else {
                    let caller = sv.host().and_then(|host| host.caller()).ok_or_else(|| s.not_modelled(Some(3)))?;
                    super::lookup::intersected(*area, caller).ok_or(Exit::Error(WorksheetErrorCode::Value))?
                };
                let mut cell = CalcValue::empty();
                let reader = aggregate::reader(s, sv, 3)?;
                let one = crate::value::ReferenceLike::cell(at);
                read_reference(s, reader, &one, 3, &mut |_, _, value| {
                    cell = value.clone();
                    Ok(())
                })?;
                if matches!(cell.core_ref(), CoreRef::Error(_)) {
                    return fail(WorksheetErrorCode::Value);
                }
                super::kit::value_as_stored(s, 3, &cell)?
            }
            _ => super::kit::num_as_stored(s, a, 3)?,
        };
        let values = match a[2].core_ref() {
            CoreRef::Reference(_) => held_values(s, &a[..3], 2, sv, rule, false, !rule.errors)?,
            // An array of references (OFFSET lifted over an array, or one that VSTACK, TAKE and
            // the like pass on) is no array of values: #VALUE!, whatever the options leave out
            // (Excel 16.0.20625, sweep280 whole r6 ref2/ref3, 1 and 10 in K1:K2:
            // `=AGGREGATE(14,6,OFFSET(K1,{0;1},0),1)`, `=AGGREGATE(16,6,OFFSET(K1,{0;1},0),0.5)`,
            // `=AGGREGATE(14,6,VSTACK(OFFSET(K1,{0;1},0),1000),1)` and
            // `=AGGREGATE(14,6,HSTACK(5,OFFSET(K1,{0,1},0)),1)` are #VALUE!).
            CoreRef::Array(array) if array.iter_row_major().any(|v| v.as_reference().is_some()) => {
                return fail(WorksheetErrorCode::Value);
            }
            CoreRef::Array(array) => array
                .iter_row_major()
                .filter(|v| !(rule.errors && matches!(v.core_ref(), CoreRef::Error(_))))
                .cloned()
                .collect(),
            _ => vec![a[2].clone()],
        };
        let mut numbers = numbers_of(&values)?;
        let result = match function {
            14 | 15 => {
                let index = order_statistic_index(numbers.len(), k, function == 14).map_err(Exit::Error)?;
                numbers.sort_by(f64::total_cmp);
                crate::ported::rank_common::chosen_place(&numbers, index).map_err(Exit::Error)?;
                return selected(s, numbers[index]);
            }
            16 => percentile_inc_kernel(&mut numbers, k),
            17 => {
                // A negative quart is #NUM! before it is truncated, as QUARTILE's is
                // (dc-ymjf.2.98; bank row admit2-scalar-AGGREGATE-1045: k -1.5e-10 is #NUM!).
                let q = k.trunc();
                if k < 0.0 || !(0.0..=4.0).contains(&q) { Err(WorksheetErrorCode::Num) }
                else { percentile_inc_kernel(&mut numbers, q / 4.0) }
            }
            18 => percentile_exc_kernel(&mut numbers, k),
            _ => {
                let q = k.trunc();
                if !(1.0..=3.0).contains(&q) { Err(WorksheetErrorCode::Num) }
                else { percentile_exc_kernel(&mut numbers, q / 4.0) }
            }
        };
        // Every form publishes a subnormal value as it is (Excel 16.0.20625, lane fxd1 2026-12-11:
        // AGGREGATE 16-19, 6 of 6; sweep280: LARGE and SMALL of cells holding 2^-1074 to 2^-1072), and a
        // value at a rank as it is ([`selected`]).
        selected(s, result.map_err(Exit::Error)?)
    }
}
