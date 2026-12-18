//! The rounding functions F1 adds beside the rounding family, ported from OxFunc
//! (functions/ceiling_floor_family.rs at 6fca3518): CEILING.MATH, CEILING.PRECISE, FLOOR.MATH,
//! FLOOR.PRECISE and ISO.CEILING. A left-out significance is 1 and a left-out mode 0, whether the
//! call stops before them, writes them empty or passes on an omitted LAMBDA parameter
//! (`CEILING.MATH(-10.3,,1)` is -11 in Excel 16.0.20625; a blank cell is still 0).

use super::kit::{given, num_as_stored, out};
use crate::kernel::{Site, Step};
use crate::ported::ceiling_floor_family as cf;
use crate::value::{CalcValue, WorksheetErrorCode};

use calc_catalogue::ported::rounding_more::{CODE, ENTRIES as DECLARATIONS};

// Every argument is read, in order, before the kernel runs, and Excel's number past the largest
// double is read as the NaN it is stored as, as the rounding family reads it: the kernel's tests
// of a zero significance come first, and its arithmetic on the NaN is #NUM! (Excel 16.0.20625,
// sweep280 whole r4 rnd1, E1 = ROUND(8E+307*2,-308): CEILING.MATH(E1,NA()) is #N/A,
// ISO.CEILING(E1,"x") #VALUE!, CEILING.MATH(5,E1) #NUM!). The mode is only asked whether it is
// zero, and that NaN is not (sweep280, G2 = ROUND(2^1023*(2-2^-52),-307): CEILING.MATH(1.5,1,G2)
// is 2, FLOOR.MATH(-1.5,1,G2) -1).

/// The significance, 1 when left out; a subnormal one is kept for the kernel's rule (dc-hlpbw).
fn significance(site: &Site<'_>, a: &[CalcValue]) -> Step<f64> {
    if given(a, 1) {
        num_as_stored(site, a, 1)
    } else {
        Ok(1.0)
    }
}

fn two(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(f64, f64) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let x = num_as_stored(site, a, 0)?;
    let significance = significance(site, a)?;
    out(site, kernel(x, significance))
}

fn three(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(f64, f64, f64) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let x = num_as_stored(site, a, 0)?;
    let significance = significance(site, a)?;
    let mode = if a.len() > 2 { num_as_stored(site, a, 2)? } else { 0.0 };
    out(site, kernel(x, significance, mode))
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 ceiling_math |s, a, sv| {
        three(s, a, cf::ceiling_math_kernel)
    }
    2 ceiling_precise |s, a, sv| {
        two(s, a, cf::ceiling_precise_kernel)
    }
    3 floor_math |s, a, sv| {
        three(s, a, cf::floor_math_kernel)
    }
    4 floor_precise |s, a, sv| {
        two(s, a, cf::floor_precise_kernel)
    }
    5 iso_ceiling |s, a, sv| {
        two(s, a, cf::iso_ceiling_kernel)
    }
}
