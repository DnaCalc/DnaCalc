//! BESSELI, BESSELJ, BESSELK and BESSELY: a clean-room implementation (dc-96l.3), written without
//! reading the code it replaces, from published mathematics and from measurements of Excel.
//!
//! # Sources
//!
//! - Abramowitz and Stegun, *Handbook of Mathematical Functions* (1964), 9.8.1 to 9.8.8: the
//!   polynomial approximations of I0, I1, K0 and K1 used here, with their published coefficients.
//! - J0, J1, Y0 and Y1 call the licensed fixed helpers in `bessel_rational`.
//!   High J uses the R27 literal-transcription hypotheses with worksheet
//!   SIN/COS. High J/Y asymptotic seeds store each operation from PC64, with
//!   high J0 multiplying `(z * sin) * corr` and high J1, Y0, and Y1 multiplying
//!   `(trig * corr) * z`.
//! - The three-term recurrence `C(n+1) = (2n/x) C(n) - C(n-1)` (A&S 9.1.27, 9.6.26), run forward
//!   for Y and K and for J above its order. Excel stores the division, both
//!   multiplications and the last addition or subtraction. J below its order
//!   calls the separately licensed adaptive backward program in `bessel_rational`.
//! - I0 and I of order at least two use the fixed published ITK GaussianOperator
//!   helpers in `bessel_rational` (Apache-2.0, commit
//!   311b7060ef39e371f3cd209ec135284ff5fde735), with the existing stored PC64
//!   operations and worksheet EXP. The fixed start, rescale and normalization
//!   reproduce all 1,431 recorded I outcomes at the R22 discovery checkpoint.
//!
//! # What was measured in Excel (16.0, 64-bit, 2026-10-30)
//!
//! - The order is truncated; a negative order, or one above 10,000,000 after truncation, is #NUM!.
//! - Basic operations on [`D`] flush subnormal operands and results (BESSELK(700,2) equals
//!   BESSELK(700,0); BESSELK(706,0) is 0). J, Y and I distinguish a computed subnormal argument
//!   from zero before these operations (Excel 16.0.20625.20206, dc-0nrwp; I: sweep280).
//! - A result that is not finite is #NUM!.
//! - K's existing A&S seed and forward program, with each basic operation
//!   stored from PC64, reproduces all 1,236 recorded K bank outcomes at R23.
//!   Its SQRT, EXP, LOG, coefficients and flushing rules are unchanged.
//! - R16 Value2 readings (Excel build 20527) bracket I's admission boundary at
//!   adjacent binary64 magnitudes: 709.7 is numeric and its successor is #NUM!,
//!   at orders 0, 1, 2, 3, 10 and 100. Negative arguments agree at orders 0..2.
//! - R19's eleven independently re-read J/Y boundaries agree with rejecting
//!   inputs whose stored published phase is above 2^27-1. The phase constants
//!   are 0.785398164 and 2.356194491; forward orders require both seeds. This is an input
//!   admission rule, not an identification of the remaining numeric bodies.
//!
//! The J/Y bodies are published methods with Excel's own departures from the published tables
//! (see `bessel_rational`), each confirmed on fresh inputs: sweep280 dist r9 BESSEL9 (97 fresh J and
//! Y questions at orders 0 to 330, x from 2^-1074 to 200) and EDGE9 (59) all agree.
//!

use crate::ported::excel_numeric::{
    excel_exp, excel_log, excel_sqrt_staged, excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub,
};
use crate::value::WorksheetErrorCode;
use core::ops::{Add, Div, Mul, Neg, Sub};

/// A binary64 that computes as Excel does here: subnormal operands and results are zero.
/// `D<true>` stores each basic operation from PC64.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
struct D<const STORED_PC64: bool = false>(f64);

impl<const STORED_PC64: bool> D<STORED_PC64> {
    fn new(v: f64) -> Self {
        if v.is_subnormal() {
            D(0.0f64.copysign(v))
        } else {
            D(v)
        }
    }
    fn abs(self) -> Self {
        D(self.0.abs())
    }
}

macro_rules! flushing_op {
    ($tr:ident, $f:ident, $op:tt, $staged:ident) => {
        impl<const STORED_PC64: bool> $tr for D<STORED_PC64> {
            type Output = Self;
            fn $f(self, rhs: Self) -> Self {
                let left = Self::new(self.0).0;
                let right = Self::new(rhs.0).0;
                Self::new(if STORED_PC64 { $staged(left, right) } else { left $op right })
            }
        }
    };
}
flushing_op!(Add, add, +, excel_x87_add);
flushing_op!(Sub, sub, -, excel_x87_sub);
flushing_op!(Mul, mul, *, excel_x87_mul);
flushing_op!(Div, div, /, excel_x87_div);

