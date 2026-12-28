//! What Excel's x87 arithmetic stores, found in plain binary64 where that is sure.
//!
//! A chain of x87 steps ends with one rounding to binary64. The number it rounds differs from the exact
//! one by a few units of the 64th bit, whichever processor answers. So the exact number, calculated here
//! as a binary64 number and what is missing from it, gives the same binary64 number wherever it lies
//! farther than that from the middle between two of them: about 99 of 100 times. Each function answers
//! `None` for the others, for which the chain itself runs.

use super::tables::{EXP_INVLN2N, EXP_NEGLN2HIN, EXP_NEGLN2LON, EXP_SHIFT, EXP_TAB};
use super::{EXP_TABLE_BITS, N_EXP};

/// 2^-900 and 2^900: between them the error of a product is a binary64 number.
pub(crate) const LEAST: f64 = f64::from_bits(123 << 52);
pub(crate) const MOST: f64 = f64::from_bits(1923 << 52);

/// 2^-64: half a unit in the last place of a 64-bit number from 1 to 2.
const HALF_64: f64 = f64::from_bits((1023 - 64) << 52);

/// Whether `result`, whose exact value is `result + error`, is what rounding to 64 bits first gives too. `false`
/// also for some results that are, and for one that is no number or very large.
#[inline(always)]
pub(crate) fn rounds_once(result: f64, error: f64) -> bool {
    /// Just under half a unit in the last place of a number from 1 to 2: 2^-53 * (1 - 2^-10).
    const NEAR_HALF: f64 = f64::from_bits(((1023 - 54) << 52) | (0x3ff << 43));
    let power = power_of(result);
    let error = error.abs();
    // Under a power of two the numbers are twice as close. Exactly in the middle, as sums often are, 64 bits hold
    // the value itself, which then goes to the even number here too.
    (result.abs() < MOST)
        & (((error <= power * NEAR_HALF) & ((result.abs() != power) | (error <= power * (NEAR_HALF * 0.5)))) | (error == power * HALF))
}

/// 2^-53, half a unit in the last place of a number from 1 to 2.
const HALF: f64 = f64::EPSILON / 2.0;

/// Whether every number within `margin` of `result + error` rounds to `result`, a normal number.
fn rounds_within(result: f64, error: f64, margin: f64) -> bool {
    let power = power_of(result);
    let half = if result.abs() == power { power * (HALF * 0.5) } else { power * HALF };
    error.abs() + margin < half
}

/// The power of two at or below the magnitude of a normal number.
#[inline(always)]
fn power_of(number: f64) -> f64 {
    f64::from_bits(number.to_bits() & (0x7ff << 52))
}

/// The exact `a * b - product`, where [`LEAST`] and [`MOST`] hold for the product: with the processor's fused
/// operation, or without it (Dekker).
#[inline(always)]
pub(crate) fn product_error<const FUSED: bool>(a: f64, b: f64, product: f64) -> f64 {
    if FUSED {
        return a.mul_add(b, -product);
    }
    let split = |x: f64| {
        let wide = x * 134_217_729.0;
        let high = wide - (wide - x);
        (high, x - high)
    };
    let ((a1, a2), (b1, b2)) = (split(a), split(b));
    ((a1 * b1 - product) + a1 * b2 + a2 * b1) + a2 * b2
}

/// The exact `a + b - sum`.
#[inline(always)]
pub(crate) fn sum_error(a: f64, b: f64, sum: f64) -> f64 {
    let taken = sum - a;
    (a - (sum - taken)) + (b - taken)
}

/// A polynomial, its coefficients in ascending degree, with each product and each sum stored.
pub(super) fn polynomial(x: f64, coefficients: impl DoubleEndedIterator<Item = f64>) -> Option<f64> {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("fma") {
        // SAFETY: the processor has what the function is compiled for.
        return unsafe { polynomial_fused(x, coefficients) };
    }
    polynomial_by::<{ cfg!(target_arch = "aarch64") }>(x, coefficients)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "fma")]
