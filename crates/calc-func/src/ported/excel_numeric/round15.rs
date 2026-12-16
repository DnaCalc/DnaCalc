//! The 15-significant-digit rounding of the CEILING and FLOOR family's quotient (dc-htmie), in the
//! x87 registers.
//!
//! Learned from Excel 16.0.20625.20174 through Touchstone (2026-12-12), rows with quotients far
//! past 2^53, where the rounded count is the result: 1,715 recorded CEILING.MATH and FLOOR.MATH
//! rows, then two rounds of fresh rows whose predictions were fixed before Excel was asked (120
//! and 78 rows over CEILING.MATH, FLOOR.MATH, CEILING.PRECISE, FLOOR.PRECISE, ISO.CEILING,
//! CEILING and FLOOR). The power of ten is applied one hexadecimal digit of the exponent at a
//! time, lowest first, each factor the extended value nearest 10^(d 16^p) when scaling up and
//! nearest 10^-(d 16^p) when scaling down, each product rounded at precision 64: 1,911 of the
//! 1,913 rows. A single factor, correctly rounded, gives 1,874; the binary-exponentiation power of
//! `excel_x87_pow10`, 1,816; the rule this replaced (the exact decimal rounding of the number
//! times the significance's x87 reciprocal), 1,825. In both remaining rows, the binary interval
//! containing the quotient crosses a power of ten. Using the upper bound's decimal
//! exponent and correcting by ten resolves both. Excel 16.0.20625.20206 through Touchstone (2026-12-15)
//! agreed on 870 further CEILING.MATH cases, 288 of which distinguish the two scaling paths.

use super::soft87::{CW_PC64_RN as CW, Ext80, ext_const, ext_from_f64 as load};
use super::{Fpu, Native};

/// `x` rounded to 15 significant digits as the CEILING and FLOOR family rounds its quotient: with
/// `k` initially estimated from the binary exponent, scale `|x|` by 10^-k ([`scale`]), correct
/// the digit count, round to an integer half away from zero, scale back by the corrected 10^k
/// and store once. Each product rounds at precision 64, so the final store can differ from
/// rounding the exact 15-digit decimal directly to binary64. Zero, an infinity
/// and a NaN are returned as they are; a rounding past the binary64 range stores an infinity.
pub(crate) fn excel_x87_round_15(x: f64) -> f64 {
    round_15_with::<Native>(x)
}

fn round_15_with<F: Fpu>(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    // 2^(b-1) <= |x| < 2^b. The decimal exponent is estimated as floor(b / 3.3219), as Excel's
    // number-to-text and ROUND routines estimate it (decimal.rs); it can overshoot by one, and
    // correcting after scaling preserves the first product's rounding near a half. The estimate
    // differs from floor(b log10 2) only at b = +-485 and +-970, and there Excel's count is this one's:
    // sweep280, Excel 16.0.20625, 9 quotients in [2^484, 2^485) and [2^969, 2^970) chosen where the two
    // give different 15-digit counts, all 8 functions of the family, 72 of 72 (the other estimate, 0).
    const CHOP: u16 = CW | 0x0C00;
    let (_, b) = libm::frexp(x.abs());
    let mut k = (b * 10_000).div_euclid(33_219) - 14;
    let mut scaled = scale::<F>(load(x.abs()), -k);
    // Truncating the positive value for the comparison keeps values just below 10^14
    // below that threshold. Use the original extended operand for the product.
    if F::store(&scaled, CHOP) < 1e14 {
        scaled = F::mul(&scaled, &load(10.0), CW);
        k -= 1;
    }
    // The scaled value is below 10^15 < 2^50, so it keeps at least 14 fraction bits: adding a
    // half is exact, and the chopped integer is the one nearest, a half going up.
    let whole = F::rndint(&F::add(&scaled, &load(0.5), CW), CHOP);
    let rounded = F::store(&scale::<F>(whole, k), CW);
    if x < 0.0 { -rounded } else { rounded }
}

/// A decimal coefficient (exact in binary64) times 10^j as Excel's number-text reader forms it:
/// [`scale`] in the registers, then one store (lane fxo4, 2026-12-12, dc-f58jt: VALUE of 4,247
/// texts at scales -330 to 300, 1,216 of them chosen where this, a single correctly rounded factor
/// and the correctly rounded reading differ, all as here).
pub(crate) fn excel_x87_decimal_scale(coefficient: f64, j: i32) -> f64 {
    Native::store(&scale::<Native>(load(coefficient), j), CW)
}

