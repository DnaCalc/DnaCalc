use crate::value::WorksheetErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PercentRankMode {
    Inclusive,
    Exclusive,
}

pub fn percentrank(
    values: &[f64],
    x: f64,
    significance: i64,
    mode: PercentRankMode,
) -> Result<f64, WorksheetErrorCode> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let order = crate::ported::real_policy::value_order;
    // One pass over the values in the order given. Below x it counts them and keeps the nearest
    // and the farthest; the farthest is replaced only by a value whose distance from x, a stored
    // difference, is larger, so once distances leave binary64 the first such value stays, and
    // the answer depends on the order of the values (Excel 16.0.20625, lane fxd1 2026-12-11:
    // 5,460 of 5,460 rows of the three names over values near +-DBL_MAX and 216 of 216
    // permutations; sweep280 stats r9 pr1 and pr2, 220 random orders). Above x it keeps the
    // nearest and the largest. Duplicates of x count apart. A number past the double range
    // orders past every other (`value_order`) and its distance is no number either (sweep280
    // stats overflow: `=PERCENTRANK({1;2;3},B1)` with B1 = ROUND(8E+307*2,-308) is #N/A,
    // `=PERCENTRANK(VSTACK(B1,1,2),1)` #NUM!).
    let (mut below, mut equal) = (0usize, 0usize);
    let mut nearest_below: Option<f64> = None;
    let mut farthest_below: Option<(f64, f64)> = None;
    let mut nearest_above: Option<f64> = None;
    let mut largest: Option<f64> = None;
    for &v in values {
        match order(v, x) {
            Less => {
                below += 1;
                nearest_below = Some(nearest_below.map_or(v, |n| if order(v, n) == Greater { v } else { n }));
                let distance = x - v;
                if farthest_below.is_none_or(|(_, far)| distance > far) {
                    farthest_below = Some((v, distance));
                }
            }
            Equal => equal += 1,
            Greater => {
                nearest_above = Some(nearest_above.map_or(v, |n| if order(v, n) == Less { v } else { n }));
                largest = Some(largest.map_or(v, |m| if order(v, m) == Greater { v } else { m }));
            }
        }
    }
    // x lies outside the values: none at or below it, or none at or above it.
    if below + equal == 0 || below == values.len() {
        return Err(WorksheetErrorCode::NA);
    }
    // Excel 20527 returns 1 for the only numeric member before checking
    // significance, in both inclusive and exclusive modes.
    if values.len() == 1 {
        return Ok(1.0);
    }
    if significance <= 0 {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel 20527 (dc-j9k.309, .354): 10^significance overflows from 309 places on; both rank
    // modes and the legacy name answer #DIV/0! there, after the range and single-member checks.
    if significance > 308 {
        return Err(WorksheetErrorCode::Div0);
    }
    // Distances that leave binary64: an exact hit is #NUM! when x less the farthest value
    // below, or the largest value less x, overflows. Between two values the largest less x
    // overflowing is #DIV/0!; then the nearest value below less the farthest one overflowing
    // is #DIV/0! too, and x less the farthest #NUM!.
    let beyond = |d: f64| !d.is_finite();
    let far = farthest_below.map(|(v, _)| v);
    let span_above = largest.map_or(0.0, |m| m - x);
    let span_below = far.map_or(0.0, |f| x - f);
    let base = if equal > 0 {
        if beyond(span_below) || beyond(span_above) {
            return Err(WorksheetErrorCode::Num);
        }
        // An exact hit on duplicates ranks the first of them: the count strictly below
        // (Excel 16.0 b20625, dc-j9k.589).
        exact_rank(below, values.len(), mode)
    } else {
        let (Some(lower_x), Some(upper_x), Some(far)) = (nearest_below, nearest_above, far) else {
            unreachable!("x lies between two values");
        };
        if beyond(span_above) || beyond(lower_x - far) {
            return Err(WorksheetErrorCode::Div0);
        }
        if beyond(span_below) {
            return Err(WorksheetErrorCode::Num);
        }
        // The neighbour span divides, and one that is no normal number is #DIV/0!, as the `/`
        // operator's divisor below the normal range is: beyond binary64 (Excel 16.0.20625, fuzz
        // dc-j9k.771, PERCENTRANK.INC of {-MAX, 1e301} at 2^33) or subnormal (sweep280 stats,
        // q = 2^-1022: `=PERCENTRANK.INC(HSTACK(q,(1+2^-50)*q),(1+2^-51)*q)`,
        // `=PERCENTRANK.EXC(..)` of the same and `=PERCENTRANK.INC(HSTACK(0,1.5*q-q),1.25*q-q)`).
        if !(upper_x - lower_x).is_normal() {
            return Err(WorksheetErrorCode::Div0);
        }
        // The interpolated rank is `first / den + fraction * (1 / den)` in binary64, with the
        // step `1 / (n + 1)` (exclusive) or `1 / (n - 1)` (inclusive), `first` the rank of the
        // value below and the fraction `(x - lower) / (upper - lower)` (Excel 16.0.20625, lane
        // fxd1 2026-12-11: 15,000 of 15,000 random rows of the three names at 15 to 110 places;
        // the x87 form of dc-j9k.716 read 14,934 once the reading of `rank * 10^places` below
        // was in place).
        let (first, den) = match mode {
            PercentRankMode::Inclusive => ((below - 1) as f64, values.len() as f64 - 1.0),
            PercentRankMode::Exclusive => (below as f64, values.len() as f64 + 1.0),
        };
        let fraction = (x - lower_x) / (upper_x - lower_x);
        first / den + fraction * (1.0 / den)
    };
    publish_truncated(base, significance)
}

