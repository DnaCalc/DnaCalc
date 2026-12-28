//! EXPON.DIST, BINOM.DIST, BINOM.DIST.RANGE, BINOM.INV, POISSON.DIST, HYPGEOM.DIST and
//! NEGBINOM.DIST: a clean-room implementation (dc-96l.3), written without reading the code it
//! replaces, from the published method and from measurements of Excel.
//!
//! # Sources
//!
//! - C. Loader, "Fast and Accurate Computation of Binomial Probabilities" (2000): the saddle-point
//!   form of the binomial and Poisson masses, the deviance `x ln(x/np) + np - x` and its series in
//!   `v = (x - np)/(x + np)`, the Stirling error `ln n! - (n + 1/2) ln n + n - ln sqrt(2 pi)`, the
//!   hypergeometric mass as a ratio of three binomial masses and the negative binomial as
//!   `s/(s+f)` times a binomial mass.
//! - BINOM.INV advances past the equal cumulative boundaries recorded in the W111 bank.
//!
//! # What was measured in Excel (16.0, 64-bit)
//!
//! The argument rules (truncation of counts, which out-of-range arguments are #NUM! and which give
//! 0 or 1), the special cases at p = 0 and p = 1 (BINOM.DIST(0,10,1,FALSE) is #NUM!), the use of
//! Excel's EXP and LN chains, the exponential distribution's cumulative form `-expm1(-lambda x)`,
//! `n ln p` at x = n, and these stages of the masses, each read from Excel's answers (live windows
//! of adjacent doubles and the bank):
//!
//! - The stored exponent: with the normalizer removed, the answers sit on its binary64 grid.
//! - The Stirling error: a table to 6 cut to 16 decimals, ten terms of its series from 7. A shape
//!   that is not whole takes the series from 6 and comes down the recurrence
//!   (`excel_stirling_recurrence`).
//! - The deviance outside its series range: `x/np`, its logarithm, the product with `x` and `np - x`
//!   each stored, then summed.
//! - BINOM.DIST's exponent: `s(n) - s(x) - d(x) - s(n-x) - d(n-x)`, stored after each subtraction.
//! - BINOM.DIST's normalizer and POISSON.DIST's first route: the exponential of a stored difference
//!   with what the stores dropped put back as a factor (`excel_exp_running`,
//!   `excel_exp_compensated`).
//! - The deviance inside its series range: `excel_deviance_series`.
//!
//! - The zero-success mass: EXP of the stored `n ln(1 - p)`, with Excel's internal logarithm of
//!   `1 + u` (`excel_log1p_times`), all 11,901 rows of the bank.

use calc_value::SameBits as _;
use crate::ported::excel_numeric::{
    excel_deviance_series, excel_exp, excel_exp_compensated, excel_exp_running,
    excel_expm1_spilled, excel_log, excel_log1p_times, excel_sqrt_staged,
    excel_stirling_recurrence, excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub,
    gammaln_excel,
};
use crate::value::WorksheetErrorCode;

type R = Result<f64, WorksheetErrorCode>;
const NUM: WorksheetErrorCode = WorksheetErrorCode::Num;

/// `ln(sqrt(2 pi))`, rounded to binary64.
const LN_SQRT_2PI: f64 = 0.9189385332046728;

/// For counts 1 through 6, truncate the Stirling error to 16 decimal places
/// before converting to binary64. For example, s(4) starts 0.020790672103765093…
/// and the table uses 0.0207906721037650. Moving any of these six entries
/// one ulp either way changes beta densities, CDFs and quantiles that match
/// Excel 16.0.20625.20206 (Touchstone, dc-vginn).
const STIRLING_ERROR: [f64; 7] = [
    0.0,
    0.0810614667953272,
    0.0413406959554092,
    0.0276779256849983,
    0.0207906721037650,
    0.0166446911898211,
    0.0138761288230707,
];

/// `stirling_error(n)`: the table below 7 for a whole count, otherwise the ten-term series at
/// `n + k` in `[6, 7)` (at `n` itself from 7) and the recurrence down from it.
///
/// Measured on GAMMA.DIST's density with `x` next to the shape (dc-j9k.5, Excel 16.0.20625,
/// 2026-12-02). There the deviance is a few units of the last place of `s(a)`, the stored exponent
/// `-s(a) - d` moves one double at a time, and the place where the answer steps names the double
/// Excel holds for `s(a)`: 599 shapes, each scanned over 97 values of `x`.
///
/// - The series is GAMMALN's stored form ([`excel_stirling_series_stored`]): 80 of 80 shapes in
///   `[6, 7)`, 90 of 90 shapes from 7 to 1000 that are not whole and 64 of 64 whole shapes from 7
///   to 1000. The same ten terms summed in the registers and stored once held 42, 53 and 48.
/// - The recurrence accumulates `stirling_step(m)` bottom-up across `m < 6` into a stored binary64
///   running sum before adding `stirling_series_stored(m)` ([`excel_stirling_recurrence`]): 360 of
///   360 `GAMMA.DIST` shapes from 1.1 to 6 (`dc-j9k.5`, where a top-down binary64 sum crossed two
///   binades below 1.31 and held 185 of 200 shapes under 2) and 11 of 11 `BETA.INV` prior-control
///   shapes at `a = 1 + eps` (`dc-7me49`).
pub(crate) fn stirling_error(n: f64) -> f64 {
    if n == n.floor() && n < 7.0 {
        return STIRLING_ERROR[n as usize];
    }
    let steps = (6.0 - n.floor()).larger(0.0);
    excel_stirling_recurrence(n, steps)
}

/// Loader's deviance `x ln(x/np) + np - x`. Excel uses the series when the stored
/// `(x - np)/(x + np)` has magnitude at most 0.2 (dc-wt455). Outside it
/// the quotient, its logarithm, the product and `np - x` are each stored and then summed.
pub(crate) fn deviance(x: f64, np: f64) -> f64 {
    if let Some(value) = excel_deviance_series(x, np) {
        return value;
    }
    // The division reads a subnormal expected count as zero here too, though `x / np` may be finite:
    // BINOM.DIST(2, 5, 2^-1025, FALSE) is #NUM! (Excel 16.0.20625.20232, dc-51lkt).
    if np.is_subnormal() {
        return f64::NAN;
    }
    excel_x87_add(
        excel_x87_mul(x, excel_log(excel_x87_div(x, np))),
        excel_x87_sub(np, x),
    )
}

/// Checked Loader deviance, for the beta density and the Poisson mass. An overflowing denominator
/// can give #DIV/0! even when the direct logarithm would be finite
/// (Excel 16.0.20625, dc-j9k.571, dc-j9k.572).
pub(crate) fn deviance_checked(x: f64, np: f64) -> R {
    if let Some(value) = excel_deviance_series(x, np) {
        return if value.is_finite() {
            Ok(value)
        } else {
            Err(NUM)
        };
    }
    // dc-hq2ec: check the stored denominator before taking the direct logarithm.
    if !excel_x87_add(x, np).is_finite() {
        // Excel 16.0.20625 (fuzz dc-j9k.776, bisected to the ULP at x = 2^1023): the series' `2x`
        // overflowing is #NUM!, and it comes before the sum's #DIV/0!. At x = 0x7fdfffffffffffff,
        // where `2x` is finite, the sum's #DIV/0! stands.
        if !(2.0 * x).is_finite() {
            return Err(NUM);
        }
        return Err(WorksheetErrorCode::Div0);
    }
    // dc-fwg2f: with both beta shapes just above 1 the stored expected
    // count n*p can be subnormal even for a normal p. The division reads
    // it as zero, leaving no finite logarithm for the deviance.
    if np.is_subnormal() {
        return Err(NUM);
    }
    // Excel 16.0.20625 (fuzz sweep BETA.DIST densities, pt9a dc-hq2ec): a stored ratio below DBL_MIN
    // is #NUM!, as POISSON.DIST's is (dc-6hlvj). Only huge counts reach it (np > x / DBL_MIN).
    let ratio = excel_x87_div(x, np);
    if x > 0.0 && ratio < f64::MIN_POSITIVE {
        return Err(NUM);
    }
    let value = excel_x87_add(excel_x87_mul(x, excel_log(ratio)), excel_x87_sub(np, x));
    if value.is_finite() {
        Ok(value)
    } else {
        Err(NUM)
    }
}

/// The binomial mass of `x` successes in `n` trials, `0 < p < 1` (Loader's saddle-point form).
///
/// The two end masses come first. Between them a probability below 2^-1026 is zero and so is the
/// mass, also where `n p` is a normal number: BINOM.DIST.RANGE(60, 2^-1026 - 2^-1074, 1) is 0 and at
/// 2^-1026 the mass; BINOM.DIST.RANGE(1, 2^-1074, 1) and BINOM.DIST(1, 1, 2^-1074, FALSE) are 2^-1074,
/// the end mass (Excel 16.0.20625.20232, dc-51lkt).
fn binom_mass(x: f64, n: f64, p: f64, q: f64) -> f64 {
    if x == 0.0 {
        if n == 0.0 {
            return 1.0;
        }
        return excel_exp(excel_log1p_times(n, -p));
    }
    if x == n {
        // With measured binary64 LN/EXP leaves, the R27 large-count readings
        // distinguish the stored PC64 product: all 300 numeric discriminants
        // and 256 controls match that program. Private leaf boundaries stay open.
        return excel_exp(excel_x87_mul(n, excel_log(p)));
    }
    if x < 0.0 || x > n || crate::catalogue::excel_hi16_zero(p) {
        return 0.0;
    }
    excel_exp_running(binom_exponent(x, n, p, q), &binom_normalizer(x, n, n - x))
}

/// Density at the coordinate selected by the caller. The worksheet and
/// Newton iteration supply x directly. The incomplete beta can instead
/// supply the opposite coordinate and exchange the shapes (dc-v6m2c).
/// Loader's exponent can propagate #DIV/0! or #NUM! (dc-j9k.571, dc-j9k.572).
///
/// The counts below are from dc-6332.8, Excel 16.0.20527, with 100 random
/// x per shape pair (docs/research/beta-family-2026-11-12.md).
///
/// - Both shapes above 1: the binomial mass of `a - 1` successes in `a + b - 2` trials, its stored
///   exponent and running normalizer, with one more running term, `-LN(a + b - 1)`: all rows at
///   15 pairs from (1.1, 1.1) to (300, 2); with a shape of 1.5, 63 to 95 of 100.
/// - A shape of 1: the mass's end forms, `(b - 1) ln(1 - x)` by the internal logarithm or the
///   stored `(a - 1) LN(x)`, with the running term `-LN(b)` or `-LN(a)`: all rows at 18 shapes.
/// - A shape below 1: `exp((a - 1) LN(x) + (b - 1) ln(1 - x) - ln B)`, the first product stored,
///   the second by the internal logarithm, `ln B` from [`excel_ln_beta`], as running terms.
pub(crate) fn beta_density_checked(x: f64, a: f64, b: f64) -> R {
    if a == 1.0 {
        return Ok(excel_exp_running(
            excel_log1p_times(excel_x87_sub(b, 1.0), -x),
            &[-excel_log(b)],
        ));
    }
    if b == 1.0 {
        return Ok(excel_exp_running(
            excel_x87_mul(excel_x87_sub(a, 1.0), excel_log(x)),
            &[-excel_log(a)],
        ));
    }
    if a < 1.0 || b < 1.0 {
        let ln_beta = crate::ported::special_math_common::excel_ln_beta(a, b);
        // Even next to one, the first logarithm is worksheet LN(x).
        // Forming it from the complement can change the last bit near a tie.
        let t1 = excel_x87_mul(excel_x87_sub(a, 1.0), excel_log(x));
        let log_y_term = excel_log1p_times(excel_x87_sub(b, 1.0), -x);
        // dc-defbz. Store the sum of the log terms, then subtract ln_beta.
        // Apply EXP to the combined rounding error. At 2^-53 + 2^-64
        // the x87 addition of 1 rounds twice to 1, while EXP gives 1 + 2^-52.
        return Ok(excel_exp_running(t1, &[-log_y_term, ln_beta]));
    }
    let k = excel_x87_sub(a, 1.0);
    let sum = excel_x87_add(a, b);
    let n = excel_x87_sub(sum, 2.0);
    if !n.is_finite() {
        return Err(NUM);
    }
    if !(n > k) {
        return Err(NUM);
    }
    // dc-e3wup: both the deviance and normalizer read the same stored
    // complement. Nonintegral beta shapes can put n - k on an x87 tie.
    // The final logarithm uses the stored shape sum again.
    let remaining = excel_x87_sub(n, k);
    let y = excel_x87_sub(1.0, x);
    let exponent = binom_exponent_checked(k, n, remaining, x, y)?;
    let normalizer = binom_normalizer(k, n, remaining);
    Ok(excel_exp_running(
        exponent,
        &[
            normalizer[0],
            normalizer[1],
            normalizer[2],
            normalizer[3],
            -excel_log(excel_x87_sub(sum, 1.0)),
        ],
    ))
}

/// The stored exponent of the binomial mass, `0 < x < n`. The stored order is read from the
/// exponent's grid: 100% of 13,000 rows of six pairs `(n, x)`.
fn binom_exponent(x: f64, n: f64, p: f64, q: f64) -> f64 {
    let lc = excel_x87_sub(stirling_error(n), stirling_error(x));
    let lc = excel_x87_sub(lc, deviance(x, excel_x87_mul(n, p)));
    let lc = excel_x87_sub(lc, stirling_error(n - x));
    excel_x87_sub(lc, deviance(n - x, excel_x87_mul(n, q)))
}

fn binom_exponent_checked(x: f64, n: f64, remaining: f64, p: f64, q: f64) -> R {
    let lc = excel_x87_sub(stirling_error(n), stirling_error(x));
    let d1 = deviance_checked(x, excel_x87_mul(n, p));
    // dc-st7y6: both calls test their own doubled count. Rounding the shape
    // sum can leave n - k at 2^1023 even when the second shape is DBL_MAX/2.
    // If n - k itself is DBL_MAX/2, doubling is finite and a denominator
    // overflow still gives #DIV/0!.
    let d2 = deviance_checked(remaining, excel_x87_mul(n, q));
    // Excel 16.0.20625.20174 (pt9a, dc-hq2ec): both calls run, and a #NUM! from either wins over a
    // #DIV/0! from the other (BETA.DIST(0.9745, 6.6e307, 8.05e307, FALSE): the first call's sum
    // overflows, the second call's product overflows; Excel answers #NUM!).
    let (d1, d2) = match (d1, d2) {
        (Err(WorksheetErrorCode::Num), _) | (_, Err(WorksheetErrorCode::Num)) => return Err(NUM),
        (d1, d2) => (d1?, d2?),
    };
    let lc = excel_x87_sub(lc, d1);
    let lc = excel_x87_sub(lc, stirling_error(remaining));
    let lc = excel_x87_sub(lc, d2);
    if lc.is_finite() {
        Ok(lc)
    } else {
        Err(NUM)
    }
}

/// `sqrt(n / (2 pi x (n - x)))` as halves of stored logarithms, in this order: outside the series
/// range 41,430 of 41,437 bank and live rows.
fn binom_normalizer(x: f64, n: f64, remaining: f64) -> [f64; 4] {
    [
        -excel_log(n) / 2.0,
        excel_log(x) / 2.0,
        excel_log(remaining) / 2.0,
        LN_SQRT_2PI,
    ]
}

