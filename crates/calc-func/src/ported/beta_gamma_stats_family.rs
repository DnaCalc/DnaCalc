use calc_value::SameBits as _;
use crate::ported::real_policy::value_order;
use crate::ported::special_math_common::{
    gratio_checked, regularized_beta_checked,
};
use crate::value::WorksheetErrorCode;

/// Exact 1-ULP subnormal shape/scale floor in Excel 16.0.20625.20108 (`2^-1026 = DBL_MIN / 16`):
/// `GAMMA.DIST`, `GAMMADIST`, `BETA.DIST`, `BETADIST`, `BETA.INV`, and `BETAINV` reject
/// `alpha` or `beta` strictly below this bit pattern (`<= 0x0000_ffff_ffff_ffff`) with `#NUM!`.
const EXCEL_SUBNORMAL_SHAPE_MIN: f64 = f64::from_bits(0x0001_0000_0000_0000);

fn validate_beta_shape(
    alpha: f64,
    beta: f64,
    lower: f64,
    upper: f64,
) -> Result<(), WorksheetErrorCode> {
    // A bound may be Excel's number past the largest double, stored as a NaN encoding (the
    // worksheet functions judge it in the shapes only); `value_order` orders it past every finite
    // number on its sign's side, as Excel's comparisons and order statistics do.
    if !alpha.is_finite() || !beta.is_finite() || lower.is_infinite() || upper.is_infinite() {
        return Err(WorksheetErrorCode::Value);
    }
    if alpha < EXCEL_SUBNORMAL_SHAPE_MIN
        || beta < EXCEL_SUBNORMAL_SHAPE_MIN
        || value_order(upper, lower).is_le()
    {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(())
}

pub(crate) fn beta_dist_kernel(
    x: f64,
    alpha: f64,
    beta: f64,
    cumulative: bool,
    lower: f64,
    upper: f64,
) -> Result<f64, WorksheetErrorCode> {
    beta_dist_at(x, alpha, beta, cumulative, lower, upper, false)
}

/// BETA.DIST and BETADIST flush a subnormal stored coordinate even on the unit interval
/// (dc-exlvh, dc-0l4pr). The inverse solver still needs the unflushed coordinate.
pub(crate) fn beta_dist_worksheet(
    x: f64,
    alpha: f64,
    beta: f64,
    cumulative: bool,
    lower: f64,
    upper: f64,
) -> Result<f64, WorksheetErrorCode> {
    beta_dist_at(x, alpha, beta, cumulative, lower, upper, true)
}

fn beta_dist_at(
    x: f64,
    alpha: f64,
    beta: f64,
    cumulative: bool,
    lower: f64,
    upper: f64,
    worksheet: bool,
) -> Result<f64, WorksheetErrorCode> {
    validate_beta_shape(alpha, beta, lower, upper)?;
    if !x.is_finite() && !(worksheet && x.is_nan()) {
        return Err(WorksheetErrorCode::Value);
    }
    // Excel orders its overflow-NaN encoding in `x`, `lower`, and `upper` by `value_order` (IEEE
    // 754 total order, preserving sign and bit order), matching its comparisons and order
    // statistics. Unary `-` keeps an overflow encoding's sign bit in Excel (`catalogue/arithmetic.rs`),
    // so with `C1 = ROUND(8E+307*2,-308)` and `C2 = -C1`, both are positive overflow encodings:
    // `=BETADIST(C1,2,3,0,C1)` is 1.0 (cfr2 flag-217), `=BETA.DIST(0.5,2,3,FALSE,C2,1)`,
    // `=BETA.DIST(0.5,2,3,TRUE,C2,1)`, `=BETADIST(0.5,2,3,C2,1)`, `=BETA.DIST(1,2,3,TRUE,C2,1)`,
    // and `=BETADIST(C2,2,3)` are #NUM! (fx-fn-q21-3, fx-fn-c0k-4), and
    // `=BETA.DIST(0.5,2,3,TRUE,0,C1)`, `=BETADIST(0.5,2,3,0,C2)`, `=BETADIST(5,2,3,0,C2)`, and
    // `=BETA.DIST(0.5,2,3,FALSE,0,C2)` fall through to the non-normal width and are #DIV/0!
    // (fx-fn-c0k-3, fx-fn-q21-3, fx-fn-c0k-4).
    if value_order(x, lower).is_lt() || value_order(x, upper).is_gt() {
        return Err(WorksheetErrorCode::Num);
    }
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_sub};
    // Excel 16.0.20625 (dc-tvlcf) decides the CDF at an actual endpoint before
    // dividing by the interval width. The density still needs that divisor.
    if cumulative {
        if value_order(x, lower).is_eq() {
            return Ok(0.0);
        }
        if value_order(x, upper).is_eq() {
            return Ok(1.0);
        }
    } else if (x == 0.0 && alpha <= 1.0) || (x == 1.0 && beta <= 1.0) {
        // dc-9p5a6: this test is on the literal x, even inside a scaled interval.
        return Err(WorksheetErrorCode::Num);
    }
    let width = excel_x87_sub(upper, lower);
    // Both a subnormal and an overflowed stored divisor give #DIV/0!.
    // For an interior CDF the overflowing shape sum takes precedence.
    if !width.is_normal() {
        if cumulative && !excel_x87_add(alpha, beta).is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        return Err(WorksheetErrorCode::Div0);
    }
    // Excel 16.0.20625 (fc5, dc-o7sw8): the stored scaled coordinate flushes when subnormal, and the
    // cumulative and the density are then 0 (a bound's value).
    // The inverse's own search calls this on the unit interval, where its subnormal coordinates are
    // live (the PDF-overflow edge of dc-iuwct.50); the worksheet's call flushes there too (dc-exlvh).
    let z = excel_x87_div(excel_x87_sub(x, lower), width);
    let unit = lower == 0.0 && upper == 1.0;
    let z = if unit && !worksheet { z } else { flush_subnormal(z) };
    if cumulative {
        // Excel 16.0.20625 (dc-hq2ec): a stored shape sum that overflows gives
        // #NUM! when scaling sends an interior input to either endpoint.
        if (z == 0.0 || z == 1.0) && !excel_x87_add(alpha, beta).is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        // W109 lane-3 (2026-07-18, b30): Excel has NO integer-shape beta
        // fast path — bratio scores integer shapes at the same wall rate as
        // fractional (344/768 vs the binomial-sum shortcut's 254/768, and
        // the shortcut loses the disagreement rows 177:87). Route all
        // shapes through the identified BRATIO.
        let cdf = regularized_beta_checked(z, alpha, beta)?;
        return if cdf.is_finite() {
            Ok(cdf)
        } else {
            Err(WorksheetErrorCode::Num)
        };
    }
    if z > 0.0 && z < 1.0 {
        let pdf = crate::ported::discrete_dist::beta_density_checked(z, alpha, beta)?;
        // dc-e3wup: the worksheet stores the unit density before scaling.
        // A narrow interval cannot recover a subnormal lost at this store.
        let pdf = if worksheet { flush_subnormal(pdf) } else { pdf };
        let pdf = excel_x87_div(pdf, width);
        return if pdf.is_finite() {
            Ok(pdf)
        } else {
            Err(WorksheetErrorCode::Num)
        };
    }
    Ok(0.0)
}

/// Lower-tail starting approximations from Abramowitz and Stegun 26.4.17 and
/// 26.5.20: an interior start (the small-shape power proposal among them), or a start rounded to an
/// endpoint, which the iteration moves 1e-6 inside.
#[derive(Clone, Copy)]
enum BetaStart {
    Interior(f64),
    UpperEndpoint,
    Failed,
    LowerEndpoint,
}

fn beta_inverse_start(p: f64, a: f64, b: f64) -> Option<BetaStart> {
    use crate::ported::excel_numeric::{
        excel_exp, excel_log, excel_log1p_times, excel_pow_chain, excel_sqrt_staged, excel_x87_add,
        excel_x87_div, excel_x87_mul, excel_x87_sub,
    };
    let z = -crate::ported::normal_log_family::norm_s_inv_kernel(p).ok()?;
    if a > 1.0 && b > 1.0 {
        // A&S 26.5.20. Every operation is an x87 operation stored to binary64 (dc-j9k.791: read from
        // BETAINV at p next to DBL_MIN, where the start is the answer; 403 of 403 separating rows,
        // plain binary64 operations 399).
        let al = excel_x87_div(excel_x87_sub(excel_x87_mul(z, z), 3.0), 6.0);
        let ra = excel_x87_div(1.0, excel_x87_sub(excel_x87_mul(2.0, a), 1.0));
        let rb = excel_x87_div(1.0, excel_x87_sub(excel_x87_mul(2.0, b), 1.0));
        let h = excel_x87_div(2.0, excel_x87_add(ra, rb));
        let first = excel_x87_div(excel_x87_mul(z, excel_sqrt_staged(excel_x87_add(al, h))), h);
        let inner = excel_x87_sub(excel_x87_add(al, 5.0 / 6.0), excel_x87_div(2.0, excel_x87_mul(3.0, h)));
        let w = excel_x87_sub(first, excel_x87_mul(excel_x87_sub(rb, ra), inner));
        let denominator = excel_x87_add(a, excel_x87_mul(b, excel_exp(2.0 * w)));
        if denominator.is_infinite() {
            // When `a + b exp(2 w)` overflows (at tiny p) the start is the interior 0.5 (Excel
            // 16.0.20527 through Touchstone, dc-n4jwx: BETAINV(1.47e-297, 1.0065, 78.2) is
            // 6.575468422814728e-152, the iterate whose correction first falls to the 1e-150 tolerance on
            // the descent from 0.5). With a huge second shape the distribution at 0.5 is #NUM!, so those
            // rows stay #NUM! (fc8, dc-j9k.559: p = 1e-300, a = 40, b = 1e303). This is the only way
            // the start reaches zero: with a > 1 a finite denominator leaves a/denominator at least
            // a / DBL_MAX, which stores as a nonzero subnormal.
            return Some(BetaStart::Interior(0.5));
        }
        let x = excel_x87_div(a, denominator);
        // dc-2j4uy: the absorption test uses the same stored sum as the CDF.
        // Just below half an ulp of an odd a, PC64 can round the sum up to
        // the midpoint, then the binary64 store rounds it to the next even word.
        return if x == 1.0 && excel_x87_add(a, b) == a {
            Some(BetaStart::Failed)
        } else if x < f64::MIN_POSITIVE {
            // Excel 20625 (dc-j9k.797): a start that stores below the normal range reads as zero and the
            // loop starts at 1e-6 (BETAINV(0.386, 1.01, 4e307, lower) is lower + 1e-6 (1 - lower)).
            Some(BetaStart::LowerEndpoint)
        } else if x >= 1.0 {
            Some(BetaStart::UpperEndpoint)
        } else {
            (x > 0.0 && x < 1.0).then_some(BetaStart::Interior(x))
        };
    }
    let nine_b = excel_x87_mul(9.0, b);
    if nine_b.is_infinite() {
        // Excel 16.0.20625 (dc-6wdee, lane fbl2): once the stored `9 * b` overflows the start is the
        // interior 0.5. Bisected on b at p = 1e-100, 1e-5 and 0.3 with a = 1: the edge is
        // 0x7fbc71c71c71c71b / ...1c, the last b with a finite 9 b and the first without.
        return Some(BetaStart::Interior(0.5));
    }
    let correction = excel_x87_div(1.0, nine_b);
    let base = excel_x87_add(
        excel_x87_sub(1.0, correction),
        excel_x87_mul(z, excel_sqrt_staged(correction)),
    );
    let log_beta = || crate::ported::special_math_common::excel_ln_beta(a, b);
    // dc-980ck: Excel stores EXP(3 * LN(|base|)) before choosing the
    // starting approximation. For a negative base this can overflow
    // even when multiplying three factors would give a finite cube.
    let cube_magnitude = if base == 0.0 {
        0.0
    } else {
        excel_pow_chain(base.abs(), 3.0)
    };
    if base < 0.0 {
        if !cube_magnitude.is_finite() {
            return Some(BetaStart::Interior(0.5));
        }
        let t = excel_x87_div(
            excel_x87_add(
                excel_log1p_times(1.0, -p),
                excel_x87_add(excel_log(b), log_beta()),
            ),
            b,
        );
        let x = -crate::ported::excel_numeric::excel_expm1_spilled(t);
        return if !x.is_finite() {
            Some(BetaStart::Interior(0.5))
        } else if x == 1.0 {
            Some(BetaStart::UpperEndpoint)
        } else if x <= 0.0 {
            Some(BetaStart::LowerEndpoint)
        } else {
            (x > 0.0 && x < 1.0).then_some(BetaStart::Interior(x))
        };
    }
    let chi = excel_x87_mul(2.0 * b, cube_magnitude);
    let numerator = excel_x87_sub(excel_x87_add(4.0 * a, 2.0 * b), 2.0);
    // dc-krfl1: compare the stored operands before dividing. Even when
    // numerator is one word above chi, the PC64 quotient can store as 1.
    // Exact cancellation in base gives chi = 0, so a nonpositive
    // numerator still takes the lower power proposal, including 0/0.
    if numerator <= chi {
        let x = if b == 1.0 {
            excel_exp(excel_x87_div(excel_log(p), a))
        } else {
            excel_exp(excel_x87_div(
                excel_x87_add(excel_log(p), excel_x87_add(excel_log(a), log_beta())),
                a,
            ))
        };
        // A power start below the normal range stays the start, unflushed (dc-6wdee): BETAINV(0.006,
        // 0.15, b) answers 0 up to b = 0x7d72f8939aa27197 and is #NUM! from the next word, where the
        // density at the start overflows (dc-iuwct.50; at 1e300 it is #NUM!, Excel 20527). The
        // density's (b - 1) ln(1 - x) is zero at a subnormal start (dc-ymjf.2.38, excel_log1p_times).
        // The 0.5 of BETAINV(p, 1, 4e307, lower), dc-j9k.798, is the overflow of `9 * b` above.
        return Some(if x <= 0.0 {
            BetaStart::LowerEndpoint
        } else if x >= 1.0 {
            BetaStart::UpperEndpoint
        } else {
            BetaStart::Interior(x)
        });
    }
    if chi == 0.0 {
        // With no divisor for the upper proposal, start at the midpoint.
        return Some(BetaStart::Interior(0.5));
    }
    let ratio = excel_x87_div(numerator, chi);
    if ratio.is_nan() {
        return Some(BetaStart::Interior(0.5));
    }
    if !ratio.is_finite() {
        return Some(BetaStart::Failed);
    }
    let x = excel_x87_sub(1.0, excel_x87_div(2.0, excel_x87_add(ratio, 1.0)));
    if x == 1.0 {
        Some(BetaStart::UpperEndpoint)
    } else if x <= 0.0 {
        Some(BetaStart::LowerEndpoint)
    } else {
        (x > 0.0 && x < 1.0).then_some(BetaStart::Interior(x))
    }
}

/// The squared Newton correction the stopping test reads, and the route it took.
///
/// dc-vrs6u, Touchstone Excel 16.0.20625.20206: square the stored residual and density separately,
/// then divide (squaring the stored quotient instead changes 67 of 773 stopping decisions). When
/// either square is not a normal number the quotient can still be in range; then the difference
/// of the stored logs is doubled (663 separating Excel cases). The Newton update itself uses the
/// unsquared quotient.
struct CorrectionSquare {
    value: f64,
    /// Whether the two squares were normal, so the quotient of squares was taken.
    in_squares: bool,
}

fn beta_correction_squared(residual: f64, density: f64) -> CorrectionSquare {
    use crate::ported::excel_numeric::{excel_exp, excel_log, excel_x87_div, excel_x87_mul, excel_x87_sub};

    let numerator = excel_x87_mul(residual, residual);
    let denominator = excel_x87_mul(density, density);
    if numerator.is_normal() && denominator.is_normal() {
        return CorrectionSquare {
            value: excel_x87_div(numerator, denominator),
            in_squares: true,
        };
    }
    let log_step = excel_x87_sub(excel_log(residual.abs()), excel_log(density.abs()));
    CorrectionSquare {
        value: excel_exp(2.0 * log_step),
        in_squares: false,
    }
}

/// AS 109 damped Newton corrections on the lower beta coordinate. On sign
/// changes `step_limit` clamps subsequent steps; a correction that is too long or leaves the unit
/// interval is divided by three and tried again. The search returns the iterate with strictly
/// smallest `|I_x(a,b) - p|`.
///
/// Two rules end the thirding (Excel 16.0.20625.20142 through Touchstone, dc-j9k.676, lane fbl2,
/// 1,998 of 1,998 fresh BETAINV rows at second shapes of 1 to 4 times `DBL_MIN`):
/// - the scaled residual `factor * (cdf - p)` is stored and flushes to zero below `DBL_MIN`; a zero
///   scaled residual ends the search with the best iterate. With `b = DBL_MIN` the density at 0.5
///   is `b * 2^(2 - a)`, so the first step is admitted only for `factor * p / b` in
///   `[1, 2^(1 - a))` and the start 0.5 is the answer otherwise;
/// - every trial of a correction, admitted or not, counts against one budget of 700 for the whole
///   search; the 700th is #NUM! unless the best residual is within 1e-12 of `p`. A step into the
///   cdf's cliff above x = 0.7 (cdf 1e-33 where the root needs 1e-260) costs 579 thirdings on the
///   way back, which is what turns such rows into #NUM!.
fn beta_newton_lower(p: f64, a: f64, b: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::{excel_pow_chain, excel_x87_div, excel_x87_mul, excel_x87_sub};
    const MAX_TRIALS: usize = 700;
    const STEP_LIMIT: usize = 500;
    const STEP_TOLERANCE: f64 = 1e-12;
    // A search out of steps answers when its residual is within 1e-12 of p. The test divides by p, so a
    // subnormal p is #DIV/0! there (Excel 16.0.20625.20232, dc-51lkt: F.INV(p, 1, 1e9) is #DIV/0! at every
    // subnormal p and #NUM! from DBL_MIN; F.INV(2^-1074, 2, 100) is #DIV/0!).
    let out_of_steps = |x: f64, residual: f64| {
        if p.is_subnormal() {
            Err(WorksheetErrorCode::Div0)
        } else if excel_x87_div(residual, p) <= STEP_TOLERANCE {
            Ok(x)
        } else {
            Err(WorksheetErrorCode::Num)
        }
    };
    // dc-j9k.558-561, dc-vrs6u. The searched shape must have a finite
    // square and a finite 10/a². Both stores round through x87.
    let square = excel_x87_mul(a, a);
    let shape_term = excel_x87_div(10.0, square);
    if !square.is_finite() || !shape_term.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    // AS 109 bounds the squared correction. Use the distribution power
    // chain for both powers, including 10^(-300) at the exponent floor.
    // A literal 1e-300 has different bits (dc-vrs6u).
    let exponent = excel_x87_sub(excel_x87_sub(-26.0, shape_term), 2.0 * excel_pow_chain(p, -0.2));
    let tolerance_squared = excel_pow_chain(10.0, exponent.larger(-300.0)).smaller(f64::EPSILON * f64::EPSILON);

    let mut iters = 0usize;
    // A start that cannot be formed (NaN) is #NUM!, as the distribution at it would be.
    let mut x = match beta_inverse_start(p, a, b) {
        None | Some(BetaStart::Failed) => return Err(WorksheetErrorCode::Num),
        Some(BetaStart::Interior(x)) => x,
        Some(BetaStart::LowerEndpoint) => 1e-6,
        Some(BetaStart::UpperEndpoint) => 1.0 - 1e-6,
    };
    let mut last_correction = 0.0;
    let mut last_adjustment: f64 = 1.0;
    let mut step_limit = f64::INFINITY;
    let mut best_x = x;
    let mut best_err = f64::INFINITY;
    let mut trials = 0;
    loop {
        let (Ok(cdf), Ok(density)) = (
            beta_dist_kernel(x, a, b, true, 0.0, 1.0),
            beta_dist_kernel(x, a, b, false, 0.0, 1.0),
        ) else {
            return Err(WorksheetErrorCode::Num);
        };
        // Read the CDF through the same store as BETA.DIST: its unit second
        // shape can publish a subnormal, and the other shapes flush it.
        let cdf = if b == 1.0 { cdf } else { flush_subnormal(cdf) };
        // Touchstone (dc-ufazo): Excel also treats a subnormal residual as zero.
        let df = flush_subnormal(excel_x87_sub(cdf, p));
        let err_df = df.abs();
        if err_df < best_err {
            best_err = err_df;
            best_x = x;
        }
        // Excel 16.0.20625 (dc-j9k.678): at most 500 completed steps, then the residual of the iterate
        // reached decides (BETAINV(1e-228, 30.9, 1e-10) answers, 1e-229 is #NUM!; on 700 fresh crawl
        // rows 0 differ in answer-or-#NUM!, against 2 with the 700-trial cap alone).
        if iters >= STEP_LIMIT {
            return out_of_steps(best_x, best_err);
        }
        if err_df == 0.0 {
            return Ok(best_x);
        }
        let correction = excel_x87_div(df, density);
        let square = beta_correction_squared(df, density);
        if !correction.is_finite() || square.value <= tolerance_squared {
            return Ok(best_x);
        }
        // Test the residual against the previous Newton correction before dividing
        // this residual by the density. Their stored product can flush to zero even
        // when successive corrections have the same sign. This also tightens the
        // step limit on a flat CDF (dc-n4jwx, Excel 16.0.20625.20206).
        if last_correction != 0.0 {
            let sign = flush_subnormal(excel_x87_mul(df, last_correction));
            // The bound tightens to the last adjustment at a sign change (a flushed product
            // counts as one) and when the product of successive full corrections overflows. On
            // that overflow, a correction the stopping test squared directly bounds the next
            // steps by a third of the last adjustment; one it squared through logs, by the
            // adjustment itself (dc-6uic0, Touchstone Excel 16.0.20625.20206; sweep280 dist r10:
            // 641 of 641 ast1 run 30 answers, BTHIRD 100 of 100, BOVER 48 of 48). Ordinary sign
            // changes take no third (BTHIRD), and the third taken on either route misses rows
            // pinned at density squared = DBL_MIN. On an overflow |correction| > 1, so the
            // residual's square is normal whenever the density's is: the route is the density's.
            let overflow = sign > 0.0 && excel_x87_mul(correction, last_correction).is_infinite();
            if sign <= 0.0 || overflow {
                step_limit = last_adjustment.abs().larger(1e-300);
                if overflow && square.in_squares {
                    step_limit = excel_x87_div(step_limit, 3.0);
                }
                // AS 109 tests both the full correction and the bound on the next step.
                if excel_x87_mul(step_limit, step_limit) <= tolerance_squared {
                    return Ok(best_x);
                }
            }
        }
        last_correction = correction;
        let mut factor = 1.0;
        loop {
            trials += 1;
            if trials >= MAX_TRIALS {
                return out_of_steps(best_x, best_err);
            }
            let scaled = flush_subnormal(excel_x87_mul(factor, df));
            if scaled == 0.0 {
                return Ok(best_x);
            }
            last_adjustment = excel_x87_div(scaled, density);
            let next = excel_x87_sub(x, last_adjustment);
            if last_adjustment.abs() < step_limit && next > 0.0 && next < 1.0 {
                if next == x {
                    // dc-hkoks: even a damped step ends the search when it
                    // rounds back to x. The CDF can jump by more than p in
                    // one ulp of x. The residual test belongs to the step
                    // and trial limits above.
                    return Ok(best_x);
                }
                x = next;
                iters += 1;
                break;
            }
            factor = excel_x87_div(factor, 3.0);
        }
    }
}

