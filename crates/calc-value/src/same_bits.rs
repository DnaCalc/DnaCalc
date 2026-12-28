//! Operations of `f64` whose answer Rust leaves to the machine or to the system, with one answer everywhere (dc-mnq7u).

/// `max`, `min` and `powi` with the same bits on every machine.
///
/// Of 0 and -0, `f64::max` and `f64::min` may give either: an x86-64 processor gives the first, an ARM one orders the
/// signs. `f64::powi` multiplies on Linux and macOS, but calls the C runtime's `pow` on Windows, which differs in the last
/// bits once a power is not exact.
pub trait SameBits {
    /// The larger number, the first of two that are equal, the other one of a NaN.
    fn larger(self, other: Self) -> Self;
    /// The smaller number, the first of two that are equal, the other one of a NaN.
    fn smaller(self, other: Self) -> Self;
    /// `self` to a whole power by repeated squaring, a negative one as the reciprocal.
    fn whole_power(self, exponent: i32) -> Self;
}

impl SameBits for f64 {
    #[inline]
    fn larger(self, other: f64) -> f64 {
        if other > self || self.is_nan() { other } else { self }
    }

    #[inline]
    fn smaller(self, other: f64) -> f64 {
        if other < self || self.is_nan() { other } else { self }
    }

    fn whole_power(self, exponent: i32) -> f64 {
        let mut left = exponent.unsigned_abs();
        let (mut square, mut power) = (self, 1.0);
        loop {
            if left & 1 == 1 {
                power *= square;
            }
            left /= 2;
            if left == 0 {
                return if exponent < 0 { 1.0 / power } else { power };
            }
            square *= square;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SameBits;

    #[test]
    fn dc_mnq7u__the_first_of_two_zeros_and_a_number_instead_of_a_nan() {
        for (a, b) in [(0.0, -0.0), (-0.0, 0.0)] {
            assert_eq!(f64::to_bits(a.larger(b)), f64::to_bits(a));
            assert_eq!(f64::to_bits(a.smaller(b)), f64::to_bits(a));
        }
        assert_eq!((1.0.larger(2.0), 1.0.smaller(2.0)), (2.0, 1.0));
        assert_eq!((f64::NAN.larger(2.0), 2.0.smaller(f64::NAN)), (2.0, 2.0));
    }

    /// The number nearest 1E-30 is one ULP (the gap to the next number) higher than the product.
    #[test]
    fn dc_mnq7u__a_whole_power_is_multiplied_on_every_system() {
        assert_eq!(10f64.whole_power(22), 1e22);
        assert_eq!([0, 1, 2, 3, -1].map(|n| 3f64.whole_power(n)), [1.0, 3.0, 9.0, 27.0, 1.0 / 3.0]);
        assert_eq!(10f64.whole_power(-30).to_bits(), 1e-30f64.to_bits() - 1);
        assert_eq!(10f64.whole_power(-23).to_bits(), 1e-23f64.to_bits() + 1);
        assert!(10f64.whole_power(-400) == 0.0 && 10f64.whole_power(i32::MIN) == 0.0);
    }
}
