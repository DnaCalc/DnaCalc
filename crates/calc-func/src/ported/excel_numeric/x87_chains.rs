//! Excel's exponential, logarithm and power chains on the x87 (dc-96l.3): a clean-room
//! implementation of the interface in `C:\Work\DnaCalc\parked\licence\nt-chains-interface.md`,
//! written without reading the code it replaces.
//!
//! # Sources
//!
//! - Intel 64 and IA-32 Architectures Software Developer's Manual, vol. 1 ch. 8 (the x87 FPU, its
//!   register format, control word and rounding) and vol. 2 (the instructions `FLDL2E`, `FLDLN2`,
//!   `FLDLG2`, `FLD1`, `FMUL`, `FSUB`, `FADD`, `FDIV`, `FRNDINT`, `F2XM1`, `FSCALE`, `FYL2X`,
//!   `FST`): the textbook x87 sequences `e^x = 2^(x log2 e)`, split into an integer part (`FRNDINT`,
//!   round to nearest) and a fraction in [-1/2, 1/2] for `F2XM1`, rejoined with `FSCALE`;
//!   `ln x = ln 2 * log2 x` and `log10 x = log10 2 * log2 x` by `FYL2X`.
//! - IEEE 754-2008 for binary64 and the rounding of the final store.
//! - Excel measurements: the control word (precision 64, round to nearest), the store rounded
//!   toward zero at GAMMA.DIST's series step, and the 249 EXP and LN witnesses of
//!   `x87_excel_ground_truth.tsv`, all from the interface record; the special values as the
//!   interface states them. Scoring candidate sequences against the 136 EXP witnesses showed that
//!   a negative exponent is computed as the extended reciprocal of the positive one (132 of 136
//!   rows; the plain sequence gives 128); the four remaining rows are one unit in the last place
//!   away and listed in `mod.rs`. The LN sequence matches all 113 LN witnesses on the hardware.
//!
//! Each chain runs on [`Native`]: the x87 instructions on x86_64, the software x87 ([`soft87`]) on
//! wasm32 and under the `soft-x87` feature.
//!
//! [`soft87`]: super::soft87

use super::{CW, Ext80, Fpu, Native, ext_abs, ext_chs, ext_l2e, ext_lg2, ext_ln2, ext_one, load};

/// The control word with rounding toward zero (RC = 11), precision 64, exceptions masked.
const CW_RZ: u16 = CW | 0x0C00;

/// `2^t` for an extended `t >= 0`: `FRNDINT`, `F2XM1` of the fraction, `+1`, `FSCALE`.
fn pow2_positive<F: Fpu>(t: &Ext80) -> Ext80 {
    let whole = F::rndint(t, CW);
    let fraction = F::sub(t, &whole, CW);
    let m = F::add(&F::f2xm1(&fraction, CW), &ext_one(), CW);
    F::scale(&m, &whole, CW)
}

/// `2^t` for an extended `t`; a negative `t` as the extended reciprocal of `2^-t` (measured: the
/// EXP witnesses of small negative arguments are the reciprocals' roundings).
fn pow2<F: Fpu>(t: &Ext80) -> Ext80 {
    if t.0[9] & 0x80 != 0 {
        F::div(&ext_one(), &pow2_positive::<F>(&ext_chs(t, CW)), CW)
    } else {
        pow2_positive::<F>(t)
    }
}

/// `2^t` as Excel's EXP forms it (ww34, 2026-12-04, Excel 16.0.20625.20108, 12,063 EXP answers): the fraction left by
/// `FRNDINT` decides, not the sign of `t`. A negative fraction `f` gives `2^f` as the extended reciprocal
/// `1 / (1 + F2XM1(-f))`, a non-negative one `1 + F2XM1(f)`; `FSCALE` then applies the whole part.
fn pow2_excel_exp<F: Fpu>(t: &Ext80) -> Ext80 {
    let whole = F::rndint(t, CW);
    let fraction = F::sub(t, &whole, CW);
    let m = if fraction.0[9] & 0x80 != 0 {
        F::div(&ext_one(), &F::add(&F::f2xm1(&ext_chs(&fraction, CW), CW), &ext_one(), CW), CW)
    } else {
        F::add(&F::f2xm1(&fraction, CW), &ext_one(), CW)
    };
    F::scale(&m, &whole, CW)
}

/// `e^t` for an extended `t`: `2^(t log2 e)`.
fn exp_ext<F: Fpu>(t: &Ext80) -> Ext80 {
    pow2_excel_exp::<F>(&F::mul(t, &ext_l2e(), CW))
}

fn exp_with<F: Fpu>(x: f64, cw: u16) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x == f64::INFINITY {
        return x;
    }
    if x == f64::NEG_INFINITY {
        return 0.0;
    }
    F::store(&exp_ext::<F>(&load(x)), cw)
}

/// Excel's `EXP`.
pub(crate) fn excel_exp(x: f64) -> f64 {
    exp_with::<Native>(x, CW)
}

/// Excel's `EXP` with the final rounding toward zero.
pub(crate) fn excel_exp_rz(x: f64) -> f64 {
    exp_with::<Native>(x, CW_RZ)
}

/// `exp(start - terms[0] - terms[1] ...)` as Excel forms the exponential of a difference. Each
/// subtraction is stored and what the store dropped is kept via magnitude-ordered Fast2Sum: the
/// exponential is the public EXP of the last stored difference, then one stored multiply by
/// `EXP(dropped)` per subtraction, in order.
///
/// Measured on POISSON.DIST's prefactor route:
/// - For small `dropped` (e.g. `x = 2`, negligible `lambda`, `lo = 2^-49`), `exp(lo)` matches
///   `1 + lo` to binary64 precision and reproduces the 1-ULP sawtooth; at `x = 1` a run of 7,500
///   adjacent means has no miss.
/// - For large counts (`dc-ymjf.2.140`, Excel 16.0.20527.20196 frozen holdouts), when the exact
///   second dropped term `d2` exceeds `LN_DBL_MAX` (`709.782712` vs `709.782713`, 2-ULP edge),
///   `exp(d2)` overflows to `+Inf` and `0 * +Inf = NaN` (`#NUM!`), even when `d1 + d2 <= LN_DBL_MAX`
///   (proving separate `exp(d1) * exp(d2)` factors and magnitude-ordered Fast2Sum when `|term| > |stored|`).
pub(crate) fn excel_exp_compensated(start: f64, terms: &[f64]) -> f64 {
    exp_compensated::<Native>(start, terms)
}

fn compensated_subtract<F: Fpu>(stored: f64, term: f64) -> (f64, f64) {
    let next = F::store(&F::sub(&load(stored), &load(term), CW), CW);
    // Magnitude-ordered Fast2Sum: `(a - s) - b` when `|a| >= |b|` (preserving the tie behavior
    // on ordinary small-count rows), and `(-b - s) + a` when `|b| > |a|` so `stored`'s low bits
    // are not lost against a much larger `term` (e.g. `gammaln(x + 1)` at `x >= 2^58`).
    let dropped = if stored.abs() >= term.abs() {
        F::store(
            &F::sub(&F::sub(&load(stored), &load(next), CW), &load(term), CW),
            CW,
        )
    } else {
        F::store(
            &F::add(&F::sub(&load(-term), &load(next), CW), &load(stored), CW),
            CW,
        )
    };
    (next, dropped)
}

fn exp_compensated<F: Fpu>(start: f64, terms: &[f64]) -> f64 {
    let mut stored = start;
    let mut factors = [1.0_f64; 2];
    for (term, factor) in terms.iter().zip(factors.iter_mut()) {
        let (next, dropped) = compensated_subtract::<F>(stored, *term);
        *factor = exp_with::<F>(dropped, CW);
        stored = next;
    }
    let mut value = exp_with::<F>(stored, CW);
    for factor in &factors[..terms.len()] {
        value = F::store(&F::mul(&load(value), &load(*factor), CW), CW);
    }
    value
}

/// `exp(start - terms...)` with one correction: the difference is stored after every subtraction,
/// what those binary64 stores dropped is accumulated as the exact sum of the terms less the stored
/// difference (`exact_sum`, matching [`excel_exp_running_over`], dc-og4eb and dc-7me49), and the
/// exponential is the public EXP of the last stored difference times the stored EXP of what was
/// dropped. BINOM.DIST's normalizer, NEGBINOM.DIST's mass and beta density above 1 (`BETAINV` cb3
/// $[662]).
///
/// The correction is EXP's chain, not the stored `1 + dropped` (dc-je54t, Excel 16.0.20625 through
/// Touchstone, lane cbn1 with a Gemini 4 Carbon round): the two differ only where `1 + dropped` in
/// the 64-bit register is within a unit of a binary64 tie, where F2XM1's `dropped^2/2` breaks it.
/// The fuzzer's 27 BINOM.DIST and 15 NEGBINOM.DIST masses 1 or 2 ulp off all sit there and all
/// match now; 60,000 random and 40,000 at-the-mean masses keep matching.
pub(crate) fn excel_exp_running(start: f64, terms: &[f64]) -> f64 {
    exp_running::<Native>(start, terms)
}

fn exp_running<F: Fpu>(start: f64, terms: &[f64]) -> f64 {
    let (stored, dropped) = exp_running_argument::<F>(start, terms);
    let factor = exp_with::<F>(dropped, CW);
    F::store(
        &F::mul(&load(exp_with::<F>(stored, CW)), &load(factor), CW),
        CW,
    )
}

/// F quantiles multiply the two stored exponentials. Excel 16.0.20625.20142
/// distinguishes EXP of the small correction from `1 + dropped` (dc-j9k.74).
pub(crate) fn excel_exp_running_with_exp_correction(start: f64, terms: &[f64]) -> f64 {
    let (stored, dropped) = exp_running_argument::<Native>(start, terms);
    super::excel_x87_mul(excel_exp(stored), excel_exp(dropped))
}

fn exp_running_argument<F: Fpu>(start: f64, terms: &[f64]) -> (f64, f64) {
    let mut stored = start;
    for term in terms {
        stored = F::store(&F::sub(&load(stored), &load(*term), CW), CW);
    }
    let mut components = vec![start];
    components.extend(terms.iter().map(|t| -t));
    components.push(-stored);
    let dropped = F::store(&load(exact_sum(&components)), CW);
    (stored, dropped)
}

/// F.DIST's density: [`excel_exp_running`], with the stored correction divided by `x` and stored
/// before it multiplies the exponential. Read from Excel 16.0.20625 (dc-j9k.73): on runs of 1,500
/// adjacent `x` at four pairs of degrees of freedom, dividing the product by `x` gave 882, 795, 934
/// and 1,138 rows and this gives 1,097, 1,166, 1,500 and 1,304.
///
/// The correction is EXP of what the stores dropped, as for the binomial masses (dc-je54t), not
/// the stored `1 + dropped` (dc-2ay1o, lane fxd1): the two differ only where `1 + dropped` rounds
/// twice, to a 64-bit tie and then to a binary64 tie. All 8 recorded F.DIST(x, 215, 345, FALSE)
/// rows 1 or 2 ulp low have `dropped = 2^-53 + 2^-64` exactly, where `1 + dropped` stores 1 and
/// Excel's factor is `1 + 2^-52`; the full bank's other 5,756 F.DIST rows keep their answers.
pub(crate) fn excel_exp_running_over(start: f64, terms: &[f64], x: f64) -> f64 {
    exp_running_over::<Native>(start, terms, x)
}

fn exp_running_over<F: Fpu>(start: f64, terms: &[f64], x: f64) -> f64 {
    // What the stores dropped is the exact sum of the terms less the stored one. Read from Excel
    // 16.0.20625 (dc-og4eb): where the exponent passes 256 in magnitude, rounding the running sum
    // to 64 bits at each step fits 1,262 of 2,000 rows at four large
    // pairs of degrees of freedom, and the exact sum 1,985; the other row sets (2,940 at large
    // degrees, 1,759 of 1,760 adjacent pairs, 3,200 at x = 1) keep their counts.
    let (stored, dropped) = exp_running_argument::<F>(start, terms);
    let factor = exp_with::<F>(dropped, CW);
    let scaled = F::store(&F::div(&load(factor), &load(x), CW), CW);
    F::store(&F::mul(&load(exp_with::<F>(stored, CW)), &load(scaled), CW), CW)
}

/// The sum of finite doubles rounded once, from a non-overlapping expansion (Shewchuk's
/// grow-expansion, with Knuth's two-sum).
fn exact_sum(values: &[f64]) -> f64 {
    let mut parts: Vec<f64> = Vec::with_capacity(values.len());
    for &value in values {
        let mut q = value;
        let mut next = Vec::with_capacity(parts.len() + 1);
        for &part in &parts {
            let s = q + part;
            let b = s - q;
            let error = (q - (s - b)) + (part - b);
            if error != 0.0 {
                next.push(error);
            }
            q = s;
        }
        next.push(q);
        parts = next;
    }
    parts.iter().sum()
}

/// The LOGNORM.DIST density's exponential. Its running sum stores after each addition.
/// Excel exponentiates the exact sum less the stored sum before combining it with the
/// exponential of the negated stored sum (dc-j9k.680, dc-sznxy).
pub(crate) fn excel_exp_of_sum(start: f64, terms: &[f64; 3]) -> f64 {
    exp_of_sum::<Native>(start, terms)
}

fn exp_of_sum<F: Fpu>(start: f64, terms: &[f64; 3]) -> f64 {
    let mut stored = start;
    for term in terms {
        stored = F::store(&F::add(&load(stored), &load(*term), CW), CW);
    }
    let [log_sigma, ln_sqrt_2pi, log_x] = *terms;
    let dropped = exact_sum(&[start, log_sigma, ln_sqrt_2pi, log_x, -stored]);
    let factor = exp_with::<F>(dropped, CW);
    F::store(
        &F::mul(&load(exp_with::<F>(-stored, CW)), &load(factor), CW),
        CW,
    )
}

