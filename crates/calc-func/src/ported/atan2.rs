use crate::ported::excel_numeric::{excel_atan_plus, excel_atan_reduced, excel_x87_div};
use crate::value::WorksheetErrorCode;

pub fn atan2_kernel(x_num: f64, y_num: f64) -> Result<f64, WorksheetErrorCode> {
    // Excel checks coordinates against zero using the high 16 bits (positive subnormals below
    // 2^-1026 behave as zero on both axes), and rejects any non-hi16-zero subnormal x_num as
    // #DIV/0! when forming y/x (dc-scgtl; Excel 16.0.20625.20142, NUM.SUBNORMAL.ATAN2).
    // Excel's overflow number, a NaN, passes the zero test too, as an unordered comparison does where
    // only equality is asked; it gives no angle otherwise (sweep280, Excel 16.0.20625, G2 =
    // ROUND(2^1023*(2-2^-52),-307): ATAN2(G2,0), ATAN2(0,G2) and ATAN2(G2,G2) are #DIV/0!,
    // ATAN2(G2,1) and ATAN2(1,G2) #NUM!).
    let zero = |n: f64| n == 0.0 || n.is_nan() || crate::catalogue::excel_hi16_zero(n);
    let x_zero = zero(x_num);
    let y_zero = zero(y_num);
    if x_zero && y_zero {
        return Err(WorksheetErrorCode::Div0);
    }
    if x_num.is_nan() || y_num.is_nan() {
        return Err(WorksheetErrorCode::Num);
    }
    if x_zero {
        return Ok(std::f64::consts::FRAC_PI_2.copysign(y_num));
    }
    if x_num.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    // Excel computes the quotient at x87 precision and stores it before ATAN (dc-j9k.79).
    let ratio = excel_x87_div(y_num, x_num);
    // Excel returns #NUM! when the implicit y/x ratio overflows to infinity
    // (x != 0 and |y| >> |x|), e.g. ATAN2(1e-200, 1e109).
    // Pinned against live Excel 16.0 b20026 (BUG-FUNC-027 B3).
    if ratio.is_infinite() {
        return Err(WorksheetErrorCode::Num);
    }
    // A subnormal y/x quotient flushes to +0 before ATAN (e.g. ATAN2(1, u_max) = +0,
    // ATAN2(-1, u_max) = +pi, ATAN2(-1, -u1) = -pi).
    if ratio.is_subnormal() {
        return Ok(if x_num > 0.0 {
            0.0
        } else if y_num >= 0.0 {
            std::f64::consts::PI
        } else {
            -std::f64::consts::PI
        });
    }
    // The stored ATAN and binary64 PI are added at PC64 and then stored.
    // The extra rounding matters for small angles near a midpoint of the
    // sum. A register-resident ATAN is distinct too (fb1 quad10a).
    if x_num < 0.0 {
        let pi = if y_num >= 0.0 { std::f64::consts::PI } else { -std::f64::consts::PI };
        Ok(excel_atan_plus(ratio, pi))
    } else {
        Ok(excel_atan_reduced(ratio))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn atan2_kernel_matches_excel_axis_order() {
        assert_eq!(atan2_kernel(1.0, 0.0), Ok(0.0));
        assert_eq!(atan2_kernel(0.0, 1.0), Ok(std::f64::consts::FRAC_PI_2));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn atan2_kernel_zero_vector_is_div0() {
        assert_eq!(atan2_kernel(0.0, 0.0), Err(WorksheetErrorCode::Div0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn atan2_overflowing_ratio_is_num_axis_stays_finite() {
        // BUG-FUNC-027 B3: Excel returns #NUM! when y/x overflows to infinity
        // (verified vs live Excel 16.0 b20026), while the axis case x==0 stays valid.
        assert_eq!(atan2_kernel(1e-200, 1e109), Err(WorksheetErrorCode::Num)); // y/x = inf
        assert_eq!(atan2_kernel(-1e-200, -6e199), Err(WorksheetErrorCode::Num)); // witness
        assert!(atan2_kernel(1e-200, 1e108).is_ok()); // y/x = 1e308, finite
        assert!(atan2_kernel(0.0, 5.0).is_ok()); // axis x==0 -> +pi/2, not #NUM!
        assert!(atan2_kernel(5.0, 0.0).is_ok()); // axis y==0 -> 0
    }

    /// Live Excel 16.0.20625 rows where the double-rounded `atan(y/x) +- PI` form missed (dc-j9k.79, dc-j9k.769).
    const EXCEL_ROWS: &[(u64, u64, u64)] = &[
        (0x4047643710fc6040, 0x407ef2bfb5eb7bc8, 0x3ff7a024f8edd1eb),
        (0x4083b485a282e306, 0xc0869ae9c11a7e51, 0xbfeb52968cde10fb),
        (0x4084c76ca9b8c144, 0xc0757d438234d8e2, 0xbfde8ae5543d665a),
        (0x4087a169fa262332, 0xc089f98ebfa3e418, 0xbfeaa4d76f4b16c1),
        (0x4088d87129d06c72, 0x4062adeff5a70b10, 0x3fc7c7ebac32e64c),
        (0x408abcea07734b8a, 0x408ed9338d0fc43c, 0x3feb69bbddfb8288),
        (0x433ffffffffffdb7, 0x3fe0000000000000, 0x3c90000000000124),
        (0x433fffffffffffef, 0x3fe0000000000000, 0x3c90000000000008),
        (0x433fffffffffffff, 0x3fd0000000000000, 0x3c80000000000000),
        (0x433fffffffffffff, 0x3fe0000000000000, 0x3c90000000000000),
        (0x433fffffffffffff, 0x3fe0000000000100, 0x3c90000000000100),
        (0x433fffffffffffff, 0x3fe00000000002f2, 0x3c900000000002f2),
        (0x433fffffffffffff, 0x3ff0000000000000, 0x3ca0000000000000),
        (0xc0465cf2c0a2f880, 0x40890c732d50c76c, 0x3ffa064c5e9bf946),
        (0xc07caa8ecd5806fe, 0x4082843c29e7cc06, 0x4001d6119ec77b0f),
        (0xc340000000000000, 0x4073dfffffffffff, 0x400921fb54442cc8),
        (0xc340000000000000, 0x4077dffffffffe54, 0x400921fb54442cb8),
        (0xc340000000000000, 0x4077dffffffffffb, 0x400921fb54442cb8),
        (0xc340000000000000, 0x4077dfffffffffff, 0x400921fb54442cb8),
        (0xc340000000000000, 0xc077dfffffffffff, 0xc00921fb54442cb8),
    ];

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn atan2_matches_excel_rows() {
        // The stored quotient takes ATAN's reduced graph before the quadrant adjustment
        // (dc-j9k.769, dc-uzk3p).
        for &(x, y, want) in EXCEL_ROWS {
            let (xf, yf) = (f64::from_bits(x), f64::from_bits(y));
            assert_eq!(atan2_kernel(xf, yf).unwrap().to_bits(), want, "{x:#x} {y:#x}");
        }
    }

    /// With x > 0 a tiny ratio's angle is ATAN of the stored quotient (dc-j9k.769, Excel
    /// 16.0.20625 through Touchstone, lane cbn1): recorded bank and fuzz rows the register form
    /// had 1 ulp off; fresh rows at ratios 1e-11 .. 3e-7, 4,294 of 4,294 with either sign of x.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn atan2_with_positive_x_is_atan_of_the_stored_quotient() {
        for &(x, y, want) in &[
            (0x4023fffffffffd32_u64, 0x3e7ad7f29abcaf48_u64, 0x3e45798ee2308f3d_u64),
            (0x4024000000000000, 0x3e7ad7f29abcaf48, 0x3e45798ee2308c3a),
            (0x4024000000000000, 0xbe7ad7f29abcaf48, 0xbe45798ee2308c3a),
            (0x411ef0696e461092, 0x3f7528ac8cd2aa67, 0x3e45e268ee6ab3c3),
            (0x413434d461058405, 0x3f9399fc6667e97c, 0x3e4f0ac7c6c560e5),
            (0x40a47759b1d941d9, 0x3eec9c6c329c22bd, 0x3e365e0f63753f98),
            // Ratios above 1 take ATAN's reduced graph.
            (0x4083b485a282e306, 0xc0869ae9c11a7e51, 0xbfeb52968cde10fb),
            (0x408abcea07734b8a, 0x408ed9338d0fc43c, 0x3feb69bbddfb8288),
            (0xc07caa8ecd5806fe, 0x4082843c29e7cc06, 0x4001d6119ec77b0f),
            (0x4059000000000000, 0x40a8134a1da7419a, 0x3ff89d1cc2a64228),
        ] {
            let got = atan2_kernel(f64::from_bits(x), f64::from_bits(y)).unwrap().to_bits();
            assert_eq!(got, want, "ATAN2({x:#x}, {y:#x}): got {got:#x}");
        }
    }
}
