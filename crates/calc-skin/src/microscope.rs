//! The Number Microscope: what a number is beneath what Excel shows.
//!
//! Everything here is read off the stored double that arrived on the wire as
//! `RawValue::Number { bits }`. The "shown" text is the engine's own formatted
//! string; nothing here re-derives Excel's display.

use serde::{Deserialize, Serialize};

/// The famous cases, as (label, formula).
pub const FAMOUS_CASES: &[(&str, &str)] = &[
    ("0.1+0.2", "=0.1+0.2"),
    ("1-0.9-0.1", "=1-0.9-0.1"),
    ("Near-zero snap", "=0.5-0.4-0.1"),
    ("Snap defeated by parentheses", "=(0.5-0.4-0.1)"),
    ("1/3", "=1/3"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Neighbour {
    pub bits: u64,
    /// The neighbour to 17 significant digits.
    pub digits17: String,
    /// A subnormal double: Excel cannot store one, so it never appears in a cell.
    #[serde(default)]
    pub subnormal: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Microscope {
    pub bits: u64,
    pub hex: String,
    pub sign: bool,
    pub exponent: u16,
    pub mantissa: u64,
    /// The stored double to 17 significant digits.
    pub digits17: String,
    /// The stored double rounded to the 15 significant digits Excel keeps.
    #[serde(default)]
    pub digits15: String,
    /// The next representable double toward minus infinity, if the value is finite.
    pub below: Option<Neighbour>,
    /// The next representable double toward plus infinity, if the value is finite.
    pub above: Option<Neighbour>,
}

fn digits17(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.16e}")
    } else {
        value.to_string()
    }
}

/// Position on the line of doubles: consecutive doubles differ by one, and
/// -0.0 and 0.0 share a position.
fn ordinal(bits: u64) -> i128 {
    let magnitude = i128::from(bits & !(1 << 63));
    if bits >> 63 == 1 { -magnitude } else { magnitude }
}

fn from_ordinal(position: i128) -> u64 {
    if position < 0 {
        (-position) as u64 | (1 << 63)
    } else {
        position as u64
    }
}

fn neighbour(bits: u64, step: i128) -> Option<Neighbour> {
    let moved = from_ordinal(ordinal(bits) + step);
    let value = f64::from_bits(moved);
    value.is_finite().then(|| Neighbour {
        bits: moved,
        digits17: digits17(value),
        subnormal: value.is_subnormal(),
    })
}

impl Microscope {
    pub fn of(bits: u64) -> Self {
        let value = f64::from_bits(bits);
        let finite = value.is_finite();
        Self {
            bits,
            hex: format!("{bits:016X}"),
            sign: bits >> 63 == 1,
            exponent: ((bits >> 52) & 0x7FF) as u16,
            mantissa: bits & ((1 << 52) - 1),
            digits17: digits17(value),
            digits15: if value.is_finite() { format!("{value:.14e}") } else { value.to_string() },
            below: finite.then(|| neighbour(bits, -1)).flatten(),
            above: finite.then(|| neighbour(bits, 1)).flatten(),
        }
    }
}

/// How far apart two stored doubles are, in representable steps. `None` when
/// either is not a number (NaN) or the sign of an infinity differs in kind.
pub fn ulp_distance(a: u64, b: u64) -> Option<u64> {
    if f64::from_bits(a).is_nan() || f64::from_bits(b).is_nan() {
        return None;
    }
    Some((ordinal(a) - ordinal(b)).unsigned_abs() as u64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Comparison {
    /// The same bits.
    Equal,
    /// Zeros of opposite sign: equal in value, different in bits.
    EqualZeros,
    /// One or both are NaN: there is no distance.
    NotComparable,
    /// Different bits, this many representable steps apart (at most the allowance).
    WithinUlps(u64),
    Different { ulps: u64 },
}

pub fn compare(a: u64, b: u64, allowance: u64) -> Comparison {
    if a == b && !f64::from_bits(a).is_nan() {
        return Comparison::Equal;
    }
    match ulp_distance(a, b) {
        Some(0) => Comparison::EqualZeros,
        Some(n) if n <= allowance => Comparison::WithinUlps(n),
        Some(n) => Comparison::Different { ulps: n },
        None => Comparison::NotComparable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(x: f64) -> u64 {
        x.to_bits()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn point_one_plus_point_two_is_three_ulps_from_point_three_neighbours() {
        let sum = Microscope::of(bits(0.1 + 0.2));
        assert_eq!(sum.hex, "3FD3333333333334");
        assert_eq!(sum.digits17, "3.0000000000000004e-1");
        assert_eq!(sum.above.as_ref().unwrap().bits, 0x3FD3333333333335);
        assert_eq!(sum.below.as_ref().unwrap().bits, 0x3FD3333333333333);
        assert_eq!(ulp_distance(bits(0.1 + 0.2), bits(0.3)), Some(1));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fields_split_the_ieee_layout() {
        let m = Microscope::of(bits(-1.5));
        assert!(m.sign);
        assert_eq!(m.exponent, 0x3FF);
        assert_eq!(m.mantissa, 1 << 51);
        assert_eq!(m.digits17, "-1.5000000000000000e0");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn neighbours_cross_zero_and_stop_at_the_largest_finite() {
        let zero = Microscope::of(0);
        assert_eq!(zero.above.unwrap().bits, 1);
        assert_eq!(zero.below.unwrap().bits, 1 | (1 << 63));
        let max = Microscope::of(bits(f64::MAX));
        assert!(max.above.is_none());
        assert!(Microscope::of(bits(f64::INFINITY)).above.is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn compare_reports_equal_within_and_different() {
        let a = bits(0.1 + 0.2);
        assert_eq!(compare(a, a, 0), Comparison::Equal);
        assert_eq!(compare(bits(0.0), bits(-0.0), 0), Comparison::EqualZeros);
        assert_eq!(compare(a, bits(0.3), 4), Comparison::WithinUlps(1));
        assert_eq!(compare(a, bits(0.3), 0), Comparison::Different { ulps: 1 });
        assert_eq!(compare(bits(1.0), bits(2.0), 4), Comparison::Different { ulps: 1 << 52 });
        assert_eq!(ulp_distance(bits(f64::NAN), bits(1.0)), None);
        assert_eq!(ulp_distance(bits(-f64::MIN_POSITIVE * f64::EPSILON), bits(f64::MIN_POSITIVE * f64::EPSILON)), Some(2));
    }

    /// dc-yf9sc M5: +0 against -0, and NaN, are not "the same stored double" or an ulp count.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn divergence_m5_zeros_and_nan_compare_honestly() {
        assert_eq!(compare(bits(0.0), bits(-0.0), 0), Comparison::EqualZeros);
        assert_eq!(compare(bits(1.5), bits(1.5), 0), Comparison::Equal);
        assert_eq!(compare(f64::NAN.to_bits(), bits(1.0), 5), Comparison::NotComparable);
        assert_eq!(compare(f64::NAN.to_bits(), f64::NAN.to_bits(), 0), Comparison::NotComparable);
    }
}