unsafe fn polynomial_fused(x: f64, coefficients: impl DoubleEndedIterator<Item = f64>) -> Option<f64> {
    polynomial_by::<true>(x, coefficients)
}

#[inline(always)]
fn polynomial_by<const FUSED: bool>(x: f64, mut coefficients: impl DoubleEndedIterator<Item = f64>) -> Option<f64> {
    let mut value = coefficients.next_back()?;
    let mut sure = true;
    while let Some(coefficient) = coefficients.next_back() {
        let product = x * value;
        sure &= (product.abs() > LEAST) & rounds_once(product, product_error::<FUSED>(x, value, product));
        value = coefficient + product;
        sure &= rounds_once(value, sum_error(coefficient, product, value));
    }
    sure.then_some(value)
}

/// `e^x` as `(number, error, exponent)`: `(number + error) * 2^exponent`, the number from 0.99 to 2 and the sum within
/// 2^-68 of the exact one, relatively. For `|x|` below 700.
fn exp_parts(x: f64) -> (f64, f64, i64) {
    // x = k ln2 / 128 + high + low, exact but for the last bits of k times the constant's lower part.
    let shifted = EXP_INVLN2N * x + EXP_SHIFT;
    let bits = shifted.to_bits();
    let k = shifted - EXP_SHIFT;
    let (rest, lower) = (x + k * EXP_NEGLN2HIN, k * EXP_NEGLN2LON);
    let high = rest + lower;
    let low = sum_error(rest, lower, high);
    // e^(high + low) - 1 - high, below 2^-17, to 2^-70: the next term of the series is below 2^-71.
    let tail = low + high * high * (0.5 + high * (1.0 / 6.0 + high * (1.0 / 24.0 + high * (1.0 / 120.0 + high / 720.0))));
    // 2^(k / 128) = power (1 + correction).
    let at = (2 * (bits % N_EXP)) as usize;
    let exponent = (k as i64) >> EXP_TABLE_BITS;
    let (correction, power) = (f64::from_bits(EXP_TAB[at]), EXP_TAB[at + 1].wrapping_add((bits % N_EXP) << (52 - EXP_TABLE_BITS)));
    let power = f64::from_bits(power);
    let first = power * high;
    let sum = power + first;
    let below = (first - (sum - power)) + product_error::<false>(power, high, first) + power * (correction + (correction * high + tail));
    let number = sum + below;
    (number, below - (number - sum), exponent)
}

/// `2^exponent`, a normal number.
fn power(exponent: i64) -> f64 {
    f64::from_bits(((1023 + exponent) as u64) << 52)
}

/// Excel's `EXP`: `2^(x log2 e)`.
///
/// The product with the constant is off by up to `1.5 |x|` units of [`HALF_64`], `F2XM1` by less than a
/// unit in its last place on either processor, and the sum and the reciprocal round once each.
pub(super) fn exp(x: f64) -> Option<f64> {
    if x.abs() >= 690.0 || x.is_nan() {
        return None;
    }
    let (number, error, exponent) = exp_parts(x);
    rounds_within(number, error, (20.0 + 4.0 * x.abs()) * HALF_64).then(|| number * power(exponent))
}