impl<const STORED_PC64: bool> Neg for D<STORED_PC64> {
    type Output = Self;
    fn neg(self) -> Self {
        D(-self.0)
    }
}

fn ln<const S: bool>(x: D<S>) -> D<S> {
    D::new(excel_log(x.0))
}
/// `c[0] + y (c[1] + y (c[2] + ...))`.
fn horner<const S: bool>(c: &[f64], y: D<S>) -> D<S> {
    let mut r = D(c[c.len() - 1]);
    for &k in c[..c.len() - 1].iter().rev() {
        r = D(k) + y * r;
    }
    r
}

/// The largest order (after truncation).
const MAX_ORDER: f64 = 10_000_000.0;
type R = Result<D, WorksheetErrorCode>;

// --- I0, I1, K0, K1: A&S 9.8.1 to 9.8.8 -------------------------------------------------------

const I0_SMALL: [f64; 7] = [
    1.0, 3.5156229, 3.0899424, 1.2067492, 0.2659732, 0.0360768, 0.0045813,
];
const I0_LARGE: [f64; 9] = [
    0.39894228,
    0.01328592,
    0.00225319,
    -0.00157565,
    0.00916281,
    -0.02057706,
    0.02635537,
    -0.01647633,
    0.00392377,
];
const I1_SMALL: [f64; 7] = [
    0.5, 0.87890594, 0.51498869, 0.15084934, 0.02658733, 0.00301532, 0.00032411,
];
const I1_LARGE: [f64; 9] = [
    0.39894228,
    -0.03988024,
    -0.00362018,
    0.00163801,
    -0.01031555,
    0.02282967,
    -0.02895312,
    0.01787654,
    -0.00420059,
];
const K0_SMALL: [f64; 7] = [
    -0.57721566,
    0.42278420,
    0.23069756,
    0.03488590,
    0.00262698,
    0.00010750,
    0.00000740,
];
const K0_LARGE: [f64; 7] = [
    1.25331414,
    -0.07832358,
    0.02189568,
    -0.01062446,
    0.00587872,
    -0.00251540,
    0.00053208,
];
const K1_SMALL: [f64; 7] = [
    1.0,
    0.15443144,
    -0.67278579,
    -0.18156897,
    -0.01919402,
    -0.00110404,
    -0.00004686,
];
const K1_LARGE: [f64; 7] = [
    1.25331414,
    0.23498619,
    -0.03655620,
    0.01504268,
    -0.00780353,
    0.00325614,
    -0.00068245,
];


// Both polynomials and the small-argument product store each operation from PC64.
fn i1(x: D<true>) -> D<true> {
    let ax = x.abs();
    if ax.0 < 3.75 {
        let t = x / D(3.75);
        x * horner(&I1_SMALL, t * t)
    } else {
        // Like the order-zero seed, store the root, scale and product from x87 extended precision.
        let scale = excel_x87_div(excel_exp(ax.0), excel_sqrt_staged(ax.0));
        let polynomial = horner(&I1_LARGE, D(3.75) / ax);
        let r = D::new(excel_x87_mul(scale, polynomial.0));
        if x.0 < 0.0 { -r } else { r }
    }
}

// Store the scale before the polynomial can bring a subnormal quotient back into
// range. Once both seeds vanish, every subsequent order is zero too.
fn k_scale(x: D<true>) -> D<true> {
    D(excel_exp(-x.0)) / D(excel_sqrt_staged(x.0))
}

fn k0(x: D<true>) -> D<true> {
    if x.0 <= 2.0 {
        let h = x / D(2.0);
        // I0 as BESSELI's order 0 forms it (a square below the normal range changes nothing there).
        let i0 = D::new(super::bessel_rational::i0(x.0, &I0_SMALL, &I0_LARGE));
        -(ln(h) * i0) + horner(&K0_SMALL, x * x / D(4.0))
    } else {
        k_scale(x) * horner(&K0_LARGE, D(2.0) / x)
    }
}

fn k1(x: D<true>) -> D<true> {
    if x.0 <= 2.0 {
        let h = x / D(2.0);
        ln(h) * i1(x) + D(1.0) / x * horner(&K1_SMALL, x * x / D(4.0))
    } else {
        k_scale(x) * horner(&K1_LARGE, D(2.0) / x)
    }
}

