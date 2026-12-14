use crate::value::WorksheetErrorCode;

pub fn fisherinv_kernel(y: f64) -> Result<f64, WorksheetErrorCode> {
    // Inverse-problem identity, live Excel 16.0 b20228: FISHERINV(y) ==
    // (EXP(2*y)-1)/(EXP(2*y)+1) on 27/27 signed rows. FISHERINV is not
    // TANH (10/27). The algebraically equal 1-2/(EXP(2*y)+1) misses (9/27).
    // Excel 16.0.20625 (dc-j9k.685): a negative y whose double overflows (y < -DBL_MAX/2) is #NUM!,
    // where the positive side saturates to 1 below.
    if (2.0 * y) == f64::NEG_INFINITY {
        return Err(WorksheetErrorCode::Num);
    }
    let e = crate::ported::excel_numeric::excel_exp(2.0 * y);
    // BUG-FUNC-027 CLASS-A6: for large positive y, e=e^(2y) overflows to +Inf and
    // the direct form gives Inf/Inf = NaN; Excel saturates to +1. The large
    // negative side already saturates to -1 via e -> 0, so only +Inf needs a guard.
    if e.is_infinite() {
        return Ok(1.0);
    }
    // The difference and the sum are stored, the quotient is the x87 one, stored (lane fzb1's
    // dc-3g2j9, Excel 16.0.20625.20174): near y = -2^-53, EXP(2y) is 1 - 2^-52 and the 64-bit
    // quotient is an exact tie of binary64 that rounds to -2^-53, where the binary64 division
    // rounds the other way; at y = 0.0434 the stored e + 1 decides the last bit.
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_sub};
    Ok(excel_x87_div(excel_x87_sub(e, 1.0), excel_x87_add(e, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// dc-3g2j9 (lane fzb1's deep fuzzer and designed set, Excel 16.0.20625.20174, each row asked
    /// alone): next to -2^-53 Excel answers -2^-53 exactly, and one row above.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fisherinv_ratio_is_the_x87_quotient() {
        let minus_half_epsilon: f64 = -1.110_223_024_625_156_5e-16;
        for y in [
            -9.881_513_358_620_506e-17,
            -1.016_133_495_448_447_1e-16,
            -1.110_223_024_625_156_5e-16,
            -1.110_223_024_625_160_5e-16,
            -1.110_223_024_625_160_2e-16,
            -1.110_223_024_625_16e-16,
            -1.110_223_024_625_159_7e-16,
        ] {
            assert_eq!(fisherinv_kernel(y).unwrap().to_bits(), minus_half_epsilon.to_bits(), "FISHERINV({y:e})");
        }
        assert_eq!(fisherinv_kernel(0.043_365_452_209_513_05).unwrap(), 0.043_338_288_828_686_94);
    }

    // BUG-FUNC-027 CLASS-A6: live Excel 16.0 b20026 FISHERINV(817.81)=1.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fisherinv_saturates_at_large_argument() {
        assert_eq!(fisherinv_kernel(817.81), Ok(1.0));
        assert_eq!(fisherinv_kernel(714.11), Ok(1.0));
        // Large negative saturates to -1 through the existing formula (e -> 0).
        assert_eq!(fisherinv_kernel(-817.81), Ok(-1.0));
    }

    /// dc-j9k.685, Excel 16.0.20625: the boundary is exactly where 2*y overflows.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fisherinv_negative_doubling_overflow_is_num() {
        assert_eq!(fisherinv_kernel(f64::MAX), Ok(1.0));
        assert_eq!(fisherinv_kernel(-f64::MAX), Err(WorksheetErrorCode::Num));
        assert_eq!(fisherinv_kernel(-1e308), Err(WorksheetErrorCode::Num));
        assert_eq!(fisherinv_kernel(-f64::MAX / 2.0), Ok(-1.0));
        assert_eq!(fisherinv_kernel(-8.9e307), Ok(-1.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fisherinv_interior_follows_worksheet_exp_identity() {
        let y = 0.5_f64;
        let e = crate::ported::excel_numeric::excel_exp(2.0 * y);
        assert_eq!(fisherinv_kernel(y), Ok((e - 1.0) / (e + 1.0)));
    }
}