/// The ten terms of the Stirling error's asymptotic series in `1/n^2`.
const STIRLING_TERMS: [f64; 10] = [
    1.0 / 12.0,
    -1.0 / 360.0,
    1.0 / 1260.0,
    -1.0 / 1680.0,
    1.0 / 1188.0,
    -691.0 / 360360.0,
    1.0 / 156.0,
    -3617.0 / 122400.0,
    43867.0 / 244188.0,
    -174611.0 / 125400.0,
];

/// GAMMALN's correction uses the same ten Bernoulli terms, with the reciprocal,
/// square, every Horner product and sum, and final product stored from PC64.
/// R44's frozen 10,212-input set supports this stored program; reciprocal
/// division separates PC64 from binary64. Individual Horner store sites
/// have not all been separated from alternatives.
pub(super) fn stirling_series_stored(n: f64) -> f64 {
    Native::store(&stirling_series::<Native, true>(&load(n)), CW)
}

fn stirling_series<F: Fpu, const STORE: bool>(n: &Ext80) -> Ext80 {
    let round = |value: Ext80| {
        if STORE {
            load(F::store(&value, CW))
        } else {
            value
        }
    };
    let z = round(F::div(&ext_one(), n, CW));
    let t = round(F::mul(&z, &z, CW));
    let mut w = load(STIRLING_TERMS[9]);
    for term in STIRLING_TERMS[..9].iter().rev() {
        w = round(F::add(&round(F::mul(&w, &t, CW)), &load(*term), CW));
    }
    round(F::mul(&z, &w, CW))
}

/// `stirling_error(n)` away from its table: a bottom-up `while m < 6.0` recurrence accumulating
/// `s(n) = stirling_step(n) + stirling_step(n + 1) + ... + stirling_series_stored(m)` with each
/// step, running sum and incremented argument stored to binary64 (`dc-j9k.5`, `dc-7me49`). Starting
/// from the largest step `stirling_step(n)` keeps all 12 `GAMMA.DIST` Touchstone controls in
/// `[1.1, 6)` (including `< 1.31`) exact while reproducing all 11 `BETA.INV` `beta-prior-controls`
/// (`n = a - 1` in `[4.4e-16, 1.1e-5]`) and `beta-lower-probability` (`$[321]`, `$[182]`) bit-for-bit.
pub(crate) fn excel_stirling_recurrence(n: f64, steps: f64) -> f64 {
    stirling_recurrence::<Native>(n, steps)
}

fn stirling_recurrence<F: Fpu>(n: f64, steps: f64) -> f64 {
    if steps <= 0.0 {
        return stirling_series_stored(n);
    }
    let mut m = n;
    let mut s = stirling_step::<F>(m);
    m = F::store(&F::add(&load(m), &ext_one(), CW), CW);
    while m < 6.0 {
        let step = stirling_step::<F>(m);
        s = F::store(&F::add(&load(s), &load(step), CW), CW);
        m = F::store(&F::add(&load(m), &ext_one(), CW), CW);
    }
    F::store(&F::add(&load(s), &load(stirling_series_stored(m)), CW), CW)
}

/// `ln(1 + u)` as Excel's internal logarithm forms it, times `c`, the product stored. For
/// `|u| < 3/8` the logarithm is `2 S`: `2 + u` is stored, `v = u / (2 + u)` runs the series of
/// `atanh v`, and `S` is the stored sum of the stored `v` and the tail, as in
/// [`excel_deviance_series`]. At the smallest normal inputs the exact half
/// survives until doubling. From `3/8` it is the public LN of the stored `1 + u`.
///
/// `n ln(1 - p)` in BINOM.DIST's zero-success mass: 11,901 of 11,901 bank rows, where LN of the
/// stored `1 - p` misses below `p = 3/8`, as the mass does for all `p` above. The bound was
/// bisected on GAMMA.DIST between `n = 2.66664` and `2.66668` with `u = 1/n`.
///
/// A subnormal `u` reads as zero, so the product is zero (Excel 16.0.20527 through Touchstone,
/// dc-ymjf.2.38): the beta density's `(b - 1) ln(1 - x)` at the inverse's subnormal power start
/// (BETA.INV's #NUM! edge at p = 0.0085, a = 0.18 is b = 0x7e16ae8c86b2f42f / ...f430; 153 of 154
/// predicted edge words on 80 (p, a) pairs, 84 with the subnormal kept), `b ln(1 + a/b)` in ln B
/// once `a/b` is subnormal (BETA.DIST density, 40 of 40 against 20), and PMT's `(1 + rate)^nper`
/// at a subnormal rate (#NUM!).
pub(crate) fn excel_log1p_times(c: f64, u: f64) -> f64 {
    log1p_times::<Native>(&load(c), u)
}

fn log1p_times<F: Fpu>(c: &Ext80, u: f64) -> f64 {
    let logarithm = if u.is_subnormal() {
        // A subnormal argument reads as zero (dc-ymjf.2.38).
        load(0.0)
    } else if (f64::MIN_POSITIVE..2.0 * f64::MIN_POSITIVE).contains(&u.abs()) {
        // Here 2 + u rounds to 2 and the atanh tail rounds to zero.
        // Doubling the exact half recovers u before the product is stored.
        // Touchstone Excel 20625 distinguishes this in GAMMA.INV and BETA.DIST.
        load(u)
    } else if u.abs() < 0.375 {
        // Next to 2^-52 (T) the sum `2 + u` is a tie or near-tie in binary64 and Excel divides by
        // the unstored extended sum. Measured on Excel 16.0.20625 (lx5, dc-j9k.222), PMT, PPMT and
        // IPMT rows against each form, every row of the grid right (the stored sum is right
        // everywhere else, 360 of 360 random small rates, and keeps the whole bank):
        // - 0.5005 T < u <= T and -1.0005 T < u < -0.5005 T (0.5005 = 0.5 (1 + 2^-11)): the quotient
        //   is stored rounding toward zero;
        // - T < u < 1.0005 T: the quotient is stored to nearest;
        // - at +-0.5 T, +1.5 T and +-2 T and beyond: the stored sum (the edges 1.0005 are bracketed
        //   between 1.0004 and 1.001 on the positive side and 1.0004 and 1.001 on the negative side).
        let t = f64::from_bits(0x3cb0_0000_0000_0000); // 2^-52
        let edge = t * (1.0 + 1.0 / 2048.0);
        let q_ext = F::add(&load(2.0), &load(u), CW);
        let toward_zero = (u > 0.5 * edge && u <= t) || (u < -0.5 * edge && u > -edge);
        let extended = u > t && u < edge;
        let (v, stored_v) = if toward_zero {
            let v = F::div(&load(u), &q_ext, CW);
            (v, F::store(&v, CW_RZ))
        } else if extended {
            let v = F::div(&load(u), &q_ext, CW);
            (v, F::store(&v, CW))
        } else {
            let q = F::store(&q_ext, CW);
            let v = F::div(&load(u), &load(q), CW);
            (v, F::store(&v, CW))
        };
        let sum = F::store(
            &F::add(&load(stored_v), &atanh_tail::<F>(&v), CW),
            CW,
        );
        F::mul(&load(2.0), &load(sum), CW)
    } else {
        let log = log_with::<F>(F::store(&F::add(&ext_one(), &load(u), CW), CW), &ext_ln2());
        load(log)
    };
    F::store(&F::mul(c, &logarithm, CW), CW)
}

/// `e - ln(1 + e)` for `|e| < 3/8` as Excel's `bratio_basym` forms it: with `q = st(2 + e)` and
/// `r = st(e / q)`, `e * r - 2 * atanh_tail(r)` avoids cancellation in `e - 2 * atanh(r)`.
pub(crate) fn excel_rlog1(e: f64) -> f64 {
    rlog1::<Native>(e)
}

fn rlog1_ext<F: Fpu>(e: f64) -> Ext80 {
    if e.abs() < 0.375 {
        let q = F::store(&F::add(&load(2.0), &load(e), CW), CW);
        let r = F::div(&load(e), &load(q), CW);
        let tail = atanh_tail::<F>(&r);
        let r_stored = load(F::store(&r, CW));
        let er = F::mul(&load(e), &r_stored, CW);
        let two_tail = F::mul(&load(2.0), &tail, CW);
        return F::sub(&er, &two_tail, CW);
    }
    let u1 = F::store(&F::add(&ext_one(), &load(e), CW), CW);
    let lg = log_with::<F>(u1, &ext_ln2());
    F::sub(&load(e), &load(lg), CW)
}

fn rlog1<F: Fpu>(e: f64) -> f64 {
    F::store(&rlog1_ext::<F>(e), CW)
}

/// `e - ln(1 + e)` as Excel's asymptotic gamma/beta expansion (`gratio_temme` and `beta_basym`)
/// evaluates it for `|e| < 3/8`: `d2 = st(e + 2)`, `r = st(e / d2)`, `r2 = st(r * r)`,
/// `sum = r^2/3 + r^4/5 + ...` (each term and partial sum stored to binary64), and
/// `st(r * st(e - st(2 * sum)))`.
fn basym_rlog1<F: Fpu>(e: f64) -> f64 {
    if e.abs() < 0.375 {
        let st = |x: Ext80| -> Ext80 { load(F::store(&x, CW)) };
        let le = load(e);
        let two = load(2.0);
        let d2 = st(F::add(&le, &two, CW));
        let r = st(F::div(&le, &d2, CW));
        let r2 = st(F::mul(&r, &r, CW));
        let mut p = r2;
        let mut sum = load(0.0);
        let mut k = 3.0;
        loop {
            let term = st(F::div(&p, &load(k), CW));
            let next = st(F::add(&sum, &term, CW));
            if next.0 == sum.0 {
                break;
            }
            sum = next;
            p = st(F::mul(&p, &r2, CW));
            k += 2.0;
        }
        let inner = st(F::sub(&le, &st(F::mul(&two, &sum, CW)), CW));
        return F::store(&F::mul(&r, &inner, CW), CW);
    }
    let u1 = F::store(&F::add(&ext_one(), &load(e), CW), CW);
    let lg = log_with::<F>(u1, &ext_ln2());
    F::store(&F::sub(&load(e), &load(lg), CW), CW)
}

/// Excel's large-shape near-median incomplete-beta asymptotic expansion (TOMS 708 `basym`,
/// `min(a0, b0) > 10_000` and `lambda <= 0.03 * min(a0, b0)`, dc-iuwct.52 / dc-j9k.621 / dc-7me49).
/// Evaluates `f = st(st(a * basym_rlog1(-lambda/a)) + st(b * basym_rlog1(lambda/b)))`, seeds
/// `j0 = st(st(0.5 / E0) * st(EXP(st(z0 * z0)) * ERFC(z0)))`, flushes `raw = st(t * st(u * summ))` below `DBL_MIN`,
/// and returns `st(E0 * raw)`.
pub(crate) fn excel_beta_basym(a: f64, b: f64, lambda_: f64, eps: f64) -> f64 {
    beta_basym::<Native>(a, b, lambda_, eps)
}