pub(crate) fn beta_inv_kernel(
    probability: f64,
    alpha: f64,
    beta: f64,
    lower: f64,
    upper: f64,
) -> Result<f64, WorksheetErrorCode> {
    validate_beta_shape(alpha, beta, lower, upper)?;
    // Computed probabilities enter the worksheet inverse from 2^-1026 (dc-0nrwp).
    if crate::catalogue::excel_hi16_zero(probability) {
        return Err(WorksheetErrorCode::Num);
    }
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul, excel_x87_sub};
    // The search's #DIV/0! is #NUM! here: BETAINV(2^-1026, 0.5, 5E+8) where F.INV(2^-1026, 1, 1E+9),
    // the same search, is #DIV/0! (Excel 16.0.20625.20232, dc-51lkt).
    let z = beta_inv_unit_root(probability, alpha, beta).map_err(|error| match error {
        WorksheetErrorCode::Div0 => WorksheetErrorCode::Num,
        other => other,
    })?;
    // Only the stored product flushes. A subnormal root can scale up to a
    // normal offset, and cancellation in the final sum can leave a subnormal
    // answer of either sign (dc-tvlcf, Touchstone Excel 16.0.20625).
    let offset = flush_subnormal(excel_x87_mul(z, excel_x87_sub(upper, lower)));
    Ok(excel_x87_add(lower, offset))
}

/// The beta quantile on the unit interval as Excel holds it before the bounds are applied.
///
/// Excel 16.0.20625 (dc-6wdee, lane fbl2): a root below the normal range is kept as the stored
/// subnormal until the bounds are applied. BETA.INV(1e-298, 1, 1e10, 0, 2^100) is
/// `1e-308 * 2^100` and with the upper bound 1 it is 0; at a root of 1e-320 the scaled answer carries
/// the subnormal's own rounding (2,024 units of 2^-1074). F.INV reads the same unflushed root.
pub(crate) fn beta_inv_unit_root(probability: f64, alpha: f64, beta: f64) -> Result<f64, WorksheetErrorCode> {
    if !probability.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    // Both beta inverse names reject the support endpoints (Excel 20527).
    if probability <= 0.0 || probability >= 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    // Upper probabilities search the reflected beta coordinate. Fresh paired
    // controls identify this staging, including the tiny-shape root floor.
    let (probability, alpha, beta, reflected) = if probability > 0.5 {
        (1.0 - probability, beta, alpha, true)
    } else {
        (probability, alpha, beta, false)
    };
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_sub};
    let z = beta_newton_lower(probability, alpha, beta)?;
    Ok(if reflected {
        excel_x87_add(0.5, excel_x87_sub(0.5, z))
    } else {
        z
    })
}

pub(crate) fn flush_subnormal(value: f64) -> f64 {
    if value.is_subnormal() { 0.0 } else { value }
}

/// Goldstein (1973, ACM Algorithm 451) unit-scale starting approximation `A` coefficients.
const GOLDSTEIN_A: [f64; 7] = [
    1.0000886,
    0.4713941,
    0.0001348028,
    -0.008553069,
    0.003125580,
    -0.0008426812,
    0.00009780499,
];

/// Goldstein's unit-scale cubic scaling `a * ((c * c) * c)`, each product stored from x87.
fn goldstein_cube(a: f64, c: f64) -> f64 {
    use crate::ported::excel_numeric::excel_x87_mul;
    excel_x87_mul(a, excel_x87_mul(excel_x87_mul(c, c), c))
}

/// Whether Excel's gamma-inverse solver accepts unit-scale start `x` into its chi-square-scaled
/// setup `1.1 * (2 * x)` without overflowing binary64 (bisected to the ulp at
/// `DBL_MAX / (2.2 * A0^3)`: `0x7fdd_154b_28e7_6972` #DIV/0! vs `0x7fdd_154b_28e7_6973` #NUM!,
/// dc-j9k.155).
fn gamma_start_fits_solver_bound(x: f64) -> bool {
    crate::ported::excel_numeric::excel_x87_mul(1.1, 2.0 * x).is_finite()
}

/// Full 7-term Goldstein (1973, ACM Algorithm 451) unit-scale starting approximation
/// `a * ((c * c) * c)` for `a > 1.0`, with `f = 1 / (2*a)`, `u = z * sqrt(f)`, and
/// stored Horner `c = sum_{k=0..6} (A[k] + f * (B[k] + f * C[k])) * u^k`.
pub(super) fn goldstein_initial_unit(z: f64, a: f64) -> Option<f64> {
    use crate::ported::excel_numeric::{
        excel_sqrt_staged, excel_x87_add, excel_x87_div, excel_x87_mul,
    };
    const B: [f64; 7] = [
        -0.2237368,
        0.02607083,
        0.01128186,
        -0.01153761,
        0.005169654,
        0.002530010,
        -0.001450117,
    ];
    const C: [f64; 7] = [
        -0.01513904,
        -0.008986007,
        0.02277679,
        -0.01323293,
        -0.006950356,
        0.001060438,
        0.001565326,
    ];
    let n = excel_x87_mul(2.0, a);
    let f = excel_x87_div(1.0, n);
    let f1 = excel_sqrt_staged(f);
    let u = excel_x87_mul(z, f1);
    let mut c = excel_x87_add(
        GOLDSTEIN_A[6],
        excel_x87_mul(f, excel_x87_add(B[6], excel_x87_mul(C[6], f))),
    );
    for k in (0..6).rev() {
        let ck = excel_x87_add(
            GOLDSTEIN_A[k],
            excel_x87_mul(f, excel_x87_add(B[k], excel_x87_mul(C[k], f))),
        );
        c = excel_x87_add(excel_x87_mul(c, u), ck);
    }
    if !(c > 0.0) {
        return None;
    }
    Some(goldstein_cube(a, c))
}

/// The solver's start at a shape so large that Goldstein's `u` vanishes: `shape * A[0]^3`, the
/// cube stored (Excel 20527; GAMMA.INV(0.5,2^998,1) and CHIINV(0.5,2^999) are this start).
fn large_shape_start(shape: f64) -> f64 {
    goldstein_cube(shape, GOLDSTEIN_A[0])
}

/// The gamma inverse at a huge shape fails before it solves, whatever the probability: when
/// 1.1 times the chi-square start `2 * shape * A0^3` overflows it is #NUM!, and when the
/// density's `2 pi shape` overflows it is #DIV/0!, or #NUM! if the start at the caller's scale
/// overflows (Excel 16.0.20625: GAMMA.INV bisected to the ulp at DBL_MAX / (2.2 A0^3) and
/// DBL_MAX / (2 pi), dc-j9k.155; sweep280: alpha 3e307 to 8e307 with beta across
/// DBL_MAX / (alpha A0^3) .. DBL_MAX / alpha and p 0.01 to 1, 100 of 100; 2026-12-17: GAMMA.INV(0.5,6E+307,2.99) and
/// GAMMA.INV(1,6E+307,2.85) are #DIV/0!, at scale 3 #NUM!; CHIINV, scale 2: CHIINV(0.5,5.8E+307)
/// is #DIV/0!, at 5.7E+307 the start).
///
/// The #DIV/0! is the solver's first density at its start, here the same `poisson_mass_checked`
/// the gamma density calls: it forms `2 pi x` at the shape and fails there (from the bisected word
/// 0x7fc45f306dc9c883; the solver run without this check gives #DIV/0! from the same word, sweep280
/// dist r10). Below the 1.1 band nothing else in that mass can fail at the start: its ratio is
/// 1 / A0^3 and its sum `x + A0^3 x` stays finite. Excel forms the density before it refuses p = 1
/// (GAMMA.INV(1,6E+307,2.85) is #DIV/0!) and after the start at the caller's scale (#NUM! at scale
/// 3), all p-independently, so this set-up stands at entry. The 1.1 x 2 x start #NUM! has no other
/// place in our solver. Below 2.86E+307 the set-up has nothing to refuse: a start past DBL_MAX at the
/// caller's scale is there a quantile past it, #NUM! by the last product (GAMMA.INV(0.5,1E+9,1E+300),
/// GAMMAINV(0.5,5E+9,1E+300)), GAMMAINV(1,100,1E+307) is p = 1's #NUM!, and CHISQ.INV.RT(0.5,5.7E+307) is
/// the start (Excel 16.0.20625.20232, dc-51lkt).
pub(crate) fn huge_shape_inverse_error(shape: f64, scale: f64) -> Option<WorksheetErrorCode> {
    use crate::ported::excel_numeric::excel_x87_mul;
    let start = large_shape_start(shape);
    if !gamma_start_fits_solver_bound(start) {
        return Some(WorksheetErrorCode::Num);
    }
    let density = crate::ported::discrete_dist::poisson_mass_checked(shape, start).err()?;
    Some(if excel_x87_mul(scale, start).is_finite() {
        density
    } else {
        WorksheetErrorCode::Num
    })
}

fn validate_gamma_shape(alpha: f64, beta: f64) -> Result<(), WorksheetErrorCode> {
    if !alpha.is_finite() || !beta.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    if alpha <= 0.0 || beta <= 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(())
}

pub fn gamma_dist_kernel(
    x: f64,
    alpha: f64,
    beta: f64,
    cumulative: bool,
) -> Result<f64, WorksheetErrorCode> {
    validate_gamma_shape(alpha, beta)?;
    if alpha < EXCEL_SUBNORMAL_SHAPE_MIN || beta < EXCEL_SUBNORMAL_SHAPE_MIN {
        return Err(WorksheetErrorCode::Num);
    }
    if !x.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    if x < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    // A positive subnormal x, even below 2^-1026, is zero to the density's division alpha / x
    // (NUM.SUBNORMAL.DIVISOR; Excel 16.0.20625.20174, dc-0nrwp: shapes 0.5 to 30, scales 2 and 1e-10).
    if !cumulative && x.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    if cumulative {
        // From 2^-1026 a subnormal scale `beta` flushes to 0.0 in the division `x / beta`,
        // returning #DIV/0! at `x = 0` too (NUM.SUBNORMAL.DIVISOR, as in WEIBULL.DIST;
        // B11-arrays `=GAMMA.DIST(0,1,2^-1024,TRUE)` is #DIV/0!, and Excel 16.0.20625.20108
        // dc-ymjf.2.156 bisected DBL_MIN -> DBL_MIN - 1ulp at x = 0.5, alpha = 0.25).
        if beta.is_subnormal() {
            return Err(WorksheetErrorCode::Div0);
        }
        // Excel 16.0.20527.20196 (dc-ymjf.2.141, frozen Touchstone controls SHA-256 50fe12bf):
        // subnormal `y = x / beta` flushes to `0.0` across all shapes.
        // The cumulative body takes the quotient rounded at PC64, then stored to binary64.
        let y = flush_subnormal(crate::ported::excel_numeric::excel_x87_div(x, beta));
        // Excel 16.0.20625 (dc-j9k.686/687): an overflowing `x / beta` is #NUM! for every shape.
        if !y.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        // Inverse-problem identity, live Excel 16.0 b20228:
        // GAMMA.DIST(x,0.5,beta,TRUE) == ERF.PRECISE(SQRT(x/beta))
        // for beta in {1,2,4} on 68/68 (and beta=2 on the earlier 154/154
        // bank). Staging is divide-then-sqrt, matching the df=1 chi route
        // when beta=2. Other shapes are not claimed.
        if alpha == 0.5 {
            // The root is the worksheet's SQRT: x87, rounded to 64 bits, then stored (48 of 48
            // separating rows, Excel 16.0.20625).
            let root = crate::ported::excel_numeric::excel_sqrt_staged(y);
            return crate::ported::special_dist_family::erf_precise_kernel(root)
                .map(flush_subnormal);
        }
        // Inverse-problem identity, live Excel 16.0 b20228:
        // GAMMA.DIST(x,1,beta,TRUE) == EXPON.DIST(x/beta,1,TRUE)
        // (85/85 on dyadic scales; 11/11 on beta=3 and beta=5).
        // EXPON.DIST(x,1/beta,TRUE) misses by 1 ULP when 1/beta is inexact.
        // PDF identity is false (33/85).
        if alpha == 1.0 {
            return crate::ported::discrete_dist::expon_dist_kernel(y, 1.0, true);
        }
        // W109 lane-3 (2026-07-18): the pre-W109 integer-shape fast path
        // (1 − e^{-x}·Σ x^k/k!) is an OxFunc-side shortcut Excel does NOT
        // take — on the b26 integer-a corpora it scored 8.1% with ±4,400-ULP
        // catastrophics vs 39.4% (worst −10) through the identified GRATIO
        // path. All other shapes route through gratio_checked.
        if y == 0.0 {
            return Ok(0.0);
        }
        let cdf = gratio_checked(alpha, y)?.0;
        if !cdf.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        // Excel 16.0.20527.20196 (dc-ymjf.2.141): wide-shape cumulative controls
        // (0.25..15000, including Temme) flush subnormal CDFs to 0.0 across all shapes.
        return Ok(flush_subnormal(cdf));
    }
    // Gamma(1) = 1 exactly; Lanczos leaves a small nonzero log at this point.
    if x > 0.0 {
        // Excel 16.0.20625.20108 (dc-ymjf.2.156, 1-ULP bisected at DBL_MIN -> DBL_MIN - 1ulp):
        // PDF with subnormal scale `beta` returns #NUM!.
        if beta.is_subnormal() {
            return Err(WorksheetErrorCode::Num);
        }
        // The density is the Poisson mass at `alpha` of mean `x/beta`, stored, times the stored
        // `alpha/x`: R30's scaled public calls read the ratio, and with this mass every one of
        // the 750 unit-shape rows of the bank agrees, where `exp(-x/beta)/beta` does not.
        // Excel 16.0.20527.20196 (dc-ymjf.2.141): subnormal `y = x/beta` flushes to 0.0 (the mass at
        // mean 0 is #NUM!), subnormal `poisson_mass` flushes to 0.0 before scaling, and subnormal
        // final `pdf` flushes to 0.0.
        use crate::ported::excel_numeric::{excel_x87_div, excel_x87_mul};
        // Excel 20625 reports #NUM! for overflow of alpha/x before the mass's #DIV/0!
        // normalizer error (dc-j9k.459).
        let scale = excel_x87_div(alpha, x);
        if !scale.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        let y = flush_subnormal(excel_x87_div(x, beta));
        if !y.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        let r = crate::ported::discrete_dist::poisson_mass_checked(alpha, y)?;
        let pdf = excel_x87_mul(r, scale);
        return if pdf.is_finite() {
            Ok(flush_subnormal(pdf))
        } else {
            Err(WorksheetErrorCode::Num)
        };
    }
    // x == 0: the density is 0 above shape 1 and #NUM! at or below it, whatever the scale
    // (Excel 16.0.20625, lane fxd1 2026-12-11: 190 of 190 shapes 1e-300 .. DBL_MAX by scales
    // DBL_MIN .. DBL_MAX). A log form gave NaN where `alpha * ln(beta)` overflows. Above shape 1 a
    // subnormal scale from 2^-1026 is a zero divisor, #DIV/0! (Excel 16.0.20625.20232, dc-51lkt: 88
    // of 88, 11 shapes 2^-1074 .. 1000 by 8 scales 2^-1074 .. 1).
    if alpha <= 1.0 {
        Err(WorksheetErrorCode::Num)
    } else if beta.is_subnormal() {
        Err(WorksheetErrorCode::Div0)
    } else {
        Ok(0.0)
    }
}

/// Excel's iterative unit-scale gamma inverse solver (cb6, dc-j9k.60; Goldstein 451 start dc-j9k.63):
/// - AS 91 `-1.24 * ln(p)` power seed `exp(((ln(p) + gammaln(a)) + ln(a)) / a)` (dc-iuwct.58),
///   Goldstein (1973) Algorithm 451 full 7-term start for `a > 1.0`, and Wilson-Hilferty start
///   for `a < 1.0` (with `z = -NORM.S.INV(q)` for right-tail chi-square callers so tiny `q`
///   survives without `1 - q` cancellation);
/// - complement residual switch strictly above `0.9999` (`0x3fefff2e48e8a71e`);
/// - `a < 1.0` Wilson-Hilferty cube `a * exp(3 * ln(c))` (dc-j9k.64, 57/60 vs 1/60 on frozen
///   live Excel 16.0.20527 holdouts);
/// - unfactored Halley step `2*df / (2*pdf - df*((a-1)/x - 1))` with no step limit or damping
///   (dc-j9k.157), `105`-step cap returning `best_x` iff `best_err <= 1e-12 * target` else `#NUM!` (dc-iuwct.58),
///   `|next - x| <= f64::EPSILON * x` relative-step stop returning `best_x` without evaluating
///   `next`, and strict-minimum residual `best_x` publication.
pub(super) fn gamma_halley_unit(
    prob: f64,
    a: f64,
    is_upper_q: bool,
) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::{
        excel_exp, excel_log, excel_sqrt_staged, excel_x87_add, excel_x87_div, excel_x87_mul,
        excel_x87_sub, gammaln_excel,
    };
    const MAX_TRIALS: usize = 105;

    // The start reads the lower-tail probability: the right-tail chi-square callers fold theirs
    // as 0.5 + (0.5 - q) and take z = -NORM.S.INV(q), so a tiny q survives without 1 - q.
    let (lower_prob, z_of) = if is_upper_q {
        (excel_x87_add(0.5, excel_x87_sub(0.5, prob)), -1.0)
    } else {
        (prob, 1.0)
    };
    let normal_quantile = || -> Result<f64, WorksheetErrorCode> {
        Ok(z_of * crate::ported::normal_log_family::norm_s_inv_kernel(prob)?)
    };
    let mut x = if 2.0 * a < excel_x87_mul(-1.24, excel_log(lower_prob)) {
        // AS 91's power estimate `exp(((ln(p) + gammaln(a)) + ln(a)) / a)`, in that addition order
        // (live Excel on a ~ exp(-8), dc-iuwct.58). A logarithm that overflows in the division by
        // the shape is #NUM! (Excel 20527, dc-j9k.284); an estimate that rounds to zero is the
        // answer 0, and a subnormal one fails with #DIV/0! before the scale is applied (Excel
        // 20527: 56 controls).
        let log_seed = excel_x87_div(
            excel_x87_add(excel_x87_add(excel_log(lower_prob), gammaln_excel(a)), excel_log(a)),
            a,
        );
        if !log_seed.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        let seed = excel_exp(log_seed);
        if seed == 0.0 {
            return Ok(0.0);
        }
        if seed.is_subnormal() {
            return Err(WorksheetErrorCode::Div0);
        }
        seed
    } else if a > 1.0 {
        goldstein_initial_unit(normal_quantile()?, a).ok_or(WorksheetErrorCode::Num)?
    } else {
        // Wilson-Hilferty's cube `a * exp(3 ln c)` (dc-j9k.64).
        let v = excel_x87_div(1.0, excel_x87_mul(9.0, a));
        let c = excel_x87_add(
            excel_x87_sub(1.0, v),
            excel_x87_mul(normal_quantile()?, excel_sqrt_staged(v)),
        );
        if !(c > 0.0) {
            return Err(WorksheetErrorCode::Num);
        }
        excel_x87_mul(a, excel_exp(excel_x87_mul(3.0, excel_log(c))))
    };

    if x == 0.0 {
        return Ok(0.0);
    }
    if !(x > 0.0 && x.is_finite()) {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel's gamma-inverse solver checks `1.1 * (2 * x)` before its first density evaluation.
    // Below that band a huge shape's first density call fails in `poisson_mass_checked` on
    // `2 * pi * a` (#DIV/0! from 0x7fc4_5f30_6dc9_c883) or underflows to 0 and publishes `x`.
    if !gamma_start_fits_solver_bound(x) {
        return Err(WorksheetErrorCode::Num);
    }

    // Complement residual switch strictly above 0.9999 (0x3fefff2e48e8a71e).
    let comp_prob = excel_x87_add(0.5, excel_x87_sub(0.5, prob));
    let switch_comp = prob > 0.9999;
    let target = if switch_comp { comp_prob } else { prob };
    let eval_df = |x_val: f64| -> Result<f64, WorksheetErrorCode> {
        if !is_upper_q && !switch_comp {
            let cdf = gamma_dist_kernel(x_val, a, 1.0, true)?;
            Ok(excel_x87_sub(cdf, prob))
        } else {
            let (p_val, q_val) = gratio_checked(a, x_val)?;
            // gratio_checked reports its domain errors itself; the NSWC sentinel (2, 2) of `gratio`
            // never reaches here.
            if !p_val.is_finite() {
                return Err(WorksheetErrorCode::Num);
            }
            if !is_upper_q {
                Ok(excel_x87_sub(comp_prob, flush_subnormal(q_val)))
            } else if !switch_comp {
                Ok(excel_x87_sub(prob, flush_subnormal(q_val)))
            } else {
                Ok(excel_x87_sub(flush_subnormal(p_val), comp_prob))
            }
        }
    };

    let mut best_x = x;
    let mut best_err = f64::INFINITY;
    let mut trials = 0usize;

    loop {
        let df = eval_df(x)?;
        let err_df = df.abs();
        let improved = err_df < best_err;
        if improved {
            best_err = err_df;
            best_x = x;
        }
        if err_df == 0.0 {
            return Ok(best_x);
        }
        // After the cap the best x is published if its residual is within 1e-12 of the target
        // (dc-iuwct.58); otherwise the pending step is still taken and tested (below).
        let exhausted = trials >= MAX_TRIALS;
        if exhausted && best_err <= excel_x87_mul(1e-12, target) {
            return Ok(best_x);
        }

        let pdf = gamma_dist_kernel(x, a, 1.0, false)?;
        if pdf == 0.0 {
            // At zero density Excel publishes the iterate just reached,
            // including after a step into the underflow region (dc-j9k.71).
            return Ok(x);
        }

        let log_slope = excel_x87_sub(excel_x87_div(excel_x87_sub(a, 1.0), x), 1.0);
        // The curvature product stores separately and flushes below the
        // normal range (Excel 16.0.20625.20142, dc-j9k.71).
        let curvature = flush_subnormal(excel_x87_mul(df, log_slope));
        let denom = excel_x87_sub(2.0 * pdf, curvature);
        // Halley's numerator 2 df is stored, and below the normal range it reads as zero, so the
        // step is zero and the search ends: a tiny probability stops once |Q - p| is below 2^-1023
        // (Excel 16.0.20625, fc5, dc-j9k.671; fc7, dc-v8jcp: 500 fresh GAMMA.INV rows with p in
        // 1e-308..1e-299, 482 of 482 answers at that edge, 456 with DBL_MIN; the plateau runs
        // from 1.1e-308 to 1.15e-308; sweep280 dist r9 GHALF9).
        let numerator = crate::ported::real_policy::excel_underflow_to_zero(2.0 * df);
        let corr = if denom == 0.0 || !denom.is_finite() {
            excel_x87_div(df, pdf)
        } else {
            excel_x87_div(numerator, denom)
        };
        // Excel 16.0.20625.20142 (dc-j9k.71) stops when the stored Halley
        // correction is subnormal, including when the initial seed is normal.
        if !corr.is_finite() || corr.is_subnormal() {
            return Ok(best_x);
        }

        // Excel 16.0.20625 (dc-j9k.157): plain Halley steps. A sign-change step limit with thirding
        // damping (AS 109) stopped 82 of 1,500 rows at 0.3 <= alpha <= 1 short of Excel's answer by
        // 1..25 ulp; with no limit 8,000 of 8,000 fresh rows match (448 differed before).
        let next = excel_x87_sub(x, corr);
        // A step that lands exactly on zero goes on to the next step's division by x, #DIV/0!
        // (lane fzb1's dc-jhv2l, Excel 16.0.20625.20174: GAMMAINV(1 - 2^-53, 6.98e-251, 360), whose
        // first step from the seed 1 is exactly 1); below zero stays #NUM!.
        if next == 0.0 {
            return Err(WorksheetErrorCode::Div0);
        }
        if !(next > 0.0 && next.is_finite()) {
            return Err(WorksheetErrorCode::Num);
        }
        // The stop is the stored difference of the stored next iterate and x, within one relative
        // epsilon of x; after the cap too (Excel 20527, dc-j9k.307: CHIINV at 5e9 shape, p = 0.1;
        // lane fzb1's dc-jhv2l, Excel 16.0.20625.20174: CHIINV(0.0824, 1e10 + 5) publishes where
        // df / pdf is 1.03 eps x but the stored step is one ulp of x).
        if excel_x87_sub(next, x).abs() <= f64::EPSILON * x {
            return Ok(best_x);
        }
        if exhausted {
            return Err(WorksheetErrorCode::Num);
        }
        trials += 1;
        x = next;
    }
}

