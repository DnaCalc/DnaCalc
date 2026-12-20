//! The logical functions F2 adds beside the logical family, ported from OxFunc (functions/ at
//! 6fca3518: choose_ifs_family.rs's IFS and switch_fn.rs's SWITCH).
//!
//! Both are eager here: every argument is evaluated before the call, and the kernel selects.
//!
//! IFS reads each condition as IF does (worksheet logical coercion, an error is the result) and
//! gives the value of the first TRUE condition's pair; no TRUE condition is #N/A. SWITCH compares
//! its expression with each case using [`super::comparison::order`] after reading blanks and
//! omitted operands as numeric zero. A number whose fifteen-digit reading overflows matches
//! every number (see `reading_overflow_pair`). An error in the expression is the result. Otherwise
//! SWITCH returns the first matching case's value, then the default, and #N/A when there is none.
//! An omitted selected value is 0, as IF's is.

use super::FunctionId;
use super::comparison::{Want, criteria_numbers, order};
use super::kit::{excel_hi16_zero, fail, flag};
use crate::call::{EvalServices, FunctionFault};
use crate::kernel::{Exit, Site, Step};
use crate::value::{CalcValue, CoreRef, NumericMode, WorksheetErrorCode};
use std::cmp::Ordering;

use calc_catalogue::logical_more::{CODE, ENTRIES as DECLARATIONS, IFS, SWITCH};

/// Recorded successor cases distinguish valid scalar selectors from invalid IFS conditions:
/// only valid selectors ignore unused result shapes. Use the kernel's own logical coercion.
pub(super) fn selects_whole_result(
    policy: super::WholeResultPolicy,
    arguments: &[CalcValue],
    numeric: &NumericMode,
) -> bool {
    match policy {
        // An odd count never reaches IFS: Excel's entry refuses it, a function value called so gives
        // itself back and MAP and the other helpers refuse the function (sweep280 lookup r13 B-ifs,
        // T-ifs).
        // Fn2 root208: once a scalar condition selects a result, later condition
        // arrays do not enlarge it. An error condition ends the call the same way, while a text
        // one takes the lifted route (Excel 16.0.20625, 2026-12-17: `=IFS(1/0,1,{1;0;1},4)` and
        // `=IFS(1/0,1,TRUE,A1:A3)` are one #DIV/0!, `=IFS("x",1,{1;0;1},4)` spills three #VALUE!).
        super::WholeResultPolicy::Conditions => {
            let services = EvalServices::new(numeric);
            let site = Site::new(IFS, &services);
            let before_error = arguments
                .iter()
                .step_by(2)
                .position(ends_ifs)
                .map_or(arguments.len(), |pair| 2 * pair);
            ifs_index(&site, &arguments[..before_error]).is_ok()
        }
        super::WholeResultPolicy::Selector => {
            // Fn2 root022: a formed scalar expression error is one result, even
            // when an unused case result is an array. Callable cores stay distinct.
            if arguments[0].callable_value().is_none()
                && matches!(arguments[0].core_ref(), CoreRef::Error(_))
            {
                return true;
            }
            let end = arguments.len() - usize::from(arguments.len().is_multiple_of(2));
            let scalar = std::iter::once(&arguments[0])
                .chain(arguments[1..end].iter().step_by(2))
                .all(|value| {
                    value.callable_value().is_none()
                        && !matches!(
                            value.core_ref(),
                            CoreRef::Array(_) | CoreRef::Reference(_) | CoreRef::Error(_)
                        )
                });
            // A matching scalar prefix never reads a later array case. Reuse SWITCH's
            // selector and comparison rules without invoking a kernel or evaluating args.
            // Fn5 selection012: a scalar case error also decides one whole
            // result before an unused array result can enlarge it.
            // An error case reached before an array one is one result too, a LAMBDA before it
            // or not (lookup r3b/SWITCH: `=SWITCH(1,LAMBDA(x,x),10,#DIV/0!,20,{1,2},30)` and
            // `=SWITCH(LAMBDA(x,x),#DIV/0!,10,{1,2},20)` are #DIV/0!).
            scalar
                || matches!(
                    switch_index(&Site::new(SWITCH, &EvalServices::new(numeric)), arguments),
                    Ok(_) | Err(Exit::Error(_))
                )
        }
        _ => false,
    }
}