pub(super) fn beta_basym<F: Fpu>(a: f64, b: f64, lambda_: f64, eps: f64) -> f64 {
    use crate::ported::discrete_dist::stirling_error;
    use crate::ported::special_dist_family::erfc_kernel;

    const NUM: usize = 20;
    const E0: f64 = 1.128_379_167_095_512_6; // 2 / sqrt(pi)
    const E1: f64 = 0.353_553_390_593_273_8; // 1 / (2 * sqrt(2)), rounded to binary64

    let st = |x: Ext80| -> Ext80 { load(F::store(&x, CW)) };
    let la = load(a);
    let lb = load(b);
    let llam = load(lambda_);
    let one = ext_one();
    let two = load(2.0);
    let half = load(0.5);
    let e0 = load(E0);
    let e1_c = load(E1);

    let e1 = F::store(&F::div(&ext_chs(&llam, CW), &la, CW), CW);
    let e2 = F::store(&F::div(&llam, &lb, CW), CW);
    let rl1 = load(basym_rlog1::<F>(e1));
    let rl2 = load(basym_rlog1::<F>(e2));
    let f_ext = st(F::add(
        &st(F::mul(&la, &rl1, CW)),
        &st(F::mul(&lb, &rl2, CW)),
        CW,
    ));
    let f_f64 = F::store(&f_ext, CW);
    let t_f64 = exp_with::<F>(-f_f64, CW);
    if t_f64 == 0.0 {
        return 0.0;
    }
    let t = load(t_f64);

    let (h, r0, r1, w0) = if a >= b {
        let h = st(F::div(&lb, &la, CW));
        let op = st(F::add(&one, &h, CW));
        let r0 = st(F::div(&one, &op, CW));
        let r1 = st(F::div(&st(F::sub(&lb, &la, CW)), &la, CW));
        let w0 = st(F::div(&one, &st(F::sqrt(&st(F::mul(&lb, &op, CW)), CW)), CW));
        (h, r0, r1, w0)
    } else {
        let h = st(F::div(&la, &lb, CW));
        let op = st(F::add(&one, &h, CW));
        let r0 = st(F::div(&one, &op, CW));
        let r1 = st(F::div(&st(F::sub(&lb, &la, CW)), &lb, CW));
        let w0 = st(F::div(&one, &st(F::sqrt(&st(F::mul(&la, &op, CW)), CW)), CW));
        (h, r0, r1, w0)
    };

    let z0_ext = st(F::sqrt(&f_ext, CW));
    let z0_f64 = F::store(&z0_ext, CW);
    let z = st(F::mul(&half, &F::div(&z0_ext, &e1_c, CW), CW));
    let z2 = st(F::add(&f_ext, &f_ext, CW));

    let zero = load(0.0);
    let mut a0 = [zero; 22];
    let mut b0 = [zero; 22];
    let mut c = [zero; 22];
    let mut d = [zero; 22];

    // Excel stores 2/3 as binary64 before forming the first correction
    // coefficient. Touchstone 16.0.20625.20142, dc-7me49.
    let two_thirds = load(2.0 / 3.0);
    a0[1] = st(F::mul(&two_thirds, &r1, CW));
    c[1] = st(ext_chs(&F::mul(&half, &a0[1], CW), CW));
    d[1] = ext_chs(&c[1], CW);

    // Excel 16.0.20625.20142 (lane fbl1, dc-7me49): the scaled complementary error function is the
    // stored product of the worksheet's EXP of the stored `z0 * z0` and the worksheet's ERFC of
    // `z0`, not the rational body `exp(x^2) erfc(x)` alone and not `exp(f)`. BINOMDIST near the
    // mean with both shapes above 10,000: 2,988 of 2,989 fresh rows (the rational body with
    // `exp(f)` below 1/2 gives 2,618; `exp(f) * ERFC` 2,492), then frozen first 1,998 of 2,000
    // BINOMDIST and 1,996 of 2,000 BETADIST rows (1,573 and 1,599 before).
    // Past `z0 = 26.55` ERFC is zero and the term is zero, also where `EXP(z0 * z0)` has overflowed
    // (`f` from 709.8 to 745): BETADIST at `a = b = 1e10` and `3e7` answers 0 for every `f` from
    // 704 to 760 and the engine's value through 702 (52 rows).
    let scaled_erfc = {
        let zz = F::store(&F::mul(&load(z0_f64), &load(z0_f64), CW), CW);
        let erfc = erfc_kernel(z0_f64).unwrap_or(f64::NAN);
        if erfc == 0.0 {
            load(0.0)
        } else {
            st(F::mul(&load(exp_with::<F>(zz, CW)), &load(erfc), CW))
        }
    };

    let mut j0 = st(F::mul(&st(F::div(&half, &e0, CW)), &scaled_erfc, CW));
    let mut j1 = e1_c;
    // Excel stores w0 * j1, then the correction, before adding it to j0.
    // The stores distinguish the rounding at half an ULP of j0 (dc-urnlv, dc-7me49).
    let scaled_j1 = st(F::mul(&w0, &j1, CW));
    let first_correction = st(F::mul(&d[1], &scaled_j1, CW));
    let mut summ = st(F::add(&j0, &first_correction, CW));
    let mut s = one;
    let h2 = st(F::mul(&h, &h, CW));
    let mut hn = one;
    let mut w = w0;
    let mut znm1 = z;
    let mut zn = z2;
    let leps = load(eps);
    let mut n = 2usize;
    while n <= NUM {
        hn = st(F::mul(&h2, &hn, CW));
        a0[n] = st(F::div(
            &F::mul(
                &F::mul(&two, &r0, CW),
                &F::add(&one, &F::mul(&h, &hn, CW), CW),
                CW,
            ),
            &load(n as f64 + 2.0),
            CW,
        ));
        let np1 = n + 1;
        s = st(F::add(&s, &hn, CW));
        a0[np1] = st(F::div(
            &F::mul(&F::mul(&two, &r1, CW), &s, CW),
            &load(n as f64 + 3.0),
            CW,
        ));
        for i in n..=np1 {
            let r = F::mul(&load(-0.5), &load(i as f64 + 1.0), CW);
            b0[1] = st(F::mul(&r, &a0[1], CW));
            for m in 2..=i {
                let mut bsum = zero;
                for jj in 1..m {
                    let term = F::mul(
                        &F::mul(
                            &F::sub(&F::mul(&load(jj as f64), &r, CW), &load((m - jj) as f64), CW),
                            &a0[jj],
                            CW,
                        ),
                        &b0[m - jj],
                        CW,
                    );
                    bsum = st(F::add(&bsum, &term, CW));
                }
                b0[m] = st(F::add(
                    &F::mul(&r, &a0[m], CW),
                    &F::div(&bsum, &load(m as f64), CW),
                    CW,
                ));
            }
            c[i] = st(F::div(&b0[i], &load(i as f64 + 1.0), CW));
            let mut dsum = zero;
            for jj in 1..i {
                dsum = st(F::add(&dsum, &F::mul(&d[i - jj], &c[jj], CW), CW));
            }
            d[i] = ext_chs(&st(F::add(&dsum, &c[i], CW)), CW);
        }
        j0 = st(F::add(
            &F::mul(&e1_c, &znm1, CW),
            &F::mul(&load(n as f64 - 1.0), &j0, CW),
            CW,
        ));
        j1 = st(F::add(
            &F::mul(&e1_c, &zn, CW),
            &F::mul(&load(n as f64), &j1, CW),
            CW,
        ));
        znm1 = st(F::mul(&z2, &znm1, CW));
        zn = st(F::mul(&z2, &zn, CW));
        w = st(F::mul(&w0, &w, CW));
        let t0 = st(F::mul(&F::mul(&d[n], &w, CW), &j0, CW));
        w = st(F::mul(&w0, &w, CW));
        let t1 = st(F::mul(&F::mul(&d[np1], &w, CW), &j1, CW));
        let correction = st(F::add(&t0, &t1, CW));
        summ = st(F::add(&summ, &correction, CW));
        let sum_abs = F::add(&ext_abs(&t0, CW), &ext_abs(&t1, CW), CW);
        let bound = F::mul(&leps, &summ, CW);
        let gap = F::sub(&bound, &sum_abs, CW);
        if (gap.0[9] & 0x80 == 0) || gap.0[..8].iter().all(|&byte| byte == 0) {
            break;
        }
        n += 2;
    }
    let sa = load(stirling_error(a));
    let sb = load(stirling_error(b));
    let sab = load(stirling_error(F::store(&F::add(&la, &lb, CW), CW)));
    // One statement: Excel adds the two corrections in the register and stores only the difference
    // (Excel 16.0.20625 through Touchstone, lane cbn1: NEGBINOM.DIST(144516, 133366, p, TRUE) at 13
    // probabilities beside 0.48000465705034710, where the stored sum left u = EXP(-bc) one unit high
    // and four answers 1 ulp low; 325 of 325 neighbouring (f, s, p) rows after, 321 before).
    let bc = st(F::sub(&F::add(&sa, &sb, CW), &sab, CW));
    let u = load(exp_with::<F>(-F::store(&bc, CW), CW));
    // Excel 16.0.20625 (dc-j9k.567 / dc-iqqk2 / dc-7me49): the right-associated pre-E0 product
    // `raw = st(t * st(u * summ))` flushes to 0.0 when `< DBL_MIN`, then multiplies by `E0`.
    let u_summ = st(F::mul(&u, &summ, CW));
    let raw = F::store(&F::mul(&t, &u_summ, CW), CW);
    // A stored product that rounds to 0.0 is below DBL_MIN too: keep the result monotone (nr3).
    if raw.abs() < f64::MIN_POSITIVE {
        return 0.0;
    }
    F::store(&F::mul(&e0, &load(raw), CW), CW)
}

/// The tail `sum_{j >= 1} v^(2j+1) / (2j+1)` of atanh by its term recurrence: with `w` the stored
/// `v^2`, each term is the stored product of the term before (the stored `v` to begin with) and
/// the stored `w * r_j`, where `r_j` is the double nearest `(2j - 1)/(2j + 1)`; the stored running
/// sum stops when a term no longer changes it.
///
/// Read on Excel 16.0.20625.20142 (lane fbl1, 2026-12-04; dc-7me49, dc-j9k.91, dc-hywrk) from
/// `BINOM.DIST(0, 16, p, FALSE)` at `p` chosen so that the stored `v + tail` sits within a few
/// ulps of the tail from a rounding boundary. Against a tail that divides each power by `2j + 1`,
/// Excel's is the same in two rows of three, one ulp lower in 30% and two lower in 4%, never
/// higher; the first term alone is `st(v * st(w * RN(1/3)))` (1,336 to 1,414 of 1,418 rows), and
/// 3,000 rows that separate 24 forms of the later terms agree with this one only (the next
/// 2,575). All 7,223 answers asked match, and PMT at 481 positive rates (the stored-power
/// division 353). One helper serves the deviance, `ln(1 + u)`, `rlog1`, the F density and the
/// payment functions, which held three different approximations of it before.
fn atanh_tail<F: Fpu>(v: &Ext80) -> Ext80 {
    atanh_series_tail::<F, true>(v)
}

fn atanh_series_tail<F: Fpu, const STORE: bool>(v: &Ext80) -> Ext80 {
    let round = |value: Ext80| {
        if STORE {
            load(F::store(&value, CW))
        } else {
            value
        }
    };
    let v = round(*v);
    let w = round(F::mul(&v, &v, CW));
    let (mut tail, mut term, mut j) = (load(0.0), v, 1.0);
    loop {
        let ratio = load((2.0 * j - 1.0) / (2.0 * j + 1.0));
        let step = round(F::mul(&w, &ratio, CW));
        term = round(F::mul(&term, &step, CW));
        let next = round(F::add(&tail, &term, CW));
        if next.0 == tail.0 {
            return tail;
        }
        tail = next;
        j += 1.0;
    }
}

/// One step down the recurrence `s(n) = s(n + 1) + (n + 1/2) ln(1 + 1/n) - 1`, the part after
/// `s(n + 1)`: [`excel_log1p_times`] of the stored `n + 1/2` and the stored `u = 1/n`, less one.
///
/// Read from GAMMA.DIST on adjacent doubles and on pairs `(x, a)` with `x` next to `a`, where the
/// deviance vanishes and the exponent is `-s(a)`, pinning each `s(a)` to a double. Lines at the
/// frequencies of `1/n` and `1 + 1/(2n)` name `u` and the stored `2 + u`, with the weights `n` and
/// `-1/(2 (1 + u/2))` that this form gives them.
fn stirling_step<F: Fpu>(n: f64) -> f64 {
    let one = ext_one();
    let u = F::store(&F::div(&one, &load(n), CW), CW);
    let half = load(F::store(&F::add(&load(n), &load(0.5), CW), CW));
    F::store(&F::sub(&load(log1p_times::<F>(&half, u)), &one, CW), CW)
}

/// Whether `x` and `np` are in the deviance's series range: `|x - np| < 0.2 (x + np)` in the
/// registers, so that the double 0.2, a little above a fifth, keeps `x/np = 3/2` inside. Of the
/// 125 misses of 2,431 interior masses at `n` to 12 and `p = m/N`, 97 sat on that edge.
pub(crate) fn excel_deviance_in_series(x: f64, np: f64) -> bool {
    in_series::<Native>(x, np)
}

fn in_series<F: Fpu>(x: f64, np: f64) -> bool {
    let (fx, fnp) = (load(x), load(np));
    let d = F::sub(&fx, &fnp, CW);
    let d = if d.0[9] & 0x80 != 0 {
        ext_chs(&d, CW)
    } else {
        d
    };
    let gap = F::sub(&F::mul(&load(0.2), &F::add(&fx, &fnp, CW), CW), &d, CW);
    gap.0[9] & 0x80 == 0 && gap.0[..8].iter().any(|&byte| byte != 0)
}

/// The upper tail's continued fraction as Moshier's Cephes writes igamc, in the 64-bit registers,
/// the answer stored once: `Q(a, x) = r` times this, with `r = x^a exp(-x) / Gamma(a)`.
pub(crate) fn excel_gamma_fraction(a: f64, x: f64) -> f64 {
    gamma_fraction::<Native>(a, x)
}

fn gamma_fraction<F: Fpu>(a: f64, x: f64) -> f64 {
    const BIG: f64 = 4_503_599_627_370_496.0;
    const BIG_INVERSE: f64 = 2.220_446_049_250_313e-16;
    let (mut y, mut c) = (1.0 - a, 0.0);
    let mut z = x + y + 1.0;
    let (mut pkm2, mut qkm2) = (ext_one(), load(x));
    let mut pkm1 = F::add(&load(x), &ext_one(), CW);
    let mut qkm1 = F::mul(&load(z), &load(x), CW);
    let mut ans = F::div(&pkm1, &qkm1, CW);
    loop {
        c += 1.0;
        y += 1.0;
        z += 2.0;
        let yc = F::mul(&load(y), &load(c), CW);
        let pk = F::sub(&F::mul(&pkm1, &load(z), CW), &F::mul(&pkm2, &yc, CW), CW);
        let qk = F::sub(&F::mul(&qkm1, &load(z), CW), &F::mul(&qkm2, &yc, CW), CW);
        let mut t = 1.0;
        if qk.0[..8].iter().any(|&byte| byte != 0) {
            let next = F::div(&pk, &qk, CW);
            t = F::store(&F::div(&F::sub(&ans, &next, CW), &next, CW), CW).abs();
            ans = next;
        }
        (pkm2, qkm2) = (pkm1, qkm1);
        (pkm1, qkm1) = (pk, qk);
        if F::store(&pk, CW).abs() > BIG {
            let inverse = load(BIG_INVERSE);
            (pkm2, pkm1) = (F::mul(&pkm2, &inverse, CW), F::mul(&pkm1, &inverse, CW));
            (qkm2, qkm1) = (F::mul(&qkm2, &inverse, CW), F::mul(&qkm1, &inverse, CW));
        }
        if t <= 1.110_223_024_625_156_5e-16 {
            return F::store(&ans, CW);
        }
    }
}