pub fn gamma_inv_kernel(
    probability: f64,
    alpha: f64,
    beta: f64,
) -> Result<f64, WorksheetErrorCode> {
    validate_gamma_shape(alpha, beta)?;
    if !probability.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    // Excel: p==0 returns the support lower bound (0); p==1 -> #NUM! (+inf);
    // p<0 or p>1 -> #NUM!. Verified vs live Excel 16.0 build 20026:
    // GAMMA.INV(0,3,2)=0, GAMMA.INV(1,3,2)=#NUM! (BUG-FUNC-039 / oxf-99zz).
    if probability < 0.0 || probability > 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    if probability == 0.0 {
        return Ok(0.0);
    }
    if let Some(error) = huge_shape_inverse_error(alpha, beta) {
        return Err(error);
    }
    // p = 1 is #NUM! (Excel 16.0.20625, dc-j9k.529).
    if probability == 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel 16.0.20625.20108 (dc-ymjf.2.156, 1-ULP bisected at DBL_MIN -> DBL_MIN - 1ulp,
    // verified down to 2^-1074): subnormal `alpha` hits `#DIV/0!` on `/ alpha` in the
    // AS 91 power seed before any `2^-1026` domain check.
    if alpha.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    use crate::ported::excel_numeric::excel_x87_mul;
    let unit = if alpha == 0.5 {
        crate::ported::normal_log_family::gamma_inv_half_unit(probability)
    } else if alpha == 1.0 {
        // Exponential inverse: -LN(1 - p) as the distributions' log1p forms it (its own switch at
        // |p| = 0.375 to the logarithm of the stored 1 - p), before the final stored scale. Fresh
        // Excel20527: 698/698 after final subnormal publication is flushed, plus 48 scaling controls.
        crate::ported::excel_numeric::excel_log1p_times(-1.0, -probability)
    } else {
        flush_subnormal(gamma_halley_unit(probability, alpha, false)?)
    };
    let result = excel_x87_mul(beta, unit);
    if result.is_finite() {
        Ok(flush_subnormal(result))
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The huge-shape errors begin where Excel's bisection put them (dc-j9k.155): #DIV/0! from
    /// DBL_MAX / (2 pi), 0x7fc45f306dc9c883, and #NUM! from DBL_MAX / (2.2 A0^3), 0x7fdd154b28e76973.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn huge_shape_inverse_errors_begin_at_the_bisected_shapes() {
        let b = f64::from_bits;
        assert_eq!(large_shape_start(1.0).to_bits(), 0x3ff0_0116_bc77_4cb6);
        assert_eq!(huge_shape_inverse_error(b(0x7fc4_5f30_6dc9_c882), 1.0), None);
        assert_eq!(huge_shape_inverse_error(b(0x7fc4_5f30_6dc9_c883), 1.0), Some(WorksheetErrorCode::Div0));
        assert_eq!(huge_shape_inverse_error(b(0x7fdd_154b_28e7_6972), 1.0), Some(WorksheetErrorCode::Div0));
        assert_eq!(huge_shape_inverse_error(b(0x7fdd_154b_28e7_6973), 1.0), Some(WorksheetErrorCode::Num));
        // Excel 16.0.20625 (sweep280 2026-12-17): GAMMA.INV(0.5,6E+307,2.99) is #DIV/0!, at 3 #NUM!.
        assert_eq!(huge_shape_inverse_error(6e307, 2.99), Some(WorksheetErrorCode::Div0));
        assert_eq!(huge_shape_inverse_error(6e307, 3.0), Some(WorksheetErrorCode::Num));
        // Ordinary and subnormal shapes pass the set-up: the density at the start is a number there
        // (the subnormal shape's #DIV/0! is the power seed's, after the set-up).
        assert_eq!(huge_shape_inverse_error(3.0, 1e300), None);
        assert_eq!(huge_shape_inverse_error(b(1), 1.0), None);
        assert_eq!(huge_shape_inverse_error(1e10, 1.0), None);
    }

    /// Excel 16.0.20625.20174 (Touchstone, pt9a 2026-12-08, dc-hq2ec): the unit-shape cumulative arms
    /// store `a * LN(x)` (and `b * LN(1 - x)`); when that product overflows, BETA.DIST is #NUM!, not
    /// the 0 or 1 its exponential would give. Where the product stays finite the answer is 0 or 1.
    /// Excel 16.0.20625.20174 (Touchstone, pt9a 2026-12-08, dc-hq2ec; 400 random densities with both
    /// shapes in 1e306..DBL_MAX): in the binomial form each deviance call whose stored sum `x + np`
    /// overflows takes the series, where an overflowing `2x` is #NUM! and otherwise the sum gives
    /// #DIV/0!; and a #NUM! from either call wins over a #DIV/0! from the other (the last row: the
    /// first call's sum overflows, the second call's product overflows).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_density_both_shapes_huge_error_order() {
        let rows: &[(u64, u64, u64, WorksheetErrorCode)] = &[
            (0x3fd3ae4fb9ea65f8, 0x7fe10c9401d94627, 0x7fdab520474a77b5, WorksheetErrorCode::Div0),
            (0x3fd1135841460984, 0x7fdf99863ea254a5, 0x7fd7f59278bed9e3, WorksheetErrorCode::Div0),
            (0x3feb7fbb2e226de3, 0x7fdda5250f9a7de8, 0x7fddbbe0064b034c, WorksheetErrorCode::Div0),
            (0x3fb7be310c285d48, 0x7fe9a0352df893d4, 0x7fa0593ade10bb77, WorksheetErrorCode::Num),
            (0x3fe1aa511d2c36ed, 0x7febd4d0d58f0d56, 0x7fa453558af2f067, WorksheetErrorCode::Num),
            (0x3fa06f717385ded0, 0x7fd4011a32a1e421, 0x7f92b5322f0c9a33, WorksheetErrorCode::Num),
            (0x3fe3ae2612605675, 0x7fdfa1570e31cc16, 0x7fde316eeaee6522, WorksheetErrorCode::Div0),
            (0x3fc9ed349a39bb18, 0x7fde48959fd06626, 0x7fd86d81e64f98c3, WorksheetErrorCode::Div0),
            (0x3fe4bd21fe25ab77, 0x7fdebeb49b7ee734, 0x7fe090d7669892f4, WorksheetErrorCode::Num),
            (0x3fef2f7c5b11d9d5, 0x7fd78640a80bca49, 0x7fdca51f1125f4d7, WorksheetErrorCode::Num),
        ];
        for &(x, a, b, code) in rows {
            let (x, a, b) = (f64::from_bits(x), f64::from_bits(a), f64::from_bits(b));
            assert_eq!(beta_dist_kernel(x, a, b, false, 0.0, 1.0), Err(code), "{x} {a:e} {b:e}");
        }
    }

    /// Excel 16.0.20625.20142 (fuzz sweep rows, dc-hq2ec): the density with a first shape just above
    /// 1 and a huge second shape is #NUM! where the binomial deviance's stored ratio
    /// `(a - 1) / ((a + b - 2) x)` falls below DBL_MIN, as POISSON.DIST's does (dc-6hlvj).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_density_subnormal_deviance_ratio_is_num() {
        let rows: [(u64, u64, u64); 6] = [
            (0x3fd6f075ff8b94cf, 0x3ff199999999999a, 0x7fdf3ee4c6bfc5ff),
            (0x3fd6f0766aeb5f3a, 0x3ff199999999999a, 0x7fdf36e50f411e1e),
            (0x3fd6f0766aeb5f3a, 0x3ff199999999999a, 0x7fdf3ee4c6bfc5ff),
            (0x3fd6f0766aeb5f3a, 0x3ff19e1b089a0275, 0x7fdf3ee4c6bfc5ff),
            (0x3fe885b3f251e68c, 0x3ff199999999999a, 0x7fabc8e27c2ab86f),
            (0x3fea5f6d7a3fd6b1, 0x3ff8000000000000, 0x7fc44eadbd0f71d2),
        ];
        for (x, a, b) in rows {
            let (x, a, b) = (f64::from_bits(x), f64::from_bits(a), f64::from_bits(b));
            assert_eq!(beta_dist_kernel(x, a, b, false, 0.0, 1.0), Err(WorksheetErrorCode::Num), "{x} {a} {b}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_dist_unit_shape_overflowing_log_power_is_num() {
        let num = Err(WorksheetErrorCode::Num);
        for huge in [8e307, 9e307, 1.2e308, 1.7e308] {
            assert_eq!(beta_dist_kernel(0.1, huge, 1.0, true, 0.0, 1.0), num, "x 0.1, a {huge}");
            assert_eq!(beta_dist_kernel(0.9, 1.0, huge, true, 0.0, 1.0), num, "x 0.9, b {huge}");
            assert_eq!(beta_dist_kernel(0.5, huge, 1.0, true, 0.0, 1.0), Ok(0.0), "x 0.5, a {huge}");
            assert_eq!(beta_dist_kernel(0.5, 1.0, huge, true, 0.0, 1.0), Ok(1.0), "x 0.5, b {huge}");
            assert_eq!(beta_dist_kernel(0.1, 1.0, huge, true, 0.0, 1.0), Ok(1.0), "x 0.1, b {huge}");
            assert_eq!(beta_dist_kernel(0.9, huge, 1.0, true, 0.0, 1.0), Ok(0.0), "x 0.9, a {huge}");
        }
        assert_eq!(beta_dist_kernel(0.1, 6e307, 1.0, true, 0.0, 1.0), Ok(0.0));
        assert_eq!(beta_dist_kernel(0.9, 1.0, 6e307, true, 0.0, 1.0), Ok(1.0));
        // The edge, bisected to the ulp on Excel (26 of 26 calls): the last shape with a finite stored
        // product and the first without.
        let at = |bits: u64| f64::from_bits(bits);
        assert_eq!(beta_dist_kernel(0.1, at(0x7fdb_cb7b_1526_e50e), 1.0, true, 0.0, 1.0), Ok(0.0));
        assert_eq!(beta_dist_kernel(0.1, at(0x7fdb_cb7b_1526_e50f), 1.0, true, 0.0, 1.0), num);
        assert_eq!(beta_dist_kernel(0.9, 1.0, at(0x7fdb_cb7b_1526_e50d), true, 0.0, 1.0), Ok(1.0));
        assert_eq!(beta_dist_kernel(0.9, 1.0, at(0x7fdb_cb7b_1526_e50e), true, 0.0, 1.0), num);
    }

    /// Excel 16.0.20625.20142 BETA.INV(p, 1e-12, DBL_MIN) for p far above the cdf at the start
    /// (dc-j9k.782, fzd4 probes grid2). The rule is the one of `beta_newton_lower` (dc-j9k.676): 0.5
    /// when the scaled residual flushes before a step is admitted, #NUM! when the step lands in the
    /// cdf's cliff above 0.7 and the way back spends the 700 trials.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_inv_tiny_second_shape_above_cdf_short_step_or_num() {
        let rows: &[(u64, Option<u64>)] = &[
            (0x2f52f8ac174d6123, None),   // p = 1e-80
            (0x2e7f152bf9f10e90, Some(0x3fe0000000000000)),   // p = 1e-84
            (0x2da97683df2f268d, None),   // p = 1e-88
            (0x2cd4dbf7b3f71cb7, Some(0x3fe0000000000000)),   // p = 1e-92
            (0x2c0116805effaeaa, None),   // p = 1e-96
            (0x2b2bff2ee48e0530, None),   // p = 1e-100
            (0x2a56ef5b40c2fc77, Some(0x3fe0000000000000)),   // p = 1e-104
            (0x2982c9d0b1923745, None),   // p = 1e-108
            (0x28aec866b79e0cba, None),   // p = 1e-112
            (0x27d9379fec069826, Some(0x3fe0000000000000)),   // p = 1e-116
            (0x2630ec4be0ad8f89, Some(0x3fe0000000000000)),   // p = 1e-124
            (0x23b29b69070816e3, Some(0x3fe0000000000000)),   // p = 1e-136
        ];
        let mut bad = Vec::new();
        for &(p, excel) in rows {
            let got = beta_inv_kernel(f64::from_bits(p), 1e-12, f64::MIN_POSITIVE, 0.0, 1.0);
            let ok = match excel {
                Some(bits) => got == Ok(f64::from_bits(bits)),
                None => got == Err(WorksheetErrorCode::Num),
            };
            if !ok {
                bad.push(format!("p={p:#x} excel={excel:x?} ours={got:?}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Excel 16.0.20625.20142 through Touchstone (dc-j9k.791, lane fbl2, 2026-12-05). BETAINV(p, a, b)
    /// with both shapes above 1 and p within 1e7 of DBL_MIN answers its start (the first correction is
    /// below the tolerance), so the A&S 26.5.20 start can be read bit for bit: every operation of
    /// `w` is an x87 operation stored to binary64. Plain binary64 operations differ on double-rounding
    /// ties, 4 of 403 rows chosen so that store patterns disagree (frozen b43e27a6772b3df0; the best
    /// of 64 patterns that keep a subexpression extended scores 179); the first four rows are those,
    /// with F.INV(0x002e5682fccaf2ff, 4, 10) 448 ulp off through the first.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_791_start_operations_are_x87_stored() {
        use crate::ported::excel_numeric::x87_cpu::answers_as_intel;

        let rows: &[(u64, u64, u64, u64)] = &[
            (0x0053dcffc75c21b4, 0x40291f194c249e98, 0x4014000000000000, 0x3ad123466f1a7eae),
            (0x002e5682fccaf2ff, 0x4000000000000000, 0x4014000000000000, 0x1f4667710271efd9),
            (0x002e5682fccaf2ff, 0x4000000000000000, 0x4049000000000000, 0x2004275ff3163ed6),
            (0x01be0f26dd96efeb, 0x40e86a0000000000, 0x3ff8000000000000, 0x3c114cae3907b191),
            (0x007715a0d5f1ec23, 0x4004000000000000, 0x4000000000000000, 0x2681037e0bc9465a),
            (0x013a2ee7060e3949, 0x402ce55e83813327, 0x405e5d31eaa4727c, 0x3b524a669c8624fd),
            (0x0161b2b26e0cafc9, 0x4028000000000000, 0x4014000000000000, 0x3aa9ddaf9c494a84),
            (0x0117f9028d500223, 0x4028000000000000, 0x4014000000000000, 0x3aa3dfb529935864),
            (0x01310f4b537076f4, 0x4028000000000000, 0x4024000000000000, 0x3a9c63b4c8dc6ef9),
            (0x0134b4d8cf65b1b4, 0x401043291d269c68, 0x40686bda53d3644a, 0x3019ace749ad2eb0),
        ];
        let mut bad = Vec::new();
        for &(p, a, b, excel) in rows {
            let got = beta_inv_kernel(f64::from_bits(p), f64::from_bits(a), f64::from_bits(b), 0.0, 1.0)
                .map(f64::to_bits);
            if got != Ok(excel) {
                let difference = format!("p={p:#x} a={a:#x} b={b:#x} excel={excel:#x} ours={got:x?}");
                // This row differs on Intel x87. The Intel Excel reading belongs to dc-ymjf.7.
                if p == 0x0134b4d8cf65b1b4 && answers_as_intel() && got.is_ok() {
                    eprintln!("Known Intel x87 difference (dc-ymjf.7): {difference}");
                } else {
                    bad.push(difference);
                }
            }
        }
        assert!(bad.is_empty(), "{} of {} rows differ\n{}", bad.len(), rows.len(), bad.join("\n"));
    }

    /// dc-x8vre: both x87 backends reach the same A&S start. At that x, the
    /// Intel Haswell CDF and density each round one bit higher than on the
    /// software backend and Excel 16.0.20625.20142 on AMD Ryzen 7 4800H.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_inv_same_start_with_excel_distribution_readings() {
        use crate::ported::excel_numeric::x87_cpu::answers_as_intel;

        let p = f64::from_bits(0x0134_b4d8_cf65_b1b4);
        let a = f64::from_bits(0x4010_4329_1d26_9c68);
        let b = f64::from_bits(0x4068_6bda_53d3_644a);
        let Some(BetaStart::Interior(x)) = beta_inverse_start(p, a, b) else {
            panic!("expected an interior beta start");
        };
        assert_eq!(x.to_bits(), 0x3262_2261_7829_6465);

        for (cumulative, excel) in [(true, 0x0a7b_146a_45af_c069), (false, 0x1828_48cd_1286_097b)] {
            let got = beta_dist_kernel(x, a, b, cumulative, 0.0, 1.0)
                .expect("numeric BETA.DIST at the interior beta start")
                .to_bits();
            if got != excel && answers_as_intel() {
                eprintln!("Known Intel x87 difference (dc-ymjf.7): BETA.DIST cumulative={cumulative} excel={excel:#x} ours={got:#x}");
            } else {
                assert_eq!(got, excel, "BETA.DIST cumulative={cumulative}");
            }
        }
    }

    /// Excel 16.0.20625.20142 through Touchstone (dc-6wdee, lane fbl2, 2026-12-04). BETA.INV(p, 1, b, 0,
    /// upper) with the root `p / b` below the normal range: the stored subnormal root is scaled by the
    /// bounds and only the answer is flushed, so an upper bound of 2^100 or 2^600 shows it and an
    /// upper bound of 1 answers 0. Once the stored `9 * b` overflows (b from 0x7fbc71c71c71c71c) the
    /// start 0.5 is the answer; a root below the subnormal range starts at 1e-6. 168 of 168 fresh
    /// rows (frozen ae4c615f659bacfd; 105 before).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_6wdee_subnormal_unit_root_is_scaled_before_the_flush() {
        let rows: &[(u64, u64, u64, u64)] = &[
            (0x0021fa182c40c758, 0x4014000000000000, 0x3ff0000000000000, 0x0000000000000000),
            (0x0056789e3750f92e, 0x4049000000000000, 0x3ff0000000000000, 0x0000000000000000),
            (0x0105f1ca820511c3, 0x40f86a0000000000, 0x3ff0000000000000, 0x0000000000000000),
            (0x009c16c5c5253575, 0x40f86a0000000000, 0x3ff0000000000000, 0x0000000000000000),
            (0x0210be08d0527e1d, 0x4202a05f20000000, 0x3ff0000000000000, 0x0000000000000000),
            (0x01a56e1fc2f8f359, 0x4202a05f20000000, 0x3ff0000000000000, 0x0000000000000000),
            (0x009c16c5c5253575, 0x4202a05f20000000, 0x3ff0000000000000, 0x0000000000000000),
            (0x14c0701bd527b498, 0x54b249ad2594c37d, 0x3ff0000000000000, 0x0000000000000000),
            (0x14550a6110d6a9b8, 0x54b249ad2594c37d, 0x3ff0000000000000, 0x0000000000000000),
            (0x134b9408eefea839, 0x54b249ad2594c37d, 0x3ff0000000000000, 0x0000000000000000),
            (0x124212dd4de70913, 0x54b249ad2594c37d, 0x3ff0000000000000, 0x0000000000000000),
            (0x11a281e8c275cbda, 0x54b249ad2594c37d, 0x3ff0000000000000, 0x0000000000000000),
            (0x3e45798ee2308c3a, 0x7e37e43c8800759c, 0x3ff0000000000000, 0x0000000000000000),
            (0x3ddb7cdfd9d7bdbb, 0x7e37e43c8800759c, 0x3ff0000000000000, 0x0000000000000000),
            (0x3cd203af9ee75616, 0x7e37e43c8800759c, 0x3ff0000000000000, 0x0000000000000000),
            (0x3bc79ca10c924223, 0x7e37e43c8800759c, 0x3ff0000000000000, 0x0000000000000000),
            (0x3b282db34012b251, 0x7e37e43c8800759c, 0x3ff0000000000000, 0x0000000000000000),
            (0x3c1d83c94fb6d2ae, 0x7fcc7b1f3cac7433, 0x3ff0000000000000, 0x3fe0000000000000),
            (0x3b482db34012b253, 0x7fcc7b1f3cac7433, 0x3ff0000000000000, 0x3fe0000000000000),
            (0x3934c4e977ba1f5d, 0x7fcc7b1f3cac7433, 0x3ff0000000000000, 0x3fe0000000000000),
            (0x2cc0aff95cc5b094, 0x7fcc7b1f3cac7433, 0x3ff0000000000000, 0x3fe0000000000000),
        ];
        let mut bad = Vec::new();
        for &(p, b, upper, excel) in rows {
            let got = beta_inv_kernel(f64::from_bits(p), 1.0, f64::from_bits(b), 0.0, f64::from_bits(upper));
            if !got.is_ok_and(|v| v.to_bits() == excel) {
                bad.push(format!("p={p:#x} b={b:#x} upper={upper:#x} excel={excel:#x} ours={:x?}", got.map(f64::to_bits)));
            }
        }
        // The edge of the 0.5 start, bisected on b at three probabilities.
        for (p, below) in [(1e-100, 0x3eb0c6f7a0b5ed8d_u64), (1e-5, 0), (0.3, 0)] {
            for (b, excel) in [(0x7fbc71c71c71c71b_u64, below), (0x7fbc71c71c71c71c, 0x3fe0000000000000)] {
                let got = beta_inv_kernel(p, 1.0, f64::from_bits(b), 0.0, 1.0);
                if !got.is_ok_and(|v| v.to_bits() == excel) {
                    bad.push(format!("p={p:e} b={b:#x} excel={excel:#x} ours={:x?}", got.map(f64::to_bits)));
                }
            }
        }
        assert!(bad.is_empty(), "{} rows differ\n{}", bad.len(), bad.join("\n"));
    }

    /// Excel 16.0.20625.20142 through Touchstone (dc-j9k.676, lane fbl2, 2026-12-04). BETAINV(p, a, b)
    /// with `b` from `DBL_MIN` to `4 * DBL_MIN` and `p = b * r * 3^n`: the scaled residual
    /// `factor * (cdf - p)` flushes to zero below `DBL_MIN` and ends the search at the best iterate,
    /// and every trial of a correction counts against one budget of 700. The first 17 rows are the
    /// bead's own (fzn3's 16 and fc7's ninth); the others are picked from 1,998 fresh rows
    /// (SHA-256 of the frozen predictions 01747bf594038c8f, 26e8e1abb8a86418, 0f40a07610c1480d), which
    /// all match: numeric iterates bit for bit, the 0.5 / #NUM! pattern in `r`, and the trial budget
    /// at `n = 349 / 350` (two rounds of `n` thirdings) and next to the cliff. `None` is #NUM!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_676_scaled_residual_flush_and_trial_budget_match_excel() {
        let rows: &[(u64, u64, u64, Option<u64>)] = &[
            (0x3bc79ca10c924223, 0x3fdccccccccccccd, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x0c06e93f5da2824c, 0x3fdccccccccccccd, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x03b8f2b061aea072, 0x3fdccccccccccccd, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x358dee7a4ad4b81f, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x2f52f8ac174d6123, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x28aec866b79e0cba, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x358dee7a4ad4b81f, 0x3fe199999999999a, 0x0010000000000000, None),
            (0x2f52f8ac174d6123, 0x3fe199999999999a, 0x0010000000000000, None),
            (0x28aec866b79e0cba, 0x3fe199999999999a, 0x0010000000000000, None),
            (0x358dee7a4ad4b81f, 0x3fe3333333333333, 0x0010000000000000, None),
            (0x2f52f8ac174d6123, 0x3fe3333333333333, 0x0010000000000000, None),
            (0x28aec866b79e0cba, 0x3fe3333333333333, 0x0010000000000000, None),
            (0x358dee7a4ad4b81f, 0x3fe8000000000000, 0x0010000000000000, None),
            (0x2f52f8ac174d6123, 0x3fe8000000000000, 0x0010000000000000, None),
            (0x28aec866b79e0cba, 0x3fe8000000000000, 0x0010000000000000, None),
            (0x358dee7a4ad4b81f, 0x3feccccccccccccd, 0x0010000000000000, None),
            (0x28cd3c9ec6bde7f8, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x0092399999999999, 0x3fe0000000000000, 0x0010000000000000, Some(0x3fe1add8348c77f2)),
            (0x02122f5c03166666, 0x3fe0000000000000, 0x0010000000000000, Some(0x3fefd6d547a6e55c)),
            (0x0095433333333333, 0x3fb999999999999a, 0x0010000000000000, Some(0x3fe62f3f8f816f13)),
            (0x01f9fa8372200000, 0x3fb999999999999a, 0x0010000000000000, Some(0x3fe35ffeb3922230)),
            (0x02122f5c03166666, 0x3fb999999999999a, 0x0010000000000000, Some(0x3fe57ece53ef8d0c)),
            (0x008eadc28f5c28f6, 0x3fe8000000000000, 0x0010000000000000, Some(0x3fe196cc52614026)),
            (0x0214c8692819999a, 0x3e7ad7f29abcaf48, 0x0010000000000000, Some(0x3fe39a476a4a7de1)),
            (0x020a3d04c2a051ec, 0x3feccccccccccccd, 0x0010000000000000, Some(0x3fef13eb8fe96406)),
            (0x008eadc28f5c28f6, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x09fb1519231ef705, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x1dcaf12664ada5ad, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x23bcd4a9adbf17a8, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x27b62b16988d658c, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x3b7fd1e28d15efe0, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x13e0138282437f6c, 0x3fe8000000000000, 0x0010000000000000, None),
            (0x27affc5775b61285, 0x3fe8000000000000, 0x0010000000000000, None),
            (0x229097700e6f0ed4, 0x3fe0000000000000, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x22a8e32815a6963e, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x2287f07223745ae1, 0x3feccccccccccccd, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x22a1f4559a974429, 0x3feccccccccccccd, 0x0010000000000000, None),
            (0x2292f636ebeca33b, 0x3fd0000000000000, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x22ac715261e2f4da, 0x3fd0000000000000, 0x0010000000000000, None),
            (0x22968461382901d6, 0x3e7ad7f29abcaf48, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x22b0e348ea1ec161, 0x3e7ad7f29abcaf48, 0x0010000000000000, None),
            (0x05d2435a41f97505, 0x3fe0000000000000, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x05eb650762f62f88, 0x3fe0000000000000, 0x0010000000000000, None),
            (0x05e70ea1f34af08a, 0x3fb999999999999a, 0x0010000000000000, Some(0x3fe0000000000000)),
            (0x06014af976783467, 0x3fb999999999999a, 0x0010000000000000, None),
            (0x01fc939097233334, 0x3e7ad7f29abcaf48, 0x001199999999999a, Some(0x3fe63823edf57b0b)),
            (0x0094330a3d70a3d6, 0x3fd0000000000000, 0x0016666666666666, Some(0x3fe24198352c4bc3)),
            (0x009cdb3333333333, 0x3fd0000000000000, 0x0020000000000000, Some(0x3fe43eddb439eb79)),
            (0x009e600000000000, 0x3fe0000000000000, 0x0030000000000000, Some(0x3fe59c90a78edf34)),
            (0x0076b872b020c49e, 0x3e7ad7f29abcaf48, 0x001199999999999a, Some(0x3fe0000000000000)),
            (0x01f36e95857e5606, 0x3fd0000000000000, 0x001199999999999a, Some(0x3fe0000000000000)),
            (0x09f29e81482549d5, 0x3fe0000000000000, 0x001199999999999a, Some(0x3fe0000000000000)),
            (0x1dc2520fde0fae1a, 0x3e7ad7f29abcaf48, 0x0013333333333333, Some(0x3fe0000000000000)),
            (0x09e8d3570adc6270, 0x3e7ad7f29abcaf48, 0x001199999999999a, None),
            (0x27a3005c82c2570c, 0x3fd0000000000000, 0x0013333333333333, None),
            (0x27ba9a1b1d7679dc, 0x3fd0000000000000, 0x0016666666666666, None),
            (0x09eeb182e3897e5e, 0x3fd0000000000000, 0x0020000000000000, None),
            // The flush falls on the 700th trial: the budget is tested first (35 of 35 rows, frozen 4bd6ef428365510b).
            (0x05f2f9ab90c90be1, 0x3e7ad7f29abcaf48, 0x0014cccccccccccd, None),
            (0x05ec2f93f85bab53, 0x3fe0000000000000, 0x0014cccccccccccd, None),
            (0x06101e52f65014bd, 0x3e7ad7f29abcaf48, 0x0020000000000000, None),
            (0x0601ac195952d570, 0x3feccccccccccccd, 0x0020000000000000, None),
            (0x0612f1a9b1a40122, 0x3fe0000000000000, 0x0028000000000000, None),
            (0x05fe4f5a7b203c14, 0x3feccccccccccccd, 0x0028000000000000, None),
        ];
        let mut bad = Vec::new();
        for &(p, a, b, excel) in rows {
            let got = beta_inv_kernel(f64::from_bits(p), f64::from_bits(a), f64::from_bits(b), 0.0, 1.0);
            let ok = match excel {
                Some(bits) => got.is_ok_and(|v| v.to_bits() == bits),
                None => got == Err(WorksheetErrorCode::Num),
            };
            if !ok {
                bad.push(format!("p={p:#x} a={a:#x} b={b:#x} excel={excel:x?} ours={:x?}", got.map(f64::to_bits)));
            }
        }
        assert!(bad.is_empty(), "{} of {} rows differ\n{}", bad.len(), rows.len(), bad.join("\n"));
    }

    /// Excel 16.0.20625.20142 BETA.INV(DBL_MIN, a, DBL_MIN) over a = 10^-2 .. 10^-15 (dc-j9k.782,
    /// fzd4 probes grid1): Excel answers the iterate at which the scaled residual flushes to zero
    /// (dc-j9k.676), the start 0.5 when that is the first. Bit for bit since the cdf's series stops on
    /// the power-term tolerance (dc-71ndz); all 393 grid1 rows match.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_inv_tiny_second_shape_stops_at_backtrack_change() {
        let rows: &[(u64, u64)] = &[
            (0x3f847ae147ae147b, 0x3f6135499ef9dd40),   // k = 2
            (0x3f8044914f3c02b0, 0x3fbcc7a06edbff8c),   // k = 1
            (0x3f79d811398ddcc0, 0x3f882e6e92a7d300),   // k = 1
            (0x3f7487543c6a9257, 0x3fe0000000000000),   // k = 0
            (0x3f704e74cc73ee88, 0x3f55672a9a360860),   // k = 3
            (0x3f69e7c6e43390b7, 0x3fc665d4b1fb10da),   // k = 1
            (0x3f6493cec2631f18, 0x3fb73afac9889b6c),   // k = 1
            (0x3f60585e4c78b079, 0x3fe0000000000000),   // k = 0
            (0x3f59f7861b7937a3, 0x3fe0000000000000),   // k = 0
            (0x3f54a050de314dd8, 0x3fa291d6d22139cc),   // k = 2
            (0x3f44acda94717d66, 0x3fe0000000000000),   // k = 0
            (0x3f3a1721471fe405, 0x3f94fb54f1d774d8),   // k = 2
            (0x3f208040b1c10b0e, 0x3f76e684acec7e80),   // k = 2
            (0x3f0a46d238da54dc, 0x3f65ac4797be4280),   // k = 3
            (0x3e8ac7ab4ae8f688, 0x3f1e6d8495af7e00),   // k = 3
            (0x3e2593b259808faf, 0x3f58b8b85afd8f80),   // k = 3
        ];
        let mut bad = Vec::new();
        for &(a, excel) in rows {
            let got = beta_inv_kernel(f64::MIN_POSITIVE, f64::from_bits(a), f64::MIN_POSITIVE, 0.0, 1.0);
            let want = f64::from_bits(excel);
            if !got.is_ok_and(|v| v.to_bits() == want.to_bits()) {
                bad.push(format!("a={a:#x} excel={excel:#x} ours={got:?}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Excel 16.0.20625 (dc-j9k.797, dc-j9k.798; the "NaN" cell 0x7fcbf3de117baba6 is a finite 4e307): with a second
    /// shape that huge Excel answers the start of the Newton loop: BETAINV(p, 1.01, b, lower) is
    /// lower + 1e-6 * (1 - lower), BETAINV(p, 1, b, lower) the interior start 0.5.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_inv_huge_second_shape_keeps_the_start() {
        let f = |bits| f64::from_bits(bits);
        let b = f(0x7fcb_f3de_117b_aba6);
        let lower = f(0xbf7a_5669_6997_c9c4);
        let r1 = beta_inv_kernel(f(0x3fd8_b386_506b_ae74), f(0x3ff0_28f5_c28f_5c29), b, lower, 1.0).map(f64::to_bits);
        assert_eq!(r1, Ok(0xbf7a_555b_403e_d85c));
        let r2 = beta_inv_kernel(f(0x3fd8_b386_506b_b268), 1.0, b, lower, 1.0).map(f64::to_bits);
        assert_eq!(r2, Ok(0x3fdf_cb53_2d2c_d06d));
        // The sweep rows' own second shape (0x7fc992b7e9611379) and the worst row of the 7.
        let b = f(0x7fc9_92b7_e961_1379);
        let r3 = beta_inv_kernel(f(0x3fd8_b386_506b_ae74), f(0x3ff0_28f5_c28f_5c29), b, lower, 1.0).map(f64::to_bits);
        assert_eq!(r3, Ok(0xbf7a_555b_403e_d85c));
        let r4 = beta_inv_kernel(f(0x3fd8_b386_506b_ae74), 1.0, b, f(0xbf7a_5669_6997_ccb2), 1.0).map(f64::to_bits);
        assert_eq!(r4, Ok(0x3fdf_cb53_2d2c_d067));
    }

    /// Live Excel 16.0.20625.20108 (dc-j9k.155): the #DIV/0! to #NUM! step is at 0x7fdd154b28e76973.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_inv_huge_alpha_is_num_from_the_bisected_step() {
        let a = |bits| f64::from_bits(bits);
        for p in [0.9375, 0.5] {
            assert_eq!(gamma_inv_kernel(p, a(0x7fc4_5f30_6dc9_c882), 1.0).is_ok(), true);
            assert_eq!(gamma_inv_kernel(p, a(0x7fc4_5f30_6dc9_c883), 1.0), Err(WorksheetErrorCode::Div0));
            assert_eq!(gamma_inv_kernel(p, a(0x7fdd_154b_28e7_6972), 1.0), Err(WorksheetErrorCode::Div0));
            assert_eq!(gamma_inv_kernel(p, a(0x7fdd_154b_28e7_6973), 1.0), Err(WorksheetErrorCode::Num));
        }
        assert_eq!(
            gamma_inv_kernel(0.9375, a(0x7fde_b981_a5aa_a577), 2.0),
            Err(WorksheetErrorCode::Num)
        );
        // Below the step a scale that overflows the result is #NUM!.
        for (alpha, beta, num) in [(3.0e307, 5.0, false), (3.0e307, 6.0, true), (4.0e307, 4.0, false),
            (4.0e307, 5.0, true), (6.0e307, 2.0, false), (6.0e307, 3.0, true), (8.0e307, 2.0, false),
            (8.0e307, 3.0, true), (8.0e307, 60.0, true)] {
            let want = if num { WorksheetErrorCode::Num } else { WorksheetErrorCode::Div0 };
            assert_eq!(gamma_inv_kernel(0.5, alpha, beta), Err(want), "{alpha} {beta}");
        }
    }

    /// Excel 16.0.20625 (dc-j9k.529): p = 1 takes the same huge-alpha #DIV/0! band as p < 1
    /// (the stored scale `beta * alpha` still finite) and is #NUM! elsewhere.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_inv_unit_probability_shares_the_huge_alpha_band() {
        let a = |bits| f64::from_bits(bits);
        let num = Err(WorksheetErrorCode::Num);
        let div0 = Err(WorksheetErrorCode::Div0);
        // The cluster's representative.
        assert_eq!(gamma_inv_kernel(1.0, a(0x7fd6_3e0c_e1bf_d521), 0.5), div0);
        assert_eq!(gamma_inv_kernel(1.0, a(0x7fd6_3e0c_e1bf_d521), 1.0), div0);
        assert_eq!(gamma_inv_kernel(1.0, a(0x7fd6_3e0c_e1bf_d521), 1e300), num);
        assert_eq!(gamma_inv_kernel(1.0, a(0x7fc4_5f30_6dc9_c882), 1.0), num);
        assert_eq!(gamma_inv_kernel(1.0, a(0x7fc4_5f30_6dc9_c883), 1.0), div0);
        assert_eq!(gamma_inv_kernel(1.0, a(0x7fdd_154b_28e7_6972), 1.0), div0);
        assert_eq!(gamma_inv_kernel(1.0, a(0x7fdd_154b_28e7_6973), 1.0), num);
        assert_eq!(gamma_inv_kernel(1.0, 5.0, 1.0), num);
        assert_eq!(gamma_inv_kernel(1.5, a(0x7fd6_3e0c_e1bf_d521), 0.5), num);
        assert_eq!(gamma_inv_kernel(-0.5, a(0x7fd6_3e0c_e1bf_d521), 0.5), num);
    }

    // BUG-FUNC-039 item 3: GAMMA.INV p=0 and p=1 boundary cases.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_inv_boundary_cases() {
        // p=0 -> 0 (Excel: GAMMA.INV(0,..) returns the support lower bound; live
        // Excel 16.0 build 20026 GAMMA.INV(0,3,2)=0).
        assert_eq!(gamma_inv_kernel(0.0, 1.0, 1.0), Ok(0.0));
        // p<0 -> #NUM!.
        assert_eq!(
            gamma_inv_kernel(-0.1, 1.0, 1.0),
            Err(WorksheetErrorCode::Num)
        );
        // p=1 -> #NUM! (Excel: p must be < 1).
        assert_eq!(
            gamma_inv_kernel(1.0, 1.0, 1.0),
            Err(WorksheetErrorCode::Num)
        );
        // Normal interior case still works.
        let v = gamma_inv_kernel(0.5, 3.0, 2.0).unwrap();
        assert!(
            (v - 5.348_).abs() < 0.01,
            "GAMMA.INV(0.5,3,2) ~ 5.348, got {v}"
        );
    }

    /// Native and browser: from a shape of 2.7e10 GAMMA.INV is the quantile times Excel's stored
    /// factor 1.000265823551. Excel 16.0.20527 answers through Touchstone (2026-11-20) and four
    /// full-bank rows (bank2 gamma.inv scalar, admit2 gammainv enrich, bank2 gammainv more);
    /// approximate to 1e-9 relative.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_inv_at_huge_shapes_carries_excel_s_factor() {
        for (p, a, b, excel) in [
            (0.5, 1e11, 1.0, 100026582354.72188),
            (0.5, 1e13, 1.0, 10002658235505.422),
            (0.1, 1e14, 1.0, 100026569537554.47),
            (0.9, 1e14, 1.0, 100026595172561.05),
            (0.5, 1e14, 3.0, 300079747065171.6),
            (0.01, 1e12, 1.0, 1000263496843.359),
            (0.999, 1e12, 1.0, 1000268914265.0203),
            (1e-10, 1e12, 1.0, 1000259461236.2035),
            (0.6378628363375689, 1628774109488000.0, 2.0, 3258414180486943.5),
            (0.3848162801459085, 1.2087509178025512e16, 0.5, 6045361145215179.0),
            (0.3980664124178507, 8.816833097759955e20, 1.0, 8.819176819562106e20),
            (0.7601870723963965, 118312400027.68289, 1.1755857128890748, 139123625450.94748),
        ] {
            let got = gamma_inv_kernel(p, a, b).expect("Excel answers");
            assert!(((got - excel) / excel).abs() < 1e-9, "GAMMA.INV({p},{a},{b}) = {got}, Excel {excel}");
        }
        // Below the factor's region the quantile stands: GAMMA.INV(0.5, 4e9, 1) is
        // 3999999999.6666665 in Excel.
        let got = gamma_inv_kernel(0.5, 4e9, 1.0).unwrap();
        assert!((got / 3999999999.6666665 - 1.0).abs() < 1e-12, "{got}");
    }

    /// Excel 20527. Fractional degrees separate gamma from the integer chi-square
    /// wrapper. The small-shape error occurs on the first proposal at unit scale.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_inverse_matches_large_fractional_shapes_and_failed_start() {
        for (p, shape, scale, expected) in [
            (0.7601870723963965, 118312400027.68289, 1.1755857128890748, 0x4240_3235_06f5_7947),
            (0.3848162801459085, 1.2087509178025512e16, 0.5, 0x4335_7a39_5399_78cb),
            (0.6378628363375689, 1628774109488000.0, 2.0, 0x4327_2705_5784_9e3f),
        ] {
            assert_eq!(gamma_inv_kernel(p, shape, scale).unwrap().to_bits(), expected);
        }
        let shape = 0.019414129356634446;
        for scale in [0.25, 0.5, 1.0, 11.0] {
            assert_eq!(gamma_inv_kernel(0.9956675931736523, shape, scale), Err(WorksheetErrorCode::Num));
            assert!(gamma_inv_kernel(0.9980675931736522, shape, scale).is_ok());
        }
    }

    /// dc-tvlcf, Touchstone Excel 16.0.20625.20206. The same divisor check
    /// applies when the subtraction overflows and when it gives a subnormal.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_interval_divisor_and_error_order() {
        let m = f64::MAX;
        let n = f64::MIN_POSITIVE;
        let div = Err(WorksheetErrorCode::Div0);
        let num = Err(WorksheetErrorCode::Num);
        for (lo, x, hi) in [(-m, 0.0, m), (n, 1.25 * n, 1.5 * n)] {
            assert_eq!(beta_dist_worksheet(lo, 2.0, 3.0, true, lo, hi), Ok(0.0));
            assert_eq!(beta_dist_worksheet(hi, 2.0, 3.0, true, lo, hi), Ok(1.0));
            assert_eq!(beta_dist_worksheet(x, 2.0, 3.0, true, lo, hi), div);
            assert_eq!(beta_dist_kernel(x, 2.0, 3.0, true, lo, hi), div);
            assert_eq!(beta_dist_worksheet(lo, 2.0, 3.0, false, lo, hi), div);
            assert_eq!(beta_dist_worksheet(x, m, m, true, lo, hi), num);
        }
        assert_eq!(beta_dist_worksheet(0.0, 1.0, 1.0, false, -m, m), num);
        // A normal width admits a subnormal numerator.
        assert_eq!(beta_dist_worksheet(1.5 * n, 1.0, 1.0, true, n, 2.0 * n), Ok(0.5));
        // The x87 sum of MAX and 2^970 - 2^959 rounds onto the overflow midpoint.
        let edge = f64::from_bits(0x7c8f_fc00_0000_0000);
        assert_eq!(beta_dist_worksheet(0.0, 1.0, 1.0, true, -m, edge.next_down()), Ok(1.0));
        assert_eq!(beta_dist_worksheet(0.0, 1.0, 1.0, true, -m, edge), div);
        // Values past the double range (NaN) are ordered by `value_order` (IEEE 754 total order).
        // Excel's unary `-` preserves an overflow encoding's sign bit (`catalogue/arithmetic.rs`),
        // so both `C1 = ROUND(8E+307*2,-308)` and `C2 = =-C1` are positive overflow NaNs (`past`).
        // Upper bound: `=BETA.DIST(0.5,2,3,TRUE,0,C1)`, `=BETADIST(0.5,2,3,0,C2)`,
        // `=BETADIST(5,2,3,0,C2)`, `=BETA.DIST(0.5,2,3,FALSE,0,C2)` -> #DIV/0! (fx-fn-c0k-3,
        // fx-fn-q21-3, fx-fn-c0k-4).
        let past = f64::from_bits(0x7ff8_0000_0000_0000);
        let smaller_past = f64::from_bits(0x7ff1_0000_0000_0000);
        assert_eq!(beta_dist_worksheet(0.5, 2.0, 3.0, true, 0.0, past), div);
        assert_eq!(beta_dist_worksheet(5.0, 2.0, 3.0, true, 0.0, past), div);
        assert_eq!(beta_dist_worksheet(0.5, 2.0, 3.0, false, 0.0, past), div);
        // Lower bound: `=BETA.DIST(0.5,2,3,FALSE,C2,1)` (fx-fn-q21-3),
        // `=BETA.DIST(0.5,2,3,TRUE,C2,1)`, `=BETADIST(0.5,2,3,C2,1)`, and
        // `=BETA.DIST(1,2,3,TRUE,C2,1)` (fx-fn-c0k-4) -> #NUM!.
        assert_eq!(beta_dist_worksheet(0.5, 2.0, 3.0, false, past, 1.0), num);
        assert_eq!(beta_dist_worksheet(0.5, 2.0, 3.0, true, past, 1.0), num);
        assert_eq!(beta_dist_worksheet(1.0, 2.0, 3.0, true, past, 1.0), num);
        // Overflow `x`: `=BETADIST(C2,2,3)` -> #NUM! (fx-fn-q21-3);
        // `=BETADIST(C1,2,3,0,C1)` -> 1.0 (flag-217).
        assert_eq!(beta_dist_worksheet(past, 2.0, 3.0, true, 0.0, 1.0), num);
        assert_eq!(beta_dist_worksheet(past, 2.0, 3.0, true, 0.0, past), Ok(1.0));
        assert_eq!(beta_dist_worksheet(past, 2.0, 3.0, false, 0.0, past), div);
        // Equal overflow bounds fail `upper <= lower`; distinct encodings keep their bit order.
        assert_eq!(beta_dist_worksheet(past, 2.0, 3.0, true, past, past), num);
        assert_eq!(beta_dist_worksheet(smaller_past, 2.0, 3.0, true, 0.0, past), div);
        assert_eq!(beta_dist_worksheet(past, 2.0, 3.0, true, 0.0, smaller_past), num);
        assert_eq!(beta_dist_worksheet(smaller_past, 2.0, 3.0, true, smaller_past, past), Ok(0.0));
        // Negative overflow encoding (sign bit 1) orders below all finite numbers.
        assert_eq!(beta_dist_worksheet(0.5, 2.0, 3.0, true, -past, 1.0), div);
        assert_eq!(beta_dist_worksheet(5.0, 2.0, 3.0, true, 0.0, -past), num);
        assert_eq!(beta_dist_worksheet(-past, 2.0, 3.0, true, -past, 1.0), Ok(0.0));
        // Direct internal kernel keeps rejecting NaN x as #VALUE!.
        assert_eq!(beta_dist_kernel(past, 2.0, 3.0, true, 0.0, 1.0), Err(WorksheetErrorCode::Value));
    }

    /// dc-tvlcf. On [n, 5n] these adjacent probabilities straddle the
    /// normal product boundary for the uniform quantile.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_inverse_flushes_the_offset_before_translation() {
        let n = f64::MIN_POSITIVE;
        assert_eq!(beta_inv_kernel(0.25_f64.next_down(), 1.0, 1.0, n, 5.0 * n), Ok(n));
        assert_eq!(beta_inv_kernel(0.25, 1.0, 1.0, n, 5.0 * n), Ok(2.0 * n));
        assert_eq!(beta_inv_kernel(0.25, 1.0, 1.0, -3.0 * n, -n), Ok(-3.0 * n));
    }

    /// Excel 20625 gives 0 for the density at a bound where a unit shape meets the log of 0 (dc-9hu49).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_dist_density_at_a_bound_with_a_unit_shape_is_zero() {
        assert_eq!(beta_dist_kernel(2.0, 1.0, 2.0, false, 2.0, 6.0), Ok(0.0));
        assert_eq!(beta_dist_kernel(6.0, 2.0, 1.0, false, 2.0, 6.0), Ok(0.0));
    }

    /// Excel 16.0.20625 (Touchstone env 08b9a38a9bc7, dc-9p5a6; 1,437 calls over every shape in
    /// 0.25, 0.5, 1, 1.5, 2, 3 and 10 at both bounds of (2,6), (0,1), (-1,1), (0,0.001), (1,3),
    /// (-2,0), (1,2), (-1,0), (0.5,1.5), (0,2), (-3,1), (0,3) and (1e-300,1)): the density at a bound is 0
    /// for every shape; the only #NUM! are where the argument x is literally 0 (shape alpha <= 1) or
    /// literally 1 (shape beta <= 1), at a bound or inside the interval.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_dist_density_at_the_bounds_follows_excel_20625() {
        let num = Err(WorksheetErrorCode::Num);
        for shape in [0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 10.0] {
            for other in [0.25, 1.0, 2.0] {
                // Bounds that are neither 0 nor 1: 0 for every shape pair.
                for (a, b, bound) in [(2.0, 6.0, 2.0), (2.0, 6.0, 6.0), (-1.0, 1.0, -1.0), (1.0, 3.0, 3.0), (0.0, 0.001, 0.001)] {
                    assert_eq!(beta_dist_kernel(bound, shape, other, false, a, b), Ok(0.0), "{shape} {other} {bound}");
                }
                // x literally 0 at the bound: #NUM! for alpha <= 1, else 0.
                for (a, b) in [(0.0, 1.0), (0.0, 3.0), (-2.0, 0.0)] {
                    let x = 0.0;
                    let want = if shape <= 1.0 { num } else { Ok(0.0) };
                    assert_eq!(beta_dist_kernel(x, shape, other, false, a, b), want, "x=0 alpha {shape} beta {other} [{a},{b}]");
                }
                // x literally 1 at the bound: #NUM! for beta <= 1, else 0.
                for (a, b) in [(0.0, 1.0), (-1.0, 1.0), (1.0, 3.0), (1e-300, 1.0)] {
                    let want = if other <= 1.0 { num } else { Ok(0.0) };
                    assert_eq!(beta_dist_kernel(1.0, shape, other, false, a, b), want, "x=1 alpha {shape} beta {other} [{a},{b}]");
                }
            }
        }
        // Inside the interval the literal 0 and 1 follow the same rule.
        assert_eq!(beta_dist_kernel(0.0, 0.5, 0.5, false, -1.0, 1.0), num);
        assert_eq!(beta_dist_kernel(0.0, 1.0, 1.0, false, -1.0, 1.0), num);
        assert_eq!(beta_dist_kernel(1.0, 1.0, 1.0, false, 0.5, 2.0), num);
        assert_eq!(beta_dist_kernel(1.0, 0.5, 0.5, false, 0.5, 2.0), num);
        assert_eq!(beta_dist_kernel(0.0, 2.0, 3.0, false, -1.0, 1.0), Ok(0.75));
        // The cumulative form is not affected: 0 at the lower bound, 1 at the upper.
        assert_eq!(beta_dist_kernel(0.0, 0.5, 0.5, true, 0.0, 1.0), Ok(0.0));
        assert_eq!(beta_dist_kernel(1.0, 0.5, 0.5, true, 0.0, 1.0), Ok(1.0));
    }

    /// BETA.DIST(x, a, b, TRUE) answers read from Excel 16.0 build 20527 (the question service,
    /// 2026-11-07): the b = 1 arm exp(a * log x) up to x = 0.9 and the a = 1 arm
    /// 0.5 + (0.5 - exp(b * log(1 - x))) from x = 0.1, at tiny x and at both edges.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_dist_unit_shape_arms_match_recorded_answers() {
        let rows: [(u64, u64, u64, u64); 10] = [
            (
                0x3f20000000000000,
                0x4000000000000000,
                0x3ff0000000000000,
                0x3e50000000000006,
            ),
            (
                0x3d00000000000000,
                0x4000000000000000,
                0x3ff0000000000000,
                0x3a0fffffffffffd6,
            ),
            (
                0x3c40000000000000,
                0x4008000000000000,
                0x3ff0000000000000,
                0x34dfffffffffff64,
            ),
            (
                0x3e10000000000000,
                0x3ff0000000000000,
                0x3ff0000000000000,
                0x3e10000000000004,
            ),
            (
                0x3feccccccccccccd,
                0x401c000000000000,
                0x3ff0000000000000,
                0x3fde9c6a99d1cdbf,
            ),
            (
                0x3feccccccccccccd,
                0x4047800000000000,
                0x3ff0000000000000,
                0x3f7cf510da63bbeb,
            ),
            (
                0x3fb999999999999a,
                0x3ff0000000000000,
                0x401c000000000000,
                0x3fe0b1cab3171920,
            ),
            (
                0x3fb999999999999a,
                0x3ff0000000000000,
                0x3fb999999999999a,
                0x3f8576ed59efe180,
            ),
            (
                0x3fe1667d2c686bfa,
                0x3ff0000000000000,
                0x401c000000000000,
                0x3fefde4aa862bc76,
            ),
            (
                0x3fdecc4833c7c22e,
                0x3ff0000000000000,
                0x4044000000000000,
                0x3fefffffffff7420,
            ),
        ];
        for (x, a, b, expected) in rows {
            let (x, a, b) = (f64::from_bits(x), f64::from_bits(a), f64::from_bits(b));
            let got = beta_dist_kernel(x, a, b, true, 0.0, 1.0).unwrap();
            assert_eq!(got.to_bits(), expected, "BETA.DIST({x:e},{a},{b},TRUE)");
        }
    }

    /// dc-j9k.813: with a huge first shape and a second shape in [~20, 40) the cumulative takes the
    /// `bup` arm, whose shift sum has overflowed coefficients, so a first term that underflows to zero
    /// still gives `0 * Inf` = #NUM! (Excel 16.0.20625.20142, Touchstone 2026-12-05; x does not matter).
    /// Outside that band the same underflow is a plain 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_dist_underflowed_first_term_with_overflowed_shift_sum_is_num() {
        // (x, a, b, Excel): Some(bits) is a number, None is #NUM!.
        let rows: [(f64, f64, f64, Option<u64>); 12] = [
            (0.5, 4503599627370494.0, 38.0, None),
            (0.5, 4503599627370494.0, 30.5, None),
            (0.5, 4503599627370494.0, 39.5, None),
            (0.1, 4503599627370494.0, 25.5, None),
            (0.9, 1e10, 39.5, None),
            (0.5, 1e20, 20.5, None),
            (0.5, 4503599627370494.0, 20.5, Some(0)),
            (0.5, 4503599627370494.0, 40.0, Some(0)),
            (0.5, 1e10, 35.5, Some(0)),
            (0.5, 1e6, 39.5, Some(0)),
            (0.999999999, 1e10, 38.0, Some(0x3feffffffffe6672)),
            (0.999999999, 1e10, 30.5, Some(0x3fefffffb3b43afb)),
        ];
        for (x, a, b, expected) in rows {
            let got = beta_dist_kernel(x, a, b, true, 0.0, 1.0);
            match expected {
                None => assert_eq!(got, Err(WorksheetErrorCode::Num), "BETA.DIST({x},{a:e},{b},TRUE)"),
                Some(bits) => assert_eq!(got.map(f64::to_bits), Ok(bits), "BETA.DIST({x},{a:e},{b},TRUE)"),
            }
        }
    }

    /// dc-j9k.813: the power series' prefactor is `EXP(hi) * sum * EXP(dropped)`, where `dropped` is the
    /// error of the stored `a LN(x) - ln B`. A first shape so large that the store absorbs `ln B` leaves
    /// `dropped = -ln B`, and once that is above 709.78 the last factor is Inf and the zero prefactor
    /// times it is #NUM!. The edge in `a` at fixed `b` and `x` is where ln B crosses -709.78 for b < 18
    /// and where `a LN(x)` reaches 2^63 (b < 26) or 2^64 beyond. Excel 16.0.20625.20142, Touchstone
    /// 2026-12-05; 3,000 of 3,000 random rows with a in 1e16..2e20 and b in 14..45 agree.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_dist_power_series_prefactor_overflow_is_num() {
        // (x, a, b, Excel): Some(bits) is a number, None is #NUM!.
        let rows: [(f64, f64, f64, Option<u64>); 12] = [
            (3.9904475264193554e-08, 4.946733044607542e+18, 22.0, None),
            (0.001, 1.4e18, 20.0, None),
            (0.001, 1.2e18, 20.0, Some(0)),
            (0.001, 2.0e18, 30.0, Some(0)),
            (0.001, 3.0e18, 30.0, None),
            (0.001, 1.0e19, 17.0, None),
            (0.001, 1.0e19, 16.0, Some(0)),
            (0.001, 2.0e20, 16.0, None),
            (5.7005579744334945e-12, 1.0075697205753507e+17, 22.0, Some(0)),
            (4.519553053810283e-11, 1.4752833993211838e+20, 14.5, Some(0)),
            (0.5173116466569779, 6.246287802964323e+16, 16.0, Some(0)),
            (0.10114471522246671, 2.4515266163083604e+19, 16.0, Some(0)),
        ];
        for (x, a, b, expected) in rows {
            let got = beta_dist_kernel(x, a, b, true, 0.0, 1.0);
            match expected {
                None => assert_eq!(got, Err(WorksheetErrorCode::Num), "BETA.DIST({x},{a:e},{b},TRUE)"),
                Some(bits) => assert_eq!(got.map(f64::to_bits), Ok(bits), "BETA.DIST({x},{a:e},{b},TRUE)"),
            }
        }
    }

    /// BETA.DIST(x, 1, b, TRUE) below x = 0.1 is -expm1(b * log1p(-x)) on the x87 chain
    /// (R43). Excel 16.0 build 20527, the question service, 2026-11-09.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_dist_unit_first_shape_below_a_tenth_matches_excel() {
        let rows: [(f64, f64, u64); 6] = [
            (0.05, 3.0, 0x3fc24189374bc6a8),
            (0.001, 2.5, 0x3f6476f2d098e78f),
            (0.01, 10.0, 0x3fb87a6a94bfa203),
            (0.07, 0.5, 0x3fa23ebda17f7999),
            (0.003, 7.0, 0x3f954fb9cbf27f4d),
            (0.02, 1.5, 0x3f9e90ddc821a601),
        ];
        for (x, b, expected) in rows {
            let got = beta_dist_kernel(x, 1.0, b, true, 0.0, 1.0).unwrap();
            assert_eq!(got.to_bits(), expected, "BETA.DIST({x},1,{b},TRUE)");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_t2t9m_density_normalizer_is_the_x87_square_root() {
        // Excel 16.0.20625.20142 (Touchstone; fzg4 2026-12-05 and fbl3 2026-12-05). In each row
        // the exact sqrt(2 pi a) lies within 0.0003 ulp of a binary64 rounding tie: the x87 root,
        // rounded to 64 bits and then stored, lands on the other side of the correctly rounded
        // root. GAMMA.DIST(x, a, 1, FALSE): (x, a, Excel).
        let density: [(u64, u64, u64); 11] = [
            (0x40317b17ecb6ed6d, 0x4008683ba5573470, 0x3ed218334d6448e1),
            (0x40133e6a4b3c6fea, 0x4022734ef970cf15, 0x3faa03c3b5d0af8a),
            (0x4038d20682ad1394, 0x40241cd2c5d9bec3, 0x3f26a63e100576e5),
            (0x402bf616b721fc03, 0x402513170c1009ff, 0x3fad9681d2ea0a35),
            (0x40120cc9e7e19654, 0x4012075b68217580, 0x3fc795cbfc638b99),
            (0x4024f6046d92d7b9, 0x4014ad95fa69f064, 0x3f909f978616a0da),
            (0x4013947f8f3b025f, 0x4023dc0a76d792df, 0x3fa1d896f6b132b4),
            (0x402d6d6f9c976cce, 0x40109fdd1bd4d840, 0x3f31a9a44e322d85),
            (0x402ad87431f49915, 0x4008454b650e4982, 0x3f2280b26fe307ef),
            (0x4030152bcebe1037, 0x4019861b25e1f4a4, 0x3f5699bd4770a9bd),
            (0x40324fcbec16cdc4, 0x4024836b4ad2dda8, 0x3f812e820fde21be),
        ];
        for (x, a, expected) in density {
            let (x, a) = (f64::from_bits(x), f64::from_bits(a));
            let got = gamma_dist_kernel(x, a, 1.0, false).unwrap();
            assert_eq!(got.to_bits(), expected, "GAMMA.DIST({x}, {a}, 1, FALSE)");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_t2t9m_half_shape_root_is_the_x87_square_root() {
        // Excel 16.0.20625.20142 (Touchstone, 2026-12-05): GAMMADIST(x, 0.5, 1, TRUE) is
        // ERF.PRECISE of the worksheet's own SQRT, the x87 root rounded to 64 bits and then
        // stored. Rows chosen where that root and the correctly rounded one differ: (x, Excel).
        let rows: [(u64, u64); 10] = [
            (0x3f64cf1a1fe5cbe0, 0x3fad17cc80ad2745),
            (0x3f9988b55495e222, 0x3fc69e826cf964df),
            (0x3fd34785323a83c0, 0x3fe1fee8bca09b84),
            (0x3f86a9dd45f91600, 0x3fbe46946590c899),
            (0x3f483b428b944d62, 0x3f9f69cb6f9fa111),
            (0x3f66e7eb0f5d0777, 0x3fae856325b51b3c),
            (0x3f2913b9573a2cba, 0x3f8ff66577d85387),
            (0x3f9207bf523c8d74, 0x3fc30dad5ab7caba),
            (0x3fa1d71e2ef4a673, 0x3fcaa69b2154b39a),
            (0x3f9bb7e32bb9fe6f, 0x3fc78cd79c48548e),
        ];
        for (x, expected) in rows {
            let x = f64::from_bits(x);
            let got = gamma_dist_kernel(x, 0.5, 1.0, true).unwrap();
            assert_eq!(got.to_bits(), expected, "GAMMADIST({x}, 0.5, 1, TRUE)");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_dist_half_shape_scale_two_matches_erf_sqrt_half_x() {
        use crate::ported::special_dist_family::erf_precise_kernel;
        for (x, beta) in [
            (0.0, 2.0),
            (0.5, 1.0),
            (1.0, 1.0),
            (1.0, 2.0),
            (2.0, 4.0),
            (6.6348966010212145, 2.0),
        ] {
            let got = gamma_dist_kernel(x, 0.5, beta, true).unwrap();
            let expect = erf_precise_kernel((x / beta).sqrt()).unwrap();
            assert_eq!(got.to_bits(), expect.to_bits(), "x={x} beta={beta}");
        }
        for (x, beta) in [(1e-12, 3.0), (3.0, 5.0), (1.0, 3.0), (8.0, 5.0)] {
            let got = gamma_dist_kernel(x, 1.0, beta, true).unwrap();
            let expect =
                crate::ported::discrete_dist::expon_dist_kernel(x / beta, 1.0, true).unwrap();
            assert_eq!(got.to_bits(), expect.to_bits(), "shape1 x={x} beta={beta}");
        }
    }

    /// Excel 16.0.20625 (lane fxd1, 2026-12-11; sweep rows GAMMA.DIST-17431698355866264579):
    /// the density at x == 0 is 0 above shape 1 and #NUM! at or below it, also where
    /// `alpha * ln(beta)` overflows (alpha 5.1e307, beta DBL_MIN was #NUM!, Excel 0).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_density_at_zero_is_zero_above_unit_shape() {
        for (alpha, beta) in [
            (5.101_612_190_384_863e307, f64::MIN_POSITIVE),
            (f64::MAX, 1e-10),
            (6.225_170_399_673_81e307, f64::MIN_POSITIVE),
            (1.000_000_000_000_000_2, 0.5),
            (2.0, 1e300),
        ] {
            assert_eq!(gamma_dist_kernel(0.0, alpha, beta, false), Ok(0.0), "alpha={alpha} beta={beta}");
        }
        for (alpha, beta) in [(1.0, 2.0), (0.5, f64::MIN_POSITIVE), (1e-300, 1e300)] {
            assert_eq!(gamma_dist_kernel(0.0, alpha, beta, false), Err(WorksheetErrorCode::Num), "alpha={alpha}");
        }
    }

    /// Excel 16.0.20527 (cb6, dc-j9k.60): alpha == 0.5 closed-form `erfinv(p)^2` across
    /// pieces A/B/C/AS 241 tail, piece boundaries (`sqrt(0.5)`, `15/16`), and unit-level
    /// subnormal flush before outer `beta = 2^100` scaling.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb6_gamma_inv_half_shape_boundaries_and_subnormal_flush() {
        let rows: [(u64, u64, u64, u64); 14] = [
            // Piece A/B boundary triple around sqrt(0.5).
            (0x3fe6a09e667f3bcc, 0x3fe0000000000000, 0x3ff0000000000000, 0x3fe1b34cec5057e4),
            (0x3fe6a09e667f3bcd, 0x3fe0000000000000, 0x3ff0000000000000, 0x3fe1b34cec5057e1),
            (0x3fe6a09e667f3bce, 0x3fe0000000000000, 0x3ff0000000000000, 0x3fe1b34cec5057e1),
            // Piece C / AS 241 tail boundary triple around 15/16.
            (0x3fedffffffffffff, 0x3fe0000000000000, 0x3ff0000000000000, 0x3ffbc216c7699397),
            (0x3fee000000000000, 0x3fe0000000000000, 0x3ff0000000000000, 0x3ffbc216c76993a9),
            (0x3fee000000000001, 0x3fe0000000000000, 0x3ff0000000000000, 0x3ffbc216c76993b4),
            // Frozen holdouts across pieces A, B, C, and tail.
            (0x3fe57325d4e00884, 0x3fe0000000000000, 0x40a7f8bbd0d50b5e, 0x4096c6828a21e7fd),
            (0x3fead7729b622ade, 0x3fe0000000000000, 0x407d6aa848a0c7f1, 0x407cdf1445a28768),
            (0x3fedeeb5d436bb05, 0x3fe0000000000000, 0x40a39dcc01097bb8, 0x40b0bf39dc86442c),
            (0x3fefffe5c57c55a5, 0x3fe0000000000000, 0x4072fcf1519ab284, 0x40a6a5fd55aae6b5),
            // Unit subnormal flush before outer beta = 2^100 multiply.
            (0x202ad0cc33744e4b, 0x3fe0000000000000, 0x3ff0000000000000, 0x0061a6187ba5ce19),
            (0x202ad0cc33744e4b, 0x3fe0000000000000, 0x4630000000000000, 0x06a1a6187ba5ce19),
            (0x1ff573d68f903ea2, 0x3fe0000000000000, 0x3ff0000000000000, 0x0000000000000000),
            (0x1ff573d68f903ea2, 0x3fe0000000000000, 0x4630000000000000, 0x0000000000000000),
        ];
        for (p, a, b, expected) in rows {
            let got = gamma_inv_kernel(f64::from_bits(p), f64::from_bits(a), f64::from_bits(b))
                .unwrap();
            assert_eq!(got.to_bits(), expected, "GAMMA.INV({p:#x}, {a:#x}, {b:#x})");
        }
    }

    /// Excel 16.0.20527 (cb6, dc-j9k.60): damped Halley solver, strict `prob > 0.9999`
    /// complement switch (both below and inside Temme), and `[2.5e10, 2^95)` Goldstein
    /// when `|z| > z_bound`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb6_gamma_inv_halley_complement_switch_and_goldstein() {
        let rows: [(u64, u64, u64, u64); 7] = [
            // Strictly above 0.9999 (0x3fefff2e48e8a71e -> 0x3fefff2e48e8a71f):
            // complement residual switches to comp(p) - Q, both at a = 2.5 and inside Temme (a = 1000).
            (0x3fefff2e48e8a71f, 0x4004000000000000, 0x3ff0000000000000, 0x4029bead4ea92c1f),
            (0x3fefff2e48e8a71f, 0x408f400000000000, 0x3ff0000000000000, 0x4091879de0b4c4bd),
            // High-shape [2.5e10, 2^95) Goldstein at p = 0.999 (|z| > 2.75).
            (0x3feff7ced916872b, 0x42174876e8000000, 0x3ff0000000000000, 0x42174a2a59101a34),
            // Frozen holdouts across small, mid, large (cb6-holdout-071; cb6-holdout-076 now hits
            // exact 0-ULP forward GAMMA.DIST on br=10 at x-1u while Excel GAMMA.INV returns x),
            // and extreme-upper regimes.
            (0x3aa38dfb8f935b70, 0x3fe79ac9e4a2e18c, 0x40345ca531b3bf9f, 0x39043831c141a704),
            (0x3fc4db2992fab098, 0x402d6c641b472c29, 0x3fc49fb9f745f0b2, 0x3ffc4b612a9b924b),
            (0x3febc083e32ecd56, 0x4071050a6a4203c1, 0x40205d169e84b527, 0x40a295dee771b057),
            (0x3fefffffe1cb8b1e, 0x40587f06ef3445e4, 0x3fc502a9de9266f8, 0x403a3c50587838ba),
        ];
        for (p, a, b, expected) in rows {
            let got = gamma_inv_kernel(f64::from_bits(p), f64::from_bits(a), f64::from_bits(b))
                .unwrap();
            assert_eq!(got.to_bits(), expected, "GAMMA.INV({p:#x}, {a:#x}, {b:#x})");
        }
        // At exactly 0.9999 (0x3fefff2e48e8a71e), the solver stays on the P - p branch
        // and lands on the binary64 CDF plateau (GAMMA.DIST == p).
        let p_eq = f64::from_bits(0x3fefff2e48e8a71e);
        let x_eq = gamma_inv_kernel(p_eq, 2.5, 1.0).unwrap();
        assert_eq!(
            gamma_dist_kernel(x_eq, 2.5, 1.0, true).unwrap().to_bits(),
            p_eq.to_bits()
        );
    }

    /// Excel 16.0.20527 (dc-j9k.63): Goldstein (1973, Algorithm 451) 7-term starting proposal
    /// for `a > 1.0` combined with cb7 half-integer Horner across GAMMA.INV and right-tail
    /// chi-square inverse frozen holdouts and plateau witnesses (`oc59`, `oc76`, `oc70`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_63_goldstein_451_start_matches_excel_bits() {
        let gamma_rows: [(u64, u64, u64, u64); 6] = [
            (0x3fcbb825ab49ca4b, 0x40638cf8e9c2c35f, 0x4008819e805f3445, 0x407c0b9b88dde21a),
            (0x3febcf9c683e8b05, 0x4077ec0f12e42733, 0x3fed30e1434e4b74, 0x4077140364228a54),
            (0x3fef2a22de855414, 0x4058b2ba8da2e53a, 0x3ff4e0f36eea7c0a, 0x406368de69acf270),
            (0x3fbb4b41901b6438, 0x4015c0930a0ace1e, 0x3ffc51cc65d2be9f, 0x4013d08a9a5eda89),
            (0x3fb670d8fae51f3c, 0x4015fea0e6caf30f, 0x40057acb7446d72a, 0x401cc96e31473339),
            (0x3fc8322556a2f9c9, 0x3ff33e0b087d0945, 0x3ff4ef4cb3cee98e, 0x3fda1fc1add81c2f),
        ];
        for (p, a, b, expected) in gamma_rows {
            let got = gamma_inv_kernel(f64::from_bits(p), f64::from_bits(a), f64::from_bits(b))
                .unwrap();
            assert_eq!(got.to_bits(), expected, "GAMMA.INV({p:#x}, {a:#x}, {b:#x})");
        }
        let chi_rt_rows: [(u64, u64, u64); 6] = [
            // oc59 (df=10, q=0.99), oc76 (df=7, q=0.97), oc70 (df=7, q=0.02)
            (0x3fefae147ae147ae, 0x4024000000000000, 0x40047737efe1de5b),
            (0x3fef0a3d70a3d70a, 0x401c000000000000, 0x3ffcd374fa538aea),
            (0x3f947ae147ae147b, 0x401c000000000000, 0x40309f570a2cbc80),
            // nx6 unseen frozen CHIINV / CHISQ.INV.RT holdouts
            (0x3f93b18667327922, 0x4031000000000000, 0x403f227a3644eb3d),
            (0x3fefdf3d1412a6d7, 0x403a000000000000, 0x4025b62a489a4e3a),
            (0x3faefaca4493affa, 0x403b000000000000, 0x40439c1394f3bed0),
        ];
        for (q, df, expected) in chi_rt_rows {
            let got = crate::ported::chi_f_t_family::chisq_inv_rt_kernel(
                f64::from_bits(q),
                f64::from_bits(df),
            )
            .unwrap();
            assert_eq!(got.to_bits(), expected, "CHIINV({q:#x}, {df:#x})");
        }
    }

    /// Excel 16.0.20527 (dc-j9k.64): `a < 1.0` Wilson-Hilferty cube `a * exp(3 * ln(c))`
    /// (frozen proof SHA-256 fb2f7609), `poisson_mass <= 1.1` inverse consistency, and
    /// Halley stopping (`|next - x| <= f64::EPSILON * x`, damping-without-improvement stop,
    /// frozen proof SHA-256 e727a10f).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_64_cb8_halley_and_small_shape_start_match_excel_bits() {
        let gamma_rows: [(u64, u64, u64, u64); 11] = [
            // a < 1.0 Wilson-Hilferty cube a * exp(3 * ln(c)) (Proof 1).
            (0x3fee_9691_352d_12ea, 0x3fe9_eda4_0e40_d6d1, 0x3ff0_0000_0000_0000, 0x4005_e147_17bd_5ec3),
            (0x3fed_0ee9_06e2_ef5a, 0x3fe7_00f7_d30d_76c2, 0x3ff0_0000_0000_0000, 0x3ffd_e73b_affa_5e2c),
            // 1.0 < a <= 1.1 poisson_mass <= 1.1 inverse holdouts (Proof 2 Bucket B).
            (0x3fe7_5229_a68b_7652, 0x3ff0_0000_0000_0004, 0x4009_f866_57b7_6ba0, 0x4010_f17e_9577_24bc),
            (0x3fe5_8e6f_9ac9_7738, 0x3ff0_0000_0000_0003, 0x4008_7d38_dc07_c006, 0x400b_6bef_21b1_d7ae),
            (0x3fec_a532_66a5_0e92, 0x3ff0_0000_0000_0003, 0x3ffa_a15e_cd54_821c, 0x400e_07db_d282_7fc8),
            // Damping-without-improvement stop (Proof 2 Buckets D and E).
            (0x3fed_bdc5_0d17_005b, 0x3fd8_687b_7b12_9cf7, 0x3ff4_b714_4760_7aa3, 0x3ffb_dc4e_0488_6909),
            (0x3fef_9063_f6b7_39bb, 0x3fe7_6167_6eb0_e9ce, 0x401f_3b00_0000_c02e, 0x403c_9913_89c5_2349),
            (0x3fed_9ab8_b8da_f6a4, 0x3fdc_5598_b6e8_873a, 0x3feb_3e8d_56ab_50b4, 0x3ff3_c844_0bae_e674),
            (0x3feb_0119_ab30_bef8, 0x3fed_db36_bbd9_6c2b, 0x4003_3abf_fbaf_82d9, 0x4010_d4dc_252b_bf46),
            (0x3fea_7287_8996_325e, 0x3fe6_7c1f_b0b0_ad47, 0x401f_475c_24b3_280f, 0x4023_f9ae_a6a2_cc29),
            (0x3fe9_ecf6_728d_31c8, 0x3fe6_43fc_b549_4ea3, 0x401b_3bb2_1d70_c8b0, 0x4020_2f55_d986_1460),
        ];
        for (p, a, b, expected) in gamma_rows {
            let got = gamma_inv_kernel(f64::from_bits(p), f64::from_bits(a), f64::from_bits(b))
                .unwrap();
            assert_eq!(got.to_bits(), expected, "GAMMA.INV({p:#x}, {a:#x}, {b:#x})");
        }
        // |next - x| <= f64::EPSILON * x without x_cand eval (Proof 2 Buckets C1 and C2).
        let chi_rt_rows: [(u64, u64, u64); 4] = [
            (0x3fe4_c850_bdb3_2700, 0x4045_8000_0000_0000, 0x4043_73e0_1b0b_a871),
            (0x3fea_9f20_3b37_4a96, 0x403e_0000_0000_0000, 0x4036_95c9_8946_a5dd),
            (0x3fec_3b5b_51b2_61af, 0x4035_0000_0000_0000, 0x402b_6508_8ae4_d4d7),
            (0x3fed_5652_4e51_6c1c, 0x403b_0000_0000_0000, 0x4031_8bbe_46b5_20ca),
        ];
        for (q, df, expected) in chi_rt_rows {
            let got = crate::ported::chi_f_t_family::chisq_inv_rt_kernel(
                f64::from_bits(q),
                f64::from_bits(df),
            )
            .unwrap();
            assert_eq!(got.to_bits(), expected, "CHISQ.INV.RT({q:#x}, {df:#x})");
        }
        let chi_inv_rows: [(u64, u64, u64); 2] = [
            (0x3fc3_3374_1214_842c, 0x401c_0000_0000_0000, 0x400a_ddeb_bdfe_a876),
            (0x3fdc_b55c_ccdb_25bd, 0x4024_0000_0000_0000, 0x4021_9848_5306_f46d),
        ];
        for (p, df, expected) in chi_inv_rows {
            let got = crate::ported::chi_f_t_family::chisq_inv_kernel(
                f64::from_bits(p),
                f64::from_bits(df),
            )
            .unwrap();
            assert_eq!(got.to_bits(), expected, "CHISQ.INV({p:#x}, {df:#x})");
        }
    }

    /// At these beta shapes GAMMALN's recurrence rounds 1 + beta to one.
    /// cb21 G1 (Excel 20625) resolves the normalizer on both sides of one.
    /// ax2 beta-end-initial-derivative [1424] and [2148] (Excel 20527)
    /// retain the original series result inside its stated accuracy.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_cdf_tiny_shape_gamma_normalizer_matches_excel() {
        for (x, alpha, beta, expected) in [
            (0x3feffec7bfaa2300, 0x4062d44250b4743f, 0x2746cc43efa13925, 0x27627fb0d4c9e52f),
            (0x3fefff2d5e27c634, 0x404cb4b660ab5615, 0x2351638f41f86f9f, 0x2373f7656d0b8a7d),
            (0x3feffffde7210be9, 0x405bfab85ed4672a, 0x3b242fe5a4c77b4a, 0x3b55831dd4ae0a2d),
            (0x3feffffde7210be9, 0x40add219dde80e07, 0x3afe42bd0b9a4728, 0x3b22e4dfeb21d174),
        ] {
            let cdf = beta_dist_kernel(
                f64::from_bits(x),
                f64::from_bits(alpha),
                f64::from_bits(beta),
                true,
                0.0,
                1.0,
            )
            .unwrap();
            assert_eq!(
                cdf.to_bits(), expected,
                "x={x:#018x} alpha={alpha:#018x} beta={beta:#018x}"
            );
        }
    }

    /// Excel 16.0.20527 (dc-iuwct.50): BETA.INV structural and billion-ULP gross rows
    /// surfaced by the discrepancies bank (`ax2`), plus live Touchstone boundary edges.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_iuwct_50_beta_inv_structural_and_gross_boundaries() {
        // 1. bfrac overflow at b >= 2^512 * (a + 2n - 1) / sqrt(n * (a + n - 1))
        //    (ax2/beta-seed-exponents, 800 structural rows + live Touchstone bisected edges).
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3f789374bc6a7efa),
                f64::from_bits(0x3ff0000000000001),
                f64::from_bits(0x5fffffffffffffff),
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits(),
            0x1f52121a985ffcca,
        );
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3f789374bc6a7efa),
                f64::from_bits(0x3ff0000000000001),
                f64::from_bits(0x6000000000000000),
                0.0,
                1.0,
            ),
            Err(WorksheetErrorCode::Num),
        );
        // ax2/beta-seed-exponents $[1684]
        assert_eq!(
            beta_inv_kernel(0.006, 1.0000000000000002, 3.432398830065305e156, 0.0, 1.0),
            Err(WorksheetErrorCode::Num),
        );
        // ax2/beta-seed-exponents $[65] and live Touchstone PDF-overflow edge (0x7d72f8939aa27197/8)
        assert_eq!(
            beta_inv_kernel(0.006, 0.15, f64::from_bits(0x7d72f8939aa27197), 0.0, 1.0),
            Ok(0.0),
        );
        assert_eq!(
            beta_inv_kernel(0.006, 0.15, f64::from_bits(0x7d72f8939aa27198), 0.0, 1.0),
            Err(WorksheetErrorCode::Num),
        );
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3f789374bc6a7efa),
                f64::from_bits(0x3fc3333333333333),
                f64::from_bits(0x7d80000000000000),
                0.0,
                1.0,
            ),
            Err(WorksheetErrorCode::Num),
        );

        // 2. beta_density n - k <= 0 error propagation (ax2/beta-absorbed-inverse 58 rows,
        //    ax2/beta-prior-controls 23 rows).
        for (p, a, b) in [
            (0x3f76b2492e99b060_u64, 0x42f7b6254d824baa_u64, 0x3ff0000000000001_u64), // absorbed $[327]
            (0x3f9dda0d451cf9d9_u64, 0x434ddb2cb42a218e_u64, 0x4000000000000000_u64), // absorbed $[785]
            (0x3fe15e8d0e79251f_u64, 0x3ff0000000000003_u64, 0x434f1b7924d5db6a_u64), // prior $[561]
        ] {
            assert_eq!(
                beta_inv_kernel(f64::from_bits(p), f64::from_bits(a), f64::from_bits(b), 0.0, 1.0),
                Err(WorksheetErrorCode::Num),
                "expected #NUM! for ({p:#x}, {a:#x}, {b:#x})",
            );
        }

        // 3. ax2/beta-prior-controls $[3] (Ext80 a/(a+b*exp(2w))) and $[4] (Ext80 n = st(a+b-2)).
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3fe0000000000001),
                f64::from_bits(0x3ff000001dc7b303),
                f64::from_bits(0x434805f26460ed59),
                1.0,
                100.0,
            )
            .unwrap()
            .to_bits(),
            0x3ff0000000000032,
        );
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3fe00a4b00f095ec),
                f64::from_bits(0x3ff0000001ffffbd),
                f64::from_bits(0x419799a9a3392c51),
                1.0,
                100.0,
            )
            .unwrap()
            .to_bits(),
            0x3ff00000bac41696,
        );
        // Live Touchstone exact x87 double-rounding edges for beta_density n = st(a + b - 2):
        assert_eq!(
            beta_dist_kernel(
                f64::from_bits(0x3feffffffa8e2da7),
                f64::from_bits(0x419799a9a3392c51),
                f64::from_bits(0x3ff0000001ffbfff),
                false,
                0.0,
                1.0,
            ),
            Err(WorksheetErrorCode::Num),
        );
        assert!(
            beta_dist_kernel(
                f64::from_bits(0x3feffffffa8e2da7),
                f64::from_bits(0x419799a9a3392c51),
                f64::from_bits(0x3ff0000001ffc000),
                false,
                0.0,
                1.0,
            )
            .is_ok(),
        );

        // 4. ax2/beta-lower-probability $[231] (700-trial exhaustion -> #NUM!).
        assert_eq!(
            beta_inv_kernel(1.1078772577623568e-31, 292.24366148288243, 1.428573466563099, 0.0, 1.0),
            Err(WorksheetErrorCode::Num),
        );

        // 5. ax2/beta-power-starts $[381] (subnormal LowerPower kept, flushed at publication;
        //    PDF overflow edge at 0x3fc4b54e1a4059d6/7).
        assert_eq!(
            beta_inv_kernel(0.1653057172940107, 0.002537240689259808, 0.8278454102205709, 0.0, 1.0),
            Ok(0.0),
        );
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3fc4b54e1a4059d6),
                0.002537240689259808,
                0.8278454102205709,
                0.0,
                1.0,
            ),
            Err(WorksheetErrorCode::Num),
        );
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3fc4b54e1a4059d7),
                0.002537240689259808,
                0.8278454102205709,
                0.0,
                1.0,
            ),
            Ok(0.0),
        );
    }

    /// Excel 16.0.20527 (dc-iuwct.58): GAMMA.INV 105-trial exhaustion tolerance
    /// (`best_err <= 1e-12 * target`, both `prob` and `comp_prob` arms) and AS 91
    /// `power_seed` sum order `((ln(p) + gammaln(a)) + ln(a)) / a`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_iuwct_58_gamma_inv_structural_and_gross_boundaries() {
        // 1. Five live Touchstone single-bit bisected MAX_TRIALS = 105 edges
        //    (p_err -> #NUM!, p_ok -> x_105 where best_err <= 1e-12 * target).
        //    With Carbon cb23 exact go200 arithmetic, all five single-bit #NUM! -> finite
        //    transitions and all five x_105 answers match live Excel bit-for-bit (0 ULP).
        let edges: [(u64, u64, u64, u64); 5] = [
            // a = 0.0252 (!switch_comp)
            (0x3f99ce075f6fd220, 0x3fefa4e3873b90a2, 0x3fefa4e3873b90a3, 0x3fe3eeb2ef1e000f),
            // a = 0.02055 (!switch_comp)
            (0x3f950b0f27bb2fec, 0x3fefdb099876b81d, 0x3fefdb099876b81e, 0x3ff03121a2dfde85),
            // a = 0.019 (!switch_comp)
            (0x3f9374bc6a7ef9db, 0x3fefe649f3cec807, 0x3fefe649f3cec808, 0x3ff2fedd97d00a21),
            // a = 0.0128 (!switch_comp)
            (0x3f8a36e2eb1c432d, 0x3feffca516ac6df6, 0x3feffca516ac6df7, 0x40029f26191448a4),
            // a = 0.0097 (p > 0.9999, switch_comp = true, target = comp_prob)
            (0x3f83dd97f62b6ae8, 0x3fefff6c4cbc26a1, 0x3fefff6c4cbc26a2, 0x400bdcc7b0943823),
        ];
        for (a_bits, p_err, p_ok, x_ok) in edges {
            let a = f64::from_bits(a_bits);
            assert_eq!(
                gamma_inv_kernel(f64::from_bits(p_err), a, 1.0),
                Err(WorksheetErrorCode::Num),
                "expected #NUM! at p={p_err:#x}, a={a_bits:#x}",
            );
            let got = gamma_inv_kernel(f64::from_bits(p_ok), a, 1.0)
                .expect("expected finite at p_ok")
                .to_bits();
            assert_eq!(
                got, x_ok,
                "expected {x_ok:#x} at p={p_ok:#x}, a={a_bits:#x}, got {got:#x}",
            );
        }

        // 2. Bank structural rows (Group A #NUM!, Group B finite) and 105-step gross rows.
        for (p_bits, a_bits) in [
            (0x3fefa4e36c3bdd1e_u64, 0x3f99ce075f6fd220_u64), // halley[5010]
            (0x3fefe649e3539e41_u64, 0x3f9374bc6a7ef9db_u64), // halley[4903]
            (0x3fefff6c4c8c49c4_u64, 0x3f83dd97f62b6ae8_u64), // cb6[237]
        ] {
            assert_eq!(
                gamma_inv_kernel(f64::from_bits(p_bits), f64::from_bits(a_bits), 1.0),
                Err(WorksheetErrorCode::Num),
            );
        }
        // Group B finite recoveries (all bit-exact with Carbon cb23 go200 arithmetic).
        let got_5008 = gamma_inv_kernel(
            f64::from_bits(0x3fefa4e3c3261e13),
            f64::from_bits(0x3f99ce075f6fd220),
            1.0,
        )
        .expect("halley[5008] must be finite")
        .to_bits();
        assert_eq!(got_5008, 0x3fe3eebdb25852fa, "halley[5008]={got_5008:#x}");
        let got_cb6_244 = gamma_inv_kernel(
            f64::from_bits(0x3fefff6c4cdc47e3),
            f64::from_bits(0x3f83dd97f62b6ae8),
            1.0,
        )
        .expect("cb6[244] must be finite")
        .to_bits();
        assert_eq!(got_cb6_244, 0x400bdcc918e32713, "cb6[244]={got_cb6_244:#x}");

        for (p_bits, a_bits, expected) in [
            (0x3fefef942c5c3563_u64, 0x3f91b71758e21965_u64, 0x3ff6aa4ac43db371_u64), // halley[4829]
            (0x3fefe649f7ff93f5_u64, 0x3f9374bc6a7ef9db_u64, 0x3ff2fedf3efed5cf_u64), // halley[4902]
            (0x3fefeb923ac27462_u64, 0x3f9288ce703afb7f_u64, 0x3ff4d9bbff0238ef_u64), // halley[4866]
            (0x3fefa4e39778f829_u64, 0x3f99ce075f6fd220_u64, 0x3fe3eeb5d9e16df9_u64), // halley[5009]
        ] {
            assert_eq!(
                gamma_inv_kernel(f64::from_bits(p_bits), f64::from_bits(a_bits), 1.0)
                    .unwrap()
                    .to_bits(),
                expected,
                "GAMMA.INV({p_bits:#x}, {a_bits:#x}, 1)",
            );
        }

        // 3. AS 91 power_seed `((ln(p) + gammaln(a)) + ln(a)) / a`: small-shape plateau gross
        //    rows and live Touchstone `a ~ exp(-8)` sum-order separating probes (0 ULP exact).
        for (p_bits, a_bits, expected) in [
            (0x3feffdad4b376a31_u64, 0x3f04062c83ec6f53_u64, 0x3f35ec85ab6bab65_u64), // halley[3955]
            (0x3feffeac9d2f16ed_u64, 0x3ef818990fed1d12_u64, 0x3f40148394102a50_u64), // halley[2604]
            (0x3feffecf145b62b3_u64, 0x3ef7f09ba7583970_u64, 0x3f4f909edec4f7e7_u64), // halley[1868]
            (0x3fefff034d91b21e_u64, 0x3ef63c60040f69a2_u64, 0x3f5f61c9e1d5b3ea_u64), // halley[982]
            (0.9985_f64.to_bits(), 0.0003354_f64.to_bits(), 0x3f7a5a9ce89bedd5_u64), // live (lp+ga)+la vs (lp+la)+ga
            (0.9975_f64.to_bits(), 0.0003355_f64.to_bits(), 0x3f352ceb5a248ca1_u64), // live (lp+ga)+la vs (lp+la)+ga
        ] {
            assert_eq!(
                gamma_inv_kernel(f64::from_bits(p_bits), f64::from_bits(a_bits), 1.0)
                    .unwrap()
                    .to_bits(),
                expected,
                "GAMMA.INV({p_bits:#x}, {a_bits:#x}, 1)",
            );
        }
    }

    /// Excel 16.0.20527.20196 (Carbon cb20 / dc-j9k.71):
    /// - Unified 7-term Goldstein (`goldstein_initial_unit`) across `2 * alpha in [5e10, 2^1000)`
    ///   in `gamma_inv_kernel` and `n >= 5e10` (`z = -norm_s_inv_kernel(p)`) in `chisq_inv_rt_kernel`
    ///   (removing the truncated 3-term `goldstein_cube_from_z` and `|z| <= 2.75` `#NUM!` cliff).
    /// - Unified AS 91 right-tail `power_seed` `((ln(p_comp) + gammaln_excel(a)) + ln(a)) / a`
    ///   in `gamma_halley_unit` (`is_upper_q == true`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb20_goldstein_7term_and_chi_rt_as91_power_seed_match_excel() {
        use crate::ported::chi_f_t_family::chisq_inv_rt_kernel;

        // P9: 7-term Goldstein on GAMMA.INV (2*alpha >= 5e10, large |z|).
        for &(label, p_bits, a_bits, b_bits, expected) in &[
            ("P9_gamma_161", 0x3139_9e31_2db4_bb33_u64, 0x4248_4e65_ce72_cef6_u64, 0x4134_2775_bc67_eeb0_u64, 0x438e_9fb8_31b2_1a07_u64),
            ("P9_gamma_162", 0x300f_c3b1_8a88_ebb4, 0x422c_af07_78fb_9a7b, 0x3eb5_4fea_e050_f03e, 0x40f3_1b6e_b632_eb80),
        ] {
            let got = gamma_inv_kernel(
                f64::from_bits(p_bits),
                f64::from_bits(a_bits),
                f64::from_bits(b_bits),
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "cb20 {label}: got {got:#018x}, expected {expected:#018x}");
        }

        // P9: 7-term Goldstein on CHIINV / CHISQ.INV.RT (5e10 <= df < 2^40, |z| > 2.75).
        // P10 & H8: AS 91 right-tail power_seed `((ln(p_comp) + gammaln(a)) + ln(a)) / a`.
        for &(label, q_bits, df_bits, expected) in &[
            ("P9_chi_171", 0x3aa8_d644_1dcc_75b9_u64, 0x4241_4c13_edaa_8000_u64, 0x4241_4d6c_f7e4_b6c8_u64),
            ("P9_chi_172", 0x3ce3_14cb_c7a5_ee91, 0x4261_2e28_4344_a800, 0x4261_2f63_d3e1_7ae4),
            ("P9_chi_176", 0x3ee7_8576_429f_5b17, 0x4258_cb13_548e_0000, 0x4258_ccd2_2ea0_a272),
            ("P9_chi_177", 0x3ab4_e2a3_75fd_5047, 0x4229_8b8d_dd26_8000, 0x4229_8db4_9dd0_a576),
            ("P10_chi_181", 0x3fef_ff57_d35c_3415, 0x4018_0000_0000_0000, 0x3fc4_76d7_f4f4_27ea),
            ("P10_chi_182", 0x3fef_ffff_ff92_b092, 0x4010_0000_0000_0000, 0x3f14_e91c_5558_28a4),
            ("P10_chi_191", 0x3fef_ffff_ffff_f545, 0x4028_0000_0000_0000, 0x3fa9_3d89_20d2_4712),
            ("P10_chi_192", 0x3fef_ffff_eea7_1b96, 0x4008_0000_0000_0000, 0x3ef9_b8b4_c933_e888),
            ("H8_chi_199", 0x3fef_ffff_ff1d_b45b, 0x4008_0000_0000_0000, 0x3ecc_4862_8a6e_35b4),
            ("H8_chi_202", 0x3fef_ffff_fffe_c35b, 0x4014_0000_0000_0000, 0x3f20_2d04_148d_fb15),
            ("H8_chi_223", 0x3fef_9e51_58c4_84e1, 0x4014_0000_0000_0000, 0x3fe3_262d_fc34_5476),
            ("H8_chi_224", 0x3fef_ffff_ffff_c4b2, 0x4014_0000_0000_0000, 0x3f10_8dcb_962a_79ef),
        ] {
            let got = chisq_inv_rt_kernel(f64::from_bits(q_bits), f64::from_bits(df_bits))
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "cb20 {label}: got {got:#018x}, expected {expected:#018x}");
        }
    }

    /// Excel 16.0.20625.20108 (Touchstone ws2 R1-R4, frozen SHA-256 7523404f / 866b6f17):
    /// 1. `gratio` go200 stores `excel_exp(gammaln_excel(a))` to binary64 and returns `#DIV/0!`
    ///    when it overflows (`a <= 0x0003_ffff_ffff_ffda`, `gammaln >= 0x4086_2e42_fefa_39f0`),
    ///    1-ULP separated from `0x0003_ffff_ffff_ffdb` across `GAMMA.DIST`, `GAMMADIST`,
    ///    `BETA.DIST`, and `BETADIST` (including `bgrat_150` and `bup_140` where `r == 0`).
    /// 2. `GAMMA.DIST`/`GAMMADIST`/`BETA.DIST`/`BETADIST`/`BETA.INV`/`BETAINV` reject shape/scale
    ///    arguments strictly below `2^-1026` (`0x0001_0000_0000_0000`) with `#NUM!`, 1-ULP
    ///    separated from `0x0000_ffff_ffff_ffff`, while `GAMMA.INV`/`GAMMAINV` accept subnormals
    ///    down to `2^-1074` (`#DIV/0!` on subnormal `alpha`, `0.0` on subnormal `beta`).
    /// 3. Subnormal divisor flushes at `DBL_MIN` (`GAMMA.DIST` scale `b`, `GAMMA.INV` shape `a`,
    ///    `BETA.DIST` `a + b` in `b / (a + b)`) and `bgrat` `r == 0` retains `exp(g) * q`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ymjf_2_156_gratio_go200_overflow_and_subnormal_shapes_match_excel() {
        use crate::value::{CalcValue, NumericMode, WorksheetErrorCode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        let eval = |name: &str, args: &[CalcValue]| -> Result<u64, WorksheetErrorCode> {
            let target = catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap_or_else(|e| panic!("unknown function {name}: {e:?}"));
            let mut prepared = SliceArgs(args);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let value = invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{name}({args:?}) faulted: {fault:?}"));
            if let Some(err) = value.as_error() {
                Err(err)
            } else if let Some(n) = value.as_number() {
                Ok(n.to_bits())
            } else {
                panic!("{name}({args:?}) unexpected value {value:?}");
            }
        };
        let n = |bits: u64| CalcValue::number(f64::from_bits(bits));
        let f = |v: f64| CalcValue::number(v);
        let b = CalcValue::logical;

        const DBL_MIN: u64 = 0x0010_0000_0000_0000;
        const MAX_SUB: u64 = 0x000f_ffff_ffff_ffff;
        const HALF_DBL_MIN: u64 = 0x0008_0000_0000_0000;
        const HALF_DBL_MIN_M1: u64 = 0x0007_ffff_ffff_ffff;
        const GO200_OK: u64 = 0x0003_ffff_ffff_ffdb;
        const GO200_OVF: u64 = 0x0003_ffff_ffff_ffda;
        const TWO_M1025: u64 = 0x0002_0000_0000_0000;
        const CUT_OK: u64 = 0x0001_0000_0000_0000;
        const CUT_NUM: u64 = 0x0000_ffff_ffff_ffff;
        const X_A2: u64 = 0x3fef_ffff_ffff_fffc; // 1 - 2^-50
        const ONE: u64 = 0x3ff0_0000_0000_0000;
        const HALF: u64 = 0x3fe0_0000_0000_0000;
        const ZERO: u64 = 0x0000_0000_0000_0000;

        // 1. Exact 1-ULP go200 overflow cliff (0x0003_ffff_ffff_ffdb -> 0x0003_ffff_ffff_ffda)
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), n(GO200_OK), f(1.0), b(true)]), Ok(ONE));
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), n(GO200_OVF), f(1.0), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMADIST", &[f(0.5), n(GO200_OK), f(1.0), b(true)]), Ok(ONE));
        assert_eq!(eval("GAMMADIST", &[f(0.5), n(GO200_OVF), f(1.0), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), n(GO200_OVF), f(1.0), b(false)]), Ok(ZERO));
        assert_eq!(eval("GAMMA.DIST", &[f(1.09), n(TWO_M1025), f(1.0), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.DIST", &[f(1.1), n(TWO_M1025), f(1.0), b(true)]), Ok(ONE));

        // Same 1-ULP cliff through BETA.DIST / BETADIST bgrat_150 & bup_140 -> gratio go200
        assert_eq!(eval("BETA.DIST", &[n(X_A2), f(20.0), n(GO200_OK), b(true)]), Ok(ZERO));
        assert_eq!(eval("BETA.DIST", &[n(X_A2), f(20.0), n(GO200_OVF), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("BETADIST", &[n(X_A2), f(20.0), n(GO200_OK)]), Ok(ZERO));
        assert_eq!(eval("BETADIST", &[n(X_A2), f(20.0), n(GO200_OVF)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("BETA.DIST", &[f(1e-300), n(GO200_OK), f(20.0), b(true)]), Ok(ONE));
        assert_eq!(eval("BETA.DIST", &[f(1e-300), n(GO200_OVF), f(20.0), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("BETA.DIST", &[n(X_A2), f(2.0), n(GO200_OK), b(true)]), Ok(ZERO));
        assert_eq!(eval("BETA.DIST", &[n(X_A2), f(2.0), n(GO200_OVF), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("BETA.DIST", &[f(0.99), f(20.0), n(TWO_M1025), b(true)]), Err(WorksheetErrorCode::Div0));

        // bgrat r == 0 retains exp(g) * q when z >= 1.1 (gratio_cf)
        for &b_bits in &[DBL_MIN, 0x0004_0000_0000_0000, TWO_M1025] {
            assert_eq!(eval("BETA.DIST", &[f(0.8), f(20.0), n(b_bits), b(true)]), Ok(0x3950_bb74_8ba3_df95));
            assert_eq!(eval("BETA.DIST", &[f(0.9), f(20.0), n(b_bits), b(true)]), Ok(0x3984_cb44_ef4d_8839));
        }

        // 2. Exact 1-ULP domain cutoff 2^-1026 (0x0001_0000_0000_0000 vs 0x0000_ffff_ffff_ffff)
        assert_eq!(eval("GAMMA.DIST", &[f(2.0), n(CUT_OK), f(1.0), b(true)]), Ok(ONE));
        assert_eq!(eval("GAMMA.DIST", &[f(2.0), n(CUT_NUM), f(1.0), b(true)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), n(CUT_OK), f(1.0), b(false)]), Ok(ZERO));
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), n(CUT_NUM), f(1.0), b(false)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), f(0.25), n(CUT_OK), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), f(0.25), n(CUT_NUM), b(true)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("GAMMADIST", &[f(2.0), n(CUT_OK), f(1.0), b(true)]), Ok(ONE));
        assert_eq!(eval("GAMMADIST", &[f(2.0), n(CUT_NUM), f(1.0), b(true)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("BETA.DIST", &[f(0.5), n(CUT_OK), f(1.0), b(true)]), Ok(ONE));
        assert_eq!(eval("BETA.DIST", &[f(0.5), n(CUT_NUM), f(1.0), b(true)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("BETA.DIST", &[f(0.5), f(1.0), n(CUT_OK), b(true)]), Ok(ZERO));
        assert_eq!(eval("BETA.DIST", &[f(0.5), f(1.0), n(CUT_NUM), b(true)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("BETADIST", &[f(0.5), n(CUT_OK), f(1.0)]), Ok(ONE));
        assert_eq!(eval("BETADIST", &[f(0.5), n(CUT_NUM), f(1.0)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("BETA.DIST", &[f(0.5), n(CUT_OK), f(20.0), b(false)]), Ok(ZERO));
        assert_eq!(eval("BETA.DIST", &[f(0.5), n(CUT_NUM), f(20.0), b(false)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("BETA.INV", &[f(0.5), f(20.0), n(CUT_OK)]), Ok(HALF));
        assert_eq!(eval("BETA.INV", &[f(0.5), f(20.0), n(CUT_NUM)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("BETAINV", &[f(0.5), f(20.0), n(CUT_OK)]), Ok(HALF));
        assert_eq!(eval("BETAINV", &[f(0.5), f(20.0), n(CUT_NUM)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("BETA.INV", &[f(0.5), n(CUT_OK), f(20.0)]), Err(WorksheetErrorCode::Num));
        for name in ["BETA.INV", "BETAINV"] {
            assert_eq!(eval(name, &[n(CUT_NUM), f(10.0), f(0.2)]), Err(WorksheetErrorCode::Num));
            assert_eq!(eval(name, &[n(CUT_OK), f(10.0), f(0.2)]), Ok(0x398d_95c4_a924_1911));
        }

        // GAMMA.INV / GAMMAINV accept subnormals below 2^-1026
        assert_eq!(eval("GAMMA.INV", &[f(0.5), n(DBL_MIN), f(1.0)]), Ok(ZERO));
        assert_eq!(eval("GAMMA.INV", &[f(0.5), n(MAX_SUB), f(1.0)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.INV", &[f(0.5), n(CUT_NUM), f(1.0)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMAINV", &[f(0.5), n(CUT_NUM), f(1.0)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.INV", &[f(0.5), f(0.25), n(CUT_NUM)]), Ok(ZERO));

        // 3. Subnormal divisor edges at DBL_MIN
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), f(0.25), n(DBL_MIN), b(true)]), Ok(ONE));
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), f(0.25), n(MAX_SUB), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.DIST", &[f(0.5), f(0.25), n(MAX_SUB), b(false)]), Err(WorksheetErrorCode::Num));
        // B11-arrays: at x = 0, a subnormal scale beta >= 2^-1026 still divides as zero in the
        // cumulative branch (`=GAMMA.DIST(0,1,2^-1024,TRUE)` -> #DIV/0!).
        assert_eq!(eval("GAMMA.DIST", &[f(0.0), f(1.0), n(0x0004_0000_0000_0000), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMADIST", &[f(0.0), f(1.0), n(0x0004_0000_0000_0000), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.DIST", &[f(0.0), f(0.5), n(CUT_OK), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.DIST", &[f(0.0), f(2.0), n(MAX_SUB), b(true)]), Err(WorksheetErrorCode::Div0));
        assert_eq!(eval("GAMMA.DIST", &[f(0.0), f(1.0), n(CUT_NUM), b(true)]), Err(WorksheetErrorCode::Num));
        assert_eq!(eval("GAMMA.DIST", &[f(0.0), f(1.0), n(DBL_MIN), b(true)]), Ok(ZERO));
        assert_eq!(eval("BETA.DIST", &[f(0.5), n(HALF_DBL_MIN), n(HALF_DBL_MIN), b(true)]), Ok(HALF));
        assert_eq!(eval("BETA.DIST", &[f(0.5), n(HALF_DBL_MIN_M1), n(HALF_DBL_MIN_M1), b(true)]), Err(WorksheetErrorCode::Div0));
    }

    /// Excel 16.0.20625.20108 (Carbon cb27 Suite 1 slice `S1c`, frozen SHA-256 964e2f89, dc-j9k.70):
    /// `beta_newton_lower` tracks `best_x` strictly (`err_df < best_err`, never `<=`); inclusive
    /// `<=` misses all six controls by 6..70 ULP while strict `<` matches bit-for-bit.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb27_beta_inv_strict_best_x_tracking_matches_excel() {
        for &(p, a, b, expected) in &[
            (0x1de0_3555_483e_620d_u64, 0x4022_0e03_d862_2520_u64, 0x4037_dfc6_5d46_ba22_u64, 0x3bfd_a9c0_f87f_7053_u64),
            (0x3fd6_40a0_9004_2cba, 0x3f9e_8510_8520_2739, 0x3f91_f8b2_60a8_1df8, 0x3fba_5d1c_4c2c_3d69),
            (0x1732_b404_f85d_297d, 0x4021_fbb4_03e2_bb31, 0x402f_848e_8444_f6a1, 0x3b43_5315_6989_d5fb),
            (0x16e1_9787_931a_ac56, 0x4026_992d_bdf9_a33a, 0x4024_5091_25e7_a26b, 0x3c33_98e6_5c13_2b53),
            (0x1760_d407_b0f5_58ac, 0x401c_ec99_e261_0085, 0x4005_b667_57c0_1ba4, 0x3a48_7582_314f_0a02),
            (0x1a22_596f_f09d_c9d8, 0x400a_05ef_6e09_7bc7, 0x4029_e6c7_5fda_f8a3, 0x3422_60ae_ec18_da23),
        ] {
            let got = beta_inv_kernel(
                f64::from_bits(p),
                f64::from_bits(a),
                f64::from_bits(b),
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                got, expected,
                "cb27 S1c BETA.INV({p:#018x}, {a:#018x}, {b:#018x}): got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    /// Excel 16.0.20625 (Touchstone, fc8, dc-j9k.559): BETA.INV(p, 40, b) is #NUM! for b from 1e155 on, and also
    /// where the lower-tail start exp(...) underflows to zero (p tiny, b >= 1e303); before, those answered the
    /// 1e-6 endpoint start (7 of 36 rows of the p x b grid). A first shape below 1 keeps the 1e-6 start.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_559_beta_inv_underflowing_start_with_a_huge_second_shape() {
        let num = Err(WorksheetErrorCode::Num);
        for (p, b) in [
            (1e-300, 1e303),
            (1e-300, 1e305),
            (1e-300, 1e306),
            (1e-300, 1e307),
            (1e-100, 1e306),
            (1e-100, 1e307),
            (1e-40, 1e307),
        ] {
            assert_eq!(beta_inv_kernel(p, 40.0, b, 0.0, 1.0), num, "p={p:e} b={b:e}");
        }
        assert_eq!(
            beta_inv_kernel(0.25, f64::from_bits(0x20094c583ada5b53), 1e10, 0.0, 1.0).unwrap().to_bits(),
            0x3eb0c6f7a0b5ed8d
        );
    }

    /// Excel 16.0.20625 (dc-j9k.732, sweep seed 15615026059457534763): BETA.INV(0.5924, 9.16e307, 1, 1.5e-7, 3883.83)
    /// answers 1941.9166273503774 (z = 0.5): the reflected shapes are (1, 9.16e307), where 2b is still
    /// finite but the A&S ratio overflows.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_732_beta_inv_reflected_unit_first_shape_with_a_huge_second_shape() {
        let f = f64::from_bits;
        let got = beta_inv_kernel(f(0x3fe2f52ef79ac3f4), f(0x7fe04d51f1a5e2e4), 1.0, f(0x3e7ad7f29abcaf48), f(0x40ae57aaa058d6f7));
        assert_eq!(got.map(f64::to_bits), Ok(0x409e57aaa05c31f6));
    }

    /// Excel 16.0.20527 (dc-j9k.558-561): BETA.INV answers #NUM! when the (reflected) first shape's
    /// square leaves the binary64 range: a*a overflows (a >= 2^512) or 10/(a*a) overflows
    /// (a < 2.3585344276198308e-154, with a large second shape). Edges bisected in Touchstone.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_558_beta_inv_first_shape_square_range() {
        let f = f64::from_bits;
        let inv = |p: f64, a: f64, b: f64| beta_inv_kernel(p, a, b, 0.0, 1.0);
        let num = Err(WorksheetErrorCode::Num);
        assert_eq!(inv(0.25, f(0x5fefffffffffffff), 1.0).unwrap().to_bits(), 0x3feffffde7210be9);
        assert_eq!(inv(0.25, f(0x5ff0000000000000), 1.0), num);
        assert_eq!(inv(0.25, f(0x5ff0000000000000), 0.5), num);
        assert_eq!(inv(0.25, f(0x5ff0000000000000), 1e300), num);
        assert_eq!(inv(0.25, 1e300, 1e300), num);
        // Upper probabilities reflect: the second shape plays the first.
        assert_eq!(inv(0.75, 1.0, 1e200), num);
        assert_eq!(inv(0.75, 1e200, 1.0).unwrap().to_bits(), 0x3ff0000000000000);
        assert_eq!(inv(0.25, f(0x20094c583ada5b52), 1e10), num);
        assert_eq!(inv(0.25, f(0x20094c583ada5b53), 1e10).unwrap().to_bits(), 0x3eb0c6f7a0b5ed8d);
        assert_eq!(inv(0.25, 1e-160, 1e100), num);
        assert_eq!(inv(0.75, 1e-200, 1e30).unwrap().to_bits(), 0x3fe0000000000000);
        // Fuzz representatives dc-j9k.558, .560, .561 (dc-j9k.559's huge second shape stays open).
        assert_eq!(inv(f(0x3fd0000000000000), f(0x7fd4038bf534d068), f(0x7f8311010084cf1b)), num);
        let five = |p: u64, a: u64, b: u64, lo: u64, hi: u64| {
            beta_inv_kernel(f(p), f(a), f(b), f(lo), f(hi))
        };
        assert_eq!(five(0x0010000000000001, 0x0010000000000000, 0x3ff8000000000000, 0x3fb999999999999a, 0x4000000000000000), num);
        assert_eq!(five(0x3fdd97827c1998b0, 0x7fb3c3acfab6ce1e, 0x7fc03562a6521aa3, 0xc053c8f68b61246b, 0x3ff0000000000000), num);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_inverse_iteration_limit_and_stalled_step_match_excel() {
        // Excel 16.0.20625 through Touchstone (dc-j9k.676, dc-j9k.678): None is #NUM!.
        let rows: [(f64, f64, f64, Option<u64>); 16] = [
            // dc-n4jwx. The sign product rounds to zero or flushes as a subnormal.
            (3.7e-255, 2.25, 1.35, Some(0x28706d5cc886aadd)),
            (7.249828853847344e-229, 4.468952406976675, 49.74621756609805, Some(0x350fd1f6cf6176e5)),
            // A damped step brings the bound below the stopping threshold.
            (8.49543197218081e-229, 1.7051659437529711, 42.44165373708477, Some(0x23d8d7a048e2c9f0)),
            (1e-228, 30.9, 1e-10, Some(0x3e7a6d3a25bbfa11)),
            (1e-229, 30.9, 1e-10, None),
            (1e-250, 5.0, 1e-10, Some(0x360021bec6dfb1e6)),
            (1e-220, 30.9, 1e-06, Some(0x3e81cd3e28b7f117)),
            (1e-240, 30.9, 1e-06, None),
            (8.854136092201444e-83, 2.0, 1e-300, None),
            (4.88854323216571e-256, 5.0, 1e-300, None),
            (3.114446291056572e-178, 19.918183748849444, 1e-300, None),
            (1e-88, 0.1, 1e-300, None),
            (0.1, 5.0, 1e-20, Some(0x3feffffde7210be9)),
            (0.5, 5.0, 1e-27, Some(0x3feffffde7210be9)),
            (1e-05, 5.0, 1e-24, Some(0x3feffffde7210be9)),
            (0.09999999999999998, 100.0, 1e-20, Some(0x3feffffde7210be9)),
        ];
        for (p, a, b, want) in rows {
            let got = beta_inv_kernel(p, a, b, 0.0, 1.0).ok().map(f64::to_bits);
            assert_eq!(got, want, "BETAINV({p:e}, {a}, {b:e})");
        }
        // dc-j9k.678's representative (a lower bound of -1.6e63).
        let rep = beta_inv_kernel(
            f64::from_bits(0x01d0f0c985779e40),
            f64::from_bits(0x403ec93d92a6ab49),
            f64::from_bits(0x3db7b9284b7592c3),
            f64::from_bits(0xcd0f3c798ee4dfa0),
            1.0,
        );
        assert!(rep.is_err());
    }

    /// Excel 16.0.20625.20142 (Touchstone Probe 3, frozen SHA-256 163902752a504020, dc-7me49):
    /// In `bup_140` (`a <= 15, b <= 1` shifted by 20 before `bgrat`), Excel's `bgrat` stops its
    /// recurrence at `|d_k j_k| <= eps * summ` on its own asymptotic sum (`20/20` on out-of-sample
    /// `G1`/`G2`), rather than diluting the stopping bound by `w / u` (`0/20`), and stores
    /// `u * summ` to `binary64` before adding `w`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_bgrat_stops_on_own_sum_without_bup_seed_dilution() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        let target = catalogue()
            .resolve_surface(Notation::Call, "BETA.DIST")
            .expect("BETA.DIST surface");
        for &(label, x, a, b, expected) in &[
            // 4 bup_140 witness-bank rows previously -1 ULP off when bound included + w/u:
            ("ax3-frac-asym-758", 0x3fe8_4068_7dd7_10c1_u64, 0x4027_82b2_9003_e032_u64, 0x3fe7_2c3e_9134_4c4d_u64, 0x3f95_ec8b_6eda_ff3f_u64),
            ("ax3-sum-stores-326", 0x3fe8_eb60_f0c2_f087, 0x402c_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3f81_d712_5722_c613),
            ("ax3-shift-len-22", 0x3fe9_e2a8_05e4_f613, 0x4023_0000_0000_0000, 0x3fd0_0000_0000_0000, 0x3f93_303f_7e23_45b6),
            ("ax3-coeff-ord-1620", 0x3fea_81ca_8ae7_6cfc, 0x401c_0000_0000_0000, 0x3fd0_0000_0000_0000, 0x3fa8_31c8_915a_82bb),
            // Out-of-sample Probe 3 G1 (separates no_l from both eps=2^-52+l and eps=2^-53+l):
            ("probe3-G1_00", 0x3feb_2a83_f4b8_2a1c, 0x402a_8b38_1b68_f97d, 0x3fe0_0000_0000_0000, 0x3fa3_e555_b57d_d038),
            ("probe3-G1_01", 0x3fe8_3866_d765_c596, 0x4022_778b_c4e3_3c9b, 0x3fe8_0000_0000_0000, 0x3fa8_4d05_453a_721d),
            ("probe3-G1_02", 0x3fe7_cf09_2d70_92cc, 0x4026_a3a0_b825_3be5, 0x3fe8_0000_0000_0000, 0x3f95_4a3b_fbce_06fb),
            // Out-of-sample Probe 3 G2:
            ("probe3-G2_00", 0x3fe9_735b_4789_4b9f, 0x4025_63ff_7645_8fe6, 0x3fd0_0000_0000_0000, 0x3f86_4a44_e820_b57c),
            ("probe3-G2_01", 0x3fe9_53d6_a52e_101d, 0x4026_78ef_d837_f9ae, 0x3fd0_0000_0000_0000, 0x3f81_e86c_e5cf_2fff),
        ] {
            let args = [
                CalcValue::number(f64::from_bits(x)),
                CalcValue::number(f64::from_bits(a)),
                CalcValue::number(f64::from_bits(b)),
                CalcValue::logical(true),
            ];
            let mut prepared = SliceArgs(&args);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let got = invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{label} faulted: {fault:?}"))
                .as_number()
                .expect("numeric BETA.DIST")
                .to_bits();
            assert_eq!(
                got, expected,
                "{label} BETA.DIST({x:#018x}, {a:#018x}, {b:#018x}, TRUE): got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_step2_inverse_callers_stirling_exp_running_and_expm1() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        let beta_inv = catalogue()
            .resolve_surface(Notation::Call, "BETA.INV")
            .expect("BETA.INV surface");
        let betainv = catalogue()
            .resolve_surface(Notation::Call, "BETAINV")
            .expect("BETAINV surface");
        let finv_rt = catalogue()
            .resolve_surface(Notation::Call, "F.INV.RT")
            .expect("F.INV.RT surface");

        for &(label, p, a, b, expected) in &[
            ("prior-692", 0x3fde_da53_121b_17c0_u64, 0x3ff0_0000_05f3_0879_u64, 0x4379_39d7_f60e_51d9_u64, 0x3c5a_aa5c_e3df_aa33_u64),
            ("prior-545", 0x3fde_dca8_ab20_1a68, 0x3ff0_0000_0021_b146, 0x4382_06fe_085d_e935, 0x3c52_aa1c_91a7_692c),
            ("prior-537", 0x3fdf_1a77_1735_831a, 0x3ff0_0000_0013_8620, 0x4351_b3d8_9e65_b3ed, 0x3c83_3778_2945_c676),
            ("prior-458", 0x3fdf_46ca_1b85_7407, 0x3ff0_0000_0000_661a, 0x4321_a45a_94ea_7760, 0x3cb3_77a8_8b19_3893),
            ("prior-503", 0x3fdf_8974_7c41_1f81, 0x3ff0_0000_0000_00ee, 0x4352_62ae_dd48_eadf, 0x3c82_de7b_33bf_6af3),
            ("prior-656", 0x3fdf_c5fa_20bf_92a8, 0x3ff0_000b_3a54_9ddf, 0x433f_9101_e899_53e2, 0x3c96_41b8_0755_08e6),
            ("lower-321", 0x0af2_0913_b8f7_eeac, 0x4000_e5ef_317d_08cf, 0x3ff2_1ec6_1503_cc16, 0x26d6_67f7_93bf_967a),
            ("lower-182", 0x0b6b_2bb5_531f_d8c4, 0x4000_06bc_4f7c_f2b3, 0x4065_1ab7_7eaf_523d, 0x2549_7207_b3a8_fa65),
            ("unit-272",  0x3f71_82a2_677c_8b80, 0x3ff0_0000_0000_0000, 0x3f82_88dc_0fa9_a09c, 0x3fd8_2284_0c1c_0867),
            ("unit-309",  0x3f84_f27e_fd69_b3c0, 0x3ff0_0000_0000_0000, 0x3f8f_641f_f93f_fe0c, 0x3fdf_4653_2e25_9c68),
        ] {
            let args = [
                CalcValue::number(f64::from_bits(p)),
                CalcValue::number(f64::from_bits(a)),
                CalcValue::number(f64::from_bits(b)),
            ];
            let mut prepared = SliceArgs(&args);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let got = invoke(beta_inv, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{label} faulted: {fault:?}"))
                .as_number()
                .expect("numeric BETA.INV")
                .to_bits();
            assert_eq!(got, expected, "{label}: got {got:#018x}, expected {expected:#018x}");
        }

        {
            let args = [
                CalcValue::number(f64::from_bits(0x3fef_ac36_040a_5931)),
                CalcValue::number(f64::from_bits(0x3f8f_641f_f93f_fe0c)),
                CalcValue::number(1.0),
                CalcValue::number(-100.0),
                CalcValue::number(13.0),
            ];
            let mut prepared = SliceArgs(&args);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let got = invoke(beta_inv, &mut prepared, &mut services, &mut scratch)
                .expect("publish-309")
                .as_number()
                .expect("numeric BETA.INV")
                .to_bits();
            assert_eq!(got, 0xc045_1c15_6ebd_3414);
        }

        {
            let args = [
                CalcValue::number(f64::from_bits(0x3fe2_401a_754e_8f47)),
                CalcValue::number(f64::from_bits(0x3fb2_324e_9ba4_e0d6)),
                CalcValue::number(f64::from_bits(0x3fb9_39c9_8ef9_a29e)),
            ];
            let mut prepared = SliceArgs(&args);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let got = invoke(betainv, &mut prepared, &mut services, &mut scratch)
                .expect("cb3-662")
                .as_number()
                .expect("numeric BETAINV")
                .to_bits();
            assert_eq!(got, 0x3fdb_231e_70e3_dd3e);
        }
        {
            let args = [
                CalcValue::number(f64::from_bits(0x3fe7_ab5a_e15a_f23a)),
                CalcValue::number(f64::from_bits(0x41e7_3cd9_6bc0_0000)),
                CalcValue::number(2.0),
            ];
            let mut prepared = SliceArgs(&args);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let got = invoke(finv_rt, &mut prepared, &mut services, &mut scratch)
                .expect("finv-rt-1499")
                .as_number()
                .expect("numeric F.INV.RT")
                .to_bits();
            assert_eq!(got, 0x3fe7_c71b_a3c2_e974);
        }
    }

    /// Excel 16.0.20625.20142 (dc-7me49, Touchstone Probe 8 frozen SHA-256 `35ab6ab539e88472`,
    /// 32/32 out-of-sample across `y > 0.99` and `0.71 <= y < 0.99`, and 710/710 Newton trajectory
    /// evaluations): the recurrence above 0.99 evaluates the density at
    /// the supplied complement with exchanged shapes. This keeps the tiny
    /// coordinate through the Newton search (dc-7me49, dc-v6m2c).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_beta_density_complement_above_099_and_tiny_shape_betainv() {
        for &(x, a, b, expected) in &[
            // Out-of-sample Probe 8 separators spanning both sides of y = 0.99 (x = 0.01):
            (0x3f74_64e1_c454_b1e8_u64, 0x3f8f_1d69_07b7_512b_u64, 0x3f8f_9275_30a0_1385_u64, 0x3fdd_c07d_00c0_ea9c_u64),
            (0x3f80_a9b8_e7d7_fe20,     0x3f8f_1d69_07b7_512b,     0x3f8f_9275_30a0_1385,     0x3fdd_f9e3_270b_3f20),
            (0x3f7e_421a_5720_6449,     0x3f8f_1d69_07b7_512b,     0x3f8f_9275_30a0_1385,     0x3fdd_ee8d_353d_8d38),
            (0x3f7c_7e55_5575_c561,     0x3f8f_1d69_07b7_512b,     0x3f8f_9275_30a0_1385,     0x3fdd_e782_9b0a_504e),
            (0x3f8c_a0a0_77c8_0176,     0x3f8f_1d69_07b7_512b,     0x3f8f_9275_30a0_1385,     0x3fde_39ea_5c97_0226),
            (0x3f88_1b10_7493_a178,     0x3f8f_1d69_07b7_512b,     0x3f8f_9275_30a0_1385,     0x3fde_257a_14e5_2d2c),
            // Newton trajectory bup_140 iterates:
            (0x3f53_76f6_b6fe_16f9,     0x3f8f_1d69_07b7_512b,     0x3f8f_9275_30a0_1385,     0x3fdd_1c0c_96af_56ae),
            (0x3f6b_ebb6_5d46_49a2,     0x3f8f_1d69_07b7_512b,     0x3f8f_9275_30a0_1385,     0x3fdd_9494_5e74_e73c),
            (0x3e9d_77f2_aa2e_b956,     0x3f7a_b55a_8d95_b081,     0x3f86_1412_4fde_a059,     0x3fe2_2057_0f6b_42c8),
        ] {
            let got = beta_dist_kernel(
                f64::from_bits(x),
                f64::from_bits(a),
                f64::from_bits(b),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "BETA.DIST x={x:#018x}");
        }

        for &(label, p, a, b, expected) in &[
            ("damp-10",  0x3fd0_f15e_29b9_c9fc_u64, 0x3f7a_b55a_8d95_b081_u64, 0x3f86_1412_4fde_a059_u64, 0x3417_f499_fe4c_e68f_u64),
            ("damp-138", 0x3fda_2f4f_159a_28c8,     0x3f7c_2846_7b8b_4d0a,     0x3f97_7644_796f_1d5f,     0x37a5_edf8_23ba_fb12),
            ("damp-347", 0x3fdd_ae2d_47ef_1858,     0x3f71_16a0_8ae5_b3c3,     0x3f8d_b807_8cdc_5647,     0x34c8_db56_4161_f6e5),
            ("mid-44",   0x3fdd_1de6_f796_feed,     0x3f7b_374c_c29a_dbba,     0x3f8a_9acc_acd8_4012,     0x3ad9_525c_394b_3821),
            ("mid-104",  0x3fdd_b0b2_31f0_c5ff,     0x3f7c_00c5_c2f8_7e25,     0x3f97_2e28_f7cc_d63f,     0x3947_93f5_d8f0_003f),
            ("mid-422",  0x3fdd_9a68_8532_9dfc,     0x3f8f_1d69_07b7_512b,     0x3f8f_9275_30a0_1385,     0x3f6d_5dba_b963_a0f2),
            ("mid-106",  0x3fdf_4feb_33c0_1b6a,     0x3f88_fe72_1f69_e9ea,     0x3f8d_4007_d3b1_f1df,     0x3f36_219e_5201_038e),
        ] {
            let got = beta_inv_kernel(
                f64::from_bits(p),
                f64::from_bits(a),
                f64::from_bits(b),
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "{label}");
        }
    }

    /// Excel 16.0.20625.20142 (dc-7me49, Touchstone Probe 6 frozen SHA-256 `a6caf00d79bc3869`,
    /// 37/37 across `BETA.DIST(3/32, 13, b, TRUE)` for `b = 1..=37`, including `sx1` `hi.rows[367]`
    /// at `b = 37`): `bup_160` sums `w_bup + w_bpser` in x87 PC=64 (`excel_x87_add`) rather than
    /// SSE2 binary64, matching Excel at `b = 35, 36, 37` where `w_bup` (`2^-12`) sits 33 binades
    /// above `w_bpser` (`2^-45`) and PC=64 double-rounds up to even.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_bup160_x87_addition_matches_sx1_367_ladder() {
        for &(b, expected) in &[
            (33.0_f64, 0x3f27_03a8_3cae_a967_u64),
            (34.0,     0x3f2d_570b_03f3_bcfe),
            (35.0,     0x3f32_8c49_d423_82c2),
            (36.0,     0x3f37_4473_422f_5476),
            (37.0,     0x3f3c_f84f_fc7d_9c8c),
        ] {
            let got = beta_dist_kernel(3.0 / 32.0, 13.0, b, true, 0.0, 1.0)
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "b={b}");
        }
    }
}