/// The argument a scalar IFS or SWITCH call gives as its result, `None` when it chooses none.
pub(super) fn selected_result(
    policy: super::WholeResultPolicy,
    arguments: &[CalcValue],
    numeric: &NumericMode,
) -> Option<usize> {
    let services = EvalServices::new(numeric);
    match policy {
        super::WholeResultPolicy::Conditions if arguments.len().is_multiple_of(2) => {
            ifs_index(&Site::new(IFS, &services), arguments).ok().flatten()
        }
        super::WholeResultPolicy::Selector => {
            switch_index(&Site::new(SWITCH, &services), arguments).ok().flatten()
        }
        _ => None,
    }
}

/// What one condition of IFS or one case of SWITCH says about the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// Nothing: the next one is looked at.
    Next,
    /// It chooses the result, or is an error, which is the result.
    Decided,
    /// The function cannot use it: a text as a condition of IFS.
    Unusable,
}

/// [`Selection`] of the single value `selector` at `index`, with SWITCH's expression `first`.
pub(super) fn selector_says(
    policy: super::WholeResultPolicy,
    first: &CalcValue,
    index: usize,
    selector: &CalcValue,
    numeric: &NumericMode,
) -> Selection {
    let services = EvalServices::new(numeric);
    let chosen = CalcValue::number(0.0);
    if is_error(selector)
        || (policy == super::WholeResultPolicy::Conditions && ends_ifs(selector))
    {
        return Selection::Decided;
    }
    let found = match policy {
        super::WholeResultPolicy::Conditions => {
            ifs_index(&Site::new(IFS, &services), &[selector.clone(), chosen])
        }
        super::WholeResultPolicy::Selector if index > 0 => switch_index(
            &Site::new(SWITCH, &services),
            &[first.clone(), selector.clone(), chosen],
        ),
        _ => Ok(None),
    };
    match found {
        Ok(None) => Selection::Next,
        Ok(Some(_)) => Selection::Decided,
        Err(_) => Selection::Unusable,
    }
}

fn is_error(value: &CalcValue) -> bool {
    value.callable_value().is_none() && matches!(value.core_ref(), CoreRef::Error(_))
}