/// The deviance `x ln(x/np) + np - x` inside its series range. With `d = x - np` and `x + np` stored
/// and `V` their stored quotient, `S` is the stored sum of `V` and the tail `v^3/3 + v^5/5 + ...` of
/// `atanh v`, so that `ln(x/np) = 2 S`. The answer is the stored sum of the stored
/// `(np - x) + st(2 x S) - st(2 x V)`, then `d`, then the stored `d V`.
///
/// Read from POISSON.DIST on runs of adjacent means, one rounding at a time. Each stored sum leaves
/// a sawtooth in the exponent's error, and the sawtooth's frequency names the sum: the tail's
/// rounding to `x` times the grid of `V` at `x = 100`, `x + np` stored at `x = 1024`, the products at
/// `x = 501`. All 1,000 rows at `x = 100` and 1,199 of 1,200 at `x = 1024` agree.
///
/// The running sums are the two sides of that reading. The series loop is compiled C on doubles:
/// `v`, `v^2`, each term and the tail are each stored (the term recurrence of `atanh_tail`), BINOM.DIST's bank 70,231 to 70,271 of 70,349.
/// The sum of the stored parts then stays in the registers up to the last addition, 70,320:
/// a store before `d` is 70,271 again, and each product left in the registers loses thousands.
pub(crate) fn excel_deviance_series(x: f64, np: f64) -> f64 {
    deviance_series::<Native>(x, np)
}

fn deviance_series<F: Fpu>(x: f64, np: f64) -> f64 {
    let (fx, fnp) = (load(x), load(np));
    let d = F::store(&F::sub(&fx, &fnp, CW), CW);
    let v = F::div(&load(d), &load(F::store(&F::add(&fx, &fnp, CW), CW)), CW);
    let tail = atanh_tail::<F>(&v);
    let quotient = load(F::store(&v, CW));
    let sum = load(F::store(&F::add(&quotient, &tail, CW), CW));
    let twice_x = load(2.0 * x);
    let gap = load(F::store(&F::sub(&fnp, &fx, CW), CW));
    let near = F::add(&gap, &load(F::store(&F::mul(&twice_x, &sum, CW), CW)), CW);
    let near = F::sub(
        &near,
        &load(F::store(&F::mul(&twice_x, &quotient, CW), CW)),
        CW,
    );
    let near = F::add(&near, &load(d), CW);
    let product = F::store(&F::mul(&load(d), &quotient, CW), CW);
    F::store(&F::add(&near, &load(product), CW), CW)
}

/// `constant * log2 x` by `FYL2X`, with the logarithm's special values.
fn log_with<F: Fpu>(x: f64, constant: &Ext80) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x == f64::INFINITY {
        return x;
    }
    if x == 1.0 {
        return 0.0;
    }
    F::store(&F::fyl2x(constant, &load(x), CW), CW)
}

/// Excel's `LN`.
pub(crate) fn excel_log(x: f64) -> f64 {
    log_with::<Native>(x, &ext_ln2())
}

/// Excel's `LOG10`.
pub(crate) fn excel_log10(x: f64) -> f64 {
    log_with::<Native>(x, &ext_lg2())
}

/// `base^exponent` with every intermediate extended: `2^(exponent log2 base)`, one store.
pub(crate) fn excel_pow_x87_direct(base: f64, exponent: f64) -> f64 {
    pow_direct::<Native>(base, exponent)
}

fn pow_direct<F: Fpu>(base: f64, exponent: f64) -> f64 {
    let t = F::fyl2x(&load(exponent), &load(base), CW);
    F::store(&pow2::<F>(&t), CW)
}

/// GEOMEAN's current root reconstruction from its caller's stored product.
pub(crate) fn excel_root_x87(product: f64, count: usize) -> f64 {
    root::<Native>(product, count)
}

/// GEOMEAN of positive values when a stored product step leaves the normal range (overflow, or a
/// subnormal intermediate): the product keeps a 53-bit significand with an unbounded binary exponent
/// and is reduced by the integer quotient of that exponent and the count, exactly as the normal root
/// reduces the stored product; the reduced product is rooted by the normal route and the quotient is
/// restored. Excel 16.0.20625 via Touchstone (dc-7zp9k, dc-84ix7): 1,185 of 1,185 comparable random
/// rows read the same bits, including products beyond the extended exponent range (the logs-sum
/// route, dc-j9k.728, read 22 of 29 and 141 of 301).
pub(crate) fn excel_geomean_extended(values: &[f64]) -> f64 {
    geomean_extended::<Native>(values)
}

fn geomean_extended<F: Fpu>(values: &[f64]) -> f64 {
    // The product's significand rounds to 53 bits at each multiply and its binary exponent is
    // unbounded: the exponent is carried apart from a significand kept in [1, 2).
    let mut significand = 1.0_f64;
    let mut exponent: i64 = 0;
    for &v in values {
        let (vm, ve) = frexp(v);
        let (m, e) = frexp(significand * vm);
        significand = m;
        exponent += ve + e;
    }
    // frexp gives [0.5, 1); the root works on [1, 2).
    let significand = significand * 2.0;
    let exponent = exponent - 1;
    let count = values.len() as i64;
    let scale = exponent / count;
    let reduced = F::store(&F::scale(&load(significand), &load((exponent - scale * count) as f64), CW), CW);
    let log = log_with::<F>(reduced, &ext_ln2());
    let reciprocal = F::store(&F::div(&ext_one(), &load(count as f64), CW), CW);
    let mean = F::store(&F::mul(&load(log), &load(reciprocal), CW), CW);
    scalbn_wide(F::store(&exp_ext::<F>(&load(mean)), CW), scale)
}

fn frexp(x: f64) -> (f64, i64) {
    let (m, e) = libm::frexp(x);
    (m, e as i64)
}

fn scalbn_wide(x: f64, e: i64) -> f64 {
    libm::scalbn(x, e.clamp(-100_000, 100_000) as i32)
}

fn root<F: Fpu>(product: f64, count: usize) -> f64 {
    // Original singleton controls return the stored product unchanged.
    if count == 1 {
        return product;
    }
    // R28 normalized-product controls distinguish this exact exponent step
    // independently of the private root. Adjust frexp to a significand in
    // [1, 2), then divide its integer exponent toward zero (not floor).
    // The caller supplies a positive normal stored product and count > 0.
    let exponent = ((product.to_bits() >> 52) & 0x7ff) as i64 - 1023;
    let n = count as i64;
    let scale = exponent / n;
    let reduced = libm::scalbn(product, -(scale * n) as i32);
    // Paired original LN/EXP controls isolate these assignments. Removing any
    // one publication contradicts the observed reduced roots. The reciprocal
    // is assigned before the multiply; direct division is distinguished too.
    let log = log_with::<F>(reduced, &ext_ln2());
    let reciprocal = F::store(&F::div(&ext_one(), &load(count as f64), CW), CW);
    let mean = F::store(&F::mul(&load(log), &load(reciprocal), CW), CW);
    libm::scalbn(F::store(&exp_ext::<F>(&load(mean)), CW), scale as i32)
}

#[cfg(test)]
mod tests {
    use super::super::soft87::ext_pi;
    use super::super::{
        Counting, Four, FourCall, Soft, SoftAmd, SoftIntel, SoftTwin, atan_reduced_with,
        atan_with, atan_plus_with, backend_name, cos_with, sin_with, take_counts, take_four_calls,
        tan_with,
    };
    use super::*;

    /// Deterministic binary64 arguments: magnitudes `2^lo .. 2^hi`, random significands.
    struct Arguments(u64);
    impl Arguments {
        fn word(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn positive(&mut self, lo: i32, hi: i32) -> f64 {
            let e = lo + (self.word() % (hi - lo + 1) as u64) as i32;
            f64::from_bits(((e + 1023) as u64) << 52 | self.word() >> 12)
        }
        fn signed(&mut self, lo: i32, hi: i32) -> f64 {
            let x = self.positive(lo, hi);
            if self.word() & 1 == 1 { -x } else { x }
        }
    }

    fn magnitude(x: &Ext80) -> (u16, u64) {
        let se = u16::from_le_bytes([x.0[8], x.0[9]]) & 0x7fff;
        (se, u64::from_le_bytes(x.0[..8].try_into().unwrap()))
    }