fn exact_rank(index: usize, len: usize, mode: PercentRankMode) -> f64 {
    match mode {
        PercentRankMode::Inclusive => index as f64 / (len as f64 - 1.0),
        PercentRankMode::Exclusive => (index as f64 + 1.0) / (len as f64 + 1.0),
    }
}

/// The rank truncated to `places` decimal places, as Excel publishes it. The scaled rank
/// `t = rank * POWER(10, places)` (an x87 product stored to binary64) is read to 15 significant
/// digits (the rounding functions' reading) and truncated to an integer (Excel 16.0.20625, lane
/// fxd1 2026-12-11: the 15th digit changes with `places` at 17 to 300 places for one rank, and
/// 15,000 of 15,000 random rows read the same digits; reading the rank itself read 14,361).
/// The kept digits are published as `N * POWER(10, places - k) / POWER(10, places)` for the
/// 15-digit integer `N` with `k` decimals, each operation stored to binary64 (Excel 20527,
/// dc-j9k.310/.311/.312/.355/.356). `places` counts decimal places, not significant digits (301
/// of 301 PERCENTRANK readings in the catalogue oracle's sheet dcj9k_statistics;
/// PERCENTRANK.INC(...,5.93) is 0.037).
fn publish_truncated(value: f64, places: i64) -> Result<f64, WorksheetErrorCode> {
    use crate::decimal::{Direction, ExactDecimal};
    if value == 0.0 || !value.is_finite() {
        return Ok(value);
    }
    // `places` is 1 to 308 and the rank lies in [0, 1], so the scaled rank is finite.
    let places = places as i32;
    let power = |exponent: i32| crate::ported::power_fn::power_kernel(10.0, f64::from(exponent));
    let scaled = crate::ported::excel_numeric::excel_x87_mul(value, power(places)?);
    if scaled == 0.0 {
        return Ok(value);
    }
    let reading = ExactDecimal::fifteen_x87(scaled, true);
    let kept = reading.round_at(0, Direction::TowardZero).unwrap_or(reading);
    if kept.coefficient.is_zero() {
        return Ok(0.0);
    }
    let mut kept = kept.normalized();
    kept.exponent -= places;
    // Pad to the 15 digits the reading carries.
    let length = kept.coefficient.digits().len() as i32;
    if length < 15 && kept.exponent - (15 - length) >= -places {
        kept.coefficient.times_pow10((15 - length) as u32);
        kept.exponent -= 15 - length;
    }
    // At most 15 digits, and no more integer digits than 10^places has.
    let digits: f64 = kept.coefficient.digits().parse().expect("decimal digits");
    let decimals = -kept.exponent;
    let numerator = if places > decimals {
        // The integer scaled by the 64-bit decimal chain the rounding functions publish with.
        let scaled = ExactDecimal { negative: false, coefficient: kept.coefficient.clone(), exponent: places - decimals };
        scaled.scaled_pc64_at_exponent().text().parse::<f64>().unwrap_or(f64::NAN)
    } else {
        digits
    };
    // The quotient is stored as an x87 division stores it: +0 below the normal range (Excel
    // 16.0.20625, lane cf-stats: PERCENTRANK.INC({0,1E+300},2.3E-8,308) is 0, where 2 / 10^308
    // is subnormal).
    Ok(crate::ported::real_policy::excel_underflow_to_zero(crate::ported::excel_numeric::excel_x87_div(
        numerator,
        power(places)?,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Excel 16.0.20625 (fuzz dc-j9k.771, sweep record 00010928).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_inc_span_overflow_is_div0() {
        let b = f64::from_bits;
        let mut values = vec![b(0xffef_ffff_ffff_ffff), b(0x7e37_e43c_8800_759c)];
        assert_eq!(percentrank(&values, b(0x41c0_0000_0000_0000), 3, PercentRankMode::Inclusive), Err(WorksheetErrorCode::Div0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_inc_seed_lane() {
        let mut values = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(
            percentrank(&values, 3.5, 3, PercentRankMode::Inclusive),
            Ok(0.625)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_exc_seed_lane() {
        let mut values = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(
            percentrank(&values, 3.5, 6, PercentRankMode::Exclusive),
            Ok(0.583333)
        );
    }

    /// Excel 16.0.20625 (Touchstone, fc11, dc-j9k.716): five rows read at 110 places, where the
    /// 15 digits read from `rank * 10^places` decide; the rank itself is binary64 (lane fxd1).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_716_exclusive_interpolation_reads_excels_fifteen_digits() {
        let rows: [(&[u64], u64, u64); 5] = [
            (&[0x406752aba00f9fa4, 0x407a001d94990018, 0xc03d7021706a61f0, 0x407f3d2eb3c90cc2, 0x40790913615721fc], 0x407ef46d125f2b02, 0x3fea609801eb826d),
            (&[0x406a28cbc9a3ec34, 0x4051519255d625a8, 0x407a28e7ececc778, 0x407b7ef921fe1a26, 0x4079d601383e676e], 0x407ade461a752766, 0x3fe8293f97de6314),
            (&[0xc05e21b0f7aa5938, 0xc06a9dd863170860, 0x405753171d3f8d20, 0x406e3021bcd0ad3c], 0x4055f44edd460316, 0x3fe30933ef0dfedc),
            (&[0xc07663e11708d8b2, 0x406ad0d7bd1dd9f0, 0x407bd9a1bb3594d0, 0xc073355f215564dc], 0xc074286323a8e650, 0x3fd5c7eff5e29867),
            (&[0xc0444c1613b96f28, 0x407447a4ad40536e, 0x4066f8e8b5fe8088, 0x4047e88fa2f9e680], 0x4065f7f9c806d93a, 0x3fe2d271ddb0bc02),
        ];
        for (values, x, excel) in rows {
            let mut v: Vec<f64> = values.iter().map(|b| f64::from_bits(*b)).collect();
            let got = percentrank(&v, f64::from_bits(x), 110, PercentRankMode::Exclusive).unwrap();
            assert_eq!(got.to_bits(), excel);
        }
    }

    /// Excel 16.0.20625 (lane fxd1, 2026-12-11): the 15 digits are read from `rank * 10^places`
    /// (an x87 product), the rank is binary64 `first / den + fraction * (1 / den)`, and the kept
    /// digits are divided by `10^places` on the x87. Sweep rows of dc-j9k.355 (PERCENTRANK, 50
    /// places), dc-j9k.310 (.INC, 61), the PERCENTRANK.EXC sweep rows (15) and dc-u21wx (.EXC, 10).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_reads_the_scaled_rank_and_divides_on_the_x87() {
        let b = f64::from_bits;
        let rows: [(&[u64], u64, i64, PercentRankMode, u64); 5] = [
            (&[0x4070472aff52194c, 0x40102d50b0e84900, 0x4053751be1b333a0, 0xc0615ef6f212507c, 0x40860bbf85017544],
             0x4077400000000001, 50, PercentRankMode::Inclusive, 0x3fea015dc09ea018),
            (&[0xc08521df2dacaaee, 0xc0806cc1a4fc086e, 0x405849f6b6bdd030], 0x4026000001000000, 61, PercentRankMode::Inclusive, 0x3fedc9548fb7854b),
            (&[0xc0892faf94d5f236, 0x407c9081a700c770], 0x4055400000020000, 46, PercentRankMode::Inclusive, 0x3fe692ef3dfbd862),
            (&[0xc07a96a4b31f4179, 0x40784f06e544e2de, 0x40623bb573853cc4, 0x4070ea3cf0c9bd94], 0xc016be55d71e0eef, 15, PercentRankMode::Exclusive, 0x3fd6345132c5696d),
            (&[0xbf184d51bb03627b, 0x40c3822fbadc51d1, 0xbfdd3dbf107df4e3, 0x3f9cfc8b3f136aac, 0xc0eb8cf9d7d3529e, 0x3f585e06d893a8af],
             0xbfe0000000000000, 10, PercentRankMode::Exclusive, 0x3fd249241d048c70),
        ];
        for (values, x, places, mode, excel) in rows {
            let mut v: Vec<f64> = values.iter().map(|bits| b(*bits)).collect();
            assert_eq!(percentrank(&v, b(x), places, mode).map(f64::to_bits), Ok(excel), "{values:x?}");
        }
    }

    /// Excel 16.0.20625 (fuzz seed 1211032, 648 rows; lane fxd1 grids 2026-12-11): distances
    /// beyond binary64 between x and the extreme values.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_overflowing_distances_are_errors_in_the_given_order() {
        use WorksheetErrorCode::{Div0, Num};
        let m = f64::MAX;
        let mode = PercentRankMode::Inclusive;
        let rank = |v: &[f64], x: f64| percentrank(&v.to_vec(), x, 3, mode);
        assert_eq!(rank(&[-536870912.0, 1e-100, 1e-7, 1e300, -10.0, -m], 1e300), Err(Num));
        assert_eq!(rank(&[-536870912.0, 1e-100, 1e-7, 1e300, -10.0, -m], 5e299), Err(Num));
        assert_eq!(rank(&[-m, -10.0, 1e-7, 1e300], -m), Err(Num));
        assert_eq!(rank(&[-m, -10.0, 1e-7, 1e300], -10.0).map(f64::to_bits), Ok(0x3fd5_4fdf_3b64_5a1d));
        assert_eq!(rank(&[-1e308, 0.0, m], -9e307), Err(Div0));
        assert_eq!(rank(&[-m, 0.0, 1e308], 9e307), Err(Num));
        assert_eq!(rank(&[-m, 5e307, 1e308], 7.5e307), Err(Div0));
        assert_eq!(rank(&[-1e308, -5e307, 1e308, m], 1.399e308), Err(Div0));
        assert_eq!(rank(&[-5e307, -1e308, 1e308, m], 1.399e308), Err(Num));
        assert_eq!(rank(&[-m, 1e300], -m / 2.0), Err(Div0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_truncates_default_significance_like_excel() {
        let mut values = vec![1.0, 2.0, 2.0, 4.0, 5.0];
        assert_eq!(
            percentrank(&values, 3.5, 3, PercentRankMode::Inclusive),
            Ok(0.687)
        );
    }

    /// Excel 16.0 b20625 (Touchstone, dc-j9k.589): exact hits on duplicate values take the first
    /// occurrence (count strictly less than x), while interpolation between distinct values uses
    /// the last occurrence of the lower neighbor and the first occurrence of the upper neighbor.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_589_percentrank_duplicates_exact_and_interpolated() {
        let mut v = vec![1.0, 2.0, 2.0, 3.0, 3.0];
        // dc-j9k.589 rep: binary_search_by landed on index 2 (0.5) instead of index 1 (0.25).
        assert_eq!(
            percentrank(&v.clone(), 2.0, 3, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x3fd0_0000_0000_0000
        );
        assert_eq!(
            percentrank(&v.clone(), 3.0, 3, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x3fe8_0000_0000_0000
        );
        assert_eq!(
            percentrank(&v.clone(), 2.5, 3, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x3fe4_0000_0000_0000
        );
        assert_eq!(
            percentrank(&v.clone(), 2.0, 3, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fd5_4fdf_3b64_5a1d
        );
        assert_eq!(
            percentrank(&v.clone(), 3.0, 3, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fe5_4fdf_3b64_5a1d
        );
        assert_eq!(
            percentrank(&v.clone(), 2.5, 3, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fe2_a7ef_9db2_2d0e
        );
        let mut all2 = vec![2.0, 2.0, 2.0, 2.0];
        assert_eq!(
            percentrank(&all2.clone(), 2.0, 3, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x0000_0000_0000_0000
        );
        assert_eq!(
            percentrank(&all2, 2.0, 3, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fc9_9999_9999_999a
        );
        let mut v3 = vec![1.0, 2.0, 2.0, 2.0, 5.0];
        assert_eq!(
            percentrank(&v3.clone(), 3.0, 10, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x3fea_aaaa_aaa6_15db
        );
        assert_eq!(
            percentrank(&v3, 3.0, 10, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fe7_1c71_c719_63e7
        );
        let _ = &mut v;
    }
}
