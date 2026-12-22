//! The random-number family fragment, after OxFunc (functions/rand_fn.rs, randbetween_fn.rs and
//! misc_conversion_family.rs's RANDARRAY at 6fca3518): RAND, RANDBETWEEN and RANDARRAY. Each
//! draws from the services' random source ([`crate::RandomSource`]). Without a source only a
//! RANDBETWEEN with one possible integer and a RANDARRAY with equal bounds can return a number. A source that gives a number
//! outside [0, 1) is refused. Recalculating these volatile functions is the engine's business (L2).

use super::kit::{fail, given, num_as_stored, opt_flag, out_with_subnormal, read_opt, reject_logical};
use crate::call::EvalServices;
use crate::kernel::{Site, Step};
use crate::value::{CalcValue, WorksheetErrorCode};

use calc_catalogue::ported::random::{CODE, ENTRIES as DECLARATIONS};

/// The next number of the services' random source, in [0, 1).
fn draw(site: &Site<'_>, sv: &mut EvalServices<'_>) -> Step<f64> {
    let Some(source) = sv.random() else {
        return Err(site.not_modelled(None));
    };
    let unit = source.next_unit();
    if unit.is_finite() && (0.0..1.0).contains(&unit) {
        Ok(unit)
    } else {
        Err(site.not_modelled(None))
    }
}

/// A bound of RANDARRAY past the double range, which is stored as its significand under the exponent
/// field 2047 and so stands for significand * 2^1024. RANDARRAY reads such a bound by its size: the
/// sign of one is not seen (Excel 16.0.20625, sweep280 OVERFLOW-WHOLE-FRESH and -SIZES, E1 =
/// ROUND((2-2^-52)*2^1023,-308), E2 = -E1: RANDARRAY(1,1,1,E2) draws 0x7ff0bbb106bdb0c5 in
/// [1, E1), RANDARRAY(1,1,E2,1,TRUE) is #VALUE! as for E1, and RANDARRAY(1,1,1,E2,TRUE) draws -2
/// and 1, RANDARRAY(1,1,5,E2,TRUE) -8, RANDARRAY(2,2,-5,E2,TRUE) -1 and RANDARRAY(1,1,E2,E2,TRUE)
/// -0.449 * 2^1024, each in the range E1 gives).
struct PastLargest;

impl PastLargest {
    /// A bound as RANDARRAY reads it: one past the double range by its size.
    fn bound(n: f64) -> f64 {
        if n.is_nan() { n.abs() } else { n }
    }

    /// The significand of a bound past the double range: the number on the scale 2^1024.
    fn significand(n: f64) -> f64 {
        f64::from_bits((n.to_bits() & !(0x7ff << 52)) | (1023 << 52))
    }

    /// Whether bound `a` is below bound `b` in their true order, either of them past the double
    /// range (and so above every ordinary number).
    fn below(a: f64, b: f64) -> bool {
        match (a.is_nan(), b.is_nan()) {
            (false, false) => a < b,
            (true, false) => false,
            (false, true) => true,
            (true, true) => Self::significand(a) < Self::significand(b),
        }
    }

    /// The number `scaled * 2^1024`: a number past the double range from a magnitude of 1 up.
    fn unscale(scaled: f64) -> Option<CalcValue> {
        if scaled.abs() < 1.0 {
            return Some(CalcValue::number(scaled * 2f64.powi(1023) * 2.0));
        }
        CalcValue::excel_overflow_number(f64::from_bits(scaled.to_bits() | (0x7ff << 52)))
    }
}

