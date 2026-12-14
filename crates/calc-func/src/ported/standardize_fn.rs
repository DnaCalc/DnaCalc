use crate::value::WorksheetErrorCode;

pub fn standardize_kernel(x: f64, mean: f64, stdev: f64) -> Result<f64, WorksheetErrorCode> {
    // A computed deviation below 2^-1026 is zero to the test, and from there a subnormal one is
    // zero to the division (Excel 16.0.20625.20174, dc-0nrwp; NUM.SUBNORMAL.DIVISOR).
    if stdev <= 0.0 || crate::catalogue::excel_hi16_zero(stdev) {
        return Err(WorksheetErrorCode::Num);
    }
    if stdev.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    // Excel 16.0.20625 (fuzz dc-j9k.757): the difference is the x87 double-rounded one (RN53(RN64(x - mean))).
    let difference = crate::ported::excel_numeric::excel_x87_sub(x, mean);
    let result = crate::ported::excel_numeric::excel_x87_div(difference, stdev);
    if !difference.is_finite() || !result.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(if result.abs() < f64::MIN_POSITIVE {
        0.0
    } else {
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn standardize_kernel_seed_lane_matches_excel_probe() {
        assert_eq!(standardize_kernel(42.0, 40.0, 1.5), Ok(4.0 / 3.0));
        assert_eq!(
            standardize_kernel(42.0, 40.0, 0.0),
            Err(WorksheetErrorCode::Num)
        );
    }

    /// Excel 0xa860000000000000 (dc-j9k.666): the quotient is double-rounded through precision 64.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn standardize_quotient_is_x87_double_rounded() {
        let got = standardize_kernel(
            f64::from_bits(0xe860000000000000),
            f64::from_bits(0xbfb999999999999a),
            f64::from_bits(0x7fefffffffffffff),
        );
        assert_eq!(got.map(f64::to_bits), Ok(0xa860000000000000));
    }

    /// Excel 16.0.20625 (fuzz dc-j9k.757, sweep record 00010068): the difference of a mean of -2^53 and x rounds twice
    /// (64 bits, then 53, to even), which moves the quotient up one ulp.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn standardize_difference_is_double_rounded_dc_j9k_757() {
        let got = standardize_kernel(f64::from_bits(0x4077_afff_ffff_fffc), f64::from_bits(0xc340_0000_0000_0000), f64::from_bits(0x4078_cfff_ff00_0000));
        assert_eq!(got.map(f64::to_bits), Ok(0x42b4_a27f_ae4a_e7cc));
    }
}
