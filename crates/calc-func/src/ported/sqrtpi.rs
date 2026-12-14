use crate::ported::excel_numeric::{excel_sqrt_staged, excel_x87_mul};
use crate::ported::real_policy::excel_underflow_to_zero;
use crate::value::WorksheetErrorCode;

pub fn sqrtpi_kernel(n: f64) -> Result<f64, WorksheetErrorCode> {
    if n < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel 16.0.20625 stores the x87 product with binary64 PI, then takes a staged
    // FSQRT (dc-gsqva). The stored product can overflow or flush to zero (dc-hlpbw).
    let product = excel_underflow_to_zero(excel_x87_mul(n, std::f64::consts::PI));
    if !product.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(excel_sqrt_staged(product))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sqrtpi_kernel_negative_is_num() {
        assert_eq!(sqrtpi_kernel(-1.0), Err(WorksheetErrorCode::Num));
    }

    /// Excel publishes `#NUM!` once the internal `n·π` intermediate overflows f64, and the
    /// finite square root below that. The boundary is the EXACT `n*π`-overflow point,
    /// `n = f64::MAX/π` which rounds to `0x7fd45f306dc9c882`; the next f64
    /// (`0x7fd45f306dc9c883`) overflows. Probed live against Excel 16.0 build 20026
    /// (.tmp/asinh-sqrtpi-oracle4.ps1): Excel returns finite at and below `0x7fd45f306dc9c882`
    /// and `#NUM!` at and above `0x7fd45f306dc9c883`. OxFunc must flip at the SAME input.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sqrtpi_kernel_matches_excel_num_on_internal_n_pi_overflow() {
        // Last finite input (n*π == f64::MAX, finite).
        let last_finite = f64::from_bits(0x7fd4_5f30_6dc9_c882);
        assert!((last_finite * std::f64::consts::PI).is_finite());
        assert!(sqrtpi_kernel(last_finite).unwrap().is_finite());

        // First input whose `n*π` overflows -> Excel #NUM!.
        let first_num = f64::from_bits(0x7fd4_5f30_6dc9_c883);
        assert!(!(first_num * std::f64::consts::PI).is_finite());
        assert_eq!(sqrtpi_kernel(first_num), Err(WorksheetErrorCode::Num));

        // The range OxFunc historically published +Inf for (Excel #NUM!): 5.8e307 .. f64::MAX.
        for n in [5.8e307, 1.0e308, f64::MAX] {
            assert_eq!(
                sqrtpi_kernel(n),
                Err(WorksheetErrorCode::Num),
                "SQRTPI({n:e})"
            );
        }

        // Finite values below the threshold stay finite and bit-exact to Excel (oracle2.ps1).
        assert_eq!(
            sqrtpi_kernel(1.0e10).unwrap().to_bits(),
            0x4105_a2eb_14aa_5ae9
        );
        assert_eq!(
            sqrtpi_kernel(1.0e300).unwrap().to_bits(),
            0x5f21_53bf_f724_c583
        );
        assert_eq!(
            sqrtpi_kernel(1.0e307).unwrap().to_bits(),
            0x5fda_c128_1685_1ee0
        );
        assert_eq!(
            sqrtpi_kernel(5.0e307).unwrap().to_bits(),
            0x5fed_e997_0174_6551
        );
    }

    /// At the last finite input the staged x87 root reaches 0x5ff0000000000000.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sqrtpi_kernel_matches_excel_bits_at_the_last_finite_input() {
        let last_finite = f64::from_bits(0x7fd4_5f30_6dc9_c882);
        assert_eq!(
            sqrtpi_kernel(last_finite).unwrap().to_bits(),
            0x5ff0_0000_0000_0000
        );
    }

    /// Excel 16.0.20625 readings separating the multiplication and square root stores (dc-gsqva).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sqrtpi_stores_the_product_before_taking_the_staged_root() {
        for (input, expected) in [
            (0x4053_bfff_ffff_ffff, 0x402f_8201_1239_d2ec),
            (0x7fd4_5f30_6dc9_c87c, 0x5fef_ffff_ffff_fffa),
        ] {
            assert_eq!(sqrtpi_kernel(f64::from_bits(input)).unwrap().to_bits(), expected);
        }
    }
}