/// RANDARRAY with a top past the double range (Excel 16.0.20625, sweep280 whole r8, r9 rand2b and
/// r10 rand3, E1 = ROUND(8E+307*2,-308), E5 = 1.8E+308 and E6 = 1.7977E+308 as ROUND gives them;
/// a bottom past the range under an ordinary top is #VALUE! before this, so the top is past it).
/// A decimal draw is worked out on the top's scale, 2^1024: the top is its significand, a bottom
/// past the range too, and a bottom below 2 in size is taken as it is, so that it stands for itself
/// times 2^1024 (RANDARRAY(n,1,0.5,E1) draws in [2^1023, E1), RANDARRAY(n,1,-1,E5) in
/// [-2^1024, E5), RANDARRAY(n,1,3,E1) and RANDARRAY(n,1,2^1023,E1) in [b, E1)). A whole-number
/// draw reads the top as 0 on the bottom's own scale and floors the draw: RANDARRAY(n,1,-5,E1,TRUE)
/// draws -5 to -1 and RANDARRAY(n,1,0,E1,TRUE) gives 0. Where the bottom then lies above the top,
/// the draw spreads evenly over (-2^(k+1), 2^(k+1)) for a bottom in [2^k, 2^(k+1)):
/// RANDARRAY(n,1,5,E1,TRUE) draws -8 to 7, RANDARRAY(n,1,2^63,E1,TRUE) about +-2^64,
/// RANDARRAY(n,1,1.5,E1) and RANDARRAY(n,1,E5,E5,TRUE) about +-2^1025.
fn past_largest(
    site: &Site<'_>,
    sv: &mut EvalServices<'_>,
    rows: usize,
    cols: usize,
    min: f64,
    max: f64,
    whole: bool,
) -> Step<CalcValue> {
    let on_scale = !whole || min.is_nan();
    let bottom = if min.is_nan() {
        PastLargest::significand(min)
    } else if whole || min.abs() < 2.0 {
        min
    } else {
        min * 2f64.powi(-512) * 2f64.powi(-512)
    };
    let top = if whole { 0.0 } else { PastLargest::significand(max) };
    let mut cells = Vec::with_capacity(rows);
    for _ in 0..rows {
        let mut row = Vec::with_capacity(cols);
        for _ in 0..cols {
            let unit = draw(site, sv)?;
            let scaled = if bottom <= top {
                bottom + unit * (top - bottom)
            } else {
                let k = bottom.log2().floor() as i32;
                (2.0 * unit - 1.0) * 2f64.powi(k) * 2.0
            };
            let value = if on_scale {
                PastLargest::unscale(scaled).ok_or_else(|| site.not_modelled(None))?
            } else if whole {
                // Below 0 the draw stays below it.
                let floored = scaled.floor();
                CalcValue::number(if bottom < 0.0 { floored.min(-1.0) } else { floored })
            } else {
                CalcValue::number(scaled)
            };
            row.push(value);
        }
        cells.push(row);
    }
    crate::value::CalcArray::from_rows(cells)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(None))
}