/// The Poisson mass at `x` for `lambda > 0`, with `x` not necessarily whole: it is also GAMMA.DIST's
/// prefactor `y^a exp(-y) / Gamma(a + 1)`, in the cumulative's arms and in the density, which is the
/// mass times the stored `a/y`. At `a = 2` the error of GAMMA.DIST jumps at `y = 1.1` (5,000 live
/// answers around it), and with this route the bank's failures fall from 29,872 to 594.
///
/// Two routes, split at `<= 1.1` (bisected on live Excel 16.0.20527 across `0x3ff199999999999a`
/// vs `0x3ff199999999999b` in both `x` and `lambda`, dc-j9k.64):
///
/// - `x <= 1.1 || lambda <= 1.1`: `exp(x ln lambda - lambda - GAMMALN(x + 1))`.
///   `ln lambda` is stored (the answers sit on its grid) and so is the product with `x`; the stored
///   GAMMALN is why the bank's constants carry its low bits (+1 unit at `x = 2, 8`). The two
///   subtractions are compensated (`excel_exp_compensated`).
/// - Otherwise: Loader's saddle point `exp(-stirling_error(x) - deviance(x, lambda)) / sqrt(2 pi x)`,
///   with the exponent and the exponential each stored: the answers sit on the exponent's binary64
///   grid once the normalizer is removed, from `lambda` near 4 to 1000 and `x` up to 100.
pub(crate) fn poisson_mass_checked(x: f64, lambda: f64) -> R {
    if x == 0.0 {
        return Ok(excel_exp(-lambda));
    }
    // A count above zero at mean zero takes the logarithm of zero: #NUM! (Excel 16.0.20625: the
    // gamma density GAMMADIST(1E-200,2,1E+200,FALSE), whose stored x / beta is subnormal, read as 0;
    // sweep280 cfr2 T05).
    if lambda == 0.0 {
        return Err(NUM);
    }
    let raw = if x <= 1.1 || lambda <= 1.1 {
        let t = excel_x87_mul(x, excel_log(lambda));
        // dc-r5av2: the gamma density and the incomplete beta tail pass
        // fractional counts. The x87 sum can reach a binary64 midpoint
        // before the store rounds GAMMALN's argument to even.
        let shifted = excel_x87_add(x, 1.0);
        excel_exp_compensated(t, &[lambda, gammaln_excel(shifted)])
    } else {
        // The gamma density and cumulative routes both expose overflow of `2*pi*x`
        // as #DIV/0! ahead of deviance overflow (Excel 20625, dc-j9k.459).
        let two_pi_x = excel_x87_mul(2.0 * core::f64::consts::PI, x);
        if !two_pi_x.is_finite() {
            return Err(WorksheetErrorCode::Div0);
        }
        // The deviance is the checked one the beta density uses: its stored ratio x / lambda below
        // DBL_MIN is #NUM! (Excel 16.0.20625, lt2 dc-6hlvj: POISSON.DIST density bisected to the
        // double at lambda = x / DBL_MIN for x = 2, 3), and its stored denominator x + lambda
        // overflowing is #DIV/0! (GAMMA.DIST(1.65E+308, 2E+307, 1, FALSE) and TRUE, and
        // GAMMADIST(1.65E+308, 2E+307, 1, TRUE) are #DIV/0!; Excel, sweep280 S05-GAMMA).
        let exponent = excel_x87_sub(-stirling_error(x), deviance_checked(x, lambda)?);
        if !exponent.is_finite() {
            return Err(NUM);
        }
        // The root is the x87 one, rounded to 64 bits and then stored (dc-t2t9m).
        excel_x87_div(excel_exp(exponent), excel_sqrt_staged(two_pi_x))
    };
    // Excel 16.0.20527.20196 (dc-ymjf.2.141, frozen Touchstone controls SHA-256 05399aac /
    // 50fe12bf): nonzero-count Poisson mass flushes subnormal results to 0.0 before callers
    // scale by `alpha / x` (GAMMA.DIST PDF) or multiply the `gratio_series` sum (GAMMA.DIST CDF).
    Ok(if raw.is_subnormal() { 0.0 } else { raw })
}

/// A finite result, with a subnormal one flushed to zero as Excel computes (EXPON.DIST(745,1,FALSE)
/// is 0); otherwise #NUM!.
fn finite(v: f64) -> R {
    if v.is_subnormal() {
        Ok(0.0)
    } else if v.is_finite() {
        Ok(v)
    } else {
        Err(NUM)
    }
}

/// Both endpoint masses are stored powers. Excel publishes a subnormal
/// power, while the interior mass and cumulative arms flush subnormals.
fn binom_probability(value: f64, k: f64, n: f64) -> R {
    if (k == 0.0 || k == n) && value.is_subnormal() {
        Ok(value)
    } else {
        finite(value)
    }
}

/// `EXPON.DIST(x, lambda, cumulative)`.
pub fn expon_dist_kernel(x: f64, lambda: f64, cumulative: bool) -> R {
    use crate::ported::excel_numeric::excel_x87_mul;
    // A computed rate below 2^-1026 is zero to the test (Excel 16.0.20625.20174, dc-0nrwp).
    if x < 0.0 || lambda <= 0.0 || crate::catalogue::excel_hi16_zero(lambda) {
        return Err(NUM);
    }
    let mut t = excel_x87_mul(lambda, x);
    if !t.is_finite() {
        return Err(NUM);
    }
    if t.is_subnormal() {
        t = 0.0;
    }
    finite(if cumulative {
        -excel_expm1_spilled(-t)
    } else {
        excel_x87_mul(lambda, excel_exp(-t))
    })
}

/// `BINOM.DIST(number_s, trials, probability_s, cumulative)`.
pub fn binom_dist_kernel(number_s: f64, trials: f64, p: f64, cumulative: bool) -> R {
    if number_s < 0.0 || trials < 0.0 {
        return Err(NUM);
    }
    let (k, n) = (number_s.trunc(), trials.trunc());
    // R28: the adjacent count operands below/at signed32's positive sentinel
    // distinguish admission before PMF/CDF and p=0/1 shortcuts. Fractional
    // counts below the sentinel still truncate into the admitted range.
    if n < 0.0 || n >= i32::MAX as f64 || k < 0.0 || k > n || !(0.0..=1.0).contains(&p) {
        return Err(NUM);
    }
    if p == 0.0 {
        return Ok(if cumulative || k == 0.0 { 1.0 } else { 0.0 });
    }
    if p == 1.0 {
        return if k == n {
            Ok(1.0)
        } else if cumulative {
            Ok(0.0)
        } else if k == 0.0 {
            Err(NUM)
        } else {
            Ok(0.0)
        };
    }
    // At the complement's midpoint the extended subtraction rounds before the binary64
    // store. This is the same stored complement used by BINOM.DIST.RANGE (dc-j9k.76).
    let q = excel_x87_sub(1.0, p);
    let value = if cumulative {
        binom_cumulative(k, n, p, q)
    } else {
        binom_mass(k, n, p, q)
    };
    binom_probability(value, k, n)
}

/// The binomial's lower tail: the mass at 0, one at `n`, and between them the incomplete beta
/// (mostly the same bits as `BETA.DIST(q, n - k, k + 1, TRUE)`: every row of 128 live ones at `n`
/// = 30 and 100). Not a sum of the masses: that sum misses nine rows in ten by up to 188 units.
fn binom_cumulative(k: f64, n: f64, p: f64, q: f64) -> f64 {
    if k == n {
        1.0
    } else if k == 0.0 {
        binom_mass(k, n, p, q)
    } else {
        // The complement output of the incomplete beta at the pair (p, q) itself, `1 - I_p(k + 1,
        // n - k)`, not `I_q(n - k, k + 1)` with `1 - q` formed again (dc-6332.8: of 1,500 Excel
        // 16.0.20527 calls at n <= 9 the two differ on 175, and Excel's answer is this one on 150
        // and the other on 16; BINOM.DIST(3, 7, 0.5, TRUE) is 0.5 - 2^-53 where
        // BETA.DIST(0.5, 4, 4, TRUE) is 0.5 + 2^-53).
        //
        // One short of n is that route too, the unit-shape arm of `I_p(n, 1)`: the power's
        // complement up to p = 0.9 and `-expm1(n LN(p))` above (dc-ymjf.2.25: 12,431 of 12,431
        // rows on Excel 16.0.20625.20142, where an arm of its own, `-expm1(n * log1p(-q))` for
        // q < 0.1, had 12,252).
        crate::ported::special_math_common::bratio(k + 1.0, n - k, p, q).1
    }
}

/// The upper tail beyond `n - 1` in BINOM.DIST.RANGE's difference of upper tails: the complement
/// output of `I_q(1, n)`, whose unit-shape arm forms its own stored `1 - q` (so the power is of
/// `1 - q`, not of `p`, and they differ below `p = 1/2`). A power that stores as a non-zero
/// subnormal is #DIV/0!, as the subnormal mass at zero is on the other side (dc-j9k.763).
///
/// Excel 16.0.20625.20142 through Touchstone (dc-7me49, lane fbl5, 2026-12-06; the smart
/// fuzzer's cluster D): on 20,000 rows `(n, p, s, n - 1)` in the upper tail Excel answers
/// #DIV/0! on 124, exactly the rows past a lower cumulative of 0.9 whose power is subnormal;
/// 14 rows with a subnormal power and a lower cumulative up to 0.9 answer a number, and so do
/// rows with `p > 0.9`, where the arm's complement is exactly 0. The edge of the error in `p`
/// follows `1 - q`: at n = 400 it sits two doubles of `p` above the edge of `p^n`.
fn range_top_tail(n: f64, q: f64) -> R {
    end_mass_tail(crate::ported::special_math_common::bratio_checked(1.0, n, q, excel_x87_sub(1.0, q))?.1)
}

/// BINOM.DIST.RANGE's rule at the two ends: a tail that holds only an end mass, the mass at zero
/// (the lower cumulative below s = 1) or the mass at n (the upper tail beyond s2 = n - 1), is a
/// stored power, and a power that stores as a non-zero subnormal is #DIV/0! (dc-j9k.763 at the
/// low end, both edges bisected at a million trials; dc-7me49 at the high end, 124 of 124 rows).
fn end_mass_tail(tail: f64) -> R {
    if tail.is_subnormal() {
        Err(WorksheetErrorCode::Div0)
    } else {
        Ok(tail)
    }
}

/// `BINOM.DIST.RANGE(trials, probability_s, number_s, [number_s2])`.
pub fn binom_dist_range_kernel(trials: f64, p: f64, number_s: f64, number_s2: Option<f64>) -> R {
    use crate::ported::beta_gamma_stats_family::flush_subnormal;
    // The second count is the first when it is left out; nothing else tells the two forms apart.
    // One count is [`binom_mass`], but not BINOM.DIST: (5, 1, 0) is 0 where BINOM.DIST(0, 5, 1, FALSE) is
    // #NUM! (sweep280 cfr2 T04).
    // Two counts take the tails of [`binom_cumulative`], which do not read a probability below 2^-1026 as
    // zero: (60, p, 0, 2) and BINOM.DIST(2, 60, p, TRUE) are #NUM! at p = 2^-1074 and 2^-1054 and 1 at
    // 2^-1027 and 2^-1026 - 2^-1074 (Excel 16.0.20625.20232, dc-51lkt).
    if trials < 0.0 || number_s < 0.0 || number_s2.is_some_and(|value| value < 0.0) {
        return Err(NUM);
    }
    let n = trials.trunc();
    let s = number_s.trunc();
    let s2 = number_s2.map_or(s, f64::trunc);
    if !(0.0..i32::MAX as f64).contains(&n) || !(0.0..=1.0).contains(&p) || s < 0.0 || s > n || s2 < s || s2 > n {
        return Err(NUM);
    }
    // Excel stores the probability complement after x87 subtraction (dc-j9k.763).
    let q = excel_x87_sub(1.0, p);
    let mass = |i: f64| {
        if p == 0.0 {
            if i == 0.0 { 1.0 } else { 0.0 }
        } else if p == 1.0 {
            if i == n { 1.0 } else { 0.0 }
        } else {
            binom_mass(i, n, p, q)
        }
    };
    if s == s2 {
        return binom_probability(mass(s), s, n);
    }
    if p == 0.0 || p == 1.0 {
        let point = if p == 0.0 { 0.0 } else { n };
        return Ok(if (s..=s2).contains(&point) { 1.0 } else { 0.0 });
    }
    // A multi-count range starting above zero answers zero when the stored
    // complement is one. Six bisected Excel 16.0.20625 edges include values
    // above 2^-54 that still round to that complement (dc-5ne91).
    if s > 0.0 && q == 1.0 {
        return Ok(0.0);
    }
    // The answer is the difference of two tails, `from - less`.
    let lower = if s == 0.0 {
        0.0
    } else if s == 1.0 {
        end_mass_tail(binom_cumulative(0.0, n, p, q))?
    } else {
        binom_cumulative(s - 1.0, n, p, q)
    };
    let (from, less) = if lower > 0.9 {
        // Beyond a cumulative of 0.9 at s - 1 Excel subtracts the two upper tails: above 0 the
        // complement of the mass at zero, -EXPM1(n * LN(q)) with the product x87-stored and the spilled
        // EXPM1 (fz10, dc-j9k.763: it is not on the 2^-53 grid a difference of two stored tails gives),
        // above n - 1 the top tail, and between them the public BETA.DIST(p, k + 1, n - k, TRUE)
        // (Touchstone 20625: 1,253 of 1,253 rows; 698 of 698 fresh ones at 3 to 3E+6 trials, s from 1 up,
        // dc-51lkt).
        use crate::ported::excel_numeric::{excel_expm1_spilled, excel_log};
        let up = |lo: f64| {
            if lo >= n {
                Ok(0.0)
            } else if lo == 0.0 {
                Ok(-excel_expm1_spilled(excel_x87_mul(n, excel_log(q))))
            } else if n - lo == 1.0 {
                range_top_tail(n, q)
            } else {
                crate::ported::beta_gamma_stats_family::beta_dist_kernel(p, lo + 1.0, n - lo, true, 0.0, 1.0)
                    .map(flush_subnormal)
            }
        };
        (up(s - 1.0)?, up(s2)?)
    } else {
        (flush_subnormal(binom_cumulative(s2, n, p, q)), flush_subnormal(lower))
    };
    let difference = excel_x87_sub(from, less);
    if difference < excel_x87_mul(0.001, less) {
        // Below a thousandth of the tail it subtracts, the difference has lost its digits and Excel sums
        // the requested masses upward (Excel 16.0.20625.20232, dc-51lkt: 299 of 299 rows at 1E+3 to
        // 2E+9 trials in both arms, the edge between 0.99995 and 1.00016 thousandths of `less`; of
        // `from` it is between 0.99895 and 0.99914, no round number).
        //
        // A negative difference is the same rule: the nearer tail flushed to zero (an incomplete beta
        // below 2^-970) and the farther one did not (24 of 24 far-tail rows, dc-7me49; below the bulk only
        // the mass at zero, s = 1, escapes that flush, dc-j9k.763). When both flush the difference is 0
        // and stays: (2410, 0.25, 2, 3) is 0 where (2410, 0.25, 3) is 6.8E-294 and (2410, 0.25, 1, 3) the
        // sum 6.84E-294 (Excel 16.0.20625, sweep280 dist r12 BDR1, 33 of 33).
        //
        // The masses are unimodal, so past the mode (n + 1) p the first that is zero ends the sum:
        // every later one is zero too, and adding them changes no bit. Below the mode the terms
        // all lie under the flushed cumulative, so the run is bounded by that tail, not by n.
        let mode = excel_x87_mul(n + 1.0, p);
        let mut total = 0.0;
        for k in s as i64..=s2 as i64 {
            let term = mass(k as f64);
            if term == 0.0 && k as f64 > mode {
                break;
            }
            total = excel_x87_add(total, term);
        }
        return finite(total);
    }
    finite(difference)
}

