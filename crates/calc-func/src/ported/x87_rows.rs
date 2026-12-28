//! Whole rows of the x87's double-rounded arithmetic at a time, for the matrix functions.
//!
//! `RN53(RN64(x))` differs from `RN53(x)` only where the 64-bit result is the middle between two binary64
//! numbers and `x` is not. So a row is calculated in plain binary64, which the processor does for several
//! numbers at once, together with the exact error of each result; where an error is that near to half a
//! unit in the last place, or a number is out of the range in which the errors are exact, those few
//! numbers are calculated again one by one as [`super::excel_numeric`] does.

use super::excel_numeric::{excel_x87_add, excel_x87_sub};
use super::real_policy::excel_stored_mul;

/// How many numbers are looked at together.
const CHUNK: usize = 8;

/// `target[i] - factor * row[i]`, each product and each difference stored; `None` when one is not finite.
pub(crate) fn subtract_multiple(target: &mut [f64], factor: f64, row: &[f64]) -> Option<()> {
    add_multiple(target, -factor, row, |held, number| excel_x87_sub(held, excel_finite(excel_stored_mul(factor, number))))
}

/// `target[i] + factor * row[i]`, each product and each sum stored; `None` when one is not finite.
pub(crate) fn add_multiple_of(target: &mut [f64], factor: f64, row: &[f64]) -> Option<()> {
    add_multiple(target, factor, row, |held, number| excel_x87_add(held, excel_finite(excel_stored_mul(factor, number))))
}

/// A product that is not finite makes what it goes into no number either.
fn excel_finite(product: f64) -> f64 {
    if product.is_finite() { product } else { f64::NAN }
}

fn add_multiple(target: &mut [f64], factor: f64, row: &[f64], one: impl Fn(f64, f64) -> f64 + Copy) -> Option<()> {
    assert_eq!(target.len(), row.len(), "two rows of one matrix");
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma") {
        // SAFETY: the processor has what the function is compiled for.
        return unsafe { add_multiple_wide(target, factor, row, one) };
    }
    add_multiple_by::<false>(target, factor, row, one)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn add_multiple_wide(target: &mut [f64], factor: f64, row: &[f64], one: impl Fn(f64, f64) -> f64 + Copy) -> Option<()> {
    add_multiple_by::<true>(target, factor, row, one)
}

#[inline(always)]
fn add_multiple_by<const FUSED: bool>(
    target: &mut [f64],
    factor: f64,
    row: &[f64],
    mut one: impl FnMut(f64, f64) -> f64,
) -> Option<()> {
    let (mut held, mut numbers) = (target.chunks_exact_mut(CHUNK), row.chunks_exact(CHUNK));
    for (held, numbers) in held.by_ref().zip(numbers.by_ref()) {
        let mut sums = [0.0; CHUNK];
        let mut sure = true;
        for at in 0..CHUNK {
            let product = factor * numbers[at];
            let error = if FUSED { factor.mul_add(numbers[at], -product) } else { product_error(factor, numbers[at], product) };
            // Below this the error of a product may itself be rounded; a product with 0 is exact.
            let zero = (factor == 0.0) | (numbers[at] == 0.0);
            sure &= rounds_once(product, error) & ((product.abs() > LEAST) | zero);
            let sum = held[at] + product;
            let taken = sum - held[at];
            let error = (held[at] - (sum - taken)) + (product - taken);
            sure &= rounds_once(sum, error);
            sums[at] = sum;
        }
        if sure {
            held.copy_from_slice(&sums);
        } else {
            for (held, number) in held.iter_mut().zip(numbers) {
                *held = one(*held, *number);
                if !held.is_finite() {
                    return None;
                }
            }
        }
    }
    for (held, number) in held.into_remainder().iter_mut().zip(numbers.remainder()) {
        *held = one(*held, *number);
        if !held.is_finite() {
            return None;
        }
    }
    Some(())
}

/// 2^-900 and 2^900: between them the error of a product is a binary64 number.
const LEAST: f64 = f64::from_bits(123 << 52);
const MOST: f64 = f64::from_bits(1923 << 52);

