//! The random-number family fragment, after OxFunc (functions/rand_fn.rs, randbetween_fn.rs and
//! misc_conversion_family.rs's RANDARRAY at 6fca3518): RAND, RANDBETWEEN and RANDARRAY. Each
//! draws from the services' random source ([`crate::RandomSource`]). Without a source only a
//! RANDBETWEEN with one possible integer and a RANDARRAY with equal bounds can return a number. A source that gives a number
//! outside [0, 1) is refused. Recalculating these volatile functions is the engine's business (L2).

use calc_value::SameBits as _;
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
        let hi = top.floor().larger(lo);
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
        s.number((lo + (unit * range).floor()).smaller(hi))
    }
    3 randarray |s, a, sv| {
        let floor = crate::ported::text_kernels::date_integer_floor;
        let rows = if given(a, 0) { floor(s.whole_number_argument(0, &a[0])?) } else { 1.0 };
        let cols = if given(a, 1) { floor(s.whole_number_argument(1, &a[1])?) } else { 1.0 };
        let min = if given(a, 2) { num_as_stored(s, a, 2)? } else { 0.0 };
        let max = if given(a, 3) { num_as_stored(s, a, 3)? } else { 1.0 };
        let whole = if given(a, 4) { opt_flag(s, a, 4, false)? } else { false };
        // Excel 16.0.20527 (dc-ztvv.26.132): a floored dimension below 0 or above the sheet's
        // rows is #VALUE!, then a zero one is #CALC!. An array of more than 16,384 columns is an
        // array inside a formula, which only a cell's spill refuses (Excel 16.0.20625:
        // COLUMNS(RANDARRAY(1,16385,1,1)) is 16385).
        let sheet_rows = 1_048_576.0;
        if rows < 0.0 || cols < 0.0 || rows > sheet_rows || cols > sheet_rows {
            return fail(WorksheetErrorCode::Value);
        }
        if rows == 0.0 || cols == 0.0 {
            return fail(WorksheetErrorCode::Calc);
        }
        // Whole-number mode requires both bounds to be integers, even one ULP from an integer
        // (dc-j9k.822). A number past the double range, of either sign, is above every other and a
        // whole number: RANDARRAY(1,1,E1,1,TRUE) is #VALUE! (Excel 16.0.20625).
        let reversed = !max.is_nan() && (min.is_nan() || max < min);
        let whole_number = |n: f64| n.is_nan() || n.fract() == 0.0;
        if reversed || (whole && !(whole_number(min) && whole_number(max))) {
            return fail(WorksheetErrorCode::Value);
        }
        // What Excel draws under a maximum past the double range is no even spread between the
        // bounds (RANDARRAY(60,1,5,E1,TRUE) gives -8 to 7), so it is refused (dc-mdn6p.4).
        if max.is_nan() {
            return Err(s.not_modelled(Some(3)));
        }
        if rows * cols > RANDARRAY_LIMIT {
            return Err(s.not_modelled(None));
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
                    (2.0 * (min * 0.5 + unit * half_span)).larger(min).smaller(max)
                } else if whole {
                    let count = span + 1.0;
                    min + (unit * count).floor().smaller(count - 1.0)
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