/// `BINOM.INV(trials, probability_s, alpha)`: 0 when alpha lies below the mass at zero, and
/// otherwise the smallest count from 1 whose public cumulative probability reaches alpha. So an
/// alpha equal to the mass at zero is 1 and one equal to a later cumulative is that count
/// (dc-j9k, Excel 16.0.20527: on 252 dyadic boundary designs, each asked at the exact lower tail
/// and three binary64 neighbours either side, the 200 with a count above zero meet alpha exactly
/// when BINOM.DIST(k, n, p, TRUE) >= alpha, and all 52 at zero only when BINOM.DIST(0, n, p, TRUE)
/// > alpha; Excel 16.0.20625, sweep280 stats r7 binv1, 56 of 56 at eight designs with p not
/// dyadic: `=BINOM.INV(7,0.3,BINOM.DIST(0,7,0.3,TRUE))` is 1, one ulp lower 0, and
/// `=BINOM.INV(7,0.3,BINOM.DIST(1,7,0.3,TRUE))` 1). The cumulative of valid arguments is always a
/// number (the incomplete beta refuses only shapes and coordinates these never reach).
pub fn binom_inv_kernel(trials: f64, p: f64, alpha: f64) -> R {
    if trials < 0.0 {
        return Err(NUM);
    }
    // A computed probability or criterion below 2^-1026 is zero to the open-interval tests,
    // #NUM! (Excel 16.0.20625.20174, dc-0nrwp).
    if crate::catalogue::excel_hi16_zero(p) || crate::catalogue::excel_hi16_zero(alpha) {
        return Err(NUM);
    }
    let n = trials.trunc();
    // Touchstone Excel 16.0.20625 admits truncated counts below the signed 32-bit sentinel.
    if !(0.0..i32::MAX as f64).contains(&n) || !(p > 0.0 && p < 1.0) || !(alpha > 0.0 && alpha < 1.0) {
        return Err(NUM);
    }
    let q = excel_x87_sub(1.0, p);
    if alpha < binom_cumulative(0.0, n, p, q) {
        return Ok(0.0);
    }
    // The first count from 1 whose cumulative reaches alpha, searched by halving: scanning the
    // masses up from zero can take billions of evaluations even at a valid trial count. The
    // cumulative at n is 1, which reaches every alpha below 1.
    let mut low = 0;
    let mut high = n as i32;
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if binom_cumulative(f64::from(mid), n, p, q) >= alpha {
            high = mid;
        } else {
            low = mid;
        }
    }
    Ok(f64::from(high))
}

/// `POISSON.DIST(x, mean, cumulative)`.
pub fn poisson_dist_kernel(x: f64, mean: f64, cumulative: bool) -> R {
    // A negative count is #NUM! before truncation; a count below one truncates to zero and answers
    // EXP(-mean) before the mean is checked, so a negative mean reaches EXP there: POISSON(0.5,-1,FALSE)
    // is 2.718281828459045, POISSON(0,-709,TRUE) is 8.2E+307 and POISSON.DIST(0,-710,FALSE), whose
    // EXP overflows, is #NUM! (Excel 16.0.20625, sweep280 dist round 12).
    if x < 0.0 {
        return Err(NUM);
    }
    let x = x.trunc();
    // P(X=0) = P(X<=0) = exp(-mean). The recorded zero-count branch retains
    // its subnormal exponential, while the nonzero-count branches flush below normal.
    if x == 0.0 {
        return Ok(excel_exp(-mean));
    }
    if mean < 0.0 {
        return Err(NUM);
    }
    if mean == 0.0 {
        return Ok(if cumulative { 1.0 } else { 0.0 });
    }
    // An overflowing deviance denominator x + mean fails inside the mass, on the cumulative too
    // (POISSON(1E+292, DBL_MAX, TRUE) is #NUM!, fb1 poi10a0 row 144): every route of the
    // incomplete gamma at such a count forms the mass, except the central expansion, which forms
    // neither the mass nor the deviance and answers (fb1 poi10b, poi10c).
    // Every failure of the mass or of the incomplete gamma is #NUM! here, also where GAMMA.DIST's
    // own route shows the overflowing 2 pi a as #DIV/0!: POISSON.DIST(3E+307,10,TRUE) and
    // POISSON.DIST(3E+307,10,FALSE) are #NUM! (Excel 16.0.20625, cell-context HUGE-SHAPES 0011, POISSON 0000).
    if !cumulative {
        return finite(poisson_mass_checked(x, mean).map_err(|_| NUM)?);
    }
    // P(X <= x) = Q(x + 1, mean), the regularized upper incomplete gamma function (A&S 6.5.13,
    // 26.4.21): measured, Excel's POISSON.DIST(k, x/2, TRUE) equals its CHIDIST(x, 2(k+1)).
    let upper = crate::ported::special_math_common::gratio_checked(excel_x87_add(x, 1.0), mean);
    finite(upper.map_err(|_| NUM)?.1)
}

/// The hypergeometric mass: `s` successes in a sample of `n` from `big_n` holding `k` successes,
/// as `(BINOM.DIST(s, k, p, FALSE) / BINOM.DIST(n, N, p, FALSE)) * BINOM.DIST(n - s, N - k, p, FALSE)`
/// at `p = max(s, n - s) / N`, `q = 1 - p`, falling back to `p = n / N`, `q = 1 - p` when
/// `BINOM.DIST(n, N, p, FALSE)` flushes below `DBL_MIN` to `0.0` (Excel 16.0.20625.20108, dc-j9k.626).
fn hypergeom_mass(s: f64, n: f64, k: f64, big_n: f64) -> f64 {
    if s < 0.0 || s > n || s > k || n - s > big_n - k {
        return 0.0;
    }
    if n == 0.0 || n == big_n {
        return if s == (if n == 0.0 { 0.0 } else { k }) {
            1.0
        } else {
            0.0
        };
    }
    let flush = |v: f64| if v.is_subnormal() { 0.0 } else { v };
    let mut p = excel_x87_div(s.larger(n - s), big_n);
    let mut q = excel_x87_sub(1.0, p);
    let mut c = flush(binom_mass(n, big_n, p, q));
    if c == 0.0 {
        p = excel_x87_div(n, big_n);
        q = excel_x87_sub(1.0, p);
        c = flush(binom_mass(n, big_n, p, q));
        if c == 0.0 {
            return 0.0;
        }
    }
    let a = flush(binom_mass(s, k, p, q));
    let b = flush(binom_mass(n - s, big_n - k, p, q));
    excel_x87_mul(excel_x87_div(a, c), b)
}

/// Excel evaluates the lower tail of the success count at or below the mean.
/// Above the mean it complements the lower tail of the failure count. The
/// failure mass uses its own ordering of the binomial factors (dc-rmfh3).
fn hypergeom_cumulative(s: f64, n: f64, k: f64, big_n: f64) -> f64 {
    if (s as i128) * (big_n as i128) <= (n as i128) * (k as i128) {
        return hypergeom_lower_tail(s, n, k, big_n);
    }
    let tail = hypergeom_lower_tail(n - s - 1.0, n, big_n - k, big_n);
    excel_x87_sub(1.0, tail)
}

/// Step down from the anchor mass and accumulate relative weights apart from
/// the unit weight of that mass, then scale the sum (dc-j9k.626).
fn hypergeom_lower_tail(s: f64, n: f64, k: f64, big_n: f64) -> f64 {
    let lo = (n + k - big_n).larger(0.0);
    if s < lo {
        return 0.0;
    }
    let mass = hypergeom_mass(s, n, k, big_n);
    if mass == 0.0 {
        return 0.0;
    }
    let mut w = 1.0;
    let mut st = 0.0;
    let mut i = s;
    while i > lo {
        let ratio = excel_x87_div(
            excel_x87_mul(i, big_n - k - n + i),
            excel_x87_mul(k - i + 1.0, n - i + 1.0),
        );
        w = excel_x87_mul(w, ratio);
        let prev = st;
        st = excel_x87_add(st, w);
        if st == prev {
            break;
        }
        i -= 1.0;
    }
    excel_x87_mul(mass, excel_x87_add(1.0, st)).smaller(1.0)
}

/// `HYPGEOM.DIST(sample_s, number_sample, population_s, number_pop, cumulative)`.
pub fn hypergeom_dist_kernel(
    sample_s: f64,
    number_sample: f64,
    population_s: f64,
    number_pop: f64,
    cumulative: bool,
) -> R {
    // W111 fractional-support controls validate the original signs. Truncating
    // first would turn a negative count between -1 and 0 into a valid zero.
    if sample_s < 0.0 || number_sample < 0.0 || population_s < 0.0 || number_pop < 0.0 {
        return Err(NUM);
    }
    let (s, n, k, big_n) = (
        sample_s.trunc(),
        number_sample.trunc(),
        population_s.trunc(),
        number_pop.trunc(),
    );
    if [s, n, k, big_n].into_iter().any(|v| v >= i32::MAX as f64) {
        return Err(NUM);
    }
    if n > big_n || k > big_n {
        return Err(NUM);
    }
    if !cumulative {
        return finite(hypergeom_mass(s, n, k, big_n));
    }
    // From the largest possible count the cumulative is 1 without a sum, except when that count is
    // 0: the cumulative is then its one mass, which Excel 16.0.20527 gives as 0.9999999999999999
    // for (0,1,0,2) and (0,12,0,13), like the mass (and 1 for (0,5,0,10) and (0,7,0,13), whose
    // mass is 1). Beyond that count it is 1 for every probe: (1,1,0,2), (5,1,0,2), (3,2,1,5).
    if s > n.smaller(k) {
        return Ok(1.0);
    }
    finite(hypergeom_cumulative(s, n, k, big_n))
}

/// Positive failure count. The density uses the stored shapes s and f+1.
/// Forming the trial count directly as (s+f)-1 loses the rounding of both
/// the second shape and the shape sum near 2^53 (dc-j5q9n).
fn negbinom_mass(f: f64, s: f64, p: f64) -> R {
    let n = excel_x87_add(s, f);
    // An overflowing divisor reads back as zero. A subnormal quotient
    // vanishes, but does not suppress errors from the density.
    if !n.is_finite() {
        return Err(WorksheetErrorCode::Div0);
    }
    let body = beta_density_checked(p, s, excel_x87_add(f, 1.0))?;
    let rate = excel_x87_div(p, n);
    finite(excel_x87_mul(body, crate::ported::real_policy::excel_underflow_to_zero(rate)))
}