    /// The backend the crate is built with: the processor's own instructions on x86_64, the
    /// software AMD model everywhere else and under `soft-x87`; a vendor feature replaces the
    /// processor for the four.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_default_backend_is_the_processor_on_x86_64_and_soft_amd_elsewhere() {
        let hardware = cfg!(all(target_arch = "x86_64", not(feature = "soft-x87")));
        let expected = match (
            hardware,
            cfg!(feature = "x87-amd"),
            cfg!(feature = "x87-intel"),
        ) {
            (true, false, false) => "hard",
            (true, true, _) => "hybrid-amd",
            (true, false, true) => "hybrid-intel",
            (false, false, true) => "soft-intel",
            (false, _, _) => "soft-amd",
        };
        assert_eq!(backend_name(), expected);
        #[cfg(all(
            target_arch = "x86_64",
            not(any(feature = "soft-x87", feature = "x87-amd", feature = "x87-intel"))
        ))]
        assert_eq!(backend_name(), "hard");
        #[cfg(not(target_arch = "x86_64"))]
        assert!(backend_name().starts_with("soft-"));
    }

    /// The counting backend returns the wrapped backend's bits, counts every operation and records
    /// each call of the four with its operands (dc-xado4).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_counting_backend_counts_and_records_the_four() {
        let _ = (take_counts(), take_four_calls());
        assert_eq!(
            exp_with::<Counting<Soft>>(1.5, CW),
            exp_with::<Soft>(1.5, CW)
        );
        let counts = take_counts();
        // EXP(1.5): FMUL by log2(e), FRNDINT, FSUB, F2XM1 of the fraction 0.164, FADD of 1,
        // FSCALE, one store.
        assert_eq!(
            (counts.f2xm1, counts.fyl2x, counts.fpatan, counts.fptan),
            (1, 0, 0, 0)
        );
        assert_eq!(
            (
                counts.mul,
                counts.rndint,
                counts.sub,
                counts.add,
                counts.scale,
                counts.store
            ),
            (1, 1, 1, 1, 1, 1)
        );
        assert_eq!((counts.div, counts.four(), counts.exact()), (0, 1, 6));
        let calls = take_four_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].instruction, Four::F2xm1);
        assert_eq!(calls[0].st1, None);
        assert_eq!(calls[0].result, Soft::f2xm1(&calls[0].st0, CW));
        // EXP(1.25) leaves a negative fraction, -0.197: one FDIV more for the reciprocal.
        exp_with::<Counting<Soft>>(1.25, CW);
        let counts = take_counts();
        assert_eq!((counts.div, counts.four(), counts.exact()), (1, 1, 7));
        let _ = take_four_calls();

        assert_eq!(
            pow_direct::<Counting<SoftAmd>>(3.0, 2.5),
            pow_direct::<SoftAmd>(3.0, 2.5)
        );
        let counts = take_counts();
        assert_eq!(
            (counts.f2xm1, counts.fyl2x, counts.fpatan, counts.fptan),
            (1, 1, 0, 0)
        );
        let calls = take_four_calls();
        assert_eq!(
            calls.iter().map(|c| c.instruction).collect::<Vec<_>>(),
            [Four::Fyl2x, Four::F2xm1]
        );
        assert_eq!((calls[0].st1, calls[0].st0), (Some(load(2.5)), load(3.0)));
        // Taking resets.
        assert_eq!(take_counts(), Default::default());
        assert!(take_four_calls().is_empty());
    }

    /// What Excel's chains feed the four (docs/x87-atlas/PLAN.md, section 5.1): the operand shapes
    /// of the ten call sites, on 400 arguments per chain across each chain's range.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_four_are_fed_only_these_operand_shapes() {
        type C = Counting<SoftAmd>;
        let one = ext_one();
        let half = load(0.5);
        let quarter_pi = C::scale(&ext_pi(), &load(-2.0), CW);
        let within = |x: &Ext80, bound: &Ext80| magnitude(x) <= magnitude(bound);
        let non_negative = |x: &Ext80| x.0[9] & 0x80 == 0;
        let only = |calls: Vec<FourCall>, instruction: Four| -> FourCall {
            assert_eq!(calls.len(), 1, "{calls:?}");
            assert_eq!(calls[0].instruction, instruction);
            calls[0]
        };
        let mut a = Arguments(0x9E37_79B9_7F4A_7C15);
        let _ = (take_counts(), take_four_calls());
        let mut four_calls = 0;
        for _ in 0..400 {
            // EXP: F2XM1 of a fraction in [0, 1/2].
            let x = a.signed(-40, 9);
            exp_with::<C>(x, CW);
            let call = only(take_four_calls(), Four::F2xm1);
            assert!(
                non_negative(&call.st0) && within(&call.st0, &half),
                "EXP({x:e}): {call:?}"
            );

            // LN and LOG10: FYL2X of the constant and the loaded binary64.
            let x = a.positive(-1022, 1023);
            for constant in [ext_ln2(), ext_lg2()] {
                log_with::<C>(x, &constant);
                let call = only(take_four_calls(), Four::Fyl2x);
                assert_eq!((call.st1, call.st0), (Some(constant), load(x)));
            }

            // The direct power: FYL2X of the two binary64 operands, then F2XM1 of a fraction of
            // either sign in [-1/2, 1/2].
            let (base, exponent) = (a.positive(-8, 8), a.signed(-6, 4));
            pow_direct::<C>(base, exponent);
            let calls = take_four_calls();
            assert_eq!(calls.len(), 2, "{calls:?}");
            assert_eq!(calls[0].instruction, Four::Fyl2x);
            assert_eq!(
                (calls[0].st1, calls[0].st0),
                (Some(load(exponent)), load(base))
            );
            assert_eq!(calls[1].instruction, Four::F2xm1);
            assert!(
                within(&calls[1].st0, &half),
                "POWER({base:e}, {exponent:e}): {calls:?}"
            );

            // ATAN: FPATAN(x, 1); above 1 in magnitude FPATAN(1, |x|); ATAN2's register sum:
            // FPATAN(stored y / x, 1).
            let x = a.signed(-40, 40);
            atan_with::<C>(x);
            let call = only(take_four_calls(), Four::Fpatan);
            assert_eq!((call.st1, call.st0), (Some(load(x)), one));
            atan_reduced_with::<C>(x);
            let call = only(take_four_calls(), Four::Fpatan);
            if x.abs() > 1.0 {
                assert_eq!((call.st1, call.st0), (Some(one), load(x.abs())));
            } else {
                assert_eq!((call.st1, call.st0), (Some(load(x)), one));
            }
            let ratio = a.signed(-40, 40);
            atan_plus_with::<C>(ratio, std::f64::consts::PI);
            let call = only(take_four_calls(), Four::Fpatan);
            assert_eq!((call.st1, call.st0), (Some(load(ratio)), one));
            let _ = take_four_calls();

            // SIN, COS, TAN: FPTAN of the FPREM1 remainder, at most pi/4 in magnitude.
            let x = a.signed(-20, 40);
            for chain in [sin_with::<C>, cos_with::<C>, tan_with::<C>] {
                chain(x);
                let call = only(take_four_calls(), Four::Fptan);
                assert!(within(&call.st0, &quarter_pi), "{x:e}: {call:?}");
            }
            four_calls += 11;
        }
        assert_eq!(take_counts().four(), four_calls);
    }

    /// Four EXP inputs where the initial and refitted AMD F2XM1 constants give different stores.
    /// Read on Excel 16.0.20625.20142 with a Ryzen 7 4800H via Touchstone.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amd_exp_matches_excel_at_f2xm1_rounding_edges() {
        for (input, expected) in [
            (0xbfd0_b9f0_0a41_99ea, 0x3fe8_a3f0_ed08_c787),
            (0xbfc5_52a4_89c5_e2df, 0x3feb_16f2_9c86_b736),
            (0xbfd0_aa03_a857_26fc, 0x3fe8_aa13_1f08_fc3c),
            (0xbfcb_d6db_af60_d52a, 0x3fe9_beba_0a17_700e),
        ] {
            assert_eq!(
                exp_with::<SoftAmd>(f64::from_bits(input), CW).to_bits(),
                expected,
                "EXP({input:#018x})"
            );
        }
    }

    /// LN on the 13 inputs where Intel and AMD hardware differ (`x87_cpu::ROWS`). Each model
    /// returns its vendor's measured result, and the exact-rounding reference retains its bits.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ln_models_return_their_measured_vendor_results() {
        use super::super::Soft;
        use super::super::x87_cpu::ROWS;
        let mut rows = 0;
        for row in ROWS.iter().filter(|row| row.function == "LN") {
            let x = f64::from_bits(row.input);
            let intel = row.for_vendor("GenuineIntel").bits;
            let amd = row.for_vendor("AuthenticAMD").bits;
            assert_eq!(
                log_with::<SoftIntel>(x, &ext_ln2()).to_bits(),
                intel,
                "LN({:#018x})",
                row.input
            );
            assert_eq!(
                log_with::<SoftAmd>(x, &ext_ln2()).to_bits(),
                amd,
                "LN({:#018x})",
                row.input
            );
            assert_eq!(
                log_with::<Soft>(x, &ext_ln2()).to_bits(),
                row.software_bits
            );
            rows += 1;
        }
        assert_eq!(rows, 13);

        // Excel 16.0.20625.20142 on Ryzen 7 4800H, via Touchstone.
        for (input, expected) in [
            (0x3fe4_fa6a_0f59_3480, 0xbfdb_0631_7fdc_c8b1),
            (0x3ff5_e981_31bc_5653, 0x3fd4_1ff9_5283_dedb),
        ] {
            assert_eq!(
                log_with::<SoftAmd>(f64::from_bits(input), &ext_ln2()).to_bits(),
                expected,
                "LN({input:#018x})"
            );
        }
    }

    /// A vendor's bits do not depend on where the exactly specified operations run: every chain
    /// gives the same result on the software x87 as on the hardware with the software model for
    /// the four.
    /// Native-only: the Hybrid backends run x87 hardware instructions and exist on x86_64 only.
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn hybrid_backends_give_the_soft_backends_bits() {
        use super::super::{HybridAmd, HybridIntel};
        let mut a = Arguments(0x2545_F491_4F6C_DD1D);
        for _ in 0..300 {
            let x = a.signed(-30, 9);
            assert_eq!(
                exp_with::<HybridAmd>(x, CW).to_bits(),
                exp_with::<SoftAmd>(x, CW).to_bits()
            );
            assert_eq!(
                exp_with::<HybridIntel>(x, CW).to_bits(),
                exp_with::<SoftIntel>(x, CW).to_bits()
            );
            let p = a.positive(-1022, 1023);
            let ln2 = ext_ln2();
            assert_eq!(
                log_with::<HybridAmd>(p, &ln2).to_bits(),
                log_with::<SoftAmd>(p, &ln2).to_bits()
            );
            assert_eq!(
                log_with::<HybridIntel>(p, &ln2).to_bits(),
                log_with::<SoftIntel>(p, &ln2).to_bits()
            );
            let (base, exponent) = (a.positive(-8, 8), a.signed(-6, 4));
            assert_eq!(
                pow_direct::<HybridIntel>(base, exponent).to_bits(),
                pow_direct::<SoftIntel>(base, exponent).to_bits()
            );
            let t = a.signed(-20, 40);
            assert_eq!(
                atan_reduced_with::<HybridAmd>(t).to_bits(),
                atan_reduced_with::<SoftAmd>(t).to_bits()
            );
            assert_eq!(
                tan_with::<HybridAmd>(t).to_bits(),
                tan_with::<SoftAmd>(t).to_bits()
            );
            assert_eq!(
                sin_with::<HybridIntel>(t).to_bits(),
                sin_with::<SoftIntel>(t).to_bits()
            );
        }
    }

    /// The software x87 gives the same bits as the backend the entry points run, on the values the
    /// interface names.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chains_run_on_the_software_x87() {
        assert_eq!(exp_with::<Soft>(1.0, CW), core::f64::consts::E);
        assert_eq!(exp_with::<Soft>(0.0, CW), 1.0);
        assert_eq!(log_with::<Soft>(core::f64::consts::E, &ext_ln2()), 1.0);
        assert_eq!(log_with::<Soft>(1000.0, &ext_lg2()), 3.0);
        assert_eq!(pow_direct::<Soft>(2.0, 10.0), 1024.0);
        assert_eq!(root::<Soft>(16.0, 2), 4.0);
        assert!(exp_with::<Soft>(1.5, CW_RZ) <= exp_with::<Soft>(1.5, CW));
        assert_eq!(
            exp_compensated::<Soft>(1.5, &[0.25]),
            exp_with::<Soft>(1.25, CW)
        );
        assert_eq!(
            exp_running::<Soft>(1.5, &[0.25]),
            exp_with::<Soft>(1.25, CW)
        );
        let exact = 4.0 * (4.0_f64 / 3.0).ln() + 3.0 - 4.0;
        assert!((deviance_series::<Soft>(4.0, 3.0) - exact).abs() < 1e-15);
        assert_eq!(
            beta_fraction::<SoftTwin>(333.0, 668.0, 0.02, 0.98, 1.0).to_bits(),
            excel_beta_fraction(333.0, 668.0, 0.02, 0.98, 1.0).to_bits()
        );
        assert_eq!(
            beta_fraction::<SoftTwin>(
                f64::from_bits(0x4058c00000000000),
                f64::from_bits(0x4051400000000000),
                f64::from_bits(0x3fdb5a1acae6e132),
                1.0 - f64::from_bits(0x3fdb5a1acae6e132),
                1.0,
            )
            .to_bits(),
            excel_beta_fraction(
                f64::from_bits(0x4058c00000000000),
                f64::from_bits(0x4051400000000000),
                f64::from_bits(0x3fdb5a1acae6e132),
                1.0 - f64::from_bits(0x3fdb5a1acae6e132),
                1.0,
            )
            .to_bits()
        );
        assert_eq!(
            beta_fraction::<SoftTwin>(
                f64::from_bits(0x4052c6332067e1c5),
                f64::from_bits(0x4075a08eb4a012f8),
                f64::from_bits(0x3fc0f909c78ccfab),
                1.0 - f64::from_bits(0x3fc0f909c78ccfab),
                1.0,
            )
            .to_bits(),
            excel_beta_fraction(
                f64::from_bits(0x4052c6332067e1c5),
                f64::from_bits(0x4075a08eb4a012f8),
                f64::from_bits(0x3fc0f909c78ccfab),
                1.0 - f64::from_bits(0x3fc0f909c78ccfab),
                1.0,
            )
            .to_bits()
        );
        assert_eq!(
            beta_fraction::<SoftTwin>(
                f64::from_bits(0x4059000000000029),
                f64::from_bits(0x405e000000000000),
                f64::from_bits(0x3fd999999999999a),
                f64::from_bits(0x3fe3333333333333),
                f64::from_bits(0x3fe8825d3fdd08a6),
            )
            .to_bits(),
            excel_beta_fraction(
                f64::from_bits(0x4059000000000029),
                f64::from_bits(0x405e000000000000),
                f64::from_bits(0x3fd999999999999a),
                f64::from_bits(0x3fe3333333333333),
                f64::from_bits(0x3fe8825d3fdd08a6),
            )
            .to_bits()
        );
        assert!(beta_fraction::<Soft>(45.0, 1.0e200, 1.0e-205, 1.0, 1.0).is_nan());
        assert_eq!(
            beta_fraction::<Soft>(
                f64::from_bits(0x4933_a9a7_9dc5_9bff),
                f64::from_bits(0x6570_0000_0000_0000),
                f64::from_bits(0x04e0_0000_0000_0000),
                1.0,
                0.0,
            )
            .to_bits(),
            0.0_f64.to_bits()
        );
        assert!(
            beta_fraction::<Soft>(
                f64::from_bits(0x4933_a9a7_9dc5_9c00),
                f64::from_bits(0x6570_0000_0000_0000),
                f64::from_bits(0x04e0_0000_0000_0000),
                1.0,
                0.0,
            )
            .is_nan()
        );
        assert_eq!(
            beta_up_sum::<SoftTwin>(3.5, 0.5, 0.875, 0.125, 20).to_bits(),
            excel_beta_up_sum(3.5, 0.5, 0.875, 0.125, 20).to_bits()
        );
        assert_eq!(
            beta_up_sum::<SoftTwin>(7.25, 0.24, 0.79, 0.21, 20).to_bits(),
            excel_beta_up_sum(7.25, 0.24, 0.79, 0.21, 20).to_bits()
        );
        assert_eq!(
            rlog1::<SoftTwin>(-0.0215).to_bits(),
            excel_rlog1(-0.0215).to_bits()
        );
        assert_eq!(
            rlog1::<SoftTwin>(0.0269).to_bits(),
            excel_rlog1(0.0269).to_bits()
        );
        for rate in [
            0.24042490731562907,
            f64::from_bits(0xbfd7_84fc_f9e6_1850),
            f64::from_bits(0x3fbe_8362_4deb_28b0),
            -0.375,
            0.375,
        ] {
            assert_eq!(
                log1p_times::<SoftTwin>(&ext_one(), rate).to_bits(),
                excel_log1p_times(1.0, rate).to_bits()
            );
        }
        assert_eq!(
            beta_power_series::<SoftTwin>(
                401.5,
                0.5,
                f64::from_bits(0x3fc6_1dc2_3827_ac17),
                crate::ported::special_math_common::excel_ln_beta(401.5, 0.5),
                true,
            )
            .to_bits(),
            0
        );
        assert_eq!(
            beta_power_series::<SoftTwin>(
                401.5,
                0.5,
                f64::from_bits(0x3fc6_1dc2_3827_ac18),
                crate::ported::special_math_common::excel_ln_beta(401.5, 0.5),
                true,
            )
            .to_bits(),
            excel_beta_power_series(
                401.5,
                0.5,
                f64::from_bits(0x3fc6_1dc2_3827_ac18),
                crate::ported::special_math_common::excel_ln_beta(401.5, 0.5),
                true,
            )
            .to_bits()
        );
        assert_eq!(
            beta_bgrat::<SoftTwin>(
                22_500.0,
                0.5,
                -0.5,
                22_499.75,
                -0.028397635994418193,
                638.9397104654108,
                2.5e-277,
                2.0e-279,
                0.0,
                1e-15,
            )
            .0
            .to_bits(),
            excel_beta_bgrat(
                22_500.0,
                0.5,
                -0.5,
                22_499.75,
                -0.028397635994418193,
                638.9397104654108,
                2.5e-277,
                2.0e-279,
                0.0,
                1e-15,
            )
            .0
            .to_bits()
        );
        assert_eq!(
            beta_bgrat::<SoftTwin>(
                31.755268574212185,
                0.7241509281178736,
                -0.2758490718821264,
                31.617344038271122,
                -0.27725352052599787,
                8.766020513123754,
                1.35e-4,
                1.30e-4,
                f64::from_bits(0x3f95_db40_4fa9_9ac3),
                f64::EPSILON,
            )
            .0
            .to_bits(),
            excel_beta_bgrat(
                31.755268574212185,
                0.7241509281178736,
                -0.2758490718821264,
                31.617344038271122,
                -0.27725352052599787,
                8.766020513123754,
                1.35e-4,
                1.30e-4,
                f64::from_bits(0x3f95_db40_4fa9_9ac3),
                f64::EPSILON,
            )
            .0
            .to_bits()
        );
        assert_eq!(
            beta_bup160_rescaled::<SoftTwin>(
                933.0,
                1.0,
                f64::from_bits(0x3fddc2cf0abec727),
                1.0 - f64::from_bits(0x3fddc2cf0abec727),
                3,
                crate::ported::special_math_common::excel_ln_beta(1.0, 933.0),
                crate::ported::special_math_common::excel_ln_beta(933.0, 1.0),
            )
            .to_bits(),
            excel_beta_bup160_rescaled(
                933.0,
                1.0,
                f64::from_bits(0x3fddc2cf0abec727),
                1.0 - f64::from_bits(0x3fddc2cf0abec727),
                3,
                crate::ported::special_math_common::excel_ln_beta(1.0, 933.0),
                crate::ported::special_math_common::excel_ln_beta(933.0, 1.0),
            )
            .to_bits()
        );
        assert_eq!(
            stirling_recurrence::<SoftTwin>(f64::from_bits(0x3e57_cc21_e400_0000), 6.0).to_bits(),
            excel_stirling_recurrence(f64::from_bits(0x3e57_cc21_e400_0000), 6.0).to_bits()
        );
        let terms_1499 = [
            f64::from_bits(0x3cd8_9bc7_ca89_01ab),
            f64::from_bits(0x4035_de42_adbe_711d),
            f64::from_bits(0xc034_deb2_9cc1_007c),
        ];
        assert_eq!(
            exp_running::<SoftTwin>(std::f64::consts::LN_2, &terms_1499).to_bits(),
            excel_exp_running(std::f64::consts::LN_2, &terms_1499).to_bits()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_power_series_stops_at_stored_sum_stationarity() {
        // Excel 16.0.20527 / 20625.20142 witnesses where `|v| <= 2^-53 * (1 / a)` or
        // `|v| <= 2^-53 * |sum|` stops one term before `st(sum + v) == sum` (dc-7me49):
        // - `dispatch-small-stores` $[311] and $[81] (`1 < b < 1.35`, `sum < 1 / a`);
        // - `fractional-asymptotic` $[514] (`b = 0.8`, `bpser_sym`, `sum > 1 / a`);
        // - frozen Touchstone holdouts separating `2^-53 / a`, `2^-53 |sum|` and `next == sum`.
        let cases: &[(u64, u64, u64, u64)] = &[
            (
                0x3fe0_bb4a_26a9_8a6b,
                0x3ffd_0038_663e_69a4,
                0x3ff5_6ba8_db34_cc02,
                0x3fda_280a_ec65_14c7,
            ),
            (
                0x3fe3_610b_3bfb_4e6b,
                0x400c_e262_0ca9_e6ea,
                0x3ff2_7e82_1223_6572,
                0x3fc9_5e7a_58f2_fefc,
            ),
            (
                0x3fe5_161c_127f_8358,
                0x4032_5437_c17d_9921,
                0x3fec_cccc_cccc_cccd,
                0x3f38_2434_4fbf_20ac,
            ),
            (
                0x3fe0_de6d_0451_817b,
                0x403b_cea6_11b4_ae59,
                0x3ff4_faa0_147e_a6f6,
                0x3e69_39e4_f194_7b03,
            ),
            (
                0x3fe4_3710_adc3_7b3f,
                0x403e_e058_41d3_d49b,
                0x3ff0_ed78_0cff_344c,
                0x3eab_bbf2_8189_9bc7,
            ),
        ];
        for &(x_bits, a_bits, b_bits, expected_bits) in cases {
            let x = f64::from_bits(x_bits);
            let a = f64::from_bits(a_bits);
            let b = f64::from_bits(b_bits);
            let actual = crate::ported::special_math_common::regularized_beta(x, a, b).to_bits();
            assert_eq!(
                actual, expected_bits,
                "x={x_bits:#x} a={a_bits:#x} b={b_bits:#x}"
            );
            let probe_x = if b < 1.0 { 1.0 - x } else { x };
            let lnb = crate::ported::special_math_common::excel_ln_beta(a, b);
            assert_eq!(
                beta_power_series::<SoftTwin>(a, b, probe_x, lnb, true).to_bits(),
                excel_beta_power_series(a, b, probe_x, lnb, true).to_bits(),
            );
        }
    }
}

