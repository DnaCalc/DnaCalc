//! Portable binary64 operations shared with the steered fuzzer.

/// Exact binary power `2.0^exp` constructed directly from IEEE-754 bits (no platform libm).
#[inline]
pub fn pow2_f64(exp: i32) -> f64 {
    if exp > 1023 {
        f64::INFINITY
    } else if exp < -1074 {
        0.0
    } else if exp >= -1022 {
        f64::from_bits(((exp + 1023) as u64) << 52)
    } else {
        f64::from_bits(1u64 << (exp + 1074) as u32)
    }
}

/// Deterministic binary exponentiation `base^exp` using only IEEE-754 multiplication.
#[inline]
pub fn pow_u64(mut base: f64, mut exp: u64) -> f64 {
    let mut acc = 1.0_f64;
    while exp > 0 {
        if (exp & 1) != 0 {
            acc *= base;
        }
        exp >>= 1;
        if exp > 0 {
            base *= base;
        }
    }
    acc
}

/// Total order-preserving bijection from finite IEEE-754 `f64` to `u64`.
/// `-f64::MAX < ... < -0.0 < +0.0 < ... < +f64::MAX`.
#[inline]
pub fn f64_to_ordered(value: f64) -> u64 {
    let bits = value.to_bits();
    if (bits >> 63) != 0 {
        !bits
    } else {
        bits ^ (1u64 << 63)
    }
}

/// Inverse of [`f64_to_ordered`].
#[inline]
pub fn ordered_to_f64(ordered: u64) -> f64 {
    let bits = if (ordered >> 63) != 0 {
        ordered ^ (1u64 << 63)
    } else {
        !ordered
    };
    f64::from_bits(bits)
}

/// Ordered coordinate of `+f64::MIN_POSITIVE` and `-f64::MIN_POSITIVE`.
pub fn min_pos_ordered() -> u64 {
    f64_to_ordered(f64::MIN_POSITIVE)
}
pub fn min_neg_ordered() -> u64 {
    f64_to_ordered(-f64::MIN_POSITIVE)
}
pub fn max_pos_ordered() -> u64 {
    f64_to_ordered(f64::MAX)
}
pub fn max_neg_ordered() -> u64 {
    f64_to_ordered(-f64::MAX)
}

/// Whether `value` survives Excel's `Value2` cell write without modification
/// (finite, non-subnormal, not `-0.0`).
#[inline]
pub fn is_value2_exact(value: f64) -> bool {
    value.is_finite() && !value.is_subnormal() && !(value == 0.0 && value.is_sign_negative())
}

/// Compress finite IEEE-754 doubles into a Value2-safe integer order where the subnormal gap
/// `(-MIN_POSITIVE, +MIN_POSITIVE)` collapses to a single point `0` (`0.0`).
#[inline]
pub fn f64_to_compact(v: f64) -> i128 {
    let pos_min = min_pos_ordered();
    let neg_min = min_neg_ordered();
    if v == 0.0 || v.is_subnormal() {
        0
    } else if v > 0.0 {
        (f64_to_ordered(v) - pos_min) as i128 + 1
    } else {
        -((neg_min - f64_to_ordered(v)) as i128 + 1)
    }
}

/// Inverse of [`f64_to_compact`], returning `None` outside `[-f64::MAX, +f64::MAX]`.
#[inline]
pub fn compact_to_f64(c: i128) -> Option<f64> {
    let pos_min = min_pos_ordered();
    let neg_min = min_neg_ordered();
    if c == 0 {
        Some(0.0)
    } else if c > 0 {
        let ord = pos_min.checked_add(u64::try_from(c - 1).ok()?)?;
        (ord <= max_pos_ordered()).then(|| ordered_to_f64(ord))
    } else {
        let dist = u64::try_from(-(c + 1)).ok()?;
        let ord = neg_min.checked_sub(dist)?;
        (ord >= max_neg_ordered()).then(|| ordered_to_f64(ord))
    }
}

/// Step a finite double by `delta` ULPs in IEEE-754 total order.
/// When `value2_safe` is true, skips subnormals and `-0.0` (so `±MIN_POSITIVE` steps to `0.0`
/// and `0.0` steps to `±MIN_POSITIVE`), ensuring Excel `Value2` round-trips identically.
pub fn step_ulps(value: f64, delta: i64, value2_safe: bool) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    if delta == 0 {
        return Some(if value2_safe && value == 0.0 {
            0.0
        } else {
            value
        });
    }
    if !value2_safe {
        let ord = f64_to_ordered(value) as i128 + delta as i128;
        if ord < max_neg_ordered() as i128 || ord > max_pos_ordered() as i128 {
            return None;
        }
        let out = ordered_to_f64(ord as u64);
        return out.is_finite().then_some(out);
    }
    compact_to_f64(f64_to_compact(value) + delta as i128)
}
