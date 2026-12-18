use crate::ported::excel_numeric::{
    excel_x87_add as add, excel_x87_div as div, excel_x87_mul as mul, excel_x87_sub as sub,
};
use crate::value::WorksheetErrorCode;

/// The stored mean, the stored two-pass sum of squared deviations, and whether any
/// arithmetic step overflowed.
///
/// Live Excel 16.0 b20625 (dc-j9k.576..580, 30/30 across SKEW, SKEW.P, KURT):
/// when an intermediate addition, subtraction, or squaring overflows during Pass 1
/// or Pass 2, Excel substitutes 0.0 and latches overflow, continuing the loop.
/// After dividing by the variance divisor, a zero or subnormal variance returns
/// `#DIV/0!` ahead of the latched overflow; otherwise the latched overflow returns
/// `#NUM!`.
fn stored_moments(values: &[f64]) -> (f64, f64, bool) {
    let mut overflowed = false;
    let mut latch = |v: f64| -> f64 {
        if v.is_finite() {
            v
        } else {
            overflowed = true;
            0.0
        }
    };
    let sum = values.iter().fold(0.0, |sum, &value| latch(add(sum, value)));
    let avg = div(sum, values.len() as f64);
    let sumsq = values.iter().fold(0.0, |sum, &value| {
        let delta = latch(sub(value, avg));
        let sq = latch(mul(delta, delta));
        let sq = if sq.is_subnormal() { 0.0 } else { sq };
        latch(add(sum, sq))
    });
    (avg, sumsq, overflowed)
}

fn moment_variance(sumsq: f64, divisor: f64, overflowed: bool) -> Result<f64, WorksheetErrorCode> {
    let variance = div(sumsq, divisor);
    if !variance.is_normal() {
        Err(WorksheetErrorCode::Div0)
    } else if overflowed {
        Err(WorksheetErrorCode::Num)
    } else {
        Ok(variance)
    }
}