fn beta_power_series_sum<F: Fpu>(a: f64, b: f64, x: f64) -> f64 {
    let st = |e: &Ext80| F::store(e, CW);
    let reciprocal = st(&F::div(&ext_one(), &load(a), CW));
    let (mut sum, mut t, mut n) = (reciprocal, 1.0_f64, 1.0_f64);
    loop {
        // The term factor is formed first, `x * (0.5 + (0.5 - b/n))`, then multiplied into the
        // running term (lx5, dc-j9k.329: 11,986 of 12,000 BETA.DIST(x, a, 0.5) rows against
        // 11,877 for `((n - b) x) / n`; every remaining miss is at x > 0.7, another arm).
        let bn = st(&F::div(&load(b), &load(n), CW));
        let half_rest = st(&F::sub(&load(0.5), &load(bn), CW));
        let ratio = st(&F::add(&load(0.5), &load(half_rest), CW));
        let u = st(&F::mul(&load(x), &load(ratio), CW));
        t = st(&F::mul(&load(t), &load(u), CW));
        let v = st(&F::div(&load(t), &load(st(&F::add(&load(a), &load(n), CW))), CW));
        let next = st(&F::add(&load(sum), &load(v), CW));
        let stationary = next == sum || !next.is_finite();
        sum = next;
        // Excel 16.0.20625 (dc-71ndz, lane fbl2): after at least two terms the series stops once the
        // power term is at most `10 * 2^-52 / a` (TOMS 708 tests the term `t / (a + n)` against
        // `eps / a`). Read from BETA.DIST(1/2 and 1/4, a, DBL_MIN) for a = 3e-16 .. 1e-9, where the
        // stored sum reads back from the answer: 900 of 900 rows, and 152 of 152 at the tolerance
        // itself (2.22e-15 fits 96 of those; with the stationarity rule alone 599 and 45). With an
        // ordinary first shape the stored sum stops changing first.
        if n >= 2.0 && t.abs() <= 10.0 * f64::EPSILON * reciprocal {
            break;
        }
        n += 1.0;
        if stationary || n > 1.0e6 {
            break;
        }
    }
    sum
}

/// Excel's power series for the incomplete beta ratio `I_x(a, b)`, the arm TOMS 708 calls `bpser`,
/// given `ln_beta = ln B(a, b)` as Excel forms it. Read from BETA.DIST on Excel 16.0.20527
/// (dc-6332.8, `docs/research/beta-family-2026-11-12.md`; dc-j9k.44.1; dc-7me49):
///
/// - The prefactor is EXP of the stored `a LN(x) - ln_beta`, with `a LN(x)` stored first and what
///   the stored difference dropped put back as the last factor `1 + dropped`.
/// - The sum starts from the stored `1/a` and takes the terms `t_n / (a + n)` in order, with
///   `t_n = t_(n-1) (x (0.5 + (0.5 - b/n)))`; every operation is stored. It stops after a term
///   `n >= 2` whose power `t_n` is at most `10 * 2^-52 / a` (dc-71ndz), or once adding `v` leaves
///   the stored `sum` unchanged (30/30 frozen Touchstone 16.0.20625.20142 separators against both
///   `2^-53 / a` and `2^-53 |sum|` on the term, dc-7me49).
/// - The answer is `(EXP * sum) * (1 + dropped)`, each product stored.
/// - When `flush_subnormal_scaled` is true (direct `bpser`/`bpser_sym` exits), Excel flushes a
///   subnormal `scaled = EXP(hi) * sum` to `0.0` before applying `1 + dropped` (verified to 1 ULP
///   across `b <= 1` and `b > 1` on Excel 16.0.20527, dc-j9k.44.1).
pub(crate) fn excel_beta_power_series(
    a: f64,
    b: f64,
    x: f64,
    ln_beta: f64,
    flush_subnormal_scaled: bool,
) -> f64 {
    beta_power_series::<Native>(a, b, x, ln_beta, flush_subnormal_scaled)
}

fn beta_power_series<F: Fpu>(
    a: f64,
    b: f64,
    x: f64,
    ln_beta: f64,
    flush_subnormal_scaled: bool,
) -> f64 {
    let st = |e: &Ext80| F::store(e, CW);
    let p = st(&F::mul(&load(a), &load(log_with::<F>(x, &ext_ln2())), CW));
    let hi = st(&F::sub(&load(p), &load(ln_beta), CW));
    // What the stored difference dropped is the exact error `p - (hi + ln_beta)`: `hi + ln_beta`
    // is exact (both near 708, the sum near `p`), so one subtraction recovers the error. Forming
    // `(p - hi) - ln_beta` rounded `p - hi` to 64 bits and left ties in `1 + dropped` that Excel
    // does not have (BETA.DIST(x, a, DBL_MIN, TRUE) at the BETA.INV iterates, 20625: 70 readings,
    // 16 of them were 1-2 ulp off, 12 now exact; dc-gqlnv).
    let hi_plus = F::add(&load(hi), &load(ln_beta), CW);
    let dropped = if F::sub(&hi_plus, &load(hi), CW) == load(ln_beta) {
        st(&F::sub(&load(p), &hi_plus, CW))
    } else {
        // The 64-bit sum rounded `ln_beta` (|p| beyond 2^63 times it), so take the error the other way,
        // `(p - hi) - ln_beta`, where `p - hi` is exact; `ln_beta` absorbed whole leaves `-ln_beta`.
        st(&F::sub(&F::sub(&load(p), &load(hi), CW), &load(ln_beta), CW))
    };
    // The prefactor's last factor is EXP of the dropped error, which is `1 + dropped` while it is tiny. A
    // stored difference that absorbed `ln_beta` (a first shape so large that `a LN(x)` has ulp beyond it)
    // leaves `dropped = -ln_beta`, beyond 709.78 when `ln_beta` is below -709.78: EXP overflows and the
    // zero prefactor times it is NaN, #NUM! (BETA.DIST(0.001, 1.4e18, 20, TRUE), dc-j9k.813: 4,000 of 4,000
    // random rows and 3,000 of 3,000 with second shape in 14..45 match Excel 16.0.20625.20142).
    let factor = exp_with::<F>(dropped, CW);
    let sum = beta_power_series_sum::<F>(a, b, x);
    let scaled = st(&F::mul(&load(exp_with::<F>(hi, CW)), &load(sum), CW));
    if flush_subnormal_scaled && scaled.is_subnormal() {
        return 0.0;
    }
    st(&F::mul(&load(scaled), &load(factor), CW))
}

/// Rescaled `bup + bpser` sum in `bup_160` (`x0 <= 0.7`) when `w_bup > 0`, `w_bup < 2^-970`
/// (`DBL_MIN / f64::EPSILON`), and the normal-flushed `bpser` term is `0.0`
/// (Excel 16.0.20625, cx7 / dc-j9k.86: 18/18 ww2 rows and 78/80 frozen Touchstone holdouts).
/// `log(bup)` is `(b - 1) ln(y) + (a - 1) ln(x) - ln B + LN(x y / b) + ln(sum)` in x87 extended, left
/// to right and stored once, with the first product and the last logarithm unstored (dc-a5vur: 288
/// of 300 rows where exactly rounded and compensated forms disagree, against 239 for the exactly
/// rounded sum of the stored terms, which also misses 1 of 369 fresh random rows; the 4 rows this
/// form loses and the 8 neither gets have the exact sum within 0.007 units of the exponent's
/// rounding midpoint, where some rounding not modelled here, likely the recurrence sum's, decides).
/// `log(bpser)` is the direct power series' prefactor
/// in logs: `hi = a LN(x) - ln B` stored, then `(hi + LN(sum)) + dropped`, each addition stored,
/// with `dropped` the exact error of `hi` (fxd1 2026-12-12, dc-a5vur: 610 of 612 saved Touchstone
/// rows on this path, including all 155 rows where `hi` or `a LN(x) + LN(sum)` is an exact rounding
/// tie; 285 of 369 fresh rows for the exactly rounded sum, 368 without `dropped`; the other two are
/// the `log(bup)` sum's). Both are shifted into the normal range by `-LN(2^-970)`
/// (`0x4085_02d2_7688_07e1`, whose binary64 rounding error `-1.0726e-14` produces the measured
/// uniform offset), exponentiated, summed, and scaled back by `2^-970`.
pub(crate) fn excel_beta_bup160_rescaled(
    a0: f64,
    b0: f64,
    x0: f64,
    y0: f64,
    n: i32,
    lnb_bup: f64,
    lnb_bps: f64,
) -> f64 {
    beta_bup160_rescaled::<Native>(a0, b0, x0, y0, n, lnb_bup, lnb_bps)
}