/// Whether `result`, whose exact value is `result + error`, is what rounding to 64 bits first gives too. `false`
/// also for some results that are, and for one that is no number or very large.
#[inline(always)]
fn rounds_once(result: f64, error: f64) -> bool {
    /// Just under half a unit in the last place of a number from 1 to 2: 2^-53 * (1 - 2^-10).
    const NEAR_HALF: f64 = f64::from_bits(((1023 - 54) << 52) | (0x3ff << 43));
    let power = f64::from_bits(result.to_bits() & (0x7ff << 52));
    let error = error.abs();
    // Under a power of two the numbers are twice as close.
    (result.abs() < MOST) & (error <= power * NEAR_HALF) & ((result.abs() != power) | (error <= power * (NEAR_HALF * 0.5)))
}

/// The exact `a * b - product` without a fused operation (Dekker).
#[inline(always)]
fn product_error(a: f64, b: f64, product: f64) -> f64 {
    let split = |x: f64| {
        let wide = x * 134_217_729.0;
        let high = wide - (wide - x);
        (high, x - high)
    };
    let ((a1, a2), (b1, b2)) = (split(a), split(b));
    ((a1 * b1 - product) + a1 * b2 + a2 * b1) + a2 * b2
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number of every row is the one the x87 gives alone, near the middles between two numbers, at the
    /// ends of the range and with zeros too.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_row_holds_what_the_x87_gives_for_each_number() {
        let mut seed = 11u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            seed ^ (seed >> 29)
        };
        let mut number = |kind: u64| {
            let (bits, small) = (next(), next());
            let sign = bits & (1 << 63);
            let mantissa = bits & ((1 << 52) - 1);
            let exponent = match kind % 5 {
                0 => 1023 + small % 3,
                1 => 1023 - small % 60,
                2 => [0, 1, 60, 122, 123, 1922, 1923, 2045][(small % 8) as usize],
                3 => return [0.0, -0.0, 1.0, -1.0, 0.5, 3.0, 1024.0, -2.0][(small % 8) as usize],
                // Few bits: many exact ties and results beside them.
                _ => return f64::from_bits(sign | (1023 - small % 56) << 52 | (mantissa & (0x1f << 47)) | (small >> 40 & 3)),
            };
            f64::from_bits(sign | exponent << 52 | mantissa)
        };
        let mut again = 0;
        for round in 0..60_000u64 {
            let factor = number(round);
            let row: Vec<f64> = (0..19).map(|at| number(if round % 7 == 0 { at } else { round })).collect();
            let held: Vec<f64> = (0..19).map(|at| number(if round % 11 == 0 { at } else { round / 5 })).collect();
            for subtract in [false, true] {
                let expected: Option<Vec<u64>> = held.iter().zip(&row).map(|(held, number)| {
                    let product = excel_stored_mul(factor, *number);
                    let sum = if subtract { excel_x87_sub(*held, product) } else { excel_x87_add(*held, product) };
                    (product.is_finite() && sum.is_finite()).then(|| sum.to_bits())
                }).collect();
                let bits = |row: Vec<f64>| row.into_iter().map(f64::to_bits).collect::<Vec<_>>();
                let mut found = held.clone();
                let done = if subtract { subtract_multiple(&mut found, factor, &row) } else { add_multiple_of(&mut found, factor, &row) };
                assert_eq!(done.map(|()| bits(found)), expected, "{factor:e} {row:?} {held:?}");
                // The route of a processor without fused operations.
                let mut found = held.clone();
                let signed = if subtract { -factor } else { factor };
                let done = add_multiple_by::<false>(&mut found, signed, &row, |held, number| {
                    again += 1;
                    let product = excel_finite(excel_stored_mul(factor, number));
                    if subtract { excel_x87_sub(held, product) } else { excel_x87_add(held, product) }
                });
                assert_eq!(done.map(|()| bits(found)), expected, "{factor:e} {row:?} {held:?}");
            }
        }
        assert!(again < 60_000 * 2 * 19, "most numbers take the short route: {again}");
    }
}