/// `NEGBINOM.DIST(number_f, number_s, probability_s, cumulative)`.
pub fn negbinom_dist_kernel(number_f: f64, number_s: f64, p: f64, cumulative: bool) -> R {
    if number_f < 0.0 {
        return Err(NUM);
    }
    let (f, s) = (number_f.trunc(), number_s.trunc());
    if f < 0.0 || s < 1.0 || !(p > 0.0 && p < 1.0) {
        return Err(NUM);
    }
    if f == 0.0 {
        // Excel preserves subnormal `exp(s * ln(p))` down to 5e-324 for f = 0
        // (both PMF and CDF; ww2 dc-iuwct.63-current-NEGBINOM.DIST.json and ig5 Touchstone).
        // Preserve the stored x87 product and its overflow (dc-j9k.821).
        let power = excel_x87_mul(s, excel_log(p));
        return if power.is_finite() { Ok(excel_exp(power)) } else { Err(NUM) };
    }
    if !cumulative {
        return negbinom_mass(f, s, p);
    }
    // The cumulative is the incomplete beta I_p(s, f + 1), not the sum of the masses: at dyadic `p`
    // it can sit on the exact dyadic sum (`fresh-negbinom.dist-00113`) where masses through EXP
    // cannot. Its errors are the incomplete beta's.
    finite(crate::ported::special_math_common::regularized_beta_checked(p, s, excel_x87_add(f, 1.0))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mass takes the complement `1 - p` as BINOM.DIST does (dc-j9k.76): subtracted in the x87
    /// register and stored, so a difference that the 64-bit result rounds onto a binary64 midpoint
    /// goes to even. A plain `f64` subtraction rounds the exact difference once and lands on the
    /// other neighbour for about one probability in 4,000; the deviance then moves the mass by up
    /// to 116 ulp.
    ///
    /// Excel 16.0.20625.20142 through Touchstone (dc-7me49, lane fbl5, 2026-12-06; the smart
    /// fuzzer's cluster F, 24 rows at `p = 0.000222`, docs/research/smart-fuzzer-plan.md appendix
    /// D): 1,500 masses at 60 such probabilities (s in 1, 2, 3, 5, 8, f in 1, 2, 5, 12, 31):
    /// 1,370 -> 1,500; 6,000 masses at random probabilities: 6,000 -> 6,000.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn negbinom_mass_takes_the_stored_x87_complement() {
        let rows: &[(f64, f64, u64, u64)] = &[
            (31.0, 2.0, 0x3f2d19157abb8801, 0x3eba4714ad38f4a7), // p = 0.000222, before +7 ulp
            (5.0, 3.0, 0x3f2d19157abb8801, 0x3def8b100c649190), // p = 0.000222, before +17 ulp
            (12.0, 3.0, 0x3f2d19157abb8801, 0x3e110f331b071988), // p = 0.000222, before +9 ulp
            (5.0, 8.0, 0x3f2d19157abb8801, 0x3a771c856bbec270), // p = 0.000222, before +46 ulp
            (2.0, 8.0, 0x3ef42f8eb72b4001, 0x386ce14e6fd55a6b), // before +116 ulp
            (2.0, 8.0, 0x3f0033141732dffc, 0x38c3dff6ef97c9ab), // before -80 ulp
            (2.0, 8.0, 0x3efd61575c14bff8, 0x38b22d4c745ca147), // before -73 ulp
            (31.0, 8.0, 0x3f276f4c1f19b7ff, 0x3b2fb01efa8b5342), // before -64 ulp
            (5.0, 8.0, 0x3f195e0c35c46ffe, 0x39dedd5016241a80), // before -62 ulp
            (2.0, 8.0, 0x3f145e7ea6e81001, 0x396f0b00414e5088), // before +62 ulp
            (5.0, 8.0, 0x3f2e19ccd293b7ff, 0x3a7e4e56ea6707e4), // before -61 ulp
            (31.0, 8.0, 0x3f239184256b17ff, 0x3b0dfc59af42f560), // before -60 ulp
            (2.0, 5.0, 0x3f1ff8a36098effe, 0x3c1ddbb04e64c04e), // before -59 ulp
            (31.0, 8.0, 0x3f1df209ce6f1001, 0x3adc36598d38bcdb), // before +57 ulp
            (12.0, 8.0, 0x3efb456b91dd4001, 0x394b5ff86a0e6fe5), // before +55 ulp
            (5.0, 8.0, 0x3f0d8aa764f62001, 0x397a1b64d4338f2e), // before +52 ulp
        ];
        for &(f, s, p_bits, expected) in rows {
            let got = negbinom_dist_kernel(f, s, f64::from_bits(p_bits), false).unwrap().to_bits();
            assert_eq!(got, expected, "NEGBINOM.DIST({f}, {s}, {p_bits:#018x}, FALSE): got {got:#018x}");
        }
    }

    /// The masses' correction factor is EXP of what the stored exponent dropped, not the stored
    /// `1 + dropped` (dc-je54t, Excel 16.0.20625 through Touchstone, lane cbn1, 2026-12-11). The
    /// smart fuzzer's rows at large counts near the mean, each 1 or 2 ulp off before: all 27
    /// BINOM.DIST and 15 NEGBINOM.DIST masses now match. Fresh masses: 40,000 random and 20,000 at
    /// the mean for each function, all matching both before and after but 3 and 2 at the mean before.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn large_count_masses_take_exp_of_the_dropped_part() {
        for &(k, n, p, expected) in &[
            (162619.0, 423209.0, 0x3fd897b8a54f00c4_u64, 0x3f54a794f3d87fcf_u64),
            (1956511.0, 1989666.0, 0x3fef77838543b8f4, 0x3f6217856217b88d),
            (4418295.0, 36506013.0, 0x3fbefbd42f0fcfb8, 0x3f2a87e09183f66a),
            (6861719.0, 105976373.0, 0x3fb0934d0879d8f0, 0x3f24a432a9ec0ff6),
            (805046535.0, 1416966956.0, 0x3fe22e44093f645b, 0x3ef66f6a3f49ed43),
            (1654742744.0, 2076267084.0, 0x3fe980dba096d6de, 0x3ef6d2b62d0583db),
        ] {
            let got = binom_dist_kernel(k, n, f64::from_bits(p), false).unwrap().to_bits();
            assert_eq!(got, expected, "BINOM.DIST({k}, {n}, {p:#018x}, FALSE): got {got:#018x}");
        }
        for &(f, s, p, expected) in &[
            (33145.0, 795.0, 0x3f97f15331249f80_u64, 0x3f35f29dfcefa377_u64),
            (85522.0, 25516.0, 0x3fcd6a622af5ded4, 0x3f456d57f591a923),
            (1353206.0, 573561.0, 0x3fd30d1bfb4c0db6, 0x3f28859e96ec64c9),
            (24691809.0, 9421924.0, 0x3fd1ad1f1bbd9dbe, 0x3f061f06ed31dde6),
            (58640730.0, 9677767.0, 0x3fc221ce02b3f630, 0x3ef48f6d59cea716),
        ] {
            let got = negbinom_dist_kernel(f, s, f64::from_bits(p), false).unwrap().to_bits();
            assert_eq!(got, expected, "NEGBINOM.DIST({f}, {s}, {p:#018x}, FALSE): got {got:#018x}");
        }
    }

    /// Excel 16.0.20625.20174 through Touchstone (dc-j9k.821, lane cbn1, 2026-12-11): with no
    /// failures the mass and the cumulative are `EXP(s * LN(p))`, and a product that overflows
    /// binary64 is #NUM!, not the exponential's 0. At p = DBL_MIN the edge is the double at which
    /// the rounded product passes DBL_MAX (s = 0x7f5720d7d1140d04 gives 0, the next double #NUM!),
    /// for both modes; s = 1e307 at p = 1e-10 is #NUM! too. The first row is the sweep's.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn negbinom_without_failures_is_num_when_the_power_product_overflows() {
        let min = f64::MIN_POSITIVE;
        for cumulative in [true, false] {
            for (s, p, expected) in [
                (0x7fefffffffffffff_u64, min, Err(NUM)),
                (0x7f5720d7d1140d05, min, Err(NUM)),
                (0x7f5720d7d1140d04, min, Ok(0.0)),
                (1e307f64.to_bits(), 1e-10, Err(NUM)),
                (1e308f64.to_bits(), 0.5, Ok(0.0)),
            ] {
                let got = negbinom_dist_kernel(min, f64::from_bits(s), p, cumulative);
                assert_eq!(got, expected, "NEGBINOM.DIST(DBL_MIN, {s:#018x}, {p:e}, {cumulative})");
            }
        }
    }

    /// Excel 16.0.20625.20142 (dc-j9k.765, sweep cluster NEGBINOM.DIST-5667050659130399627): the
    /// cumulative NEGBINOM.DIST at shapes near 2.5e6, far in the tail (answers near 1e-287). The
    /// representative was 743 ulp off, then 1 ulp; exact since basym's leading term became the stored
    /// `EXP(z0^2) * ERFC(z0)` (dc-7me49, d8e23dcc9). Fresh rows at s in 1e5..3e6: 300 of 300.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_765_negbinom_dist_large_shapes_match_excel() {
        for &(f, s, p, expected) in &[
            (0x413d4dad00000000, 0x41435f9a80000000, 0x3fe1f2a279ee45d1, 0x04373988914adbb9_u64),
            (0x413d4dad00000000, 0x41435f9a80000010, 0x3fe1f2a279ee45d1, 0x04373988914adbb9),
            (0x413d4dad00000073, 0x41435f9a80000000, 0x3fe1f2a279ee45d1, 0x04373988914adbb9),
            (0x413d4dad00000000, 0x41435f9a80000000, 0x3fe1f2a279ee4785, 0x043739889433f43b),
            (0x413d4dacfffffdba, 0x41435f9a80000000, 0x3fe1f2a279ee45d1, 0x0436c6204e7d716d),
            (0x413d4dad00000000, 0x41435f9a8147ae14, 0x3fe1f2a279ee45d1, 0x04373988914adbb9),
            (0x413d4dacfffffc5b, 0x41435f9a80000000, 0x3fe1f2a279ee45d1, 0x0436c6204e7d716d),
            (0x413d552d6dd2f1a9, 0x41435f9a80000000, 0x3fe1f2a279ee45d1, 0x079083d11c850f1e),
            (0x413d4dad00418937, 0x41435f9a80000000, 0x3fe1f2a279ee45d1, 0x04373988914adbb9),
            (0x413d4dad00000000, 0x41435f9a82000000, 0x3fe1f2a279ee45d1, 0x04373988914adbb9),
            (0x413d4dad00000000, 0x41435f9a80040000, 0x3fe1f2a279ee45d1, 0x04373988914adbb9),
        ] {
            let got = negbinom_dist_kernel(f64::from_bits(f), f64::from_bits(s), f64::from_bits(p), true).unwrap().to_bits();
            assert_eq!(got, expected, "f = {f:#018x}, s = {s:#018x}, p = {p:#018x}");
        }
    }

    /// Excel 16.0.20625 through Touchstone (lane cbn1, run 3 probes2/negbinom.json): the cumulative at
    /// f = 144516, s = 133366 near p = 0.48 goes through basym, whose Stirling corrections Excel adds in
    /// the register before subtracting the third; storing the first sum left four of thirteen
    /// probabilities 1 ulp low (the recorded row is the second).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn negbinom_cumulative_basym_adds_the_stirling_corrections_in_the_register() {
        for &(p, expected) in &[
            (0x3fdeb86573fd5f33_u64, 0x3fe0ed65cb5c51fe_u64),
            (0x3fdeb86573fd5f38, 0x3fe0ed65cb5c56a3),
            (0x3fdeb86573fd5f39, 0x3fe0ed65cb5c56a3),
            (0x3fdeb86573fd5f3e, 0x3fe0ed65cb5c5b47),
        ] {
            let got = negbinom_dist_kernel(144516.0, 133366.0, f64::from_bits(p), true).unwrap().to_bits();
            assert_eq!(got, expected, "p = {p:#018x}");
        }
    }

    /// Excel 16.0.20625.20174 through Touchstone (dc-j9k.821; smart fuzzer seed 20261212, cluster C01,
    /// 2,464 rows of Excel #NUM! where we answered 0): the cumulative at shapes beside 2^52 with fewer
    /// than 39 failures. The arm is bup then bgrat (`b0 = f + 1 < 40`, `b0 x0 > 0.7`, no swap while
    /// `lambda >= 0`), and bup's shift-sum coefficients `(a + b + i) / (a + 1 + i)` overflow, so the
    /// sum is NaN. Excel's #NUM! runs from the bpser edge `35 p = 0.7` to the swap at `lambda = 0`
    /// whether the density is normal, subnormal or zero: the flushed zero still multiplies the sum,
    /// and bgrat's `total < 2^-970` test lets the NaN through. With `f + 1 = 40` bfrac answers.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_821_overflowed_shift_sum_is_num_to_the_swap() {
        let two52 = f64::from_bits(0x4330_0000_0000_0000);
        let f34 = f64::from_bits(0x4041_0000_0000_0001);
        for &(f, s, p, cumulative, expected) in &[
            // The cluster's minimal and worst representatives.
            (f34, f64::from_bits(0x4300_0000_0000_0000), 0x3fef_ffff_ffff_fc14_u64, true, Err(NUM)),
            (f34, two52, 0x3fef_ffff_ffff_f9e6, true, Err(NUM)),
            // Edges in p: the bpser edge at 0.02 and the swap at 1 - 69.5 * 2^-53.
            (f34, two52, 0x3f94_7ae1_47ae_147a, true, Ok(0.0)),
            (f34, two52, 0x3f94_7ae1_47ae_147b, true, Err(NUM)),
            (f34, two52, 0x3fef_ffff_ffff_ffba, true, Err(NUM)),
            (f34, two52, 0x3fef_ffff_ffff_ffbb, true, Ok(f64::from_bits(0x3fe0_5d09_e3c4_fb00))),
            // Edge in s, both sides #NUM!; edge in f at 39 failures; the mass beside it.
            (f34, f64::from_bits(0x4330_00ed_c64f_0e3b), 0x3fef_ffff_ffff_f9e6, true, Err(NUM)),
            (f34, f64::from_bits(0x4330_00ed_c64f_0e3c), 0x3fef_ffff_ffff_f9e6, true, Err(NUM)),
            (f64::from_bits(0x4043_7fff_ffff_ffff), two52, 0x3fef_ffff_ffff_f9e6, true, Err(NUM)),
            (39.0, two52, 0x3fef_ffff_ffff_f9e6, true, Ok(f64::from_bits(0x0753_066e_350a_0cd7))),
            (f34, two52, 0x3fef_ffff_ffff_f9e6, false, Ok(f64::from_bits(0x05f2_070b_f855_46c8))),
        ] {
            let got = negbinom_dist_kernel(f, s, f64::from_bits(p), cumulative);
            assert_eq!(got, expected, "NEGBINOM.DIST({f}, {s:e}, {p:#018x}, {cumulative})");
        }
    }

    /// Excel 16.0.20625.20142 (dc-j9k.821, Touchstone frozen SHA-256 `9a260d425b30c3cb` and
    /// `401d1feb3af60c47`): `bfrac` does not skip the continued fraction when `bf == 0`. Modified
    /// Lentz checks `|del - 1| <= 10 * EPS` at `iter = 0` (`del_0 = st(st(b0 + 1e30) * st(1 / b0))`):
    /// when `iter = 0` already converges (`|b0|` above ~`4.385e44`, including `dc-j9k.662` near `2^1022`),
    /// `bfrac` exits before `iter = 1` and `0 * f = 0`; below that threshold `iter = 1` runs and an
    /// overflowing `nox` turns `0 * NaN` into `#NUM!`. Across `s = 0x4933a9a79dc59bf8..=c08` at
    /// `f = 2^600, p = 2^-945` and `0x4933ad3fa84ed0bc..=0c2` at `f = 2^900`, `del_0` oscillates
    /// between `1 + 10 * EPS` (`0.0`) and `1 + 11 * EPS` (`#NUM!`), matching all 29 boundary points
    /// and all 16 sweep `00018800` rows.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_821_bfrac_iter0_lentz_stop_and_nox_overflow_match_excel() {
        let p = f64::from_bits(0x04e0_0000_0000_0000);
        // Sweep 00018800 representative (cumulative = #NUM!, mass = 0.0) and neighbors.
        assert_eq!(
            negbinom_dist_kernel(f64::from_bits(0x7e37_e43c_8800_759e), f64::from_bits(0x4340_0000_0000_0000), p, false),
            Ok(0.0),
        );
        for &(f, s, prob) in &[
            (0x7e37_e43c_8800_759e_u64, 0x4340_0000_0000_0000_u64, 0x04e0_0000_0000_0000_u64),
            (0x7e37_e43c_8800_759e, 0x433f_ffff_ffff_ffff, 0x04e0_0000_0000_0000),
            (0x7e37_e43c_8800_759e, 0x4340_0000_0000_0000, 0x04df_ffff_ffff_fc4e),
            (0x7e38_2166_18b8_c8b7, 0x4340_0000_0000_0000, 0x04e0_0000_0000_0000),
        ] {
            assert_eq!(
                negbinom_dist_kernel(f64::from_bits(f), f64::from_bits(s), f64::from_bits(prob), true),
                Err(NUM),
                "f = {f:#018x}, s = {s:#018x}, p = {prob:#018x}",
            );
        }

        // First continued-fraction `nox` overflow 1-ULP edge at `s = 64, p = 2^-945`.
        assert_eq!(negbinom_dist_kernel(f64::from_bits(0x6020_3fff_ffff_fffe), 64.0, p, true), Ok(0.0));
        assert_eq!(negbinom_dist_kernel(f64::from_bits(0x6020_3fff_ffff_ffff), 64.0, p, true), Ok(0.0));
        assert_eq!(negbinom_dist_kernel(f64::from_bits(0x6020_4000_0000_0000), 64.0, p, true), Err(NUM));
        assert_eq!(negbinom_dist_kernel(f64::from_bits(0x6020_4000_0000_0001), 64.0, p, true), Err(NUM));

        // Nonmonotone period-3 `del_0` sawtooth at `f = 2^600, p = 2^-945`.
        let f600 = f64::from_bits(0x6570_0000_0000_0000);
        for su in 0x4933_a9a7_9dc5_9bf8_u64..=0x4933_a9a7_9dc5_9c08 {
            let expected = if matches!(su & 0xfff, 0xbf9 | 0xbfc | 0xbff | 0xc02 | 0xc05 | 0xc08) {
                Ok(0.0)
            } else {
                Err(NUM)
            };
            assert_eq!(
                negbinom_dist_kernel(f64::from_bits(f600.to_bits()), f64::from_bits(su), p, true),
                expected,
                "f600 s = {su:#018x}",
            );
        }

        // Double-zero `del_0` window at `f = 2^900, p = 2^-945`.
        let f900 = f64::from_bits(0x7830_0000_0000_0000);
        for &(su, ok_zero) in &[
            (0x4933_ad3f_a84e_d0bc_u64, true),
            (0x4933_ad3f_a84e_d0bd, false),
            (0x4933_ad3f_a84e_d0be, false),
            (0x4933_ad3f_a84e_d0bf, true),
            (0x4933_ad3f_a84e_d0c0, true),
            (0x4933_ad3f_a84e_d0c1, false),
            (0x4933_ad3f_a84e_d0c2, true),
            (0x4934_0000_0000_0000, false),
            (0x4934_0000_0000_0001, true),
            (0x4934_0000_0000_0002, true),
            (0x4934_0000_0000_0003, false),
            (0x4934_0000_0000_0004, true),
        ] {
            let expected = if ok_zero { Ok(0.0) } else { Err(NUM) };
            assert_eq!(
                negbinom_dist_kernel(f900, f64::from_bits(su), p, true),
                expected,
                "f900 s = {su:#018x}",
            );
        }
    }

    /// Excel 16.0.20625.20142 (dc-7me49, lane fbl1, Touchstone 2026-12-04): BINOMDIST(k, n, p, TRUE)
    /// in the large-shape asymptotic arm (`min(k + 1, n - k) > 10,000`, near the mean). The
    /// expansion's leading term takes the scaled complementary error function as the stored
    /// `EXP(st(z0 * z0)) * ERFC(z0)`, `z0 = sqrt(f)`, with the worksheet's own ERFC. Ten of 2,989
    /// fresh rows (SHA-256 `879193ca4c19a062`; this form 2,988, the rational `exp(x^2) erfc(x)`
    /// body 2,618), three with `z0` below 1/2.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_basym_leading_term_is_exp_times_erfc() {
        for &(k, n, p, expected) in &[
            (0x40fb6b0000000000_u64, 0x4118185000000000_u64, 0x3fd2350ddff083df_u64, 0x3fdfb1c728633bef_u64),
            (0x40d03d0000000000, 0x40e5f90000000000, 0x3fd7a5732efb7aaa, 0x3fe047b4aaa607d5),
            (0x40dadf8000000000, 0x40e5f90000000000, 0x3fe3921ed7f63a8b, 0x3fdf45782cef529d),
            (0x4108148800000000, 0x4112aa8c00000000, 0x3fe49bee3a193ef4, 0x3febf1cb2eac8244),
            (0x40ca608000000000, 0x40e5f90000000000, 0x3fd35dbcc9b206cd, 0x3fc03405c35e2947),
            (0x40ec09e000000000, 0x40f2f3d000000000, 0x3fe7c03eec2bcd64, 0x3fac88ac32729cc1),
            (0x40fa807000000000, 0x41150b3800000000, 0x3fd43b0b816145a9, 0x3fac55231b7e7b47),
            (0x40dc1bc000000000, 0x40f2e42000000000, 0x3fd8238c9514e780, 0x3f57c9b129037209),
            (0x40e8b8a000000000, 0x4105a10800000000, 0x3fd27e6992254e83, 0x3f567d447019c7be),
            (0x40df0d8000000000, 0x40e5f90000000000, 0x3fe6d113e2b0dda0, 0x3f56d5bfe1efe50a),
        ] {
            let got = binom_dist_kernel(f64::from_bits(k), f64::from_bits(n), f64::from_bits(p), true)
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "k = {k:#018x}, n = {n:#018x}, p = {p:#018x}");
        }
    }

    /// Excel 16.0.20625.20142 (dc-7me49 / dc-j9k.91 / dc-hywrk, lane fbl1, Touchstone 2026-12-04):
    /// `BINOM.DIST(0, 16, p, FALSE) = exp(16 ln(1 - p))`, with the logarithm's atanh tail summed by
    /// the term recurrence `t = st(t * st(w * RN((2j - 1)/(2j + 1))))`. Twelve of the 3,000 frozen
    /// rows (SHA-256 `9804865f43a126da`) chosen to separate 24 step forms: the recurrence gives
    /// 3,000 of 3,000, the next form 2,575, and dividing the 80-bit power by `2j + 1` gives 1,555.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_atanh_tail_term_recurrence_matches_excel_zero_success_mass() {
        for &(p, expected) in &[
            (0x3fb9_9b3a_a022_7181_u64, 0x3fc7_b54b_3ed5_297a_u64),
            (0x3fc6_599d_8a35_5c34, 0x3fa7_c22b_40a1_b788),
            (0x3fc8_dcfd_3fb2_249a, 0x3fa0_29c4_c762_9fa3),
            (0x3fcf_8771_94b6_497f, 0x3f86_32ae_96eb_90dd),
            (0x3fd2_601e_173a_67c4, 0x3f72_397b_2d5e_24d7),
            (0x3fd3_c692_737f_9513, 0x3f66_22b3_0dc3_d871),
            (0x3fd4_f4ab_5515_12f6, 0x3f5c_b851_c4bc_1e4b),
            (0x3fd5_c116_7b89_6d42, 0x3f55_48e6_5fab_04e1),
            (0x3fd6_6988_b748_ed92, 0x3f50_8ea8_7ad6_f028),
            (0x3fd6_dda8_ee65_30da, 0x3f4b_c8f1_0fd3_360c),
            (0x3fd7_466a_cdf7_0642, 0x3f47_ad72_8529_546d),
            (0x3fd7_934b_3ac1_2250, 0x3f45_0887_82ae_6688),
        ] {
            let got = binom_dist_kernel(0.0, 16.0, f64::from_bits(p), false)
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "p = {p:#018x}");
        }
    }

    /// The beta density's three forms against Excel 16.0.20527's BETA.DIST(x, a, b, FALSE) (the
    /// Excel answer service, 2026-11-12; dc-6332.8).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_density_matches_excel() {
        let rows = [
            (0.25, 3.0, 5.0, 0x40009c8000000001_u64),
            (0.375, 2.5, 3.5, 0x3ffed1fa1511a903),
            (0.625, 300.0, 2.0, 0x3433c06c1adf8155),
            (0.55, 40.5, 30.25, 0x4018dedd5a1e2a24),
            (0.3, 1.0, 6.0, 0x3ff0227d028a1dfb),
            (0.7, 5.5, 1.0, 0x3ff1ad78a8d85149),
            (0.4, 0.5, 2.5, 0x3fe3f5d22a359e32),
            // Larger shape above 8 (Excel 16.0.20527 via Touchstone, dc-j9k.54).
            (0.5, 0.5, 9.0, 0x3f82e29f2428ba01),
            (0.68, 0.5, 9.5, 0x3f20f78e21fc4018),
            (0.25, 0.5, 15.3, 0x3fb25150313da3ba),
            (0.25, 0.5, 20.45, 0x3f934ae2696443d9),
        ];
        for (x, a, b, excel) in rows {
            let density = beta_density_checked(x, a, b).unwrap();
            assert_eq!(density.to_bits(), excel, "BETA.DIST({x}, {a}, {b}, FALSE)");
        }
    }

    /// Touchstone 16.0.20625, dc-beta-density-reflected-log1p-8x8s8.
    /// These six rows separate the stored logarithm from the atanh series.
    /// The midpoint cases in dc-v6m2c identify that logarithm as LN(x).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_density_above_099_uses_a_stored_logarithm() {
        #[rustfmt::skip]
        let rows: &[(u64, u64, u64, u64)] = &[
            (0x3fefffe4ec1ee382, 0x40f2e898bed8cf88, 0x3fec57f50c1c6c95, 0x40d9c0ed092d8e30),
            (0x3fefffe4ec1ee382, 0x40f2e898bed8cf88, 0x3fec57f50c1c6c96, 0x40d9c0ed092d8e33),
            (0x3fefe4d33131b1c1, 0x3fc9a8166639b3c3, 0x3ff5d5f119d832ab, 0x3f9bf4c0033ffdc3),
            (0x3fefd40f695935fe, 0x3feafedaddfa31e4, 0x3fb1c7d68a992ac0, 0x4021af5bcf94c575),
            (0x3feffeb19d560fd9, 0x40b7c08bb61a19a4, 0x3fc9ccd862dfe3ea, 0x4080398bd9b9917b),
            (0x3feff482afbc5283, 0x40b3401b0e3e3a43, 0x3fe8600cf304d476, 0x4004664f396c74bf),
        ];
        for &(x, a, b, excel) in rows {
            let (x, a, b) = (f64::from_bits(x), f64::from_bits(a), f64::from_bits(b));
            let density = beta_density_checked(x, a, b).unwrap();
            assert_eq!(density.to_bits(), excel, "BETA.DIST({x:e}, {a:e}, {b:e}, FALSE)");
        }
    }

    /// The binomial's lower tail is the beta's complement output at (p, q): Excel 16.0.20527
    /// gives BINOM.DIST(3, 7, 0.5, TRUE) = 0.5 - 2^-53 where BETA.DIST(0.5, 4, 4, TRUE) is
    /// 0.5 + 2^-53 (dc-6332.8).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binomial_lower_tail_is_the_beta_complement_at_p() {
        let rows = [
            (3.0, 7.0, 0.5, 0x3fdffffffffffffe_u64),
            (2.0, 5.0, 0.3, 0x3feac80c73abc947),
            (4.0, 9.0, 0.25, 0x3fee6f3000000000),
            (1.0, 6.0, 0.1, 0x3fec57f0ed3d859c),
            // Large-shape bfrac witness (dc-j9k.54).
            (667.0, 1000.0, 0.98, 0x024efd3fa03d6eaa),
        ];
        for (k, n, p, excel) in rows {
            let tail = binom_dist_kernel(k, n, p, true).unwrap();
            assert_eq!(tail.to_bits(), excel, "BINOM.DIST({k}, {n}, {p}, TRUE)");
        }
    }

    /// dc-j9k's D180: the Temme arm keeps Excel's truncated fraction.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn poisson_tail_keeps_the_truncated_fraction() {
        let mean = (128159288.0 * 67108864.0 + 59652325.0) / 70368744177664.0;
        assert_eq!(
            poisson_dist_kernel(100.0, mean, true).unwrap().to_bits(),
            0x3f96_a06a_3c48_3193
        );
    }

    /// BINOM.DIST(n - 1, n, p, TRUE) with 1 - p below 0.1 is not BETA.DIST(1 - p, 1, n): at n = 10,
    /// p = 0.99 the two Excel answers differ by five units. Excel 16.0 build 20527, the question
    /// service, 2026-11-09 (R43). It is the other unit-shape arm, the complement output of
    /// `I_p(n, 1)`; see `binomial_cdf_one_short_of_n_is_the_unit_shape_arm`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binomial_cdf_one_short_of_n_matches_excel() {
        let rows: [(f64, f64, f64, u64); 6] = [
            (19.0, 20.0, 0.95, 0x3fe4874887e5b9b4),
            (99.0, 100.0, 0.999, 0x3fb85f8ab6781056),
            (9.0, 10.0, 0.99, 0x3fb87a6a94bfa208),
            (49.0, 50.0, 0.97, 0x3fe9059bc30fc602),
            (4.0, 5.0, 0.93, 0x3fd379d77d69880c),
            (29.0, 30.0, 0.995, 0x3fc1deee48dd912d),
        ];
        for (k, n, p, expected) in rows {
            let got = binom_dist_kernel(k, n, p, true).unwrap();
            assert_eq!(got.to_bits(), expected, "BINOM.DIST({k},{n},{p},TRUE)");
        }
    }

    /// One success short of all, the cumulative has no arm of its own: it is the complement output
    /// of the incomplete beta's unit-shape arm at the pair `(p, q)`, `0.5 + (0.5 - EXP(n LN(p)))`
    /// up to `p = 0.9` and `-expm1(n LN(p))` above, the stored x87 product and the stored-step
    /// `expm1`. The arm this replaced (`-expm1(n * log1p(-q))` for `q < 0.1`, a correctly rounded
    /// `log1p` and the binary64 `expm1`) differed in three places, all found by the smart-fuzzer
    /// batches of 2026-12-05 (docs/research/smart-fuzzer-plan.md, appendices C and D):
    /// at `p = 0.9` exactly, where `q < 0.1` holds and `p > 0.9` does not; where `ln p` is a
    /// binary64 tie (`1 - p` = 2, 12, 40, 56, 144, ... units of 2^-53: Excel's stored logarithm
    /// rounds the 64-bit tie to even); and on scattered rows where the two `expm1` graphs part.
    ///
    /// Excel 16.0.20625.20142 through Touchstone (dc-ymjf.2.25, lane fbl5, 2026-12-06), `k = n - 1`:
    /// `p = 0.9`, n 2..600: 507 -> 599 of 599; `1 - p` = 1..64 units, 16 values of n: 971 ->
    /// 1,024 of 1,024; 65..599 units, 6 values of n: 3,184 -> 3,210 of 3,210; `p` = 0.93359375
    /// and 0.9189453125, n 2..800: 1,596 -> 1,598 of 1,598; 6,000 random rows (`1 - p` 1e-13 ..
    /// 0.1, n 2..200,000): 5,994 -> 6,000.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binomial_cdf_one_short_of_n_is_the_unit_shape_arm() {
        let rows: &[(f64, f64, u64, u64)] = &[
            // p = 0.9 exactly.
            (2.0, 3.0, 0x3feccccccccccccd, 0x3fd15810624dd2f0), // before +1 ulp
            (4.0, 5.0, 0x3feccccccccccccd, 0x3fda35696e58a32e), // before +2 ulp
            (63.0, 64.0, 0x3feccccccccccccd, 0x3feff6576b490a16), // before -1 ulp
            (77.0, 78.0, 0x3feccccccccccccd, 0x3feffdca5a50cc80), // before +1 ulp
            (115.0, 116.0, 0x3feccccccccccccd, 0x3feffff5ad95d936), // before -1 ulp
            (240.0, 241.0, 0x3feccccccccccccd, 0x3feffffffffeb5ca), // before -1 ulp
            (317.0, 318.0, 0x3feccccccccccccd, 0x3fefffffffffffe6), // before +1 ulp
            // ln p a binary64 tie: 1 - p = 2, 12, 40, 144, 176, 208, 240 units of 2^-53.
            (1.0, 2.0, 0x3feffffffffffffe, 0x3cbffffffffffffe), // before +2 ulp
            (33.0, 34.0, 0x3feffffffffffffe, 0x3d00ffffffffffee), // before +1 ulp
            (609.0, 610.0, 0x3feffffffffffffe, 0x3d430ffffffffe95), // before +1 ulp
            (4.0, 5.0, 0x3feffffffffffff4, 0x3cfdffffffffffe9), // before +1 ulp
            (143.0, 144.0, 0x3feffffffffffff4, 0x3d4afffffffffd2b), // before +2 ulp
            (2583.0, 2584.0, 0x3feffffffffffff4, 0x3d8e47ffffffc6b6), // before +1 ulp
            (33.0, 34.0, 0x3fefffffffffffd8, 0x3d453ffffffffe49), // before +1 ulp
            (986.0, 987.0, 0x3fefffffffffffd8, 0x3d9346ffffffd198), // before +1 ulp
            (1.0, 2.0, 0x3fefffffffffff70, 0x3d21ffffffffffd7), // before +1 ulp
            (6.0, 7.0, 0x3fefffffffffff50, 0x3d433ffffffffec1), // before +1 ulp
            (29.0, 30.0, 0x3fefffffffffff30, 0x3d685ffffffff706), // before +1 ulp
            (999.0, 1000.0, 0x3fefffffffffff10, 0x3dbd4bfffffe5346), // before +1 ulp
            // Dyadic p above 0.9 (the two rows of the fuzzer's dyadic batch).
            (12.0, 13.0, 0x3fede00000000000, 0x3fe2e6ed1e204fb2), // before +2 ulp
            (212.0, 213.0, 0x3fed680000000000, 0x3feffffff7dc6d22), // before +1 ulp
            // Random rows.
            (426.0, 427.0, 0x3fefffffffffdfff, 0x3dfab0d57fe9ca2c), // before +2 ulp
            (2678.0, 2679.0, 0x3feffffa0d4c8585, 0x3f7f013b94a7f80e), // before -1 ulp
            (2.0, 3.0, 0x3fefffffff756841, 0x3e29fc73cf8f7412), // before +1 ulp
            (716.0, 717.0, 0x3fefffffffffefff, 0x3df669667ff05352), // before +1 ulp
            (112955.0, 112956.0, 0x3fefffee3fcbbe74, 0x3fe3b30e2d963e50), // before -1 ulp
            (20497.0, 20498.0, 0x3fefffffffffd280, 0x3e5c7665f9abda18), // before +1 ulp
        ];
        for &(k, n, p_bits, expected) in rows {
            let got = binom_dist_kernel(k, n, f64::from_bits(p_bits), true).unwrap().to_bits();
            assert_eq!(got, expected, "BINOM.DIST({k}, {n}, {p_bits:#018x}, TRUE): got {got:#018x}");
        }
    }

    /// BINOM.DIST.RANGE(n, p, s, n - 1) past a lower cumulative of 0.9 is #DIV/0! when the tail
    /// beyond `n - 1` stores as a non-zero subnormal; that tail is the power of the stored `1 - q`
    /// (see `range_top_tail`). Excel 16.0.20625.20142 through Touchstone (dc-7me49, lane fbl5,
    /// 2026-12-06): 32,012 rows (20,000 upper-tail rows, 1,012 rows on both edges of the error at
    /// eight n, 11,000 rows mapping `n ln p` from -690 to -815): 30,358 -> 32,011.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binom_dist_range_top_tail_subnormal_is_div0() {
        let rows: &[(u64, u64, u64, u64, Option<u64>)] = &[
            // The error: before, the engine answered the number in the comment.
            (0x406ba00000000000, 0x3fa1e1d1a6e893a7, 0x4043800000000000, 0x406b800000000000, None), // n=221 s=39: 1.05e-16
            (0x4088b00000000000, 0x3fd97da956ddd8a8, 0x4077a00000000000, 0x4088a80000000000, None), // n=790 s=378
            (0x4056800000000000, 0x3f361311ef28cbad, 0x3ff0000000000000, 0x4056400000000000, None), // n=90 s=1: 0.0299
            (0x4070000000000000, 0x3fb0075ce3421089, 0x404d800000000000, 0x406fe00000000000, None), // n=256 s=59
            (0x408b200000000000, 0x3fdbd9ea0f55657a, 0x407bc00000000000, 0x408b180000000000, None), // n=868 s=444
            (0x4049000000000000, 0x3e96a09e667f3bd6, 0x3ff0000000000000, 0x4048800000000000, None), // n=50 s=1, p^n = 0
            (0x4049000000000000, 0x3e96a09e667f3bd6, 0x4000000000000000, 0x4048800000000000, None), // n=50 s=2, p^n = 0
            (0x4056800000000000, 0x3f39029c3062eaa6, 0x4000000000000000, 0x4056400000000000, None), // n=90 s=2
            // The edge follows 1 - q, not p: p^n is already normal on the first row.
            (0x4079000000000000, 0x3fc5c7f14f9f2c8a, 0x4057800000000000, 0x4078f00000000000, None),
            (0x4079000000000000, 0x3fc5c7f14f9f2c8b, 0x4057800000000000, 0x4078f00000000000, Some(0x3f42a2d59c3b73e6)),
            // Numbers: a lower cumulative up to 0.9 with a subnormal power, and p above 0.9.
            (0x4079000000000000, 0x3fc5c7f14f9f2c83, 0x3ff0000000000000, 0x4078f00000000000, Some(0x3ff0000000000000)),
            (0x4079000000000000, 0x3fc5c7f14f9f2c83, 0x4051000000000000, 0x4078f00000000000, Some(0x3fe0c622ac53439c)),
            (0x40d3880000000000, 0x3feee1656255e22d, 0x40d3644000000000, 0x40d387c000000000, Some(0x21346191cfeed958)),
            (0x40d3880000000000, 0x3feee14c1646890d, 0x40d3644000000000, 0x40d387c000000000, Some(0x2130b409b34906e3)),
        ];
        for &(n, p, s, s2, expected) in rows {
            let got = binom_dist_range_kernel(f64::from_bits(n), f64::from_bits(p), f64::from_bits(s), Some(f64::from_bits(s2)));
            let want = expected.map(f64::from_bits).ok_or(WorksheetErrorCode::Div0);
            assert_eq!(
                got.map(f64::to_bits),
                want.map(f64::to_bits),
                "BINOM.DIST.RANGE({}, {p:#018x}, {}, {})",
                f64::from_bits(n),
                f64::from_bits(s),
                f64::from_bits(s2)
            );
        }
    }

    /// Far in the upper tail the incomplete beta flushes small values to zero unevenly (at n = 396
    /// the tail beyond 392 is 2.4e-307 and the tails beyond 388 to 391 are 0), so the difference
    /// of upper tails can come out negative. Excel then answers the sum of the masses, added
    /// upward from `s`, the mirror of what it does when the upper cumulative is zero at the low
    /// end (dc-j9k.763). When both tails are zero it answers 0.
    ///
    /// Excel 16.0.20625.20142 through Touchstone (dc-7me49, lane fbl5, 2026-12-06): 250,000
    /// engine-screened far-tail rows held 24 where the difference was negative; Excel is the
    /// ascending sum of the engine's own masses on 24 of 24 (the descending sum on 21). The first
    /// row is the smart fuzzer's (docs/research/smart-fuzzer-plan.md appendix D, cluster E).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binom_dist_range_negative_tail_difference_sums_the_masses() {
        let rows: &[(u64, u64, u64, u64, u64)] = &[
            (0x4078c00000000000, 0x3fc467a38da6b62c, 0x4078700000000000, 0x4078800000000000, 0x0161899fcf5c882d), // (396, p, 391, 392)
            (0x4073b00000000000, 0x3fb7ac2384ee1b67, 0x4072f00000000000, 0x4073400000000000, 0x03301f3ff101ef37), // n=315 s=303 s2=308
            (0x40a67e0000000000, 0x3fe90eaca909461e, 0x40a6740000000000, 0x40a67c0000000000, 0x03062a2a09db8ff2), // n=2879 s=2874 s2=2878
            (0x40a6920000000000, 0x3fe9165cbe1ad4bb, 0x40a6880000000000, 0x40a6900000000000, 0x031e415f254c7114), // n=2889 s=2884 s2=2888
            (0x40a0200000000000, 0x3fe6c02981afd51a, 0x40a0160000000000, 0x40a01e0000000000, 0x030c6eef4cbc90d4), // n=2064 s=2059 s2=2063
            (0x409f540000000000, 0x3fe67b3068da0aed, 0x409f400000000000, 0x409f500000000000, 0x02b67a96708b56d1), // n=2005 s=2000 s2=2004
            (0x4071500000000000, 0x3fb081660d7a62fd, 0x4070800000000000, 0x4070c00000000000, 0x03218650cf4eb41d), // n=277 s=264 s2=268
            (0x4073a00000000000, 0x3fb7993e66b38f51, 0x4072f00000000000, 0x4073300000000000, 0x02d0de06eafe2ed2), // n=314 s=303 s2=307
            // Both tails zero: 0, though the masses are positive (396, p, 390, 391).
            (0x4078c00000000000, 0x3fc467a38da6b62c, 0x4078600000000000, 0x4078700000000000, 0),
        ];
        for &(n, p, s, s2, expected) in rows {
            let got = binom_dist_range_kernel(f64::from_bits(n), f64::from_bits(p), f64::from_bits(s), Some(f64::from_bits(s2)))
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "BINOM.DIST.RANGE({}, {p:#018x}, {}, {})", f64::from_bits(n), f64::from_bits(s), f64::from_bits(s2));
        }
    }

    /// Below a thousandth of the tail it subtracts, the difference gives way to the sum of the masses
    /// (Excel 16.0.20625.20232, dc-51lkt): each pair is the last row that sums and the first that subtracts.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binom_dist_range_sums_the_masses_below_a_thousandth_of_the_tail() {
        let rows: &[(f64, f64, f64, f64, u64)] = &[
            (388500585.0, 0.5, 194220725.0, 194220727.0, 0x3eb6_a0c0_0daa_4cfe),
            (388306291.0, 0.5, 194123586.0, 194123588.0, 0x3eb6_a344_a4b5_9c00),
            (596180831.0, 0.5, 298078203.0, 298078210.0, 0x3f24_c822_6c11_2a19),
            (595882673.0, 0.5, 297929127.0, 297929134.0, 0x3f24_c971_29ea_4800),
            (233600149.0, 0.2, 46723081.0, 46723092.0, 0x3f46_a4d7_90b1_34c5),
            (233483322.0, 0.2, 46699714.0, 46699725.0, 0x3f46_a6b0_3bcb_f800),
            (308545489.0, 0.5, 154283264.0, 154283303.0, 0x3f4c_fb29_fe67_dce7),
            (308391181.0, 0.5, 154206107.0, 154206146.0, 0x3f4c_fd63_b201_9800),
            (541869607.0, 0.5, 270952259.0, 270952264.0, 0x3f11_80fe_8fdd_feff),
            (541598611.0, 0.5, 270816757.0, 270816762.0, 0x3f11_81e7_6138_cc00),
            (574650746.0, 0.5, 287349342.0, 287349346.0, 0x3ef7_9ec1_2c38_9a46),
            (862683800.0, 0.2, 172560255.0, 172560259.0, 0x3ef8_184f_2ba0_5400),
            (462500696.0, 0.7, 323780051.0, 323780053.0, 0x3eb6_a30b_0532_e299),
            (462269394.0, 0.7, 323618133.0, 323618135.0, 0x3eb6_a317_7657_e400),
        ];
        for &(n, p, s, s2, expected) in rows {
            let got = binom_dist_range_kernel(n, p, s, Some(s2)).unwrap().to_bits();
            assert_eq!(got, expected, "BINOM.DIST.RANGE({n}, {p}, {s}, {s2})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn argument_rules_match_excel() {
        assert_eq!(binom_dist_kernel(0.0, 10.0, 1.0, false), Err(NUM));
        assert_eq!(binom_dist_kernel(6.0, 10.0, 1.0, false), Ok(0.0));
        assert_eq!(binom_dist_kernel(6.0, 10.0, 0.0, true), Ok(1.0));
        assert_eq!(binom_dist_kernel(11.0, 10.0, 0.5, true), Err(NUM));
        assert_eq!(binom_inv_kernel(10.0, 1.0, 0.5), Err(NUM));
        assert_eq!(binom_inv_kernel(6.0, 0.5, 0.75), Ok(4.0));
        assert_eq!(poisson_dist_kernel(2.0, 0.0, false), Ok(0.0));
        assert_eq!(expon_dist_kernel(1e-300, 1e-10, true), Ok(0.0));
        assert_eq!(hypergeom_dist_kernel(5.0, 4.0, 8.0, 20.0, true), Ok(1.0));
        assert_eq!(negbinom_dist_kernel(10.0, 5.0, 1.0, false), Err(NUM));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn stirling_table_is_the_definition() {
        // stirling_error(1) = 1 - ln sqrt(2 pi), cut to 16 decimals.
        assert!((stirling_error(1.0) - (1.0 - LN_SQRT_2PI)).abs() < 1e-16);
        // The series arm against the definition's value at 8 and 100.
        assert!((stirling_error(8.0) - 0.010411265261972096).abs() < 1e-16);
        assert!((stirling_error(100.0) - 0.0008333305556349147).abs() < 1e-17);
    }

    /// Excel 16.0.20527 (dc-j9k.64, frozen proof SHA-256 e727a10f): `poisson_mass` and
    /// `poisson_compensation_error` use the compensated `exp` route for `x <= 1.1 || lambda <= 1.1`
    /// (inclusive at `0x3ff199999999999a`, switching to Loader at `0x3ff199999999999b`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn poisson_mass_threshold_is_inclusive_one_point_one() {
        use crate::ported::beta_gamma_stats_family::gamma_dist_kernel;
        let rows: [(u64, u64, bool, u64); 9] = [
            // 1.0 < alpha <= 1.1 interior PDF and CDF (x > 1.1).
            (0x402c_d737_0130_3c56, 0x3ff1_09f6_d142_f97f, false, 0x3ea6_8cd0_3470_4d10),
            (0x3ff5_8d95_3d77_8a94, 0x3ff0_0696_2231_3be7, true, 0x3fe7_a967_fe48_a288),
            (0x4020_98a1_2697_b948, 0x3ff0_4ec2_c768_47d2, false, 0x3f31_2e0a_25ce_1a08),
            // Exact alpha == 1.1 vs next_up(1.1) switch.
            (0x4011_c116_f0d0_c789, 0x3ff1_9999_9999_999a, false, 0x3f8d_844e_a734_fe8c),
            (0x4011_c116_f0d0_c789, 0x3ff1_9999_9999_999b, false, 0x3f8d_844e_a734_fe95),
            // Exact x == 1.1 vs next_up(1.1) switch (PDF and CDF).
            (0x3ff1_9999_9999_999a, 0x4010_92d7_4810_cc80, false, 0x3faf_eae6_ae86_5147),
            (0x3ff1_9999_9999_999b, 0x4010_92d7_4810_cc80, false, 0x3faf_eae6_ae86_514a),
            (0x3ff1_9999_9999_999a, 0x4018_6529_3948_3a7e, true, 0x3f4a_85ed_ce9d_ded6),
            (0x3ff1_9999_9999_999b, 0x4018_6529_3948_3a7e, true, 0x3f4a_85ed_ce9d_dedc),
        ];
        for (x_bits, a_bits, cum, expected) in rows {
            let got = gamma_dist_kernel(f64::from_bits(x_bits), f64::from_bits(a_bits), 1.0, cum)
                .unwrap()
                .to_bits();
            assert_eq!(
                got, expected,
                "GAMMA.DIST({x_bits:#018x}, {a_bits:#018x}, 1, {cum})"
            );
        }
        // Compensation overflow boundary at lambda == 1.1 vs next_up(1.1): #NUM! at 1.1, 0.0/1.0 above.
        let one_point_one = f64::from_bits(0x3ff1_9999_9999_999a);
        let above_one_point_one = f64::from_bits(0x3ff1_9999_9999_999b);
        assert!(!poisson_mass_checked(2.0_f64.powi(60), one_point_one).is_ok_and(f64::is_finite));
        assert_eq!(poisson_mass_checked(2.0_f64.powi(60), above_one_point_one), Ok(0.0));
        assert_eq!(poisson_dist_kernel(2.0_f64.powi(60), one_point_one, false), Err(NUM));
        assert_eq!(poisson_dist_kernel(2.0_f64.powi(60), one_point_one, true), Err(NUM));
        assert_eq!(poisson_dist_kernel(2.0_f64.powi(60), above_one_point_one, false), Ok(0.0));
        assert_eq!(poisson_dist_kernel(2.0_f64.powi(60), above_one_point_one, true), Ok(1.0));
        // The mass's deviance denominator alpha + x / beta overflows with 2 pi alpha finite:
        // Excel gives #DIV/0! for GAMMA.DIST(8.25E+307*2, 2E+307, 1, FALSE) and TRUE (sweep280
        // S05-GAMMA); the Poisson functions show every such failure as #NUM!.
        let huge = 8.25e307 * 2.0;
        for cum in [false, true] {
            assert_eq!(gamma_dist_kernel(huge, 2e307, 1.0, cum), Err(WorksheetErrorCode::Div0));
            assert_eq!(poisson_dist_kernel(2e307, huge, cum), Err(NUM));
        }
        // A count below one answers EXP(-mean) ahead of the mean's check (Excel 16.0.20625,
        // sweep280 dist round 12): POISSON(0.5,-1,FALSE) is 2.718281828459045,
        // POISSON(0,-709,TRUE) is 8.2E+307, POISSON.DIST(0,-710,FALSE) is #NUM! (an EXP overflow,
        // published as #NUM! by the number rule); a negative count is #NUM!.
        assert_eq!(poisson_dist_kernel(0.5, -1.0, false), Ok(excel_exp(1.0)));
        assert!((excel_exp(1.0) - 2.718281828459045).abs() < 1e-15);
        assert_eq!(poisson_dist_kernel(0.0, -709.0, true), Ok(excel_exp(709.0)));
        assert!(excel_exp(709.0) > 8.2e307 && excel_exp(709.0).is_finite());
        assert!(!poisson_dist_kernel(0.0, -710.0, false).unwrap().is_finite());
        assert_eq!(poisson_dist_kernel(-0.5, 1.0, false), Err(NUM));
        assert_eq!(poisson_dist_kernel(1.0, -1.0, false), Err(NUM));
    }

    /// A large-population cumulative takes bounded work: HYPGEOM.DIST(N/2, N-1, N, 2N, TRUE) at
    /// N near 2^30 summed about 5*10^8 masses (minutes) before dc-6332.17. The ratio route agrees with
    /// the one-by-one sum to 1e-12 where both can run.
    /// Native-only: wall-clock bound, wide enough for a machine that runs many builds beside it.
    #[test]
    fn large_population_cumulative_is_bounded() {
        assert_eq!(
            hypergeom_dist_kernel(536870912.0, 1073741823.0, 1073741824.0, 2147483648.0, true),
            Err(NUM),
        );
        let n = 1073741822.0;
        let t = std::time::Instant::now();
        let v = hypergeom_dist_kernel(n / 2.0, n - 1.0, n, 2.0 * n, true).unwrap();
        let v2 = hypergeom_dist_kernel(n - 2.0, n - 1.0, n, n, true).unwrap_or(1.0);
        assert!(t.elapsed().as_secs_f64() < 20.0, "took {:?}", t.elapsed());
        assert!(v > 0.0 && v < 1.0 && v2 <= 1.0);
        for (s, nn, k, bn) in [
            (30000.0, 70000.0, 60000.0, 100000.0),
            (45000.0, 70000.0, 60000.0, 100000.0),
            (50000.0, 99999.0, 100000.0, 200000.0),
            (20000.0, 50000.0, 40000.0, 100000.0),
        ] {
            let slow: f64 = (0..=(s as u64))
                .map(|i| hypergeom_mass(i as f64, nn, k, bn))
                .sum();
            let fast = hypergeom_cumulative(s, nn, k, bn);
            assert!((slow.min(1.0) - fast).abs() < 1e-12, "{s} {nn} {k} {bn}: {slow} {fast}");
        }
    }

    /// Excel 16.0.20527.20196 (dc-iuwct.52): large-shape near-mean BINOMDIST/BETA.DIST
    /// (`min(a, b) > 10_000 && lambda <= 0.03 * min(a, b)`) runs `bratio_basym` with Excel's
    /// `rlog1` and scaled `erfc`, and the `[368]` reflected saddle-point mass/CDF stays accurate
    /// across `atanh_tail`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_iuwct_52_binomdist_basym_and_reflected_prefactor_match_excel() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;

        // $[239] (ww2 dc-iuwct.52-current-BINOMDIST.json): a=25029, b=19972, lam/b=0.0269 -> basym.
        let got_239 = binom_dist_kernel(
            f64::from_bits(0x40d380c000000000),
            f64::from_bits(0x40e5f90000000000),
            f64::from_bits(0x3fdd2b5b5996353c),
            true,
        )
        .unwrap()
        .to_bits();
        let exp_239 = 0x3e870a244375fef5_u64;
        assert!(
            got_239.abs_diff(exp_239) == 0,
            "$[239] got {got_239:#018x}, expected {exp_239:#018x} ({} ULP)",
            got_239.abs_diff(exp_239)
        );

        // Additional n=45,000 basym rows from ax2/beta-stages-BINOMDIST-answers.jsonl (exact).
        let exact_basym_rows: &[(u64, u64, u64, u64)] = &[
            (0x40d30ec000000000, 0x40e5f90000000000, 0x3fdc0328c09f30b4, 0x3fa600316ed71f88), // $[425]
            (0x40d3b60000000000, 0x40e5f90000000000, 0x3fdd1f35f6381ce7, 0x3f6767d665a55dfb), // $[208]
            (0x40d6454000000000, 0x40e5f90000000000, 0x3fe087f8fc739266, 0x3ef071e2b3d968ea), // $[461]
            (0x40d8228000000000, 0x40e5f90000000000, 0x3fe1bb04d445fdb4, 0x3f93598f6ca960f9), // $[323]
            (0x40da228000000000, 0x40e5f90000000000, 0x3fe32f92f563f536, 0x3f92a550890db5ba), // $[369]
            (0x40e04de000000000, 0x40e5f90000000000, 0x3fe7e9e691b76a4b, 0x3f75006b17d600f1), // $[366]
            (0x40e06f8000000000, 0x40e5f90000000000, 0x3fe8024e1f8038e0, 0x3fc10584ac3542c8), // $[295]
        ];
        for &(kb, nb, pb, exp) in exact_basym_rows {
            let got = binom_dist_kernel(
                f64::from_bits(kb),
                f64::from_bits(nb),
                f64::from_bits(pb),
                true,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                got, exp,
                "BINOMDIST({kb:#018x}, {nb:#018x}, {pb:#018x}, TRUE) got {got:#018x}, expected {exp:#018x} ({} ULP)",
                got.abs_diff(exp)
            );
        }

        // Exact b == 10_000 (bfrac) vs next_up(10_000) (basym) boundary on BETA.DIST.
        let x_edge = (15000.0 - 0.02 * 10000.0) / 25000.0;
        let at_10k = beta_dist_kernel(x_edge, 15000.0, 10000.0, true, 0.0, 1.0)
            .unwrap()
            .to_bits();
        let above_10k = beta_dist_kernel(x_edge, 15000.0, 10000.0_f64.next_up(), true, 0.0, 1.0)
            .unwrap()
            .to_bits();
        assert!(
            at_10k.abs_diff(0x3f7464f2c23df2c5) == 0,
            "at_10k got {at_10k:#018x}, expected ~0x3f7464f2c23df2c5 ({} ULP)",
            at_10k.abs_diff(0x3f7464f2c23df2c5)
        );
        assert!(above_10k.abs_diff(0x3f7464f2c23df585) == 0);

        // $[368] (ww2 dc-iuwct.52-current-BINOMDIST.json & BINOM.DIST.json): reflected mass & CDF.
        let got_368_pmf = binom_dist_kernel(
            f64::from_bits(0x40a3620000000000),
            f64::from_bits(0x40aff40000000000),
            f64::from_bits(0x3fda8a9379aada7c),
            false,
        )
        .unwrap()
        .to_bits();
        let exp_368_pmf = 0x241a688b62963e03_u64;
        assert!(
            got_368_pmf.abs_diff(exp_368_pmf) == 0,
            "$[368] PMF got {got_368_pmf:#018x}, expected {exp_368_pmf:#018x} ({} ULP)",
            got_368_pmf.abs_diff(exp_368_pmf)
        );
        let got_368_cdf = binom_dist_kernel(
            f64::from_bits(0x4099240000000000),
            f64::from_bits(0x40aff60000000000),
            f64::from_bits(0x3fe2bab6432a92c2),
            true,
        )
        .unwrap()
        .to_bits();
        let exp_368_cdf = 0x2420acf3c222a627_u64;
        assert!(
            got_368_cdf.abs_diff(exp_368_cdf) == 0,
            "$[368] CDF got {got_368_cdf:#018x}, expected {exp_368_cdf:#018x} ({} ULP)",
            got_368_cdf.abs_diff(exp_368_cdf)
        );
    }

    /// ax2/beta-stages-BINOMDIST-answers.jsonl $[219], re-read through
    /// Touchstone on Excel 16.0.20625.20142. The basym first correction
    /// uses the binary64 2/3 coefficient (dc-7me49).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn basym_binomdist_ax2_219_matches_excel() {
        let actual = binom_dist_kernel(
            f64::from_bits(0x40cd128000000000),
            f64::from_bits(0x40e5f90000000000),
            f64::from_bits(0x3fd58896360aa93c),
            true,
        )
        .unwrap()
        .to_bits();
        assert_eq!(actual, 0x3f76129842676111);
    }

    /// Excel 16.0.20527 (ww2 `dc-iuwct.63-current-NEGBINOM.DIST.json` & ig5 Touchstone probes):
    /// 1. `NEGBINOM.DIST(0, s, p, FALSE/TRUE)` preserves subnormal `exp(s * ln(p))` down to `5e-324`.
    /// 2. `bratio_bgrat` returns `0.0` (discarding the `bup` seed `w` as well) when both
    ///    `|u * s_no| < DBL_MIN` (the `n >= 1` recurrence starting from `j = 0`) and
    ///    `w + u * summ < 2^-970` (`DBL_MIN / f64::EPSILON`).
    /// 3. `bratio_bup` flushes `first = (x * y / a) * density` (not `x * y * density`) when subnormal.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_iuwct_63_negbinom_and_bgrat_underflow_match_excel() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;

        // f = 0 subnormal preservation (both CDF and PMF).
        let f0_subnormal_rows: &[(&str, f64, u64, u64)] = &[
            ("933-708.4-0", 933.0, 0x3fddf3d550cdb752, 0x000ff15b469edf89),
            ("933-714.38-0", 933.0, 0x3fddc2cf0abec727, 0x00000a46d11b1509),
            ("933-724-0", 933.0, 0x3fdd74b0e5da5397, 0x000000002ce791f3),
            ("45000-708.4-0", 45000.0, 0x3fef800caa1d5685, 0x000ff15b469f0764),
            ("181323-714.38-0", 181323.0, 0x3fefdfc9cdb574be, 0x00000a46d11b1507),
        ];
        for &(label, s, p_bits, exp) in f0_subnormal_rows {
            let p = f64::from_bits(p_bits);
            for cum in [false, true] {
                let got = negbinom_dist_kernel(0.0, s, p, cum).unwrap().to_bits();
                assert_eq!(
                    got, exp,
                    "NEGBINOM.DIST(0, {s}, {p_bits:#018x}, {cum}) [{label}]"
                );
            }
        }

        // Large-s bgrat 2^-970 cutoff (f = 1..5 zero; f = 13 nonzero; s = 933 bpser nonzero).
        let zero_rows: &[(&str, f64, f64, u64)] = &[
            ("45000-714.38-3", 3.0, 45000.0, 0x3fef7efa2648ba69),
            ("45000-706-1", 1.0, 45000.0, 0x3fef807ac4c3147e),
            ("45000-706-5", 5.0, 45000.0, 0x3fef807ac4c3147e),
            ("181323-714.38-3", 3.0, 181323.0, 0x3fefdfc9cdb574be),
        ];
        for &(label, f, s, p_bits) in zero_rows {
            let got = negbinom_dist_kernel(f, s, f64::from_bits(p_bits), true)
                .unwrap()
                .to_bits();
            assert_eq!(got, 0, "NEGBINOM.DIST({f}, {s}, {p_bits:#018x}, TRUE) [{label}]");
        }
        let got_f13 = negbinom_dist_kernel(13.0, 45000.0, f64::from_bits(0x3fef807ac4c3147e), true)
            .unwrap()
            .to_bits();
        assert!(
            got_f13.abs_diff(0x05ec703f7dba5b13) == 0,
            "45000-706-13 got {got_f13:#018x}, expected 0x05ec703f7dba5b13"
        );
        let got_933_f1 = negbinom_dist_kernel(1.0, 933.0, f64::from_bits(0x3fddc2cf0abec727), true)
            .unwrap()
            .to_bits();
        assert!(
            got_933_f1 != 0 && got_933_f1.abs_diff(0x001413c2eb41cb11) == 0,
            "933-714.38-1 got {got_933_f1:#018x}, expected 0x001413c2eb41cb11"
        );

        // bup flushes `first = (x*y/a)*density`, not `x*y*density` (a=45000, b=14.1, b0=0.1).
        let x_nz = (-709.0_f64 / 45000.0).exp();
        let x_zr = (-709.5_f64 / 45000.0).exp();
        let got_bup_nz = beta_dist_kernel(x_nz, 45000.0, 14.1, true, 0.0, 1.0)
            .unwrap()
            .to_bits();
        let got_bup_zr = beta_dist_kernel(x_zr, 45000.0, 14.1, true, 0.0, 1.0)
            .unwrap()
            .to_bits();
        assert!(
            got_bup_nz != 0 && got_bup_nz.abs_diff(0x05b1c25ea3ebd38b) == 0,
            "BETA.DIST(exp(-709/45000), 45000, 14.1, TRUE) got {got_bup_nz:#018x}"
        );
        assert_eq!(got_bup_zr, 0, "BETA.DIST(exp(-709.5/45000), 45000, 14.1, TRUE)");

        // Catalogue-route check (Honesty Rule 5): NEGBINOM.DIST, NEGBINOMDIST, BETA.DIST,
        // and BETADIST publish measured subnormals rather than flushing or refusing them.
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
            value::{CalcValue, NumericMode},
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
        let call = |name: &str, args: &[CalcValue]| -> u64 {
            let target = catalogue().resolve_surface(Notation::Call, name).unwrap();
            let mut prepared = SliceArgs(args);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap()
                .as_number()
                .unwrap()
                .to_bits()
        };
        let p933 = f64::from_bits(0x3fddf3d550cdb752);
        assert_eq!(
            call(
                "NEGBINOM.DIST",
                &[
                    CalcValue::number(0.0),
                    CalcValue::number(933.0),
                    CalcValue::number(p933),
                    CalcValue::logical(true),
                ],
            ),
            0x000ff15b469edf89
        );
        assert_eq!(
            call(
                "NEGBINOMDIST",
                &[
                    CalcValue::number(0.0),
                    CalcValue::number(933.0),
                    CalcValue::number(p933),
                ],
            ),
            0x000ff15b469edf89
        );
        assert_eq!(
            call(
                "BETA.DIST",
                &[
                    CalcValue::number(p933),
                    CalcValue::number(933.0),
                    CalcValue::number(1.0),
                    CalcValue::logical(true),
                ],
            ),
            0x000ff15b469edf89
        );
        assert_eq!(
            call(
                "BETADIST",
                &[
                    CalcValue::number(p933),
                    CalcValue::number(933.0),
                    CalcValue::number(1.0),
                ],
            ),
            0x000ff15b469edf89
        );
        // Non-unit beta still flushes subnormal bpser results to 0.0.
        assert_eq!(
            call(
                "BETA.DIST",
                &[
                    CalcValue::number(1e-155),
                    CalcValue::number(2.0),
                    CalcValue::number(3.0),
                    CalcValue::logical(true),
                ],
            ),
            0
        );
    }

    /// Excel 16.0.20625.20108 via Touchstone (dc-j9k.626, cb30): `HYPGEOM.DIST` / `HYPGEOMDIST`
    /// evaluates `(BINOM.DIST(s, k, p, FALSE) / BINOM.DIST(n, N, p, FALSE)) * BINOM.DIST(n-s, N-k, p, FALSE)`
    /// at `p = max(s, n - s) / N`, `q = 1 - p`, with each `BINOM.DIST` leaf flushing subnormals to
    /// `0.0` and falling back to `p = n / N`, `q = 1 - p` when `BINOM.DIST(n, N, p, FALSE) == 0.0`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_626_hypergeom_saddle_point_and_fallback_match_excel() {
        let rows: &[(&str, f64, f64, f64, f64, bool, u64)] = &[
            // dc-j9k.626 representative (was +44 ULP under p = n / N).
            ("dc-j9k.626", 4.0, 80.0, 1_837_295.0, 2_832_151.0, false, 0x39e4deef47be4cf7),
            // Orbit triplet separating p = max(s, n - s) / N and (a / c) * b.
            ("orbit-240", 240.0, 800.0, 300.0, 1000.0, false, 0x3fb19709a9b0298a),
            ("orbit-60", 60.0, 200.0, 300.0, 1000.0, false, 0x3fb19709a9b0281c),
            ("orbit-140", 140.0, 700.0, 200.0, 1000.0, false, 0x3fb19709a9b0285e),
            // Exact DBL_MIN fallback boundary on c = BINOM.DIST(n, N, p, FALSE):
            // at N = 4892, c > DBL_MIN keeps p = 1/4; at N = 4896, c flushes to 0 and falls back to p = 1/2.
            ("c-above-dbl-min", 1223.0, 2446.0, 2446.0, 4892.0, false, 0x3f975bfc6f4d358e),
            ("c-flushed-fallback", 1224.0, 2448.0, 2448.0, 4896.0, false, 0x3f97598b24011404),
            // Numerator leaf underflow when c > DBL_MIN does not trigger fallback.
            ("a-flushed-zero", 615.0, 2440.0, 2440.0, 4880.0, false, 0x0000000000000000),
            ("a-above-dbl-min", 620.0, 2440.0, 2440.0, 4880.0, false, 0x0804ab1576f8102f),
            // Cumulative outward ratio tail around the mean s * N <= n * k.
            ("cdf-mean-60", 60.0, 200.0, 300.0, 1000.0, true, 0x3fe12fd02ab09627),
            ("cdf-above-mean-61", 61.0, 200.0, 300.0, 1000.0, true, 0x3fe3587a7a73140a),
            ("cdf-large-49999", 49999.0, 99999.0, 100000.0, 200000.0, true, 0x3fdffffffffffffe),
        ];
        for &(label, s, n, k, big_n, cum, exp) in rows {
            let got = hypergeom_dist_kernel(s, n, k, big_n, cum)
                .unwrap()
                .to_bits();
            assert_eq!(
                got, exp,
                "HYPGEOM.DIST({s}, {n}, {k}, {big_n}, {cum}) [{label}] got {got:#018x}, expected {exp:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binom_dist_range_subtracts_upper_tails_past_a_cumulative_of_nine_tenths() {
        // Excel 16.0.20625 through Touchstone (dc-j9k.447). Rows 0-1 straddle the switch:
        // the cumulative at s - 1 is 0.8839 and 0.9201. Past 0.9 Excel's answer is
        // BETA.DIST(p, s, n - s + 1) - BETA.DIST(p, s2 + 1, n - s2); the difference of the lower
        // cumulatives rounds to 0 for the far-tail rows (3 and 4). Row 6 is the dc-j9k.447
        // representative (n = 2670262), now matched bit-for-bit via dc-7me49's beta_basym staging.
        let rows: [(f64, f64, f64, f64, u64); 7] = [
            (100.0, 0.3, 36.0, 38.0, 0x3fb5047ada4d1cb0),
            (100.0, 0.3, 37.0, 39.0, 0x3fae2705b374d722),
            (1000.0, 0.5, 510.0, 525.0, 0x3fcc3d003fbc2d50),
            (60.0, 0.05, 45.0, 50.0, 0x36904623b2cf4aab),
            (5000.0, 0.95, 4935.0, 5000.0, 0x3694c2cbf5a9757c),
            (60.0, 0.77, 48.0, 60.0, 0x3fd6a7bc6eec3d30),
            (
                f64::from_bits(0x41445f5b00000000),
                f64::from_bits(0x3fd3dfd324a5909e),
                f64::from_bits(0x4129bc1600000000),
                f64::from_bits(0x413add8100000000),
                0x300abdbb1970971d,
            ),
        ];
        for (n, p, s, s2, want) in rows {
            let got = binom_dist_range_kernel(n, p, s, Some(s2)).unwrap().to_bits();
            assert_eq!(got, want, "BINOM.DIST.RANGE({n}, {p}, {s}, {s2})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binom_dist_range_far_lower_tail_matches_excel_fuzz_rows() {
        // dc-j9k.783: Excel 16.0.20625.20142 (sweep fuzz cluster, n = 2139678, mean far above s2): the
        // cumulative at s2 is the whole answer (the tail below s is 0), the incomplete beta's far tail.
        // Not covered: p = 3.9e-20 (1 - p rounds to 1), where Excel answers 0 and we answer n*p.
        let rows: [(u64, u64, u64, u64, u64); 5] = [
            (0x4140530f00000000, 0x3fe7333157d66dfc, 0x3ff0000000000000, 0x41379be900000000, 0x3df9b9c225323a00),
            (0x4140530f00000000, 0x3fe7333157d66dfc, 0x3ff0000000000000, 0x41379be9000003da, 0x3df9b9c225323a00),
            (0x4140530f00000000, 0x3fe7333157d66dfc, 0x3ff000001ad7f29b, 0x41379be900000000, 0x3df9b9c225323a00),
            (0x4140530f00000000, 0x3fe7333157d66dfc, 0x3fefae147ae147ae, 0x41379be900000000, 0x3df9b9c225323a00),
            (0x4140530f00000000, 0x3fe7333157d66dfc, 0x3ff0000000000000, 0x41379be900040000, 0x3df9b9c225323a00),
        ];
        for (n, p, s, s2, want) in rows {
            let (n, p, s, s2) = (f64::from_bits(n), f64::from_bits(p), f64::from_bits(s), f64::from_bits(s2));
            let got = binom_dist_range_kernel(n, p, s, Some(s2)).unwrap().to_bits();
            assert_eq!(got, want, "BINOM.DIST.RANGE({n}, {p}, {s}, {s2})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binom_cumulative_keeps_the_recurrence_when_the_unit_shape_addend_flushes() {
        // Excel 16.0.20625.20142, Touchstone dc-7me49. Each adjacent pair
        // straddles the cutoff of the power term or of the recurrence seed.
        let cases = [
            (3.0, 5_000.0, 0x3fc0_1d3a_37ba_245a, 0x04e3_e44a_d32c_0dd9),
            (3.0, 5_000.0, 0x3fc0_1d3a_37ba_245b, 0x04e3_e44a_cb2c_0b61),
            (3.0, 716_717.0, 0x3f4e_b9b3_d798_4c01, 0x04e8_3ab5_06d8_d6b7),
            (3.0, 716_717.0, 0x3f4e_b9b3_d798_4c02, 0x04e8_3ab4_fed8_d3b1),
            (1.0, 2_299.0, 0x3fd0_5df0_dbfa_b9e1, 0x0350_0000_0000_01e8),
            (1.0, 2_299.0, 0x3fd0_5df0_dbfa_b9e2, 0),
            (1.0, 67_500.0, 0x3f84_7e93_4306_edc9, 0x0350_0000_0000_027d),
            (1.0, 67_500.0, 0x3f84_7e93_4306_edca, 0),
        ];
        for (k, n, bits, expected) in cases {
            let p = f64::from_bits(bits);
            assert_eq!(
                binom_dist_kernel(k, n, p, true).unwrap().to_bits(),
                expected,
                "BINOM.DIST({k}, {n}, {bits:#018x}, TRUE)",
            );
        }
        let n = 18_945.0;
        let p = f64::from_bits(0x3fa2_1a3c_98a0_0865);
        assert_eq!(
            binom_dist_kernel(3.0, n, p, true).unwrap().to_bits(),
            0x040d_91b6_5f9c_d0bb,
        );
        assert_eq!(
            binom_dist_range_kernel(n, p, 1.0, Some(3.0)).unwrap().to_bits(),
            0x040d_91b6_56c2_53dd,
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_basym_temme_rlog1_and_staging_match_excel() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;

        // Excel 16.0.20625.20142 via Touchstone (cx10 Probe 1 `1C_rlog1_sep_0..9`):
        // large-shape near-median BETA.DIST rows where Temme-style `rlog1(e) = r * (e - 2*sum)`
        // and binary64-stored `a * rlog1(-lam/a) + b * rlog1(lam/b)` separate from Ext80-fused
        // `atanh_tail` staging by up to 12 ULP.
        let sep_exact_rows: &[(u64, u64, u64, u64)] = &[
            (0x3fdf7004e2ed50db, 0x40d86a0000000000, 0x40d86a0000000000, 0x3f063c4d14676b27),
            (0x3fdf896f0d56aaaa, 0x40d3880000000000, 0x40d3880000000000, 0x3f5f143011a7649a),
            (0x3fdf9897c3683f60, 0x40d86a0000000000, 0x40d86a0000000000, 0x3f6381d3863544c9),
            (0x3fdf89fd1eb5e70c, 0x40d86a0000000000, 0x40d86a0000000000, 0x3f44e74fa2d5b108),
            (0x3fdf4cc6522017b3, 0x40d86a0000000000, 0x40d86a0000000000, 0x3ea0b0ee4186d839),
            (0x3fdf9f9899020990, 0x40d3880000000000, 0x40d3880000000000, 0x3f8308eaef95e979),
            (0x3fdf1f6c15126c22, 0x40d3880000000000, 0x40d3880000000000, 0x3e5657ac70e3db2d),
            (0x3fdf323e7e64760c, 0x40d86a0000000000, 0x40d86a0000000000, 0x3e44d939eac63075),
            (0x3fdf2821f507f450, 0x40d3880000000000, 0x40d3880000000000, 0x3e7233f2933f09e8),
        ];
        for &(xb, ab, bb, exp) in sep_exact_rows {
            let got = beta_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                got, exp,
                "BETA.DIST({xb:#018x}, {ab:#018x}, {bb:#018x}, TRUE) got {got:#018x}, expected {exp:#018x} ({} ULP)",
                got.abs_diff(exp)
            );
        }
        let sep_5 = beta_dist_kernel(
            f64::from_bits(0x3fdf8461dcb364cf),
            f64::from_bits(0x40d86a0000000000),
            f64::from_bits(0x40d86a0000000000),
            true,
            0.0,
            1.0,
        )
        .unwrap()
        .to_bits();
        assert!(sep_5.abs_diff(0x3f383d4ea9547de6) == 0);

        // Remaining ax2 BINOMDIST basym rows ($[335] was -4 ULP, $[166] was +15 ULP; now exact).
        let bounded_binom_rows: &[(u64, u64, u64, u64)] = &[
            (0x40c6a58000000000, 0x40e5f90000000000, 0x3fd0dd22c5403d7d, 0x3f646a26aecb7f68), // $[335]
            (0x40d3fa4000000000, 0x40e5f90000000000, 0x3fddf0e8aecfe47e, 0x3e442976df952601), // $[166]
        ];
        for &(kb, nb, pb, exp) in bounded_binom_rows {
            let got = binom_dist_kernel(
                f64::from_bits(kb),
                f64::from_bits(nb),
                f64::from_bits(pb),
                true,
            )
            .unwrap()
            .to_bits();
            assert!(
                got.abs_diff(exp) == 0,
                "BINOMDIST({kb:#018x}, {nb:#018x}, {pb:#018x}, TRUE) got {got:#018x}, expected {exp:#018x} ({} ULP)",
                got.abs_diff(exp)
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_bfrac_left_to_right_binade_sums_match_excel() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;

        // Excel 16.0.20625.20142 via Touchstone (cx11 frozen Probe 1, SHA-256 b2b22f4f7582fbde,
        // 30/30 exact) and recorded witness-bank rows across BETA.DIST and BETADIST:
        // DiDonato & Morris (1992) Eq. (2.8) evaluates `(a + n) - 1`, `(ab + n) - 1`,
        // `((a + n) + n) - 1`, and `((a + n) + n) + 1` left-to-right in binary64, so sums that
        // cross a power-of-two binade round before `- 1` (and `(a + n) + n` double-rounds across
        // multi-binade shifts where `a + 2*n` would single-round).
        let rows: &[(u64, u64, u64, u64)] = &[
            // Frozen Probe 1 G1 (`((a + n) + n)` vs `a + 2*n` double-rounding discriminators):
            (0x3f9ff0e365830d2b, 0x400ea82bc455754b, 0x40528b3553ad7d9f, 0x3fcfed8ef25a411e),
            (0x3f944c874f8407fb, 0x40085c45b15561bb, 0x405ad02c45733918, 0x3fd6e7d006027e84),
            // Frozen Probe 1 G2 (`(a + n) - 1` vs `a + (n - 1)`):
            (0x3fb58b660bd1ab81, 0x402c512baa3e7d5d, 0x4059054b9940a720, 0x3fb61d33cca11715),
            (0x3fb0bbc89903f1e6, 0x402d5f19293d4b8f, 0x406235c7f888dbf0, 0x3fbdd1ad07a7c915),
            // Frozen Probe 1 G3 (`(ab + n) - 1` vs `ab + (n - 1)`):
            (0x3fc3e81f0224f558, 0x404167683450c758, 0x4056f04550a5a131, 0x3f37a29765fbe256),
            (0x3fc9d5013e1c37d0, 0x4041388da958e5c8, 0x40571c1d4423b22f, 0x3fa08cf24bba5d39),
            // Frozen Probe 1 G4 (`((a + n) + n) - 1` vs `s += 2`):
            (0x3fbdab6a889ffd79, 0x404d6ebed7be87e9, 0x40616acbd8f2fd90, 0x3d94209960c91a06),
            (0x3fc45bf8c9e354d8, 0x404d6080fb6d6831, 0x406a836158419ee8, 0x3f7c3ad790ea5afe),
            // Witness-bank BETA.DIST and BETADIST rows (including -3..+2 ULP binade crossings):
            (0x3fd999999999999a, 0x4059000000000029, 0x405e000000000000, 0x3faa2238079cf761),
            (0x3fb880f410f324aa, 0x401c1fa4dbe31e5d, 0x4047b4ee4ad591a9, 0x3fcf33c2ee6b2b07),
            (0x3febee846bfac688, 0x408b7f6d2c49fd57, 0x405f31f8c0765b8e, 0x3fd858e589ca4913),
            (0x3fe95cc10086b268, 0x408a0083daad7ce2, 0x406b8cbd8b2d8aad, 0x3fe1d489bbdb4fea),
        ];
        for &(xb, ab, bb, exp) in rows {
            let got = beta_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                got, exp,
                "BETA.DIST({xb:#018x}, {ab:#018x}, {bb:#018x}, TRUE) got {got:#018x}, expected {exp:#018x} ({} ULP)",
                got.abs_diff(exp)
            );
        }
    }

    /// Excel 16.0.20625.20142 (fz10, dc-j9k.763): with the first count 1 and the mass at 0 near 1 the answer is the
    /// stored -EXPM1(n * LN(q)) minus the tail, not on the 2^-53 grid a difference of two stored tails gives. 800
    /// of 800 fresh s = 1 rows on Excel 16.0.20625.20232 agree (dc-51lkt).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn binom_dist_range_from_one_is_the_extended_difference_dc_j9k_763() {
        let rows: [([u64; 4], u64); 4] = [
            ([0x4018000000000000, 0x3f1a12c8621e8086, 0x3ff0000000000000, 0x4018000000000000], 0x3f438cd7a9ee8510),
            ([0x4037000000000000, 0x3ef1be780788cc5a, 0x3ff0000000000000, 0x4010000000000000], 0x3f3980956b29d8f2),
            ([0x4073600000000000, 0x3f0b891a91c18176, 0x3ff0000000000000, 0x4010000000000000], 0x3f908990e538074b),
            ([0x4117f97800000000, 0x3e7bb177aeada8c2, 0x3ff0000000000000, 0x4008000000000000], 0x3fa4554154d61798),
        ];
        for ([n, p, s, s2], excel) in rows {
            let got = binom_dist_range_kernel(f64::from_bits(n), f64::from_bits(p), f64::from_bits(s), Some(f64::from_bits(s2))).unwrap();
            assert_eq!(got.to_bits(), excel, "BINOM.DIST.RANGE({n:#x}, {p:#x}, 1, {s2:#x})");
        }
    }
}
