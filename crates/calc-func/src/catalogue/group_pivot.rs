//! The grouping family fragment (dc-h9u): PERCENTOF, the share of a subset's sum in a whole's.
//!
//! Measured in Excel 16.0.20527 through COM on 2026-10-30: PERCENTOF(1,4) is 0.25,
//! PERCENTOF({1,2},{1,2,3,4}) 0.3, PERCENTOF("1",4) and PERCENTOF(TRUE,4) 0.25, PERCENTOF(,4) 0,
//! PERCENTOF(1,0) #DIV/0!, PERCENTOF(1,"a") #VALUE!, PERCENTOF(#N/A,4) #N/A; over a reference only
//! its numbers count, and a union is summed area by area; an error a reference or an array holds
//! is #NUM! (PERCENTOF(C1,4) over C1 = #N/A, PERCENTOF({1,#N/A},4)), as is a LAMBDA, a direct error
//! the error.

use super::aggregate::{Held, direct_first, each_number};

use crate::call::{EvalServices, FunctionFault};
use crate::kernel::{Exit, Site};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};

use calc_catalogue::group_pivot::{CODE, ENTRIES as DECLARATIONS, PERCENTOF};

attach_family! {
    code: CODE; declarations: DECLARATIONS;
    PERCENTOF => Eager(percentof);
}

/// PERCENTOF (dc-h9u): the sum of data_subset divided by the sum of data_all, each summed as SUM
/// sums its one argument; #DIV/0! when the second sum is 0.
fn percentof(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(PERCENTOF, services);
    // An array whose cells hold arrays is read through, the held arrays' elements in the place of the
    // cell, as SUM reads it (sweep280, Excel 16.0.20625, whole r12 s11 and p1, G =
    // GROUPBY({"a";"a";"b"},{5;2;3},LAMBDA(x,x),0,0): `=PERCENTOF(G,10)`, `=PERCENTOF(10,G)` and
    // `=PERCENTOF(G,{1,2,7})` are 1, as `=SUM(G)` is 10; over held text 0; an error held is #NUM!).
    let read_through = super::aggregate::read_through_held_arrays(arguments);
    let arguments: &[CalcValue] = read_through.as_deref().unwrap_or(arguments);
    let mut sums = [0.0f64; 2];
    // The left operand of each sum's last addition, which SUM's adjustment reads (dc-j9k.777).
    let mut last_left = [0.0f64; 2];
    // Both direct arguments are read before either sum, so a direct error in data_all comes before an
    // error data_subset holds (sweep280, Excel 16.0.20625: PERCENTOF({#N/A},#VALUE!) is #VALUE!).
    let mut read = direct_first(&site, &arguments[..2]);
    for (index, total) in sums.iter_mut().enumerate() {
        let left = &mut last_left[index];
        let one = std::slice::from_ref(&arguments[index]);
        // A LAMBDA is held as well, as the one-element array holding it (sweep280, Excel 16.0.20625:
        // PERCENTOF(LAMBDA(x,x),{2,3,5,10}) and PERCENTOF(SUM,4) are #NUM!, while
        // PERCENTOF(LAMBDA(x,x),#VALUE!) is #VALUE!, the direct error read first).
        let held = one[0].callable_value().is_some()
            || matches!(one[0].core_ref(), CoreRef::Reference(_) | CoreRef::Array(_));
        read = read
            .and_then(|()| {
                each_number(&site, one, services, Held::Numbers, &mut |n| {
                    *left = *total;
                    *total = site.add(*total, n)?;
                    // A running sum that overflows is #NUM! even if a later term would cancel
                    // it (Excel 16.0.20625).
                    if !total.is_finite() {
                        return Err(Exit::Error(WorksheetErrorCode::Num));
                    }
                    Ok(())
                })
                .map_err(|exit| match exit {
                    // An error a reference or an array holds is #NUM! (Excel 16.0.20527:
                    // PERCENTOF(C1,4) over C1 = #N/A, PERCENTOF({1,#N/A},4) are #NUM!).
                    Exit::Error(_) if held => Exit::Error(WorksheetErrorCode::Num),
                    other => reindex(other, index),
                })
            });
    }
    // Each sum is adjusted as SUM adjusts its last addition (Excel 16.0.20625, dc-j9k.777).
    let [subset, all] = [0, 1].map(|i| crate::adjust_final_sum(last_left[i], sums[i]));
    // The division is the / operator's: a subnormal whole is a zero divisor (sweep280, Excel 16.0.20625:
    // PERCENTOF(1, 2^-1074) and PERCENTOF(E2, E2) over a computed 2^-1074 are #DIV/0!), and, as in
    // AVERAGE, the stored division flushes a subnormal quotient (dc-jkw0c).
    let quotient = |()| {
        if all.is_subnormal() {
            return Err(Exit::Error(WorksheetErrorCode::Div0));
        }
        super::kit::out_flushing_subnormal(&site, Ok(site.divide(subset, all)?))
    };
    Site::finish(read.and_then(quotient))
}

/// A refusal or fault naming argument 0 of a one-argument read, renamed to argument `index`.
fn reindex(exit: Exit, index: usize) -> Exit {
    match exit {
        Exit::Fault(FunctionFault::NotImplemented {
            id,
            argument: Some(0),
        }) => Exit::Fault(FunctionFault::NotImplemented {
            id,
            argument: Some(index),
        }),
        other => other,
    }
}