/// Whether IFS's condition `value` ends the call with its error: an error, or a LAMBDA or function
/// value, which is #VALUE! as a condition, before an array condition after it can lift the call
/// (Excel 16.0.20625, sweep280 money r10 L1: `=IFS(LAMBDA(x,x),1,TRUE,A1:A3)`,
/// `=IFS(FALSE,1,LAMBDA(x,x),2,{1;0;1},4)` and `=IFS(RATE,1,{1;0},2)` are one #VALUE!, while
/// `=IFS({1;0;1},4,LAMBDA(x,x),1)` spills 4, #VALUE!, 4 and `=IFS("x",1,TRUE,A1:A2)` two #VALUE!).
fn ends_ifs(value: &CalcValue) -> bool {
    value.callable_value().is_some() || is_error(value)
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
attach_eager_family! {
    code: CODE; declarations: DECLARATIONS;
    IFS => ifs;
    SWITCH => switch;
}

fn selected(value: &CalcValue) -> CalcValue {
    if value.is_missing() {
        CalcValue::number(0.0)
    } else {
        value.clone()
    }
}

/// A selected result may be an array. The caller owns lifting array conditions/cases;
/// scalar selectors return their chosen result whole, without inspecting unused results.
/// A callable keeps its identity here; worksheet publication owns its visible core.
fn selection(
    id: FunctionId,
    arguments: &[CalcValue],
    services: &EvalServices<'_>,
    select: impl FnOnce(&Site<'_>, &[CalcValue]) -> Step<CalcValue>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(id, services);
    Site::finish(select(&site, arguments))
}

fn ifs(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    // Testing Excel's number past the largest as a condition raises the floating-point status, as
    // IF's test does ([`crate::float_status`]; sweep280 lookup r10 SC:
    // `=IF(A2=1,ISERROR(IFS($Z$1,1))*0,ISERROR(ROUND(5,0)))` over three records is 3, r11 P1:
    // `=IFS($Z$1,1,TRUE,2)*0+ISERROR(ROUND(5,0))` is 1). IFS tests every condition it is given,
    // whichever one holds or stops the call: with K7 past the largest, K10 2^-1050, which reads
    // FALSE, and K4 #DIV/0!, `=IFS(K10,1,K7,2,TRUE,3)*0+ROUND(5,0)`,
    // `=IFS("TRUE",1,K7,2)*0+ROUND(5,0)`, `=IFERROR(IFS("bad",1,K7,2),0)+ROUND(5,0)` and
    // `=IFERROR(IFS(K4,1,K7,2),0)+ROUND(5,0)` are #NUM! (B04-distributions).
    let services: &EvalServices<'_> = services;
    for condition in arguments.iter().step_by(2) {
        crate::float_status::tested(services, condition);
    }
    selection(IFS, arguments, services, |s, a| {
        if !a.len().is_multiple_of(2) {
            return fail(WorksheetErrorCode::Value);
        }
        match ifs_index(s, a)? {
            Some(index) => Ok(selected(&a[index])),
            None => fail(WorksheetErrorCode::NA),
        }
    })
}

/// The first true IFS condition. Shape admission and selection share logical coercion;
/// the kernel validates pair structure before using the selected result index.
fn ifs_index(site: &Site<'_>, arguments: &[CalcValue]) -> Step<Option<usize>> {
    for pair in (0..arguments.len()).step_by(2) {
        if flag(site, arguments, pair)? {
            return Ok(Some(pair + 1));
        }
    }
    Ok(None)
}

fn switch(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    // SWITCH compares numbers in binary64 (`same_numbers`); IFS only reads its conditions as
    // logicals, in any numeric mode.
    selection(SWITCH, arguments, services, |s, a| {
        s.binary64()?;
        match switch_index(s, a)? {
            Some(index) => Ok(selected(&a[index])),
            None => fail(WorksheetErrorCode::NA),
        }
    })
}

/// The selected SWITCH argument, or no match without a default. Both shape admission
/// and the kernel use this one selector; comparisons read no host or random services.
fn switch_index(site: &Site<'_>, arguments: &[CalcValue]) -> Step<Option<usize>> {
    let callable = |value: &CalcValue| value.callable_value().is_some();
    if !callable(&arguments[0])
        && let CoreRef::Error(code) = arguments[0].core_ref()
    {
        return fail(code);
    }
    let operand = |value: &CalcValue| match value.core_ref() {
        CoreRef::Empty | CoreRef::Missing => CalcValue::number(0.0),
        _ => value.clone(),
    };
    let expression = operand(&arguments[0]);
    let has_default = arguments.len().is_multiple_of(2);
    let cases = arguments.len() - usize::from(has_default);
    let mut at = 1;
    while at + 1 < cases {
        // A case is compared with the expression in turn: an error case reached is the result,
        // whatever the expression, while a LAMBDA, as the expression or a case, matches nothing,
        // another LAMBDA included (Excel 16.0.20625, 2026-12-16: `=SWITCH(LAMBDA(x,x),1,1,0)`,
        // `=SWITCH(1,LAMBDA(x,x),1,0)` and `=SWITCH(LAMBDA(x,x),LAMBDA(x,x),1,0)` are 0;
        // 2026-12-17, lookup r3b/SWITCH: `=SWITCH(LAMBDA(x,x),1,1,#DIV/0!,2,0)` and
        // `=SWITCH(SUM,#DIV/0!,1,0)` are #DIV/0!, `=SWITCH(1,1,1,#DIV/0!,2,0)` 1).
        // An array case still lifts the call over its elements (`=SWITCH(LAMBDA(x,x),2,1,{1,2},3)`
        // spills #N/A twice), so it is no case to pass over here.
        let case = &arguments[at];
        if !callable(case)
            && let CoreRef::Error(code) = case.core_ref()
        {
            return fail(code);
        }
        if callable(case) {
            at += 2;
            continue;
        }
        if callable(&expression) {
            if matches!(case.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_)) {
                return Err(site.not_modelled(Some(at)));
            }
            at += 2;
            continue;
        }
        let pair = [expression.clone(), operand(&arguments[at])];
        let same = match (pair[0].as_number(), pair[1].as_number()) {
            (Some(x), Some(y)) => same_numbers(site, x, y)?,
            _ => order(site, &pair, Want::Equality)? == Ordering::Equal,
        };
        if same {
            return Ok(Some(at + 1));
        }
        at += 2;
    }
    Ok(has_default.then_some(arguments.len() - 1))
}

/// The smallest magnitude whose fifteen-digit reading, 1.79769313486232E+308, lies past
/// binary64's range: DBL_MAX less three units (ROUND(x,-293) publishes the overflow pattern
/// 0x7ff000000000000a from here up, and 0x7fefffffffffffe2 at DBL_MAX less four units).
const READING_OVERFLOW: f64 = f64::from_bits(0x7fef_ffff_ffff_fffc);

/// Whether SWITCH takes two numbers for the same: as a criterion does, reading them to fifteen
/// digits in binary64's top binade too, where the = operator does not (Excel 16.0.20625, sweep280
/// neartie.txt: 20 of 20 there, and as = in 200 of 200 below). A reading past binary64's range is no
/// number to the comparison, which then finds it equal to every other: SWITCH(x, y, 1, 0) is 1 for x
/// the overflow number, DBL_MAX or up to three units below it and every number and blank y tried,
/// either sign and either side, and 0 at DBL_MAX less four units (Excel 16.0.20527).
///
/// The expression less the case is taken first: a difference that is +0 or a positive number whose
/// high 16 bits are zero (below 2^-1026, [`excel_hi16_zero`], where SIGN and TEXT's sections read a
/// number as zero) is a match, a negative one is not (Excel 16.0.20625, 2026-12-17, sweep280
/// subswitch.txt with x = 2^-1022*(1+2^-k)-2^-1022: SWITCH(x,0,1,0) is 1 for k from 5 to 12 and 0 for
/// k up to 4, SWITCH(0,x,1,0) 0 for every k, SWITCH(2^-1026,2^-1027,1,0) 1 and
/// SWITCH(2^-1029,2^-1027,1,0) 0, while = holds none of them equal).
fn same_numbers(site: &Site<'_>, x: f64, y: f64) -> Step<bool> {
    let past = |n: f64| !(n.abs() < READING_OVERFLOW);
    let below = excel_hi16_zero(site.subtract(x, y)?);
    Ok(past(x) || past(y) || below || criteria_numbers(site, x, false, y, false)? == Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FloatStatus;

    /// Whether `IFS(conditions…)` raises the floating-point status, each condition paired with 1.
    fn raises(conditions: &[CalcValue]) -> bool {
        let numeric = NumericMode::Fast;
        let status = FloatStatus::formula();
        let mut services = EvalServices::new(&numeric).with_float_status(&status);
        let arguments: Vec<CalcValue> = conditions
            .iter()
            .flat_map(|condition| [condition.clone(), CalcValue::number(1.0)])
            .collect();
        let _ = ifs(&arguments, &mut services);
        status.is_raised()
    }

    /// IFS tests every condition it is given, after the one that holds or stops it too
    /// (B04-distributions, K7 past the largest: `=IFS(K10,1,K7,2,TRUE,3)*0+ROUND(5,0)` with K10
    /// 2^-1050, `=IFS("TRUE",1,K7,2)*0+ROUND(5,0)`, `=IFERROR(IFS("bad",1,K7,2),0)+ROUND(5,0)` and
    /// `=IFERROR(IFS(K4,1,K7,2),0)+ROUND(5,0)` with K4 #DIV/0! are #NUM!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ifs_tests_every_condition() {
        let past = CalcValue::excel_overflow_number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)).unwrap();
        let tiny = CalcValue::number(2f64.powi(-1050));
        assert!(raises(&[tiny, past.clone(), CalcValue::logical(true)]));
        assert!(raises(&[CalcValue::logical(false), past.clone()]));
        assert!(raises(&[super::super::kit::text_value("TRUE"), past.clone()]));
        assert!(raises(&[super::super::kit::text_value("bad"), past.clone()]));
        assert!(raises(&[CalcValue::error(WorksheetErrorCode::Div0), past.clone()]));
        assert!(!raises(&[CalcValue::logical(false), CalcValue::logical(true)]));
    }
}