/// Excel's `LN`: `near` is the logarithm to binary64 or almost, which `x e^-near - 1` puts right.
///
/// `FYL2X` is off by less than a unit in its last place on either processor, and its constant by half of one.
pub(super) fn ln(x: f64, near: impl Fn(f64) -> f64) -> Option<f64> {
    if !(LEAST..MOST).contains(&x) {
        return None;
    }
    let near = near(x);
    // Beside 1 the error of the exponential is no longer small against the logarithm.
    if near.abs() < 1.0 / 128.0 {
        return None;
    }
    let (number, error, exponent) = exp_parts(-near);
    let x = x * power(exponent);
    let product = x * number;
    let missing = (product - 1.0) + (product_error::<false>(x, number, product) + x * error);
    let result = near + missing;
    let error = missing - (result - near);
    rounds_within(result, error, 8.0 * HALF_64 * (1.0 / 16.0 + 2.0 * power_of(result))).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::super::*;

    fn numbers(count: usize) -> impl Iterator<Item = u64> {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        std::iter::repeat_with(move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        })
        .take(count)
    }

    /// A number from 1 to 2 times 2^`exponent`, of either sign, often with few bits.
    fn number(bits: u64, exponent: i64) -> f64 {
        let mantissa = if bits.is_multiple_of(5) { (bits >> 12) & (0x3ff << 42) } else { bits >> 12 };
        f64::from_bits((bits & (1 << 63)) | ((1023 + exponent) as u64) << 52 | mantissa)
    }

    /// The short way gives what each processor's chain does, for ordinary, tiny and large numbers, and takes
    /// nearly all of the ordinary ones.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn exp_and_ln_are_those_of_both_processors() {
        let (mut exps, mut logs) = (0, 0);
        const COUNT: usize = 60_000;
        for (at, bits) in numbers(COUNT).enumerate() {
            let x = number(bits, [-1, 0, 1, 2, 3, -3, -8, 5, 9, -60][at % 10]);
            if let Some(found) = super::exp(x) {
                exps += 1;
                let chains = [x87_chains::exp_of::<SoftAmd>(x), x87_chains::exp_of::<SoftIntel>(x), x87_chains::exp_of::<Soft>(x)];
                assert!(chains.iter().all(|chain| chain.to_bits() == found.to_bits()), "exp({x:e}): {found:e}, {chains:?}");
            }
            let x = number(bits, [-1, 0, 1, 2, 6, -3, -8, 100, 900, -901][at % 10]).abs();
            if let Some(found) = super::ln(x, log_portable) {
                logs += 1;
                let chains = [x87_chains::ln_of::<SoftAmd>(x), x87_chains::ln_of::<SoftIntel>(x), x87_chains::ln_of::<Soft>(x)];
                assert!(chains.iter().all(|chain| chain.to_bits() == found.to_bits()), "ln({x:e}): {found:e}, {chains:?}");
            }
        }
        assert!(exps > COUNT * 3 / 4 && logs > COUNT * 3 / 4, "{exps} exponentials, {logs} logarithms of {COUNT}");
        for x in [0.0, -0.0, 1.0, -1.0, 690.0, -745.2, 710.0, f64::MIN_POSITIVE, 5e-324, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(super::exp(x).is_none_or(|found| found.to_bits() == x87_chains::exp_of::<Soft>(x).to_bits()), "exp({x:e})");
            assert!(super::ln(x, log_portable).is_none_or(|found| found.to_bits() == x87_chains::ln_of::<Soft>(x).to_bits()), "ln({x:e})");
        }
        assert!(super::exp(f64::NAN).is_none() && super::ln(f64::NAN, log_portable).is_none());
    }

    /// Every step of a polynomial is stored as the x87 stores it, with fused operations and without.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_polynomial_is_the_one_of_stored_steps() {
        let bits: Vec<u64> = numbers(180_000).collect();
        let mut sure = 0;
        for (at, bits) in bits.chunks_exact(9).enumerate() {
            let wide = if at % 7 == 0 { 400 } else { 3 };
            let numbers: Vec<f64> = bits.iter().map(|bits| number(*bits, (bits >> 3) as i64 % wide - wide / 2)).collect();
            let (x, coefficients) = numbers.split_first().expect("nine numbers");
            let coefficients = coefficients.iter().copied();
            let chain = stored_steps::<Soft>(*x, coefficients.clone());
            for found in [super::polynomial(*x, coefficients.clone()), super::polynomial_by::<false>(*x, coefficients)] {
                sure += usize::from(found.is_some());
                assert!(found.is_none_or(|found| found.to_bits() == chain.to_bits()), "{numbers:?}: {found:?}, {chain:e}");
            }
        }
        assert!(sure > 30_000, "most polynomials take the short way: {sure}");
    }
}
