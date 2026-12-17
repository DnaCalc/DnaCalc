use crate::ported::chi_f_t_family::t_inv_2t_kernel;
use crate::ported::excel_numeric::excel_sqrt_staged;
use crate::ported::real_policy::excel_underflow_to_zero;
use crate::ported::variance_common::centered_variance_from_mean;
use crate::value::WorksheetErrorCode;

pub fn confidence_t_kernel(
    alpha: f64,
    standard_dev: f64,
    size: f64,
) -> Result<f64, WorksheetErrorCode> {
    if !alpha.is_finite() || !standard_dev.is_finite() || !size.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    let n = size.trunc();
    // A computed deviation below 2^-1026 is zero to the test (dc-0nrwp).
    if !(0.0 < alpha && alpha < 1.0) || standard_dev <= 0.0 || crate::catalogue::excel_hi16_zero(standard_dev) || n < 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    if n == 1.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    // Excel 20527: scale first, then multiply the quantile (512/512
    // controls; multiplying the quantile first matched 330/512).
    use crate::ported::excel_numeric::{excel_x87_div, excel_x87_mul};
    // Excel 16.0.20625 (fc5, dc-j9k.672): both the stored scale and the stored product flush when
    // subnormal (sd = DBL_MIN answers 0 at every size, where the product alone would be normal).
    use crate::ported::beta_gamma_stats_family::flush_subnormal;
    let scale = flush_subnormal(excel_x87_div(standard_dev, excel_sqrt_staged(n)));
    // Excel 16.0.20625 (fuzz dc-j9k.768): a tiny alpha at one degree of freedom is #NUM!, where
    // T.INV.2T's own flush answers #DIV/0!.
    let quantile = match t_inv_2t_kernel(alpha, n - 1.0) {
        Err(WorksheetErrorCode::Div0) => return Err(WorksheetErrorCode::Num),
        other => other?,
    };
    Ok(flush_subnormal(excel_x87_mul(scale, quantile)))
}