pub(crate) fn kurt_kernel(values: &[f64]) -> Result<f64, WorksheetErrorCode> {
    if values.len() < 4 {
        return Err(WorksheetErrorCode::Div0);
    }
    let (avg, sumsq, overflowed) = stored_moments(values);
    let n = values.len() as f64;
    // Every operation is stored from the x87: the two-pass sum of squares, its square root, each
    // z, the square of z squared, the running sum, and the coefficient before the product. All
    // 4,508 bank rows; the division after the product holds 3,212.
    let deviation =
        crate::ported::excel_numeric::excel_sqrt_staged(moment_variance(sumsq, n - 1.0, overflowed)?);
    let fourths = values.iter().fold(0.0, |sum, &value| {
        let z = div(sub(value, avg), deviation);
        let square = mul(z, z);
        add(sum, mul(square, square))
    });
    let coefficient = div(mul(n, n + 1.0), mul(mul(n - 1.0, n - 2.0), n - 3.0));
    let offset = div(mul(3.0, mul(n - 1.0, n - 1.0)), mul(n - 2.0, n - 3.0));
    let result = sub(mul(coefficient, fourths), offset);
    if result.is_finite() {
        Ok(result)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

// A pair of opposite large observations can cancel exactly, leaving only
// the small observations' cubes. Excel drops each subnormal cube before
// adding it, then flushes the final product or quotient too (dc-n05z9).
fn standardized_cubes(values: &[f64], avg: f64, deviation: f64) -> f64 {
    use super::paired_stats_common::{div, mul};
    values.iter().fold(0.0, |sum, &value| {
        let z = div(sub(value, avg), deviation);
        add(sum, mul(mul(z, z), z))
    })
}

pub(crate) fn skew_kernel(values: &[f64]) -> Result<f64, WorksheetErrorCode> {
    if values.len() < 3 {
        return Err(WorksheetErrorCode::Div0);
    }
    let (avg, sumsq, overflowed) = stored_moments(values);
    let n = values.len() as f64;
    let deviation =
        crate::ported::excel_numeric::excel_sqrt_staged(moment_variance(sumsq, n - 1.0, overflowed)?);
    let cubes = standardized_cubes(values, avg, deviation);
    // F1 (dc-8dq): the factor n/((n-1)(n-2)) first, then times the sum, as Excel's SKEW gives
    // SKEW(1,2,3,5) (the catalogue oracle's capture); n*sum/((n-1)(n-2)) is one ulp above it.
    let result = super::paired_stats_common::mul(div(n, mul(n - 1.0, n - 2.0)), cubes);
    if result.is_finite() {
        Ok(result)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

pub(crate) fn skew_p_kernel(values: &[f64]) -> Result<f64, WorksheetErrorCode> {
    if values.len() < 3 {
        return Err(WorksheetErrorCode::Div0);
    }
    // The same stored x87 stages as SKEW, with the population divisor n (dc-j9k.520).
    let (avg, sumsq, overflowed) = stored_moments(values);
    let n = values.len() as f64;
    let deviation =
        crate::ported::excel_numeric::excel_sqrt_staged(moment_variance(sumsq, n, overflowed)?);
    let cubes = standardized_cubes(values, avg, deviation);
    let result = super::paired_stats_common::div(cubes, n);
    if result.is_finite() {
        Ok(result)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

pub(crate) fn steyx_kernel(pairs: &[(f64, f64)]) -> Result<f64, WorksheetErrorCode> {
    if pairs.is_empty() {
        return Err(WorksheetErrorCode::Div0);
    }
    use crate::ported::excel_numeric::excel_sqrt_staged;
    // STEYX shares SLOPE's product and quotient underflow rule (dc-tq3mr).
    // Individually subnormal squares disappear before summing, and a
    // subnormal residual variance disappears before the square root.
    use crate::ported::paired_stats_common::{div, mul};
    // Excel 16.0.20625 (fz10, dc-j9k.778; 6,000 wide-range rows 31 -> 0 differing, 6,000 wide-range hard rows with
    // powers of two and integers 65 -> 0, 4,000 near-exact fits 816 -> 0): every sum, product, difference and quotient is
    // stored (x87 double rounding), and a negative residual is #NUM! however small (the old |sse| < 1e-12 clamp to 0
    // answered a value where Excel answers #NUM!, or a different tiny value).
    let n = pairs.len() as f64;
    let mean_x = div(pairs.iter().fold(0.0, |acc, (x, _)| add(acc, *x)), n);
    let mean_y = div(pairs.iter().fold(0.0, |acc, (_, y)| add(acc, *y)), n);
    let mut sum_x2 = 0.0;
    let mut sum_y2 = 0.0;
    let mut sum_xy = 0.0;
    for (x, y) in pairs {
        let dx = sub(*x, mean_x);
        let dy = sub(*y, mean_y);
        sum_x2 = add(sum_x2, mul(dx, dx));
        sum_y2 = add(sum_y2, mul(dy, dy));
        sum_xy = add(sum_xy, mul(dx, dy));
    }
    if !(sum_x2.is_finite() && sum_y2.is_finite() && sum_xy.is_finite()) {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel (dc-j9k.762): the overflow check comes before the short-sample #DIV/0!.
    if pairs.len() < 3 || sum_x2 == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    // The residual is divided by n - 2 before it is checked, so one whose quotient is below the
    // normal range is +0 rather than negative (Excel 16.0.20625, lane cf-stats: STEYX of
    // y = {-0.75,-0.75,0.25,0.5}*2^-511 over x = {1,1,4,4}, whose residual is -2.8e-308, is 0).
    let variance = div(sub(sum_y2, div(mul(sum_xy, sum_xy), sum_x2)), n - 2.0);
    if variance < 0.0 || variance.is_nan() {
        return Err(WorksheetErrorCode::Num);
    }
    let result = excel_sqrt_staged(variance);
    if result.is_finite() {
        Ok(result)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

pub(crate) fn trimmean_kernel(values: &mut [f64], percent: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub};
    // A percent of 1 is #NUM! too, though Microsoft's page names only one above 1 (Excel
    // 16.0.20430, 2026-10-25, dc-6au: `=TRIMMEAN(A1:A3,1)` #NUM!, `=TRIMMEAN(A1:A3,0.9999999999)` 2).
    if !(0.0..1.0).contains(&percent) {
        return Err(WorksheetErrorCode::Num);
    }
    if values.is_empty() {
        return Err(WorksheetErrorCode::Num);
    }
    // A number past the double range orders past every other (`value_order`), so it is trimmed
    // as the largest, and kept it makes the mean no number: #NUM! (Excel 16.0.20625, sweep280
    // stats overflow: `=TRIMMEAN(VSTACK(B1,1,2),0.5)` with B1 = ROUND(8E+307*2,-308)).
    let order = crate::ported::real_policy::value_order;
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| order(*a, *b));
    // The product is an x87 one, as every later step is (Excel 16.0.20625, sweep280 T14, 2026-12-17:
    // of 8,191 values at a percent whose exact product is just below 3,072 Excel cuts 1,536 at each end).
    let to_trim = excel_x87_mul(percent, values.len() as f64).floor() as usize;
    let each_side = to_trim / 2;
    if each_side * 2 >= values.len() {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel adds, in the values' own order (dc-j9k: 20 of 20 TRIMMEAN readings in the catalogue
    // oracle's sheet dcj9k_statistics; the sorted sum matched 18), every value between the first
    // and the last kept value inclusive, then subtracts the copies of those two values that
    // belong to the trimmed ends: the low one's, then the high one's. Each step is an x87
    // operation stored to binary64, and the division by the count is on the x87 (Excel
    // 16.0.20625, lane fxd1 2026-12-11: sweep rows of dc-l5o5m; 2,692 of 2,692 random trimmed rows
    // with repeated values, where skipping one occurrence of each trimmed value read 2,634).
    // Unlike AVERAGE, the sum keeps a cancelled last addition: {2^53 - 1, -2^53} at 0 is -0.5
    // (1,500 cancellation-rich rows; AVERAGE's final adjustment read 1,479).
        let (low, high) = (sorted[each_side], sorted[sorted.len() - 1 - each_side]);
    let mut total = 0.0;
    for &value in values.iter() {
        if order(low, value).is_le() && order(value, high).is_le() {
            total = excel_x87_add(total, value);
        }
    }
    let surplus_low = sorted[..each_side].iter().filter(|&&v| order(v, low).is_eq()).count();
    let surplus_high = sorted[sorted.len() - each_side..].iter().filter(|&&v| order(v, high).is_eq()).count();
    for _ in 0..surplus_low {
        total = excel_x87_sub(total, low);
    }
    for _ in 0..surplus_high {
        total = excel_x87_sub(total, high);
    }
    // A subnormal mean is +0, as Excel's division stores it (Excel 16.0.20625, lane fxd1
    // 2026-12-11: TRIMMEAN({-1E300, 1E300, DBL_MIN}, 1E-307) and ({-1, 1, 2 DBL_MIN}, 0) are 0).
    let mean = excel_x87_div(total, (values.len() - 2 * each_side) as f64);
    Ok(if mean.is_subnormal() { 0.0 } else { mean })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Excel 16.0.20625 (lane fxd1, 2026-12-11): the sweep row of dc-l5o5m (x87 sum), four equal
    /// values (the surplus copies are subtracted from the sum of all four) and a row whose low
    /// cut value repeats.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trimmean_sums_between_the_cuts_and_subtracts_the_surplus_copies() {
        let b = f64::from_bits;
        let mut sweep = [0xc021abafe793975e, 0x3f0c6e9a5aa9f029, 0xbf6d4acaf665b7ff].map(b);
        assert_eq!(trimmean_kernel(&mut sweep, b(0x3fd92c845d90a706)).map(f64::to_bits), Ok(0xc00791fca0d0896b));
        let mut equal = [b(0xc1601048d2c1c5dd); 4];
        assert_eq!(trimmean_kernel(&mut equal, 0.875112006244901).map(f64::to_bits), Ok(0xc1601048d2c1c5de));
        let (a, c, d) = (b(0xc08853313be22e5e), b(0x4074087ae147ae14), b(0xc01b4e923749b60e));
        let mut repeated = [a, c, d, a, a, d];
        assert_eq!(trimmean_kernel(&mut repeated, 0.5).map(f64::to_bits), Ok(0xc07889ce6050c1cb));
        let mut subnormal = [-1.0, 1.0, 2.0 * f64::MIN_POSITIVE];
        assert_eq!(trimmean_kernel(&mut subnormal, 0.0).map(f64::to_bits), Ok(0));
    }

    /// Excel 16.0.20625 (lane fxd1, 2026-12-11, Touchstone): TRIMMEAN keeps a cancelled last
    /// addition, which AVERAGE would set to 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trimmean_keeps_a_cancelled_last_addition() {
        let p = 2f64.powi(53);
        let mut seven = [-1e10, -0.001, 1e-4, 1e-15, 1e10, p - 1.0, -p];
        assert_eq!(trimmean_kernel(&mut seven, 0.0).map(f64::to_bits), Ok(0xbfc2492492492492));
        let mut three = [3.0, p - 1.0, -p];
        assert_eq!(trimmean_kernel(&mut three, 0.0).map(f64::to_bits), Ok(0x3fe5555555555555));
        let mut pair = [-(p - 1.0), p];
        assert_eq!(trimmean_kernel(&mut pair, 0.5).map(f64::to_bits), Ok(0x3fe0000000000000));
        let mut ones = [1.0, 1.0 + 2f64.powi(-50), -1.0, -1.0];
        assert_eq!(trimmean_kernel(&mut ones, 0.0).map(f64::to_bits), Ok(0x3cb0000000000000));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_576_580_moment_overflow_reports_num_when_remaining_variance_is_normal() {
        // Live Excel 16.0 b20625 (Touchstone ng6, 30/30 across SKEW, SKEW.P, KURT):
        // Pass 1/Pass 2 overflows substitute 0.0 and latch overflow; if the final
        // variance is subnormal/zero Excel returns #DIV/0!, otherwise #NUM!.
        for (vals, expected) in [
            (vec![1e308, 1e308, 1.0, 1.0], Err(WorksheetErrorCode::Num)),
            (vec![1e308, 1e308, 0.0, 0.0], Err(WorksheetErrorCode::Div0)),
            (vec![1e308, 1e308, 1e-154, -1e-154], Err(WorksheetErrorCode::Div0)),
            (vec![1e308, 1e308, 2.2e-154, -2.2e-154], Err(WorksheetErrorCode::Num)),
            (vec![1e154, -1e154, 0.0, 3e-154], Err(WorksheetErrorCode::Div0)),
            (vec![1e154, -1e154, 0.0, 1e-153], Err(WorksheetErrorCode::Num)),
            (vec![1e154, -1e154, 1e153, 1e153], Err(WorksheetErrorCode::Num)),
            (vec![0.0, 1.0, 1e154, -1e154], Err(WorksheetErrorCode::Div0)),
            (vec![1e154, -1e154, 0.0, 1.0], Err(WorksheetErrorCode::Num)),
            (vec![-1e308, 1e308, 1e308, 1e308], Err(WorksheetErrorCode::Div0)),
        ] {
            assert_eq!(skew_kernel(&vals), expected, "SKEW({vals:?})");
            assert_eq!(skew_p_kernel(&vals), expected, "SKEW.P({vals:?})");
            assert_eq!(kurt_kernel(&vals), expected, "KURT({vals:?})");
        }
        // Exact divisor boundary: 8e-308 / 3 is normal (#NUM! for SKEW/KURT) while
        // 8e-308 / 4 is subnormal (#DIV/0! for SKEW.P) in live Excel 16.0 b20625.
        let split = [1e308, 1e308, 2e-154, -2e-154];
        assert_eq!(skew_kernel(&split), Err(WorksheetErrorCode::Num));
        assert_eq!(kurt_kernel(&split), Err(WorksheetErrorCode::Num));
        assert_eq!(skew_p_kernel(&split), Err(WorksheetErrorCode::Div0));
        // Representative from dc-j9k.577 (arity=3):
        let rep_577 = [
            f64::from_bits(0xffefffffffffffff),
            f64::from_bits(0x3f50624dd2f1a9fc),
            f64::from_bits(0x2b2bff2ee48e0530),
            f64::from_bits(0x0000000000000000),
            f64::from_bits(0x54b249ad2594c37d),
            f64::from_bits(0x7e37e43c88007689),
            f64::from_bits(0xbff0000000000000),
            f64::from_bits(0x3f1a36e2eb1c432d),
            f64::from_bits(0xffefffffffffffff),
            f64::from_bits(0x3f50624dd2f1a9fc),
        ];
        assert_eq!(skew_kernel(&rep_577), Err(WorksheetErrorCode::Num));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_5ab9a_dc_yk472_moment_overflow_bands_and_subnormal_squares_match_excel() {
        // dc-5ab9a: Excel 16.0.20625 KURT(1, 2, 3, x) and SKEW(1, 2, 3, x) alternating bands:
        // x <= 1e154 finite; 1.585e154 #DIV/0!; 2.0e154..2.8e154 #NUM!; 3.16e154, 3.55e154 #DIV/0!;
        // 3.98e154..5.0e154 #NUM!; >= 5.62e154 #DIV/0!.
        assert!(kurt_kernel(&[1.0, 2.0, 3.0, 1e154]).is_ok());
        assert!(skew_kernel(&[1.0, 2.0, 3.0, 1e154]).is_ok());
        for (x, expected) in [
            (1.585e154, Err(WorksheetErrorCode::Div0)),
            (2.0e154, Err(WorksheetErrorCode::Num)),
            (2.8e154, Err(WorksheetErrorCode::Num)),
            (3.16e154, Err(WorksheetErrorCode::Div0)),
            (3.55e154, Err(WorksheetErrorCode::Div0)),
            (3.98e154, Err(WorksheetErrorCode::Num)),
            (5.0e154, Err(WorksheetErrorCode::Num)),
            (5.62e154, Err(WorksheetErrorCode::Div0)),
        ] {
            assert_eq!(kurt_kernel(&[1.0, 2.0, 3.0, x]), expected, "KURT(1,2,3,{x:e})");
            assert_eq!(skew_kernel(&[1.0, 2.0, 3.0, x]), expected, "SKEW(1,2,3,{x:e})");
        }
        // dc-yk472: Excel 16.0.20625 [a, -a, b] overflow bands for SKEW.P and SKEW.
        for (vals, expected) in [
            ([1e154, -1e154, 1.0], Err(WorksheetErrorCode::Num)),
            ([1e154, -1e154, 0.0], Err(WorksheetErrorCode::Div0)),
            ([1e155, -1e155, 1e155], Err(WorksheetErrorCode::Div0)),
            ([1e154, -1e154, 1e154], Err(WorksheetErrorCode::Num)),
        ] {
            assert_eq!(skew_p_kernel(&vals), expected, "SKEW.P({vals:?})");
            assert_eq!(skew_kernel(&vals), expected, "SKEW({vals:?})");
        }
        // dc-yk472: Excel 16.0.20625 flushes subnormal squared deviations (delta^2) to 0.0.
        let got = skew_p_kernel(&[1e-154, 2e-154, 5e-154]).unwrap().to_bits();
        assert_eq!(
            got, 0x3fe2_48d2_df7b_d583,
            "SKEW.P(1e-154, 2e-154, 5e-154) got {got:#018x}, expected 0x3fe248d2df7bd583"
        );
    }

    /// Excel 16.0.20625 (fz10, dc-j9k.778; Touchstone): STEYX stores every sum, product and quotient, and a negative residual is
    /// #NUM! however small. Rows are (y bits, x bits, Excel bits): three wide-range rows one ulp off before, and the sweep's
    /// 2^52 row.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn steyx_stores_every_stage_and_a_negative_residual_is_num_dc_j9k_778() {
        let b = f64::from_bits;
        let rows: [(&[u64], &[u64], u64); 4] = [
            (&[0xbd50000000000000, 0x3db6e20154a5b25b, 0xc000000000000000, 0xc022000000000000, 0xc340000000000000, 0x40138e4b1f988a7c, 0x424e431aba185780, 0xc350000000000000], &[0x416cfa8d06a474ff, 0x3ed93b1e6351e66c, 0x4084702fb671b636, 0x405460beb5387c11, 0x4022000000000000, 0xbff0000000000000, 0x40916f8d8fdc6311, 0xc006401c57424aea], 0x43392d69ef8989b3),
            (&[0x4000000000000000, 0xc014000000000000, 0x41db2df4b537ce92, 0xc1f0000000000000, 0xbc223537c0440320, 0xc1dbb90a49ac57d9], &[0xc250000000000000, 0xbc40000000000000, 0xc000000000000000, 0x3de0000000000000, 0x4370000000000000, 0xc1188bc7328d5d6a], 0x41e1443990d532c4),
            (&[0x4010000000000000, 0x4008000000000000, 0xc0527037e76b453b, 0xc370000000000000, 0xbf7832cb35f720ba], &[0xc273309afd26788a, 0x401c000000000000, 0xbf617cdd9a83b7ba, 0xbf2cadd82f7ee541, 0x4022000000000000], 0x43600000000011c8),
            (&[0xc340000000000000, 0xc000000000000000, 0, 0x2b2bff2ee48e0530, 0xbf1a36e2eb1c432d], &[0xbfb999999999999a, 0x3f847ae147ae142a, 0x3ff0000000000000, 0x3cd203af9ee75616, 0x54b249ad2594c37d], 0x4330000000000000),
        ];
        for (ys, xs, excel) in rows {
            let pairs: Vec<(f64, f64)> = xs.iter().zip(ys).map(|(x, y)| (b(*x), b(*y))).collect();
            assert_eq!(steyx_kernel(&pairs).unwrap().to_bits(), excel);
        }
        // A near-exact fit whose residual comes out slightly negative: Excel #NUM! (the old clamp answered 0).
        let ys = [0xc014000000000000_u64, 0x3fea3d70a3d70a40, 0xbfd5555555555558, 0xc010000000000000, 0xc00a1b4e81b4e81b, 0xc00f0369d0369d03];
        let xs = [0xc022000000000000_u64, 0x4020eb851eb851ec, 0x4014000000000000, 0xc018000000000000, 0xc00e51eb851eb852, 0xc016851eb851eb85];
        let pairs: Vec<(f64, f64)> = xs.iter().zip(ys).map(|(x, y)| (b(*x), b(y))).collect();
        assert_eq!(steyx_kernel(&pairs), Err(WorksheetErrorCode::Num));
        // A fit whose residual is zero stays 0.
        let ys = [0x400a666666666666_u64, 0xc00599999999999a, 0x403b4cccccd11850];
        let xs = [0xbff0000000000000_u64, 0x3ff0000000000000, 0xc022000000000000];
        let pairs: Vec<(f64, f64)> = xs.iter().zip(ys).map(|(x, y)| (b(*x), b(y))).collect();
        assert_eq!(steyx_kernel(&pairs).unwrap(), 0.0);
    }
}