/// The largest RANDARRAY this family builds; a larger spill is not modelled.
const RANDARRAY_LIMIT: f64 = 1_048_576.0;

ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 rand |s, a, sv| {
        let unit = draw(s, sv)?;
        s.number(unit)
    }
    2 randbetween |s, a, sv| {
        // Excel rounds bottom up and top down to integers; only a raw bottom above the raw top is
        // #NUM!, and a top that floors below the rounded bottom collapses to it (dc-j9k.185).
        // Excel 16.0.20625 (dc-j9k.538): top is read before bottom, and a logical in either slot
        // is #VALUE!.
        let read = |index: usize| {
            reject_logical(&a[index])?;
            read_opt(s, a, index, [0.0])
        };
        let (top, bottom) = (read(1)?, read(0)?);
        let ([top], [bottom]) = (top.judged()?, bottom.judged()?);
        if bottom > top {
            return fail(WorksheetErrorCode::Num);
        }
        // The bottom rounds up as minus the floor of its negation, and Excel's negation loses a
        // positive number below 2^-1026 (NUM.SUBNORMAL.NEGATE, `excel_hi16_zero`), so such a bottom
        // rounds up to 0 (sweep280, Excel 16.0.20625: RANDBETWEEN(b,b) is 0 for b = 2^-1074, 2^-1027
        // and 2^-1026 - 2^-1074, and 1 for 2^-1026, 2^-1026 + 2^-1074 and 2^-1023).
        let lo = if super::kit::excel_hi16_zero(bottom) { 0.0 } else { bottom.ceil() };
        let hi = top.floor().max(lo);
        // A collapsed range has the same result for every unit draw.
        // If a stream is present, still consume and validate its next draw
        // so later calls see the same sequence (fb1 rand14a through c).
        if lo == hi && sv.random().is_none() {
            return s.number(lo);
        }
        // A range wider than the largest double is #NUM! (sweep280, Excel 16.0.20625:
        // RANDBETWEEN(-9e307, 9e307) and RANDBETWEEN(-1e308, 1e308) are #NUM!, RANDBETWEEN(0, DBL_MAX) draws).
        let range = hi - lo + 1.0;
        if range.is_infinite() {
            return fail(WorksheetErrorCode::Num);
        }
        let unit = draw(s, sv)?;
        s.number((lo + (unit * range).floor()).min(hi))
    }
    3 randarray |s, a, sv| {
        let floor = crate::ported::text_kernels::date_integer_floor;
        let rows = if given(a, 0) { floor(s.whole_number_argument(0, &a[0])?) } else { 1.0 };
        let cols = if given(a, 1) { floor(s.whole_number_argument(1, &a[1])?) } else { 1.0 };
        let min = if given(a, 2) { PastLargest::bound(num_as_stored(s, a, 2)?) } else { 0.0 };
        let max = if given(a, 3) { PastLargest::bound(num_as_stored(s, a, 3)?) } else { 1.0 };
        let whole = if given(a, 4) { opt_flag(s, a, 4, false)? } else { false };
        // Excel 16.0.20527 (dc-ztvv.26.132): a floored dimension below 0 or above the sheet's
        // rows is #VALUE!, then a zero one is #CALC!. An array of more than 16,384 columns is built
        // like any other, and is #SPILL! only where a cell is to show it (Excel 16.0.20625, eval1
        // q3: `=COLUMNS(RANDARRAY(1,16385,7,7))` is 16385, `=INDEX(RANDARRAY(1,16386,6,6),1,16386)` 6).
        let sheet_rows = 1_048_576.0;
        if rows < 0.0 || cols < 0.0 || rows > sheet_rows || cols > sheet_rows {
            return fail(WorksheetErrorCode::Value);
        }
        if rows == 0.0 || cols == 0.0 {
            return fail(WorksheetErrorCode::Calc);
        }
        // Whole-number mode
        // requires both bounds to be integers, even one ULP from an integer (dc-j9k.822).
        // A number past the double range is a whole number and, read by its size, above every other.
        let whole_number = |n: f64| n.is_nan() || n.fract() == 0.0;
        if PastLargest::below(max, min) || (whole && !(whole_number(min) && whole_number(max))) {
            return fail(WorksheetErrorCode::Value);
        }
        if rows * cols > RANDARRAY_LIMIT {
            return Err(s.not_modelled(None));
        }
        if min.is_nan() || max.is_nan() {
            return past_largest(s, sv, rows as usize, cols as usize, min, max, whole);
        }
        // Equal bounds give the bound itself whatever is drawn, so without a random source there is
        // still an answer; with one, its draws are taken so later calls see the same sequence.
        let span = max - min;
        if span == 0.0 && sv.random().is_none() {
            let cells = vec![vec![out_with_subnormal(s, Ok(min))?; cols as usize]; rows as usize];
            return crate::value::CalcArray::from_rows(cells)
                .map(CalcValue::array)
                .ok_or_else(|| s.not_modelled(None));
        }
        // Excel returns bounded numeric draws in either mode even when the span
        // exceeds binary64 (dc-081b5). Interpolate at half scale in that case.
        // The bounds and every representable draw at this scale are integers.
        let half_span = max * 0.5 - min * 0.5;
        let mut cells = Vec::with_capacity(rows as usize);
        for _ in 0..rows as usize {
            let mut row = Vec::with_capacity(cols as usize);
            for _ in 0..cols as usize {
                let unit = draw(s, sv)?;
                let drawn = if span.is_infinite() {
                    (2.0 * (min * 0.5 + unit * half_span)).clamp(min, max)
                } else if whole {
                    let count = span + 1.0;
                    min + (unit * count).floor().min(count - 1.0)
                } else {
                    min + unit * span
                };
                // A draw is published as worked out, a subnormal one too: equal subnormal bounds
                // give the bound (dc-hlpbw, Excel 16.0.20625, Touchstone 2026-12-12:
                // RANDARRAY(1,1,-(2^-1022 - 2^-1074),-(2^-1022 - 2^-1074)) is 0x800fffffffffffff).
                row.push(out_with_subnormal(s, Ok(drawn))?);
            }
            cells.push(row);
        }
        crate::value::CalcArray::from_rows(cells)
            .map(CalcValue::array)
            .ok_or_else(|| s.not_modelled(None))
    }
}
