use crate::ported::excel_numeric::{excel_atan, excel_atan2, excel_x87_div};
use crate::value::WorksheetErrorCode;

const TINY_RATIO: f64 = 1.0 / (1u64 << 26) as f64;

pub fn atan2_kernel(x_num: f64, y_num: f64) -> Result<f64, WorksheetErrorCode> {
    // Excel checks coordinates against zero using the high 16 bits (positive subnormals below
    // 2^-1026 behave as zero on both axes), and rejects any non-hi16-zero subnormal x_num as
    // #DIV/0! when forming y/x (dc-scgtl; Excel 16.0.20625.20142, NUM.SUBNORMAL.ATAN2).
    let x_zero = x_num == 0.0 || crate::catalogue::excel_hi16_zero(x_num);
    let y_zero = y_num == 0.0 || crate::catalogue::excel_hi16_zero(y_num);
    if x_zero {
        return if y_zero {
            Err(WorksheetErrorCode::Div0)
        } else {
            Ok(std::f64::consts::FRAC_PI_2.copysign(y_num))
        };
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
    // A ratio so small that its arctangent is the ratio itself stays in the x87 register: the
    // quotient is not stored as a binary64 before the angle is formed.
    if ratio.abs() < TINY_RATIO {
        return Ok(excel_atan2(y_num, x_num));
    }
    let angle = excel_atan(ratio);
    Ok(if x_num > 0.0 {
        angle
    } else if y_num >= 0.0 {
        angle + std::f64::consts::PI
    } else {
        angle - std::f64::consts::PI
    })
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
    fn atan2_tiny_ratio_matches_excel_rows() {
        // The eight rows of EXCEL_ROWS with a ratio above TINY_RATIO are the old form's: two match Excel, six stay 1 ulp off (dc-j9k.769).
        let mut checked = 0;
        for &(x, y, want) in EXCEL_ROWS {
            let (xf, yf) = (f64::from_bits(x), f64::from_bits(y));
            if (yf / xf).abs() >= TINY_RATIO {
                continue;
            }
            checked += 1;
            assert_eq!(atan2_kernel(xf, yf).unwrap().to_bits(), want, "{x:#x} {y:#x}");
        }
        assert_eq!(checked, 12);
    }
}
