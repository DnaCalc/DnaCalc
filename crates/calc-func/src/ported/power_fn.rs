use crate::ported::excel_numeric::{
    excel_exp, excel_log, excel_sqrt_staged, excel_x87_mul, excel_x87_recip, excel_x87_round_15,
};
use crate::value::WorksheetErrorCode;

fn exact_integer_magnitude(power: f64) -> Option<u32> {
    if !power.is_finite() {
        return None;
    }
    let magnitude = power.abs();
    // W111 width controls distinguish the unsigned32 sentinel itself from
    // its predecessor. Out-of-range integers use the noninteger body below.
    if magnitude.fract() != 0.0 || magnitude >= u32::MAX as f64 {
        None
    } else {
        Some(magnitude as u32)
    }
}

/// Excel's real-root acceptance for a negative base with a fractional exponent.
/// Excel accepts `POWER(x<0, y)` only when `1/y`, rounded to **15 significant
/// decimal digits**, is an odd integer of magnitude below `i32::MAX`. The result is then
/// `-POWER(|x|, y)`, evaluated at the ORIGINAL `y`. (Round-1 live-Excel finding:
/// the acceptance band around `n=101` is exactly 100x the band around `n=3` — a
/// decimal signature no binary tolerance reproduces. BUG-FUNC-042 / W108.)
fn accept_negative_base_odd_root(power: f64) -> bool {
    // dc-d7zbn: the reciprocal stores from PC64 before decimal rounding.
    // Excel rejects the signed 32-bit sentinel for either exponent sign.
    let degree = excel_x87_round_15(excel_x87_recip(power)).abs();
    degree < i32::MAX as f64 && degree.fract() == 0.0 && (degree as i32) % 2 == 1
}

/// LSB-first (right-to-left) square-and-multiply `base^n` for `n >= 0`, with
/// staged products followed by binary64 stores (W111 numerical observations,
/// distinct from `powf`). Returns the POSITIVE power; the caller reciprocates.
pub(crate) fn binexp_positive(base: f64, mut n: u64) -> f64 {
    let mut acc = 1.0;
    let mut b = base;
    while n > 0 {
        if n & 1 == 1 {
            acc = crate::ported::excel_numeric::excel_x87_mul(acc, b);
        }
        n >>= 1;
        if n > 0 {
            b = crate::ported::excel_numeric::excel_x87_mul(b, b);
        }
    }
    acc
}

/// 10 to the integer `scale`, from -308 to 308, as Excel's decimal power publishes it: 1E+scale
/// rounded to a 64-bit significand (the x87 unit's precision control) and then to binary64, which
/// is the nearest binary64 except where that double rounding lands a unit in the last place away:
/// 1E+126 is 0x5A17A2ECC414A040, not ...A03F. Excel 16.0.20527 through the question service,
/// POWER(10, k) and PERMUTATIONA(10, k) for every k from 0 to 308: 126 is the only difference from
/// the nearest value, the same discriminator as ROUNDUP's power-of-ten unit (jnt_w111_rounding row
/// 5910 holds it for PERMUTATIONA).
pub(crate) fn ten_to(scale: i32) -> f64 {
    crate::decimal::ExactDecimal::unit(scale)
        .rounded_pc64()
        .text()
        .parse()
        .unwrap_or(f64::INFINITY)
}

/// `number` to a whole power below 2^32 as POWER forms it before any reciprocal: positive ten
/// takes the decimal scale [`ten_to`] (the scale wraps through signed32: 2^32-2 selects -2), every
/// other base the staged binary exponentiation. Negative ten keeps the repeated products and
/// differs at many large powers. The bond discounts use the same power: PRICE at a yield of 9,
/// annual, with redemption 1E+k and no coupon is exactly 1 in Excel for every k from 20 to 300
/// asked (sweep280 money r4 BOND10, 2026-12-17), binary exponentiation of ten misses by up to 5 ulp.
pub(crate) fn integer_power(number: f64, magnitude: u32) -> f64 {
    if number != 10.0 {
        return binexp_positive(number, u64::from(magnitude));
    }
    let scale = magnitude as i32;
    if scale > 308 {
        f64::INFINITY
    } else if scale < -308 {
        0.0
    } else {
        ten_to(scale)
    }
}