pub fn z_test_kernel(
    values: &[f64],
    x: f64,
    sigma: Option<f64>,
) -> Result<f64, WorksheetErrorCode> {
    // Excel checks the sample count even when a population sigma is supplied.
    if values.is_empty() {
        return Err(WorksheetErrorCode::NA);
    }
    if values.len() == 1 {
        return Err(WorksheetErrorCode::Div0);
    }
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub};
    let count = values.len() as f64;
    // Live ZTEST probes with small supplied sigma distinguish x87 rounding of both
    // the running sum and the quotient for the mean.
    // The mean is AVERAGE's: the final addition adjusted as in SUM before the division (Excel
    // 16.0.20625, lane fxd1 2026-12-11: Z.TEST fuzz seed 1211091, a sum ending 2^53 - 1 - 2^53 is 0).
    let (mut last_left, mut total) = (0.0, 0.0);
    for &value in values {
        last_left = total;
        total = excel_x87_add(total, value);
    }
    // A mean below the normal range is 0, as AVERAGE's is (Excel 16.0.20625, sweep280 2026-12-16:
    // Z.TEST of {0, 2^-1022} at x = sigma = 2^-1022 is 0.9213503964748575, z = sqrt(2); at x = 0, 0.5).
    let mean = excel_underflow_to_zero(excel_x87_div(crate::adjust_final_sum(last_left, total), count));
    let sigma = match sigma {
        // A computed sigma below 2^-1026 is zero to the test (Excel 16.0.20625, sweep280
        // 2026-12-17: Z.TEST({0,0},2^-1022,2^-1027) is #NUM!, at 2^-1026 0.5).
        Some(value) if value <= 0.0 || crate::catalogue::excel_hi16_zero(value) => {
            return Err(WorksheetErrorCode::Num);
        }
        Some(value) => value,
        None => {
            // Excel centers the sample first and flushes each subnormal square (dc-j9k.409).
            let variance = centered_variance_from_mean(
                values,
                mean,
                count - 1.0,
                excel_underflow_to_zero,
            );
            if variance == 0.0 {
                return Err(WorksheetErrorCode::Div0);
            }
            // A stored variance below the normal range reads as 0 (dc-j9k.409).
            excel_sqrt_staged(excel_underflow_to_zero(variance))
        }
    };
    if !sigma.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel stores the scaled difference before dividing by sigma and uses the
    // lower normal CDF of the resulting statistic (catalogue Z.TEST({1,5,3},2)).
    // Excel 16.0.20625 (fuzz dc-j9k.810): the product with sqrt(n) and the quotient are each stored before the next step.
    // The difference x - mean and sigma are stored values, and one below the normal range reads as
    // 0, as the mean does (Excel 16.0.20625, sweep280 2026-12-17: Z.TEST({0,0},2^-1022,2^-1023) and
    // Z.TEST({0,0},1E-300,2^-1023) are 0.5, sigma 0 making z infinite; Z.TEST({0,0},2^-1023,2^-1022)
    // and Z.TEST of {2^-1022,2^-1022} at x = 1.5 * 2^-1022 are 0.5, the difference 0).
    let difference = excel_underflow_to_zero(excel_x87_sub(x, mean));
    let z = excel_x87_div(
        excel_x87_mul(difference, excel_sqrt_staged(count)),
        excel_underflow_to_zero(sigma),
    );
    // Excel returns the midpoint when standardization overflows with a valid mean (dc-j9k.407),
    // and when it is 0 / 0 (Excel 16.0.20625, sweep280 2026-12-17: Z.TEST({0,0},0,2^-1023) is 0.5),
    // or x is past the double range (sweep280 stats overflow, B1 = ROUND(8E+307*2,-308):
    // `=Z.TEST({1;2;3},B1)` and `=Z.TEST({1;2;3},B1,1)` are 0.5; a sigma there is #NUM! above).
    if mean.is_finite() && !z.is_finite() {
        return Ok(0.5);
    }
    crate::ported::normal_log_family::norm_s_dist_kernel(z, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn confidence_t_matches_known_lane() {
        let got = confidence_t_kernel(0.05, 2.5, 50.0).unwrap();
        assert!((got - 0.7104921387393248).abs() < 1e-9);
    }

    /// Excel 16.0.20625 (fuzz dc-j9k.768, sweep record 00010856): alpha = DBL_MIN, size 2 is #NUM!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn confidence_t_tiny_alpha_at_size_two_is_num() {
        let b = f64::from_bits;
        assert_eq!(confidence_t_kernel(b(0x0010_0000_0000_0000), b(0x3f84_7ae1_4b1d_b076), 2.0), Err(WorksheetErrorCode::Num));
        // Size 1 stays #DIV/0!.
        assert_eq!(confidence_t_kernel(0.05, 1.0, 1.0), Err(WorksheetErrorCode::Div0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn confidence_t_rejects_invalid_domain() {
        assert_eq!(
            confidence_t_kernel(1.0, 2.0, 10.0),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(
            confidence_t_kernel(0.05, 0.0, 10.0),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(
            confidence_t_kernel(0.05, 2.0, 1.0),
            Err(WorksheetErrorCode::Div0)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn z_test_matches_seed_lane_with_supplied_sigma() {
        let values = [3.0, 6.0, 7.0, 8.0, 6.0];
        let got = z_test_kernel(&values, 4.0, Some(1.5)).unwrap();
        assert!((got - 0.0014345563960383074).abs() < 1e-12);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn z_test_omitted_sigma_matches_normsdist_stdev_s_identity() {
        // Live Excel 16.0 b20326 Value2: Z.TEST = NORMSDIST((x-mean)/(STDEV.S/√n)).
        assert_eq!(
            z_test_kernel(&[1.0, 2.0, 3.0, 4.0, 5.0], 4.0, None)
                .unwrap()
                .to_bits(),
            0x3fed7bb3d3a08445
        );
        assert_eq!(
            z_test_kernel(&[10.0, 12.0, 15.0, 11.0], 13.0, None)
                .unwrap()
                .to_bits(),
            0x3fea53ce6913b61a
        );
        assert_eq!(
            z_test_kernel(&[1.0, 2.0, 3.0, 4.0, 5.0], 4.0, Some(2.0))
                .unwrap()
                .to_bits(),
            0x3febc87d3294a339
        );
    }

    /// Excel 16.0.20625 (fuzz dc-j9k.810, sweep record 00016414): the product of the centred mean with sqrt(n) and the
    /// quotient by sigma are each stored; one bit-for-bit row.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn z_test_stores_the_scaled_difference_before_dividing_dc_j9k_810() {
        let b = f64::from_bits;
        let values = [0xbf5b_a0d2_755d_21cb_u64, 0x3eb2_efef_abb2_8122, 0x411d_1f5e_0371_11e9, 0x4111_96d5_b80a_b2b5, 0x3fb8_b96f_c5b1_dd01].map(b);
        let got = z_test_kernel(&values, b(0xc022_db51_488a_33a9), None).unwrap();
        assert_eq!(got.to_bits(), 0x3fae_a5cc_d29c_e387);
    }

    /// Excel 16.0.20625 (lane fxd1, 2026-12-11, Z.TEST fuzz seed 1211091 row fxd1-Z.TEST-00001): the
    /// mean is AVERAGE's, so a sum whose last addition cancels (2^53 - 1 then -2^53) is 0, not -1.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn z_test_mean_adjusts_the_final_addition_as_average_does() {
        let b = f64::from_bits;
        let values = [
            0xc202a05f20000000_u64, 0xbf50624dd2f1a9fc, 0x3f1a36e2eb1c432d, 0x3cd203af9ee75616,
            0x4202a05f20000000, 0x433fffffffffffff, 0xc340000000000000,
        ]
        .map(b);
        let got = z_test_kernel(&values, b(0xbf847ae147ae147b), Some(b(0x3fb999999999999a))).unwrap();
        assert_eq!(got.to_bits(), 0x3fd952a182d4efdd);
    }
}