fn beta_bup160_rescaled<F: Fpu>(
    a0: f64,
    b0: f64,
    x0: f64,
    y0: f64,
    n: i32,
    lnb_bup: f64,
    lnb_bps: f64,
) -> f64 {
    const TWO_TO_MINUS_970: f64 = f64::from_bits(0x0350_0000_0000_0000);
    let st = |e: &Ext80| F::store(e, CW);
    let c_970_ln2 = -log_with::<F>(TWO_TO_MINUS_970, &ext_ln2());

    let sb = beta_up_sum::<F>(b0, a0, y0, x0, n);
    // `(b - 1) ln(y)` with the logarithm and the product kept extended.
    let tx = if b0 == 1.0 {
        load(0.0)
    } else {
        let bm1 = st(&F::sub(&load(b0), &ext_one(), CW));
        F::mul(&load(bm1), &F::fyl2x(&ext_ln2(), &load(y0), CW), CW)
    };
    let am1 = st(&F::sub(&load(a0), &ext_one(), CW));
    let ty = if y0 > 0.99 {
        let comp = st(&F::sub(&ext_one(), &load(y0), CW));
        st(&F::mul(&load(am1), &load(log_with::<F>(comp, &ext_ln2())), CW))
    } else {
        log1p_times::<F>(&load(am1), -y0)
    };
    let xy = st(&F::mul(&load(x0), &load(y0), CW));
    let sc = st(&F::div(&load(xy), &load(b0), CW));
    let tsc = log_with::<F>(sc, &ext_ln2());
    // One extended sum, left to right, stored once; `ln(sum)` is the unstored FYL2X result.
    let tsb = if sb == 1.0 || !sb.is_finite() || sb <= 0.0 {
        load(log_with::<F>(sb, &ext_ln2()))
    } else {
        F::fyl2x(&ext_ln2(), &load(sb), CW)
    };
    let e_bup = st(&F::add(
        &F::add(&F::sub(&F::add(&tx, &load(ty), CW), &load(lnb_bup), CW), &load(tsc), CW),
        &tsb,
        CW,
    ));
    let bup_sc = exp_with::<F>(st(&F::add(&load(e_bup), &load(c_970_ln2), CW)), CW);

    let s_bps = beta_power_series_sum::<F>(a0, b0, x0);
    let p_bps = st(&F::mul(&load(a0), &load(log_with::<F>(x0, &ext_ln2())), CW));
    let hi_bps = st(&F::sub(&load(p_bps), &load(lnb_bps), CW));
    let hi_plus = F::add(&load(hi_bps), &load(lnb_bps), CW);
    let dropped = st(&F::sub(&load(p_bps), &hi_plus, CW));
    let ls_bps = log_with::<F>(s_bps, &ext_ln2());
    let e_bps = st(&F::add(&load(st(&F::add(&load(hi_bps), &load(ls_bps), CW))), &load(dropped), CW));
    let bps_sc = exp_with::<F>(st(&F::add(&load(e_bps), &load(c_970_ln2), CW)), CW);

    let sum_sc = st(&F::add(&load(bup_sc), &load(bps_sc), CW));
    st(&F::mul(&load(TWO_TO_MINUS_970), &load(sum_sc), CW))
}

/// Excel's continued fraction for the incomplete beta ratio `I_x(a, b)` when `a, b > 1`
/// (DiDonato & Morris 1992 Eq. (2.8) in Thompson-Barnett Modified Lentz, Carbon cb18 / dc-j9k.89,
/// refined by cx6 and cx11 / dc-7me49). Each C operation evaluates in x87 PC64 and stores to
/// binary64 in left-to-right C operator order: `TINY = 1e-30`, `lam = st(a - st((a + b) * x))`,
/// `b0 = st(st(a / (a + 1)) * c)`, `f1 = st(st((a + n) - 1) / s)`,
/// `f2 = st(st((ab + n) - 1) / s)` with `s = st(st((a + n) + n) - 1)` and
/// `sp2 = st(st((a + n) + n) + 1)` (frozen Touchstone SHA-256 `b2b22f4f7582fbde`, 30/30 exact),
/// `nox = st(st(st(f1 * f2) * n) * st(b - n))` (overflow -> `NaN`, `dc-iuwct.50`),
/// `alpha = st(st(nox * x) * x)`, `w = st(st(n * x) * st(b - n))`,
/// `e2 = st((a + n) / sp2)`, `ct = st(c + n * (y + 1))`, stopping at `|del - 1| <= 10 * EPS`.
pub(crate) fn excel_beta_fraction(a: f64, b: f64, x: f64, y: f64, bf: f64) -> f64 {
    beta_fraction::<Native>(a, b, x, y, bf)
}

fn beta_fraction<F: Fpu>(a: f64, b: f64, x: f64, y: f64, bf: f64) -> f64 {
    const TINY: f64 = 1.0e-30;
    const STOP_TOL: f64 = 10.0 * f64::EPSILON;
    let st = |e: &Ext80| F::store(e, CW);
    let (one, la, lb, lx, ly) = (ext_one(), load(a), load(b), load(x), load(y));
    let ab = st(&F::add(&la, &lb, CW));
    let lam = st(&F::sub(&la, &load(st(&F::mul(&load(ab), &lx, CW))), CW));
    let c = st(&F::add(&one, &load(lam), CW));
    let yp1 = st(&F::add(&ly, &one, CW));
    let ap1 = st(&F::add(&la, &one, CW));
    let b0 = st(&F::mul(&load(st(&F::div(&la, &load(ap1), CW))), &load(c), CW));
    let mut f = TINY;
    let mut cl = TINY;
    let mut dl = if b0.abs() < TINY { TINY } else { b0 };
    cl = st(&F::add(&load(b0), &load(st(&F::div(&one, &load(cl), CW))), CW));
    if cl.abs() < TINY {
        cl = TINY;
    }
    dl = st(&F::div(&one, &load(dl), CW));
    let del0 = st(&F::mul(&load(cl), &load(dl), CW));
    f = st(&F::mul(&load(f), &load(del0), CW));
    // Excel 16.0.20625 (Touchstone, dc-j9k.821): Modified Lentz checks `|del - 1| <= 10 * EPS`
    // at `iter = 0` as well (`del_0 = st(st(b0 + 1e30) * st(1 / b0))`), exiting before `iter = 1`
    // when `|b0|` is large enough (reproducing both dc-j9k.662 near 2^1022 and the period-3
    // `#NUM! <-> 0` sawtooth around `s ~ 4.385e44`).
    if (del0 - 1.0).abs() <= STOP_TOL {
        return st(&F::mul(&load(bf), &load(f), CW));
    }
    for iter in 1..=10_000 {
        let ln = load(iter as f64);
        let lan = load(st(&F::add(&la, &ln, CW)));
        let a2n = load(st(&F::add(&lan, &ln, CW)));
        let ls = load(st(&F::sub(&a2n, &one, CW)));
        let sp2 = st(&F::add(&a2n, &one, CW));
        let f1 = st(&F::div(&load(st(&F::sub(&lan, &one, CW))), &ls, CW));
        let f2 = st(&F::div(
            &load(st(&F::sub(&load(st(&F::add(&load(ab), &ln, CW))), &one, CW))),
            &ls,
            CW,
        ));
        let bmn = st(&F::sub(&lb, &ln, CW));
        let f12 = st(&F::mul(&load(f1), &load(f2), CW));
        let nox = st(&F::mul(&load(st(&F::mul(&load(f12), &ln, CW))), &load(bmn), CW));
        if !nox.is_finite() {
            return f64::NAN;
        }
        let alpha = st(&F::mul(&load(st(&F::mul(&load(nox), &lx, CW))), &lx, CW));
        let w = st(&F::mul(&load(st(&F::mul(&ln, &lx, CW))), &load(bmn), CW));
        let e2 = st(&F::div(&lan, &load(sp2), CW));
        let ct = st(&F::add(&load(c), &load(st(&F::mul(&ln, &load(yp1), CW))), CW));
        let beta = st(&F::add(
            &load(st(&F::add(&ln, &load(st(&F::div(&load(w), &ls, CW))), CW))),
            &load(st(&F::mul(&load(e2), &load(ct), CW))),
            CW,
        ));
        dl = st(&F::add(&load(beta), &load(st(&F::mul(&load(alpha), &load(dl), CW))), CW));
        if dl.abs() < TINY {
            dl = TINY;
        }
        cl = st(&F::add(&load(beta), &load(st(&F::div(&load(alpha), &load(cl), CW))), CW));
        if cl.abs() < TINY {
            cl = TINY;
        }
        dl = st(&F::div(&one, &load(dl), CW));
        let del = st(&F::mul(&load(cl), &load(dl), CW));
        f = st(&F::mul(&load(f), &load(del), CW));
        if (del - 1.0).abs() <= STOP_TOL {
            break;
        }
    }
    st(&F::mul(&load(bf), &load(f), CW))
}

/// The finite `a`-shift sum `1 + sum_{m=1}^{n-1} c_m x^m` of `bratio_bup`, as Excel forms it for
/// every `n >= 2`: the twenty-step shift before `bgrat` (`b <= 1`, dc-j9k.55) and the
/// `b`-reduction loop (`b > 1`, dc-j9k.45), lane lb1. With `apb = a + b` and `ap1 = a + 1` stored:
/// - `c_1 = apb / ap1`, and for `i >= 2` `c_i = c_(i-1) * (((apb + i) - 1) / ((ap1 + i) - 1))`,
///   every sum, difference, quotient and product stored binary64 (the paper's `a + b + i - 1`
///   read left to right: a sum that crosses a binade rounds there before the `- 1`);
/// - the terms up to index `top` are a Horner evaluation in binary64, `s = c_m + x * s` from
///   `c_top` down, the product and the sum both stored;
/// - every later term is the stored product `c_i * exp(i ln x)` (the distribution power chain),
///   added forward in binary64.
///
/// `top` is TOMS 708's index of the largest term, held one short of the end so the last term is
/// always a forward one: `n - 2` for `b <= 1` and for `b > 1` when `y <= 1e-4` or
/// `r = (b - 1) x / y - a >= n - 1`; otherwise `trunc(r)`, and `0` when `r < 1`.
///
/// Measured on Excel 16.0.20625: 2,000 of 2,000 `BETA.DIST(z, 12.5, 0.5)` sums and 2,849 of 2,849
/// unit-ratio (`b = 1 - 2^-53`) sums (the earlier extended-precision forward sum held 1,240 of the
/// 2,000); the operand rule on 7,876 of 7,920 sums at odd-mantissa `a` beside a binade; for
/// `b > 1`, 146 of 146 sums whose largest term is inside the loop
/// (docs/research/beta-bup-sum-2026-11-28.md).
pub(crate) fn excel_beta_up_sum(a: f64, b: f64, x: f64, y: f64, n: i32) -> f64 {
    beta_up_sum::<Native>(a, b, x, y, n)
}

fn beta_up_sum<F: Fpu>(a: f64, b: f64, x: f64, y: f64, n: i32) -> f64 {
    const STACK_TERMS: usize = 64;
    let terms = n.max(1) as usize;
    if terms <= STACK_TERMS {
        let mut coeff = [1.0_f64; STACK_TERMS];
        beta_up_sum_split::<F>(a, b, x, y, &mut coeff[..terms])
    } else {
        let mut coeff = vec![1.0_f64; terms];
        beta_up_sum_split::<F>(a, b, x, y, &mut coeff)
    }
}

/// `coeff` has one slot per term; see [`excel_beta_up_sum`].
fn beta_up_sum_split<F: Fpu>(a: f64, b: f64, x: f64, y: f64, coeff: &mut [f64]) -> f64 {
    let st = |e: &Ext80| F::store(e, CW);
    let terms = coeff.len();
    if terms < 2 {
        return 1.0;
    }
    let ab = st(&F::add(&load(a), &load(b), CW));
    let a1 = st(&F::add(&load(a), &ext_one(), CW));
    coeff[0] = 1.0;
    for m in 1..terms {
        let (num, den) = if m == 1 {
            (ab, a1)
        } else {
            let i = load(m as f64);
            (
                st(&F::sub(&load(st(&F::add(&load(ab), &i, CW))), &ext_one(), CW)),
                st(&F::sub(&load(st(&F::add(&load(a1), &i, CW))), &ext_one(), CW)),
            )
        };
        let ratio = st(&F::div(&load(num), &load(den), CW));
        coeff[m] = st(&F::mul(&load(coeff[m - 1]), &load(ratio), CW));
    }
    // TOMS 708 bup's index of the largest term; the last term always stays a forward one.
    let last = terms - 1;
    let mut top = last - 1;
    if b > 1.0 && y > 1.0e-4 {
        let r = (b - 1.0) * x / y - a;
        if r < 1.0 {
            top = 0;
        } else if r < last as f64 {
            top = (r as usize).min(last - 1);
        }
    }
    let lx = load(x);
    let mut sum = coeff[top];
    for m in (0..top).rev() {
        let product = st(&F::mul(&lx, &load(sum), CW));
        sum = st(&F::add(&load(coeff[m]), &load(product), CW));
    }
    let log_x = log_with::<F>(x, &ext_ln2());
    for (m, &c) in coeff.iter().enumerate().skip(top + 1) {
        let exponent = st(&F::mul(&load(m as f64), &load(log_x), CW));
        let power = exp_with::<F>(exponent, CW);
        let term = st(&F::mul(&load(c), &load(power), CW));
        sum = st(&F::add(&load(sum), &load(term), CW));
    }
    sum
}

/// The prefactor `r = exp(-z) z^b / Gamma(b)` of the asymptotic arm (TOMS 708 `bgrat`) for
/// `b < 1`, as Excel forms it: `exp(b * ln z - z - GAMMALN(b))`, the logarithm and the log-gamma
/// stored binary64, the exponent and `exp` extended, the result stored.
///
/// Measured on Excel 16.0.20625.20142 (dc-zcdae, lane fbl4): at `b` near 1e4 DBL_MIN the edge in
/// `b` where the arm's corrections reach DBL_MIN stays put over 24 adjacent `x` and steps by 512
/// units of 2^-1074, a relative grid of 2^-43: the spacing of doubles near ln(DBL_MIN) = -708. All
/// 455 bisected edges sit on a rounding boundary of the stored `LN(b)`, which is GAMMALN(b) there.
/// The public gamma density (`z` times which the prefactor was taken to be) has no such grid.
pub(crate) fn excel_beta_bgrat_prefactor(b: f64, z: f64, ln_gamma_b: f64) -> f64 {
    beta_bgrat_prefactor::<Native>(b, z, ln_gamma_b)
}