/// `POWER(x, y)` candidate graph (the `^` operator shares this kernel).
/// Extends the black-box BUG-FUNC-042 / W108 graph with W111 integer-power
/// observations: positive base ten has a decimal-scale branch and other integer
/// exponents use staged binary exponentiation. Half powers store the extended
/// square root. Other fractional exponents use the x87 log/exp chain. For
/// `y < 0`, the positive power is stored to binary64 before the x87 reciprocal.
pub fn power_kernel(number: f64, power: f64) -> Result<f64, WorksheetErrorCode> {
    power_kernel_with_pos_overflow(number, power).map(|(value, _)| value)
}

/// Same calculation as [`power_kernel`], also reporting whether a negative exponent
/// overflowed its positive power `|base|^|power|` to `+inf` before reciprocating to `0.0`
/// (used by `RATE`'s negative-period asymptotic rescue in `dc-j9k.97`).
pub(crate) fn power_kernel_with_pos_overflow(
    number: f64,
    power: f64,
) -> Result<(f64, bool), WorksheetErrorCode> {
    // An exponent past the double range (Excel's overflow number, a NaN with its sign): the power
    // `number^|power|` has overflowed whatever the base, 0 and 1 included, so a positive exponent is
    // #NUM! and a negative one 0; a base below 0 or past the range itself is #NUM! (Excel
    // 16.0.20625, dc-6tn5f, A1 = ROUND(8E+307*2,-308), A2 = ROUND(-8E+307*2,-308): POWER(x,A2) is 0
    // for x = 0, 0.5, 1, 1.5, 2 and 10 and #NUM! for -2, -1, A1 and A2; POWER(x,A1) is #NUM! for
    // all of them).
    if !power.is_finite() {
        return if power.is_sign_negative() && number >= 0.0 {
            Ok((0.0, true))
        } else {
            Err(WorksheetErrorCode::Num)
        };
    }
    // 1. zero exponent
    if power == 0.0 {
        return if number == 0.0 || crate::catalogue::excel_hi16_zero(number) {
            Err(WorksheetErrorCode::Num) // POWER(0, 0) and positive subnormal < 2^-1026
        } else {
            Ok((1.0, false))
        };
    }
    // 2. zero base
    if number == 0.0 {
        return if power < 0.0 {
            Err(WorksheetErrorCode::Div0) // POWER(0, negative)
        } else {
            Ok((0.0, false))
        };
    }

    // 3. integer exponent → binary-exponentiation publication. This is the
    // declared precision quirk on `POWER_META`, also used by `^`. Consumers
    // retain their separately assessed call-site graphs. Dispatch is EXACT —
    // `POWER(2, 3+ulp)` takes the fractional
    // path. The positive power is formed by `binexp`, reciprocated for `y<0`.
    if let Some(magnitude) = exact_integer_magnitude(power) {
        let mut p = integer_power(number, magnitude);
        // A power that is no finite number has overflowed, as on the fractional path below (a NaN
        // from Excel's overflow number as the base: POWER(G2,-1) is 0).
        if !p.is_finite() {
            p = f64::INFINITY;
        }
        let mut pos_overflow = false;
        if power < 0.0 {
            if p.abs() < f64::MIN_POSITIVE {
                return Err(WorksheetErrorCode::Div0); // reciprocal sees tiny magnitude as zero
            }
            if p.is_infinite() {
                pos_overflow = true;
            }
            p = excel_x87_recip(p); // 1/inf -> 0, published below
        }
        if p.is_nan() || p.is_infinite() {
            return Err(WorksheetErrorCode::Num);
        }
        // Integer path flushes subnormal / -0 / 0 to +0 (Excel: POWER(2,-1023)=0).
        return Ok((
            if p.abs() < f64::MIN_POSITIVE { 0.0 } else { p },
            pos_overflow,
        ));
    }

    // 4. fractional exponent.
    // For positive subnormals below 2^-1026 (excel_hi16_zero), half powers (±0.5) still use the
    // direct sqrt path, while all other fractional powers take the zero-base branch: #DIV/0! for
    // y < 0 and the base unchanged for y > 0 (dc-qxb8i; Excel 16.0.20625.20142).
    let magnitude = power.abs();
    if magnitude != 0.5 && crate::catalogue::excel_hi16_zero(number) {
        return if power < 0.0 {
            Err(WorksheetErrorCode::Div0)
        } else {
            Ok((number, false))
        };
    }

    let mut sign = 1.0;
    let mut base = number;
    if number < 0.0 {
        if !accept_negative_base_odd_root(power) {
            return Err(WorksheetErrorCode::Num); // no real root
        }
        sign = -1.0;
        base = -number; // continue with |x|
    }

    // Half powers store the PC64 square root before the usual reciprocal stage.
    // Excel 16.0.20625.20108 places midpoint ties on this route in POWER,
    // FV and RATE. Other fractional exponents share the stored log/exp chain.
    let p = if magnitude == 0.5 {
        excel_sqrt_staged(base)
    } else {
        // The product |y| ln|x| is stored; one past the double range, of either sign, is an
        // overflowed power: #NUM! for y > 0 and 1/+inf = 0 for y < 0 (Excel 16.0.20625, dc-j9k.637,
        // IMPOWER sweep 00003021; cfr2 ask/10: POWER(2^-1022,1E+307) #NUM!, POWER(2^-1022,-1E+307) 0).
        let t = excel_x87_mul(magnitude, excel_log(base));
        if !t.is_finite() {
            f64::INFINITY
        } else {
            excel_exp(t)
        }
    };

    if power > 0.0 {
        if p.is_infinite() {
            return Err(WorksheetErrorCode::Num); // overflow
        }
        if p == 0.0 {
            return Ok((0.0, false));
        }
        return Ok((sign * p, false)); // subnormals ARE published on the y>0 path
    }

    // y < 0: reciprocal staging (the resolved 1-ULP puzzle).
    if p < f64::MIN_POSITIVE {
        return Err(WorksheetErrorCode::Div0); // subnormal/zero positive power (DAZ-style)
    }
    if p.is_infinite() {
        return Ok((0.0, true)); // 1 / inf
    }
    // RN53(RN64(1/p)); p is at least the least normal number, so the reciprocal is at most 2^1022.
    let r = excel_x87_recip(p);
    if r < f64::MIN_POSITIVE {
        return Ok((0.0, false)); // subnormal quotient flushes to +0
    }
    Ok((sign * r, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ten_to_is_the_double_rounded_power_of_ten() {
        // Excel 16.0.20527: POWER(10, k) is the nearest binary64 for k from 0 to 308 except 126.
        for k in 0..=308 {
            let nearest: f64 = format!("1e{k}").parse().unwrap();
            let expected = if k == 126 {
                f64::from_bits(nearest.to_bits() + 1)
            } else {
                nearest
            };
            assert_eq!(ten_to(k).to_bits(), expected.to_bits(), "10^{k}");
        }
        assert_eq!(ten_to(126).to_bits(), 0x5A17_A2EC_C414_A040);
        assert_eq!(
            power_kernel(10.0, 126.0).unwrap().to_bits(),
            0x5A17_A2EC_C414_A040
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn power_kernel_matches_excel_domain_lanes() {
        assert_eq!(power_kernel(2.0, 3.0), Ok(8.0));
        assert_eq!(power_kernel(2.0, -3.0), Ok(0.125));
        assert_eq!(power_kernel(2.0, -1023.0), Ok(0.0));
        assert_eq!(power_kernel(2.0, -1022.0), Ok(f64::MIN_POSITIVE));
        assert_eq!(power_kernel(0.0, 0.0), Err(WorksheetErrorCode::Num));
        assert_eq!(power_kernel(-0.0, 0.0), Err(WorksheetErrorCode::Num));
        assert_eq!(power_kernel(0.0, -1.0), Err(WorksheetErrorCode::Div0));
        assert_eq!(power_kernel(-1.0, 0.5), Err(WorksheetErrorCode::Num));
    }

    // BUG-FUNC-027 CLASS-A4: live Excel 16.0 b20026 POWER(10,700)=#NUM!,
    // POWER(0.001,-700)=#DIV/0!, POWER(10,-700)=0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn power_kernel_overflow_maps_to_excel_error_codes() {
        assert_eq!(power_kernel(10.0, 700.0), Err(WorksheetErrorCode::Num));
        assert_eq!(power_kernel(0.001, -700.0), Err(WorksheetErrorCode::Div0));
        assert_eq!(power_kernel(10.0, -700.0), Ok(0.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn power_kernel_matches_excel_integer_publication_rows() {
        assert_eq!(power_kernel(1.05, 10.0), Ok(1.6288946267774416));
        assert_eq!(power_kernel(1.01, 48.0), Ok(1.6122260776824653));
        assert_eq!(
            power_kernel(1.0 + 0.08 / 12.0, 10.0),
            Ok(1.0687026403740616)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn power_kernel_matches_excel_negative_base_reciprocal_odd_root_rows() {
        // Reciprocal odd-integer roots of negative bases: bit-exact Excel publication
        // via -exp(power * ln(-base)). 1/3 and its 16/17-digit decimal literals
        // round to the same f64, so all three reach the exp/ln path identically.
        assert_eq!(power_kernel(-8.0, 1.0 / 3.0), Ok(-1.9999999999999998));
        assert_eq!(
            power_kernel(-8.0, 0.3333333333333333),
            Ok(-1.9999999999999998)
        );
        assert_eq!(
            power_kernel(-8.0, 0.33333333333333331),
            Ok(-1.9999999999999998)
        );
        assert_eq!(power_kernel(-27.0, 1.0 / 3.0), Ok(-2.9999999999999996));
        assert_eq!(power_kernel(-32.0, 1.0 / 5.0), Ok(-2.0));

        // Non-reciprocal-odd negative-base exponents fall through to #NUM!.
        assert_eq!(power_kernel(-8.0, 2.0 / 3.0), Err(WorksheetErrorCode::Num));
        assert_eq!(power_kernel(-8.0, 0.5), Err(WorksheetErrorCode::Num));
    }

    // W108 Phase D: Excel special-cases exponent 0.5 to a square root.
    // Live Excel 16.0.20625.20108 midpoint probes locate its PC64 rounding.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn power_kernel_exponent_half_is_sqrt() {
        // POWER(2, 0.5) = √2 exactly (0x…bcd); exp(0.5·ln2) is 1 ULP low (0x…bcc).
        assert_eq!(power_kernel(2.0, 0.5), Ok(2.0f64.sqrt()));
        assert_eq!(
            power_kernel(2.0, 0.5).unwrap().to_bits(),
            0x3ff6a09e667f3bcd
        );
        assert_eq!(power_kernel(16.0, 0.5), Ok(4.0));
        assert_eq!(power_kernel(0.25, 0.5), Ok(0.5));
        // y = -0.5: positive power is sqrt, then the x87 double-rounded reciprocal.
        assert_eq!(power_kernel(4.0, -0.5), Ok(0.5));
        // negative base with 0.5 stays #NUM! (1/0.5 = 2 is even → no real root).
        assert_eq!(power_kernel(-4.0, 0.5), Err(WorksheetErrorCode::Num));
    }

    // W108 Phase D: fractional-path witnesses pinned to live Excel (the previously
    // 1-ULP "DIVERGE" rows, now bit-exact via the y<0 reciprocal staging).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn power_kernel_fractional_pins_live_excel() {
        let rows: &[(u64, u64, u64)] = &[
            // base_bits, exp_bits, excel_result_bits
            (0x4093551c15e0b619, 0xbff2ead4957fb090, 0x3f2ceb593d898c6a), // 1237.28^-1.182
            (0x3f265c8a48107e4d, 0xc02a0aee3a890266, 0x4a1fc17fcee62254), // 1.7e-4^-13.02
            (0x404deffe2214465f, 0xc034acb0e18b10b2, 0x384eb120beb7818a), // 59.87^-20.67
            (0x40780a045b93fb26, 0xbff0a944c2b86230, 0x3f60a779471f9ac7), // 384.6^-1.041 (AGREE)
        ];
        for &(xb, yb, rb) in rows {
            assert_eq!(
                power_kernel(f64::from_bits(xb), f64::from_bits(yb)),
                Ok(f64::from_bits(rb)),
                "POWER(0x{xb:016x}, 0x{yb:016x})"
            );
        }
    }
}
