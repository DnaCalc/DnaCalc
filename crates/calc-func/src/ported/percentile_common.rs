use crate::value::WorksheetErrorCode;
pub fn percentile_inc_kernel(values: &mut [f64], k: f64) -> Result<f64, WorksheetErrorCode> {
    if values.is_empty() {
        return Err(WorksheetErrorCode::Num);
    }
    if !(0.0..=1.0).contains(&k) {
        return Err(WorksheetErrorCode::Num);
    }
    values.sort_by(|a, b| crate::ported::real_policy::value_order(*a, *b));
    if values.len() == 1 {
        return Ok(values[0]);
    }
    // `k * (n - 1)` stored, then `1 +` it on the x87 and stored (Excel 16.0.20625, lane fxd1
    // 2026-12-11: k = 2^-53 + 2^-70 between two values answers the lower one, which a binary64
    // sum does not; PERCENTILE(6 values, 0.705) needs the product stored before the sum).
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul};
    let rank = excel_x87_add(1.0, excel_x87_mul(k, values.len() as f64 - 1.0));
    interpolate_sorted(values, rank)
}

pub fn percentile_exc_kernel(values: &mut [f64], k: f64) -> Result<f64, WorksheetErrorCode> {
    if values.is_empty() {
        return Err(WorksheetErrorCode::Num);
    }
    values.sort_by(|a, b| crate::ported::real_policy::value_order(*a, *b));
    let rank = crate::ported::excel_numeric::excel_x87_mul(k, values.len() as f64 + 1.0);
    if rank < 1.0 || rank > values.len() as f64 {
        return Err(WorksheetErrorCode::Num);
    }
    interpolate_sorted(values, rank)
}

fn interpolate_sorted(values: &[f64], rank: f64) -> Result<f64, WorksheetErrorCode> {
    let lower_index = rank.floor() as usize;
    let upper_index = rank.ceil() as usize;
    if lower_index == 0
        || upper_index == 0
        || lower_index > values.len()
        || upper_index > values.len()
    {
        return Err(WorksheetErrorCode::Num);
    }
    crate::ported::rank_common::chosen_place(values, lower_index - 1)?;
    let lower = values[lower_index - 1];
    let upper = values[upper_index - 1];
    // Two equal neighbours are that value, one past the double range too, which is no number to
    // interpolate (Excel 16.0.20625, sweep280 stats overflow, B1 = ROUND(8E+307*2,-308):
    // `=PERCENTILE(VSTACK(B1,B1),0.5)` is B1); for other numbers it is what interpolation gives.
    if lower_index == upper_index || crate::ported::real_policy::value_order(lower, upper).is_eq() {
        return Ok(lower);
    }
    // The difference, the step `fraction * (upper - lower)` and the sum are x87 operations each
    // stored to binary64; a subnormal stored step is +0, a subnormal sum is kept (Excel
    // 16.0.20625, lane fxd1 2026-12-11: fuzz seed 1211001 1,309 of 1,309, 4,000 random rows,
    // 300 rows where only the difference's double rounding decides, and the subnormal
    // PERCENTILE, PERCENTILE.EXC, QUARTILE and AGGREGATE rows).
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul, excel_x87_sub};
    let step = excel_x87_mul(rank - lower_index as f64, excel_x87_sub(upper, lower));
    let step = if step.is_subnormal() { 0.0 } else { step };
    // A value past the double range (a NaN, `value_order`) is chosen at its own rank and is no
    // number to interpolate: #NUM! (Excel 16.0.20625, sweep280 stats overflow, B1 =
    // ROUND(8E+307*2,-308): `=PERCENTILE(VSTACK(B1,1,2),0.5)` is 2, `=QUARTILE(VSTACK(B1,1,2),1)`
    // 1.5, `=MEDIAN(B1,1)` #NUM!).
    let value = excel_x87_add(lower, step);
    if value.is_nan() {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentile_inc_interpolates_seed_lane() {
        let mut values = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(percentile_inc_kernel(&mut values, 0.3), Ok(2.2));
    }

    /// Excel 16.0.20625 (sweep rows PERCENTILE-12482017176666915465 and -11620168510791269815,
    /// lane fxd1 2026-12-11): a subnormal interpolation step is +0, a subnormal sum is kept.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentile_subnormal_step_is_zero_and_subnormal_sum_is_kept() {
        let m = f64::MIN_POSITIVE;
        let lower = f64::from_bits(0x8031_fa18_2c40_c60d);
        let mut values = vec![0.5, m, 9_007_199_254_740_991.0, lower, 1e300, -m, 0.0001];
        assert_eq!(percentile_inc_kernel(&mut values, 1e-7).map(f64::to_bits), Ok(0x8031_fa18_2c40_c60d));
        let mut values = vec![lower, 0.1, -m];
        assert_eq!(percentile_inc_kernel(&mut values, 1e-4).map(f64::to_bits), Ok(0x8031_fa18_2c40_c60d));
        assert_eq!(percentile_inc_kernel(&mut vec![-m, 2.0 * m], 0.25), Ok(-m));
        assert_eq!(percentile_inc_kernel(&mut vec![m, 2.0 * m], 0.3), Ok(m));
        assert_eq!(percentile_inc_kernel(&mut vec![-m, m], 0.75).map(f64::to_bits), Ok(0x0008_0000_0000_0000));
        assert_eq!(percentile_inc_kernel(&mut vec![-4.0 * m, 0.0], 0.8).map(f64::to_bits), Ok(0x800c_cccc_cccc_cccc));
        assert_eq!(percentile_exc_kernel(&mut vec![m, 2.0 * m], 0.533_333_333_333_333_3), Ok(m));
        assert_eq!(percentile_exc_kernel(&mut vec![-m, 2.0 * m], 0.5).map(f64::to_bits), Ok(0x0008_0000_0000_0000));
    }

    /// Excel 16.0.20625 (fuzz seed 1211001 rows fxd1-PERCENTILE-00001 and -00002; rank rows
    /// asked by lane fxd1 2026-12-11): the rank, difference, step and sum are x87 statements.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentile_rank_and_step_are_double_rounded() {
        let row = |first: u64| vec![f64::from_bits(first), 0.1, 1e-4, f64::from_bits(0xbe7a_d7f2_9abc_af48)];
        let k = f64::from_bits(0x3cd2_03af_9ee7_5617);
        assert_eq!(percentile_inc_kernel(&mut row(0xc024_0000_0000_0000), k).map(f64::to_bits), Ok(0xc023_ffff_ffff_ffee));
        assert_eq!(percentile_inc_kernel(&mut row(0xc024_0000_0000_0010), k).map(f64::to_bits), Ok(0xc023_ffff_ffff_fffe));
        let pair = || vec![0.0, 1e10];
        assert_eq!(percentile_inc_kernel(&mut pair(), 2f64.powi(-53) + 2f64.powi(-70)), Ok(0.0));
        assert_eq!(percentile_inc_kernel(&mut pair(), 3.0 * 2f64.powi(-53) - 2f64.powi(-70)), Ok(4.440892098500626e-6));
        let mut six = vec![-56799735.94464394, -72.92379702154983, 5.08965491867338e-7, 4.119907428799743e-5, 10.119957674900675, 51028328140.505455];
        assert_eq!(percentile_inc_kernel(&mut six, 0.705).map(f64::to_bits), Ok(0x4015_4082_6084_c052));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentile_exc_interpolates_seed_lane() {
        let mut values = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let got = percentile_exc_kernel(&mut values, 0.3).unwrap();
        assert!((got - 1.8).abs() < 1e-12);
    }
}
