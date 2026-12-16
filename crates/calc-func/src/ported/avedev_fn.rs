/// AVEDEV stores the running mean sum after x87 rounding (dc-j9k.740: 6,002 of 6,002
/// rows match Excel 16.0.20625, versus 5,994 with binary64 additions). It also stores
/// each subtraction from the mean (dc-j9k.816), each addition to the deviation sum
/// (dc-o15wq) and both divisions by the count after x87 rounding (Excel 16.0.20625, lane
/// cf-stats: over 2049 zeros and +-(2^51+827) AVEDEV is 0x427ff4047e50aeaa, the x87 quotient
/// (2^52+1654)/2051, where one rounding gives ...aeab; over 2053 zeros and +-(2^51+78) it is
/// ...b2dc, where one rounding gives ...b2db).
pub fn avedev_kernel(values: &[f64]) -> Option<f64> {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_sub};
    let (&last, prefix) = values.split_last()?;
    let n = values.len() as f64;
    // AVEDEV centres on AVERAGE's adjusted sum. Appending a numeric zero
    // moves the cancellation away from the last addition (dc-xkccw).
    let left = prefix.iter().copied().fold(0.0, excel_x87_add);
    let sum = crate::adjust_final_sum(left, excel_x87_add(left, last));
    // Both divisions flush subnormal quotients (dc-jkw0c). In particular
    // [0, MIN_POSITIVE, -2*MIN_POSITIVE] is centred on zero.
    let divide = |total: f64| {
        let quotient = excel_x87_div(total, n);
        if quotient.is_subnormal() { 0.0 } else { quotient }
    };
    let mean = divide(sum);
    let deviations = values
        .iter()
        .fold(0.0, |sum, v| excel_x87_add(sum, excel_x87_sub(*v, mean).abs()));
    Some(divide(deviations))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn avedev_deviation_sum_is_x87_double_rounded() {
        // The small deviations straddle the midpoint on opposite sides.
        // Touchstone Excel 16.0.20625.20142, dc-o15wq.
        let rows = [
            (0x3fe0000000000000, 0x3ca0010000000000, 0x3fd0000000000000),
            (0x3fe0000000000001, 0x3c9ffe0000000000, 0x3fd0000000000002),
        ];
        for (large, small, expected) in rows {
            let large = f64::from_bits(large);
            let small = f64::from_bits(small);
            assert_eq!(
                avedev_kernel(&[large, -large, small, -small]).map(f64::to_bits),
                Some(expected),
            );
        }
    }

    /// Excel 0x41870f3346f27ef0 on the 43 values of the fuzz representative (dc-j9k.740).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn avedev_mean_sum_is_x87_double_rounded() {
        let bits: [u64; 43] = [
        0xbf1123c9e70b9637, 0x4190bc2dd351d011, 0x41a349fd921c3a79, 0x3f29c6d5ca053227,
        0x410baf9aca5efa85, 0x40b3db8c308f1f54, 0xc15c900d98656488, 0x3e513a9520e21d01,
        0xc0a96717a353b640, 0x3e1901f6e4f1cb6a, 0x3eb7b7a1f354eee8, 0xc0aae2b387e7e187,
        0x412671e3141bc089, 0x3fef464532bda18d, 0x3f97559043ac57a8, 0x4178118ac80c13d9,
        0xc060a27566ed2b6b, 0x412600cc293c478a, 0x41697b0ad83155cd, 0xbe5790b5227199c8,
        0x41bf25eeb3ec20ea, 0xc06be0ff9ee003e8, 0xc01366eff54e72e7, 0x4081b89fc8d9f1f3,
        0x3e57a9c31b5b75a1, 0xc0228abab8609196, 0x3ffd9a23a34db623, 0xbf7af8a0464f22f8,
        0x4133fdefd24b8e09, 0x40f35d0ecd2bcd70, 0x3e600a94eb0a6a57, 0x3e2e643b232f392e,
        0x3e8f15e5098ec8d9, 0xbe4f6294a21c2404, 0x402cefe9dce3ce34, 0xbeb595d470a5f636,
        0x40c1539368831ee1, 0xbec944ddbff40ae6, 0x3f6472389c01d913, 0x3ea0faea49849bc4,
        0x3eb73ae0802ae2db, 0x3e43e726c1ddd8c7, 0x41b78f8ca49444ad,
        ];
        let values: Vec<f64> = bits.iter().map(|b| f64::from_bits(*b)).collect();
        assert_eq!(avedev_kernel(&values).map(f64::to_bits), Some(0x41870f3346f27ef0));
    }
}