// --- J0, J1, Y0, Y1 ---------------------------------------------------------------------------

fn admit_phase(x: D, phase: f64) -> Result<(), WorksheetErrorCode> {
    // R16/R19 Value2 observations, including adjacent input pairs at eleven
    // function/order/sign combinations. The phase argument |x| - phase, the x87 difference stored
    // as the asymptotic seeds form it, above 2^27 - 1 is #NUM!. Higher forward orders inherit the
    // J0/Y0 bound.
    if excel_x87_sub(x.0.abs(), phase) > ((1_u32 << 27) - 1) as f64 {
        Err(WorksheetErrorCode::Num)
    } else {
        Ok(())
    }
}

// Public-library numeric bodies, with the independently measured admission rule.
fn j0(x: D) -> R {
    admit_phase(x, 0.785398164)?;
    if x.0.abs() < 8.0 {
        let value = super::bessel_rational::j0(x.0);
        return if value.is_finite() {
            Ok(D::new(value))
        } else {
            Err(WorksheetErrorCode::Num)
        };
    }
    let value = super::bessel_rational::j0_large(x.0);
    if value.is_finite() {
        Ok(D::new(value))
    } else {
        Err(WorksheetErrorCode::Num)
    }
}
fn j1(x: D) -> R {
    admit_phase(x, 2.356194491)?;
    if x.0.abs() < 8.0 {
        let value = super::bessel_rational::j1(x.0);
        return if value.is_finite() {
            Ok(D::new(value))
        } else {
            Err(WorksheetErrorCode::Num)
        };
    }
    let value = super::bessel_rational::j1_large(x.0);
    if value.is_finite() {
        Ok(D::new(value))
    } else {
        Err(WorksheetErrorCode::Num)
    }
}
fn y0(x: D) -> R {
    admit_phase(x, 0.785398164)?;
    // The caller admits only x > 0: below 8 the low seed, from 8 the asymptotic one.
    let value = if x.0 >= 8.0 {
        super::bessel_rational::y0_large(x.0)
    } else {
        super::bessel_rational::y0(x.0)
    };
    if value.is_finite() {
        Ok(D::new(value))
    } else {
        Err(WorksheetErrorCode::Num)
    }
}
fn y1(x: D) -> R {
    admit_phase(x, 2.356194491)?;
    let value = if x.0 >= 8.0 {
        super::bessel_rational::y1_large(x.0)
    } else {
        super::bessel_rational::y1(x.0)
    };
    if value.is_finite() {
        Ok(D::new(value))
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

// --- orders two and up --------------------------------------------------------------------------

/// The order as Excel reads it: truncated; #NUM! when negative or above [`MAX_ORDER`].
fn order(n: f64) -> Result<u32, WorksheetErrorCode> {
    if !(n >= 0.0) {
        return Err(WorksheetErrorCode::Num);
    }
    let n = n.trunc();
    if n > MAX_ORDER {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(n as u32)
}

/// The forward recurrence from orders 0 and 1 up to `n`: `next = j (2/x) c - previous` for J and
/// Y, `next = previous + j (2/x) c` for K.
fn forward<const S: bool>(x: D<S>, n: u32, c0: D<S>, c1: D<S>, plus: bool) -> D<S> {
    let tox = D(2.0) / x;
    let (mut before, mut c) = (c0, c1);
    for j in 1..n {
        let step = D(j as f64) * tox * c;
        let next = if plus { before + step } else { step - before };
        before = c;
        c = next;
        // Once an order is not finite every later one is not either: the answer is #NUM!.
        if !c.0.is_finite() {
            break;
        }
    }
    c
}

fn forward_jy(x: D, n: u32, c0: D, c1: D) -> D {
    D(forward::<true>(D(x.0), n, D(c0.0), D(c1.0), false).0)
}

/// I_n(x) from the defining positive series (DLMF 10.25.2).
/// Sum relative to its leading term; logarithms combine the normalizer and sum
/// so an underflowed leading term does not erase a normal result.
#[cfg(test)]
fn i_series(x: D, n: u32) -> D {
    let half = x.abs().0 / 2.0;
    if half == 0.0 {
        return D(0.0);
    }
    let leading_log = (n as f64) * libm::log(half) - libm::lgamma(n as f64 + 1.0);
    let maximum_log = libm::log(f64::MAX);
    if leading_log > maximum_log {
        return D(f64::INFINITY);
    }
    let quarter_square = half * half;
    let (mut term, mut sum, mut log_scale) = (1.0, 1.0, 0.0);
    let mut k = 0u32;
    loop {
        k += 1;
        let ratio = quarter_square / ((k as f64) * (n as f64 + k as f64));
        // Rescale only at the binary64 representation limit, never at a bound
        // selected from Excel answers. Both terms carry the same scale.
        if ratio > 1.0 && term > f64::MAX / ratio {
            log_scale += libm::log(sum);
            term /= sum;
            sum = 1.0;
        }
        term *= ratio;
        if sum > f64::MAX - term {
            sum *= 0.5;
            term *= 0.5;
            log_scale += std::f64::consts::LN_2;
        }
        let next = sum + term;
        if !next.is_finite() {
            return D(next);
        }
        // Every term is positive: an overflowing partial result proves that
        // the complete sum overflows. Rescaling alone would keep iterating
        // long after the represented Bessel value has exceeded binary64.
        if leading_log + log_scale + libm::log(next) > maximum_log {
            return D(f64::INFINITY);
        }
        if next == sum {
            break;
        }
        sum = next;
    }
    D::new(libm::exp(leading_log + log_scale + libm::log(sum)))
}

fn odd_sign(x: D, n: u32, v: D) -> D {
    if x.0 < 0.0 && n % 2 == 1 { -v } else { v }
}

fn finish(v: R) -> Result<f64, WorksheetErrorCode> {
    let v = v?.0;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

/// `BESSELJ(x, n)`.
pub fn besselj_kernel(x: f64, n: f64) -> Result<f64, WorksheetErrorCode> {
    if !x.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let n = order(n)?;
    let x = D(x);
    finish(match n {
        0 => j0(x),
        1 => j1(x),
        _ if x.0 == 0.0 => Ok(D(0.0)),
        // For any nonzero subnormal, even the first backward step overflows:
        // its multiplier is at least 10 * (2 / |x|) for n >= 2.
        _ if x.0.is_subnormal() => Err(WorksheetErrorCode::Num),
        _ => {
            let ax = x.abs();
            let v = if ax.0 > n as f64 {
                forward_jy(ax, n, j0(ax)?, j1(ax)?)
            } else {
                D::new(super::bessel_rational::jn(n as i32, ax.0))
            };
            Ok(odd_sign(x, n, v))
        }
    })
}

/// `BESSELY(x, n)`.
pub fn bessely_kernel(x: f64, n: f64) -> Result<f64, WorksheetErrorCode> {
    if !x.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let n = order(n)?;
    let x = D(x);
    if !(x.0 > 0.0) {
        return Err(WorksheetErrorCode::Num);
    }
    finish(match n {
        // At a positive subnormal x the order-one functions are 0, J1 and I1 by their product with x
        // and Y1 too, even where 1/x would still fit; order 0 is a number (Y0 takes the logarithm of
        // x itself) and the higher orders #NUM!, the recurrence's 2/x overflowing (Excel 16.0.20625,
        // sweep280 dist r9 EDGE9, subnormals made by subtraction, which Excel keeps: BESSELY(x,1) is 0
        // at 2^-1074, 2^-1023, 2^-1022 - 2^-1074 and 2^-1022 - 2^-1062, BESSELY(x,0) -473.999.. at
        // 2^-1074, BESSELY(x,2) and BESSELY(x,3) #NUM!; BESSELJ(x,1) and BESSELI(x,1) 0).
        0 => y0(x),
        1 if x.0.is_subnormal() => Ok(D(0.0)),
        1 => y1(x),
        _ if x.0.is_subnormal() => Err(WorksheetErrorCode::Num),
        _ => Ok(forward_jy(x, n, y0(x)?, y1(x)?)),
    })
}

/// `BESSELI(x, n)`.
pub fn besseli_kernel(x: f64, n: f64) -> Result<f64, WorksheetErrorCode> {
    // Use one admission policy across orders, extending the adjacent-input
    // measurements at orders 0, 1, 2, 3, 10 and 100. Higher orders still need
    // Excel measurements; a representable series value alone cannot settle
    // their admission. EXP itself admits larger x.
    if !x.is_finite() || x.abs() > super::real_policy::ENGINEERING_EXP_LIMIT {
        return Err(WorksheetErrorCode::Num);
    }
    let n = order(n)?;
    // As in J and Y, a computed subnormal x is not zero to the higher orders: the recurrence's
    // 2 / |x| overflows, #NUM! (Excel 16.0.20625, sweep280 2026-12-17: BESSELI(2^-1023,2),
    // BESSELI(2^-1027,2) and BESSELI(-2^-1023,2) are #NUM!, as BESSELI(1E-154,2) is; orders 0
    // and 1 give 1 and 0).
    let x = D(x);
    finish(Ok(match n {
        0 => D::new(super::bessel_rational::i0(x.0, &I0_SMALL, &I0_LARGE)),
        1 => D(i1(D(x.0)).0),
        _ if x.0 == 0.0 => D(0.0),
        _ => {
            let ax = x.abs();
            let normalizer = super::bessel_rational::i0(ax.0, &I0_SMALL, &I0_LARGE);
            odd_sign(
                x,
                n,
                D::new(super::bessel_rational::in_(n, ax.0, normalizer)),
            )
        }
    }))
}

/// `BESSELK(x, n)`.
pub fn besselk_kernel(x: f64, n: f64) -> Result<f64, WorksheetErrorCode> {
    if !x.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let n = order(n)?;
    let x: D<true> = D::new(x);
    if !(x.0 > 0.0) {
        return Err(WorksheetErrorCode::Num);
    }
    let value = match n {
        0 => k0(x),
        1 => k1(x),
        _ => forward(x, n, k0(x), k1(x), true),
    };
    finish(Ok(D(value.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Excel 16.0 (64-bit) readings, as their bits.
    fn excel(bits: u64) -> f64 {
        f64::from_bits(bits)
    }

    // Mathematical references from the defining series at 100 and 200 decimal
    // digits (identical binary64 rounding), not Excel readings.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn besseli_series_mathematical_controls() {
        for (x, n, expected) in [
            (1.0, 2.0, 0.13574766976703828_f64),
            (20.0, 10.0, 3540200.2090195213),
            // The leading term alone underflows; the complete sum is normal.
            (709.7, 1570.0, 6.766516533174238e-301),
            // The relative sum needs representation rescaling twice.
            (7000.0, 10000.0, 9.241488714987718e284),
        ] {
            let got = i_series(D(x), n as u32).0;
            assert!(
                (got - expected).abs() <= expected.abs() * 2e-11,
                "I_{n}({x}): {got:e}, mathematical {expected:e}"
            );
        }
        assert_eq!(besseli_kernel(f64::NAN, 2.0), Err(WorksheetErrorCode::Num));
        // The positive partial sum already exceeds MAX at term 14. This must
        // terminate without iterating toward the enormous series mode.
        assert_eq!(besseli_kernel(1e12, 2.0), Err(WorksheetErrorCode::Num));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn spot_values_record_exact_controls_and_known_gaps() {
        assert_eq!(
            besselj_kernel(1.9, 2.0).unwrap().to_bits(),
            0x3fd51d81390f83eb,
            "recorded Excel excel(0x3fd51d81390f83eb)"
        );
        assert_eq!(besseli_kernel(1.5, 1.0), Ok(excel(0x3fef69cfb6bc3907)));
        assert_eq!(besselk_kernel(1.5, 1.0), Ok(excel(0x3fd1c0b8c63a3a82)));
        assert_eq!(
            bessely_kernel(100.0, 1.0).unwrap().to_bits(),
            0xbf94dc7ab5ff838f,
            "recorded Excel -0.020372311933786909"
        );
        assert_eq!(
            bessely_kernel(0.5, 0.0).unwrap().to_bits(),
            0xbfdc72feb3fe171f,
            "recorded Excel -0.44451873376270784"
        );
        assert_eq!(
            besselj_kernel(0.0, 0.0).unwrap().to_bits(),
            0x3ff0000000c292b1,
            "recorded Excel 1.00000000283141"
        );
        assert_eq!(
            besselj_kernel(-2.5, 1.0).unwrap().to_bits(),
            0xbfdfd063c8529f24,
            "recorded Excel -0.49709410250442176"
        );
        assert_eq!(besseli_kernel(-2.5, 1.0), Ok(-2.5167162420253608));
        assert_eq!(besselk_kernel(700.0, 2.0), besselk_kernel(700.0, 0.0));
        assert_eq!(besselk_kernel(706.0, 0.0), Ok(0.0));
    }

    /// dc-ztvv.26.135: an answer known early is the one the whole recurrence gives.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn besselj_ends_early_with_the_same_answer() {
        use crate::ported::bessel_rational::jn_walk;
        let magnitudes = [2.3e-308, 1e-300, 1e-20, 3e-8, 1e-6, 0.5, 3.75, 41.6, 99.0, 500.0, 1999.0];
        for order in [2, 3, 10, 57, 58, 170, 171, 400, 1001, 2000] {
            for x in magnitudes.into_iter().filter(|x| *x < f64::from(order)) {
                let (early, walked) = (jn_walk::<true>(order, x), jn_walk::<false>(order, x));
                assert!(early.to_bits() == walked.to_bits() || early.is_nan() && walked.is_nan(), "{order} {x}: {early} {walked}");
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();
        assert_eq!(besselj_kernel(3.75, 1e7), Ok(0.0));
        assert!(besselj_kernel(-2.3e-308, 1e7).is_err());
        #[cfg(not(target_arch = "wasm32"))]
        assert!(started.elapsed().as_secs() < 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn domain_controls_and_known_besselj_underflow_gap() {
        use WorksheetErrorCode::Num;
        assert_eq!(besselj_kernel(1.0, -1.0), Err(Num));
        assert_eq!(besselj_kernel(1.0, -0.5), Err(Num));
        assert_eq!(besselj_kernel(5.0, 10_000_001.0), Err(Num));
        assert_eq!(besselj_kernel(5.0, 10_000_000.5), Ok(0.0));
        assert_eq!(bessely_kernel(0.0, 1.0), Err(Num));
        assert_eq!(besselk_kernel(-1.0, 1.0), Err(Num));
        assert_eq!(
            besselj_kernel(134217728.0, 0.0),
            Err(Num),
            "original recorded Excel NUM"
        );
        assert_eq!(
            besselj_kernel(134217727.5, 0.0).unwrap().to_bits(),
            0xbf03e23978ae0497,
            "original Excel20527 reading r16-besselj-015 at the admitted phase boundary"
        );
        assert_eq!(besseli_kernel(709.78, 0.0), Err(Num));
        // Original Excel NUM reading; the published backward program agrees.
        assert_eq!(besselj_kernel(1e-300, 2.0), Err(Num));
    }

    // Touchstone Excel 16.0.20625.20174, dc-j9k.825.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn besseli_order_one_uses_staged_square_root() {
        for (x, expected) in [
            (0x400f_ffff_ffff_fffb, 0x4023_84d8_9dfa_ebcb),
            (0x400f_ffff_ffff_ffff, 0x4023_84d8_9dfa_ebd5),
            (0x4010_0000_0000_0007, 0x4023_84d8_9dfa_ebf5),
            (0x4010_0000_0000_000b, 0x4023_84d8_9dfa_ec07),
        ] {
            assert_eq!(
                besseli_kernel(f64::from_bits(x), 1.0).map(f64::to_bits),
                Ok(expected),
                "BESSELI({x:016x}, 1)"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn besseli_order_one_stores_the_large_argument_scale_and_product_from_x87() {
        for (x, expected) in [
            (0x4049_6ec7_25f2_2612, 0x4442_8a23_d5d9_0e00),
            (0x4049_6ec7_25f2_2920, 0x4442_8a23_d5d9_7e2a),
            (0x4049_6ec7_25f2_2bcb, 0x4442_8a23_d5d9_e023),
        ] {
            assert_eq!(
                besseli_kernel(f64::from_bits(x), 1.0).map(f64::to_bits),
                Ok(expected),
                "BESSELI({x:016x}, 1)"
            );
        }
    }

    /// Excel 16.0.20625 (fuzz dc-j9k.775, Touchstone readings of 3000 BESSELI(x, n), x in {10, 17, 18.5,
    /// 20, 30}, n 100 to 699): the order's recurrence answer is zero once its rescaled stored value is
    /// subnormal, though the true result is a normal number; neighbouring orders are unaffected.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn besseli_high_order_answer_underflow_is_zero() {
        for (x, n) in [(18.5, 286.0), (18.5, 288.0), (17.0, 280.0), (20.0, 294.0), (30.0, 327.0), (30.0, 334.0), (18.5, 286.998_999_999_999_97)] {
            assert_eq!(besseli_kernel(x, n), Ok(0.0), "{x} {n}");
        }
        for (x, n, bits) in [(18.5, 287.0, 0x009d_007f_2e7f_3bcd_u64), (18.5, 285.0, 0x013b_39fe_7eb8_c241), (17.0, 281.0, 0x0052_157e_f74b_c5ec), (10.0, 244.0, 0x0014_0652_9e0f_ddec)] {
            assert_eq!(besseli_kernel(x, n).map(f64::to_bits), Ok(bits), "{x} {n}");
        }
    }
}
