use crate::value::WorksheetErrorCode;

pub fn standardize_kernel(x: f64, mean: f64, stdev: f64) -> Result<f64, WorksheetErrorCode> {
    if stdev <= 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    let difference = x - mean;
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
}