fn beta_bgrat_prefactor<F: Fpu>(b: f64, z: f64, ln_gamma_b: f64) -> f64 {
    let ln_z = log_with::<F>(z, &ext_ln2());
    let power = F::mul(&load(b), &load(ln_z), CW);
    let exponent = F::sub(&F::sub(&power, &load(z), CW), &load(ln_gamma_b), CW);
    F::store(&exp_ext::<F>(&exponent), CW)
}

/// Excel's asymptotic expansion for the incomplete beta ratio `I_x(a, b)` when `a > b` and
/// `b <= 1` (TOMS 708 `bgrat`, dc-i2wk3). When `r * exp(g)` underflows to zero, keeps
/// `q * exp(g)` above `2^-970` and the recurrence seed `w` below `2^-970`. Otherwise, for
/// `b < 1`, Bol'shev's leading incomplete gamma tail `q = Q(b, z)` already equals
/// `q exp(g) (1 + sum_k d_k (b)_{2k} / (4 nu^2)^k)`: Excel scales the standalone `j_0 = 0`
/// correction `s_no`, stores it to binary64 (flushing subnormals below `DBL_MIN`), adds the
/// stored correction directly to `q`, stores the tail, and adds `w` (dc-7me49). The unit shape
/// drops its power term below `2^-970` and applies that cutoff to `w` alone.
#[allow(clippy::too_many_arguments)]
pub(crate) fn excel_beta_bgrat(
    a: f64,
    b: f64,
    bm1: f64,
    nu: f64,
    lnx: f64,
    z: f64,
    r: f64,
    q: f64,
    w: f64,
    eps: f64,
) -> (f64, i32) {
    beta_bgrat::<Native>(a, b, bm1, nu, lnx, z, r, q, w, eps)
}

#[allow(clippy::too_many_arguments)]
fn beta_bgrat<F: Fpu>(
    a: f64,
    b: f64,
    _bm1: f64,
    nu: f64,
    lnx: f64,
    z: f64,
    r: f64,
    q: f64,
    w: f64,
    eps: f64,
) -> (f64, i32) {
    // `DBL_MIN / f64::EPSILON = 2^-970`: below this, `eps * total` flushes to zero.
    const TWO_TO_MINUS_970: f64 = f64::from_bits(0x0350_0000_0000_0000);
    if b == 1.0 && q < TWO_TO_MINUS_970 {
        // Excel 16.0.20625.20142 (dc-7me49), adjacent BINOM.DIST rows at both
        // cutoffs. Here q = exp(-z) and the correction terms vanish. Excel
        // drops q and compares the recurrence seed itself with 2^-970.
        return (if w < TWO_TO_MINUS_970 { 0.0 } else { w }, 1);
    }
    let one = ext_one();
    let two = load(2.0);
    let quarter = load(0.25);
    let zero = load(0.0);
    let la = load(a);
    let lb = load(b);
    let lnu = load(nu);
    let llnx = load(lnx);
    let lz = load(z);
    let lr = load(r);
    let lq = load(q);
    let lw = load(w);

    let log_parts = |u: &Ext80| {
        let v = F::div(u, &F::add(&two, u, CW), CW);
        (v, atanh_series_tail::<F, false>(&v))
    };
    let h = F::div(&lb, &la, CW);
    let (v, tail) = log_parts(&h);
    let rl = F::sub(&F::mul(&h, &v, CW), &F::mul(&two, &tail, CW), CW);
    let lp1 = F::mul(&two, &F::add(&v, &tail, CW), CW);
    let b_minus_one = F::sub(&lb, &one, CW);
    let h2 = F::div(&b_minus_one, &F::mul(&two, &la, CW), CW);
    let (v2, tail2) = log_parts(&h2);
    let lp2 = F::mul(&two, &F::add(&v2, &tail2, CW), CW);

    let t1 = ext_chs(&F::mul(&la, &rl, CW), CW);
    let t2_g = F::mul(&F::sub(&lb, &load(0.5), CW), &lp1, CW);
    let t3 = F::mul(&lb, &lp2, CW);
    let t4 = F::sub(
        &stirling_series::<F, false>(&F::add(&la, &lb, CW)),
        &stirling_series::<F, false>(&la),
        CW,
    );
    let g = F::add(&F::sub(&F::add(&t1, &t2_g, CW), &t3, CW), &t4, CW);

    let eg = exp_ext::<F>(&g);
    let u = F::mul(&lr, &eg, CW);
    if F::store(&u, CW) == 0.0 {
        let qe = F::store(&F::mul(&lq, &eg, CW), CW);
        let total = F::store(&F::add(&lw, &load(qe), CW), CW);
        // Excel 16.0.20625 (dc-65vvn, lane fbl2; fc8, dc-j9k.676): a total below 2^-970 answers the seed
        // `w` for a shape other than 1 (BETA.DIST(0.95, 0.1, DBL_MIN) is w = 2.79888e-307, not
        // w + 9.4e-309; at x >= 0.99 the normal `q exp(g)` of 1.03 b to 11 b is not added either: 48
        // rows); the unit shape answers 0 (dc-iuwct.63, dc-j9k.44.1). A larger total is kept (the
        // 1e-31 of the cdf's cliff below x = 0.9465).
        return (below_two_to_minus_970(total, w, b), 1);
    }

    let v = F::div(&quarter, &F::mul(&lnu, &lnu, CW), CW);
    let t2 = F::mul(&F::mul(&quarter, &llnx, CW), &llnx, CW);
    let mut j = F::div(&lq, &lr, CW);
    let mut summ = j;
    // The standalone corrections starting from j_0 = 0 (dc-iuwct.63 / dc-iuwct.66 / dc-7me49).
    let mut j_no = zero;
    let mut s_no = zero;
    let mut t = one;
    let mut cn = one;
    let mut n2 = zero;
    let mut c = [zero; 31];
    let mut d = [zero; 31];
    let leps = load(eps);

    for k in 1..=30usize {
        let bp2n = F::add(&lb, &n2, CW);
        // `b + 2n + 1` is a stored double (lane fxd1, dc-ua443: 11,227 -> 11,242 of the 11,861 tie rows;
        // at n = 0 it is the stored `b + 1` of the power).
        let bp2n_p1 = load(F::store(&F::add(&bp2n, &one, CW), CW));
        let fac = F::mul(&bp2n, &bp2n_p1, CW);
        let rhs = F::mul(&F::add(&lz, &bp2n_p1, CW), &t, CW);
        j = F::mul(&F::add(&F::mul(&fac, &j, CW), &rhs, CW), &v, CW);
        j_no = F::mul(&F::add(&F::mul(&fac, &j_no, CW), &rhs, CW), &v, CW);
        n2 = F::add(&n2, &two, CW);
        t = F::mul(&t, &t2, CW);
        // Excel stages the series arrays `c[k]` and `d[k]` as binary64 doubles, forming
        // `(b - 1) * cn` as `st(st(b * cn) - cn)` with stored inner Cauchy sums (dc-ua443).
        let divisor = F::mul(&n2, &F::add(&n2, &one, CW), CW);
        cn = load(F::store(&F::div(&cn, &divisor, CW), CW));
        c[k] = cn;
        let mut s = zero;
        let lk = load(k as f64);
        if k != 1 {
            let mut coef = F::sub(&lb, &lk, CW);
            for i in 1..k {
                let prod = F::mul(&F::mul(&coef, &c[i], CW), &d[k - i], CW);
                s = load(F::store(&F::add(&s, &prod, CW), CW));
                coef = F::add(&coef, &lb, CW);
            }
        }
        let b_cn = load(F::store(&F::mul(&lb, &cn, CW), CW));
        let lead_dk = load(F::store(&F::sub(&b_cn, &cn, CW), CW));
        d[k] = load(F::store(&F::add(&lead_dk, &F::div(&s, &lk, CW), CW), CW));
        let dj = F::mul(&d[k], &j, CW);
        let dj_no = F::mul(&d[k], &j_no, CW);
        summ = F::add(&summ, &dj, CW);
        s_no = F::add(&s_no, &dj_no, CW);
        if (summ.0[9] & 0x80 != 0) || summ.0[..8].iter().all(|&byte| byte == 0) {
            return (w, 1);
        }
        // Excel 16.0.20625.20142: the sum stops on its standalone `j_0 = 0` corrections,
        // `|d_k j_no| <= eps * |s_no|`, without the leading `j` and without `w / u`
        // (Touchstone Probe 3, frozen SHA-256 163902752a504020, dc-7me49).
        let abs_dj = ext_abs(&dj_no, CW);
        let bound = F::mul(&leps, &ext_abs(&s_no, CW), CW);
        let gap = F::sub(&bound, &abs_dj, CW);
        if (gap.0[9] & 0x80 == 0) || gap.0[..8].iter().all(|&byte| byte == 0) {
            break;
        }
    }

    if b == 1.0 {
        let prod = F::store(&F::mul(&u, &summ, CW), CW);
        let total = F::store(&F::add(&lw, &load(prod), CW), CW);
        if total >= TWO_TO_MINUS_970 {
            return (total, 0);
        }
        return (below_two_to_minus_970(total, w, b), 1);
    }

    let correction = beta_bgrat_scaled_correction::<F>(a, b, nu, lnx, z, &s_no);
    let corr_stored = F::store(&correction, CW);
    let flushed = corr_stored.abs() < f64::MIN_POSITIVE;
    let prod = F::store(&F::add(&lq, &load(corr_stored), CW), CW);
    let total = F::store(&F::add(&lw, &load(prod), CW), CW);
    if total < TWO_TO_MINUS_970 && flushed {
        return (below_two_to_minus_970(total, w, b), 1);
    }

    let tail = if flushed {
        lq
    } else {
        F::add(&lq, &load(corr_stored), CW)
    };
    // Adding w to the extended tail moves answers in the seeded arm (dc-7me49).
    let stored_tail = F::store(&tail, CW);
    (F::store(&F::add(&lw, &load(stored_tail), CW), CW), 0)
}

/// Scale the correction with `exp(-z - LN(nu) - ln B(a, b)) * (-ln x)^(b + 1)` and
/// `s_no * nu^2 / z`. The binary64 stores in the prefactor give the repeated crossings of
/// `DBL_MIN` over adjacent `b` on Excel 16.0.20625.20142 (dc-ua443).
///
/// The normalization `exp(-z - LN(nu) - ln B)` is Excel's compensated exponential
/// ([`excel_exp_compensated`]): the stored differences `-z - LN(nu)` and then `- ln B`, the EXP
/// of the last, times the stored EXP of what each store dropped, each product stored. It
/// multiplies the stored product of the power and the scaled sum. Read from Excel 16.0.20625
/// through Touchstone (lane fxd1, 2026-12-12): of 11,861 random direct-arm rows whose
/// `q + st(correction)` lies within 3.5 units of the correction from a rounding midpoint of the
/// tail (x 0.715 .. 0.985, a 16 .. 4000, b 0.02 .. 0.98), the extended `exp(-z) / exp(LN(nu) +
/// ln B)` matched 10,838 and the compensated form with the power in the register 11,142; the
/// other orders of the two subtractions 10,954 to 11,011, stored `1 + dropped` factors or no
/// stored products fewer. Storing `power * s_no * nu^2 / z` first (the same single store in
/// every order of its five factors; no second store in the chain helps) and the series' stored
/// `b + 2n + 1` take the Python model of those rows from 11,117 to 11,242 (lane fxd1 run 8,
/// docs/research/bgrat-flush-residual-2026-12-06).
fn beta_bgrat_scaled_correction<F: Fpu>(a: f64, b: f64, nu: f64, lnx: f64, z: f64, s_no: &Ext80) -> Ext80 {
    let ln2 = ext_ln2();
    let lnu = load(nu);
    let power = F::store(&F::add(&load(b), &ext_one(), CW), CW);
    let ln_base = load(log_with::<F>(-lnx, &ln2));
    let log_power = F::store(&F::mul(&load(power), &ln_base, CW), CW);
    let ln_nu = log_with::<F>(nu, &ln2);
    let ln_beta = crate::ported::special_math_common::excel_ln_beta(a, b);
    // The power is a stored double (Excel's POWER of the same arguments).
    let numerator = exp_with::<F>(log_power, CW);
    let normalization = exp_compensated::<F>(-z, &[ln_nu, ln_beta]);
    let scaled_sum = F::div(&F::mul(&F::mul(s_no, &lnu, CW), &lnu, CW), &load(z), CW);
    // The power times the scaled sum is a stored double before the normalization multiplies it.
    let powered_sum = F::store(&F::mul(&load(numerator), &scaled_sum, CW), CW);
    F::mul(&load(normalization), &load(powered_sum), CW)
}

/// What `bgrat` answers once its correction has flushed: the total when it is at least 2^-970
/// (`DBL_MIN / f64::EPSILON`), else the seed `w` for a second shape other than 1 and 0 for the unit
/// shape or a subnormal seed.
fn below_two_to_minus_970(total: f64, w: f64, b: f64) -> f64 {
    const TWO_TO_MINUS_970: f64 = f64::from_bits(0x0350_0000_0000_0000);
    // The test is `total < 2^-970`, so a NaN total (a seed from an overflowed shift sum) stays
    // NaN and answers #NUM! (dc-j9k.821).
    if !(total < TWO_TO_MINUS_970) {
        total
    } else if b == 1.0 || w.is_subnormal() {
        0.0
    } else {
        w
    }
}