/// `v * 10^j`: one factor per hexadecimal digit of `|j|`, lowest digit first, from [`UP`] for a
/// positive `j` and [`DOWN`] for a negative one, each product rounded at precision 64. Larger
/// exponents repeat the 10^±256 factor.
fn scale<F: Fpu>(v: Ext80, j: i32) -> Ext80 {
    let (table, top) = if j > 0 { (&UP, &UP_256) } else { (&DOWN, &DOWN_256) };
    let mut rest = j.unsigned_abs();
    let mut v = v;
    for row in table {
        let digit = (rest & 15) as usize;
        if digit != 0 {
            v = F::mul(&v, &row[digit - 1], CW);
        }
        rest >>= 4;
    }
    for _ in 0..rest {
        v = F::mul(&v, top, CW);
    }
    v
}

// 10^(d 16^p) and 10^-(d 16^p), each rounded to the nearest extended value (ties to even): the
// rows are p = 0 and p = 1 for d = 1..=15, then 10^±256. Up to 10^27 the powers are exact.
const UP: [[Ext80; 15]; 2] = [
    [
        ext_const(0x4002, 0xa000000000000000), // 1e1
        ext_const(0x4005, 0xc800000000000000), // 1e2
        ext_const(0x4008, 0xfa00000000000000), // 1e3
        ext_const(0x400c, 0x9c40000000000000), // 1e4
        ext_const(0x400f, 0xc350000000000000), // 1e5
        ext_const(0x4012, 0xf424000000000000), // 1e6
        ext_const(0x4016, 0x9896800000000000), // 1e7
        ext_const(0x4019, 0xbebc200000000000), // 1e8
        ext_const(0x401c, 0xee6b280000000000), // 1e9
        ext_const(0x4020, 0x9502f90000000000), // 1e10
        ext_const(0x4023, 0xba43b74000000000), // 1e11
        ext_const(0x4026, 0xe8d4a51000000000), // 1e12
        ext_const(0x402a, 0x9184e72a00000000), // 1e13
        ext_const(0x402d, 0xb5e620f480000000), // 1e14
        ext_const(0x4030, 0xe35fa931a0000000), // 1e15
    ],
    [
        ext_const(0x4034, 0x8e1bc9bf04000000), // 1e16
        ext_const(0x4069, 0x9dc5ada82b70b59e), // 1e32
        ext_const(0x409e, 0xaf298d050e4395d7), // 1e48
        ext_const(0x40d3, 0xc2781f49ffcfa6d5), // 1e64
        ext_const(0x4108, 0xd7e77a8f87daf7fc), // 1e80
        ext_const(0x413d, 0xefb3ab16c59b14a3), // 1e96
        ext_const(0x4173, 0x850fadc09923329e), // 1e112
        ext_const(0x41a8, 0x93ba47c980e98ce0), // 1e128
        ext_const(0x41dd, 0xa402b9c5a8d3a6e7), // 1e144
        ext_const(0x4212, 0xb616a12b7fe617aa), // 1e160
        ext_const(0x4247, 0xca28a291859bbf93), // 1e176
        ext_const(0x427c, 0xe070f78d3927556b), // 1e192
        ext_const(0x42b1, 0xf92e0c3537826146), // 1e208
        ext_const(0x42e7, 0x8a5296ffe33cc930), // 1e224
        ext_const(0x431c, 0x9991a6f3d6bf1766), // 1e240
    ],
];
const UP_256: Ext80 = ext_const(0x4351, 0xaa7eebfb9df9de8e); // 1e256
const DOWN: [[Ext80; 15]; 2] = [
    [
        ext_const(0x3ffb, 0xcccccccccccccccd), // 1e-1
        ext_const(0x3ff8, 0xa3d70a3d70a3d70a), // 1e-2
        ext_const(0x3ff5, 0x83126e978d4fdf3b), // 1e-3
        ext_const(0x3ff1, 0xd1b71758e219652c), // 1e-4
        ext_const(0x3fee, 0xa7c5ac471b478423), // 1e-5
        ext_const(0x3feb, 0x8637bd05af6c69b6), // 1e-6
        ext_const(0x3fe7, 0xd6bf94d5e57a42bc), // 1e-7
        ext_const(0x3fe4, 0xabcc77118461cefd), // 1e-8
        ext_const(0x3fe1, 0x89705f4136b4a597), // 1e-9
        ext_const(0x3fdd, 0xdbe6fecebdedd5bf), // 1e-10
        ext_const(0x3fda, 0xafebff0bcb24aaff), // 1e-11
        ext_const(0x3fd7, 0x8cbccc096f5088cc), // 1e-12
        ext_const(0x3fd3, 0xe12e13424bb40e13), // 1e-13
        ext_const(0x3fd0, 0xb424dc35095cd80f), // 1e-14
        ext_const(0x3fcd, 0x901d7cf73ab0acd9), // 1e-15
    ],
    [
        ext_const(0x3fc9, 0xe69594bec44de15b), // 1e-16
        ext_const(0x3f94, 0xcfb11ead453994ba), // 1e-32
        ext_const(0x3f5f, 0xbb127c53b17ec159), // 1e-48
        ext_const(0x3f2a, 0xa87fea27a539e9a5), // 1e-64
        ext_const(0x3ef5, 0x97c560ba6b0919a6), // 1e-80
        ext_const(0x3ec0, 0x88b402f7fd75539b), // 1e-96
        ext_const(0x3e8a, 0xf64335bcf065d37d), // 1e-112
        ext_const(0x3e55, 0xddd0467c64bce4a1), // 1e-128
        ext_const(0x3e20, 0xc7caba6e7c5382c9), // 1e-144
        ext_const(0x3deb, 0xb3f4e093db73a093), // 1e-160
        ext_const(0x3db6, 0xa21727db38cb0030), // 1e-176
        ext_const(0x3d81, 0x91ff83775423cc06), // 1e-192
        ext_const(0x3d4c, 0x8380dea93da4bc60), // 1e-208
        ext_const(0x3d16, 0xece53cec4a314ebe), // 1e-224
        ext_const(0x3ce1, 0xd5605fcdcf32e1d7), // 1e-240
    ],
];
const DOWN_256: Ext80 = ext_const(0x3cac, 0xc0314325637a193a); // 1e-256

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ported::excel_numeric::Soft;

    // Excel 20625, CEILING.MATH with unit significance. The extra product changes
    // which side of a half the scaled value lands on in both directions.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn corrects_the_decimal_exponent_in_extended_precision() {
        for (input, expected) in [
            (0x46c1_5b63_0c31_e768, 0x46c1_5b63_0c31_e765),
            (0x6a7c_19b1_2dab_41fb, 0x6a7c_19b1_2dab_41ff),
        ] {
            let x = f64::from_bits(input);
            assert_eq!(round_15_with::<Native>(x).to_bits(), expected);
            assert_eq!(round_15_with::<Soft>(x).to_bits(), expected);
        }
    }

    // Ties go away from zero, and past 2^53 the scaling rounds (dc-htmie).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rounds_to_fifteen_digits_in_the_registers() {
        assert_eq!(excel_x87_round_15(2.5e15 + 5.0), 2.5e15 + 10.0);
        assert_eq!(excel_x87_round_15(-1353280785859645.0), -1353280785859650.0);
        assert_eq!(excel_x87_round_15(1353280785859644.0), 1353280785859640.0);
        assert_eq!(excel_x87_round_15(123456789012345.5), 123456789012346.0);
        assert_eq!(excel_x87_round_15(2.9999999999999996), 3.0);
        assert_eq!(excel_x87_round_15(0.30000000000000004), 0.3);
        assert_eq!(excel_x87_round_15(0.0), 0.0);
        assert!(excel_x87_round_15(f64::MAX).is_infinite());
    }

    // The table's entries are the powers: exact up to 10^27, and each stores to the binary64
    // nearest the power.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_table_holds_the_powers_of_ten() {
        let store = |x: &Ext80| Native::store(x, CW);
        for (p, (up, down)) in UP.iter().zip(DOWN.iter()).enumerate() {
            for d in 1..=15i32 {
                let e = d * 16i32.pow(p as u32);
                if e <= 308 {
                    assert_eq!(store(&up[d as usize - 1]), format!("1e{e}").parse::<f64>().unwrap(), "1e{e}");
                    assert_eq!(store(&down[d as usize - 1]), format!("1e-{e}").parse::<f64>().unwrap(), "1e-{e}");
                }
            }
        }
        assert_eq!(store(&UP_256), 1e256);
        assert_eq!(store(&DOWN_256), 1e-256);
        let mut ten = load(1.0);
        for d in 1..=15 {
            ten = Native::mul(&ten, &load(10.0), CW);
            assert_eq!(UP[0][d - 1].0, ten.0, "1e{d}");
        }
        assert_eq!(UP[1][0].0, Native::mul(&UP[0][7], &UP[0][7], CW).0, "1e16");
    }
}
