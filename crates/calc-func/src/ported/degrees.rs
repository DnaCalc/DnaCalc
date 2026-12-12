use crate::ported::real_policy::ExcelRealPolicy;
use crate::value::WorksheetErrorCode;

/// The angle times the binary64 constant 180/PI, an x87 product stored to binary64 (dc-fpsrh,
/// Excel 16.0.20625: four confirmed rows of the deep visit, -1.5490426310545828e306 to
/// -7445272.669172906, match this and no binary64 order; the extended product does not overflow
/// below DBL_MAX * PI / 180).
pub fn degrees_kernel(n: f64) -> f64 {
    crate::ported::excel_numeric::excel_x87_mul(n, 180.0 / std::f64::consts::PI)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn degrees_kernel_maps_pi_to_180() {
        assert_eq!(degrees_kernel(std::f64::consts::PI), 180.0);
    }

    // dc-fpsrh: the deep visit's confirmed rows (Excel 16.0.20625.20174), each one ulp from the
    // binary64 product; 86 of 86 fresh rows where the two products differ matched the x87 one.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn degrees_is_an_x87_product_with_the_binary64_constant() {
        for (x, excel) in [
            (-1.5490426310545828e306, 0xffdf_98ea_c3d6_a27e_u64),
            (-2.9588316586987226e306, 0xffee_2d55_8a6b_15e0),
            (-2.982557060469943e306, 0xffee_6b47_9e74_8f8a),
            (-7445272.669172906, 0xc1b9_6d22_ad44_8890),
        ] {
            assert_eq!(degrees_kernel(x).to_bits(), excel, "DEGREES({x:e})");
        }
    }

    // BUG-FUNC-027 / oxf-vgxs: live Excel DEGREES(1E307)=#NUM! (overflow guard on surface).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn degrees_overflow_maps_to_num() {
        assert_eq!(
            ExcelRealPolicy::FINITE.publish(1e307, degrees_kernel(1e307)),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(
            ExcelRealPolicy::FINITE
                .publish(std::f64::consts::PI, degrees_kernel(std::f64::consts::PI)),
            Ok(180.0)
        );
    }
}
