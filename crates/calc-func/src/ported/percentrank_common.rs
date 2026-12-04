use crate::value::WorksheetErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PercentRankMode {
    Inclusive,
    Exclusive,
}

pub fn percentrank(
    values: &mut [f64],
    x: f64,
    significance: i64,
    mode: PercentRankMode,
) -> Result<f64, WorksheetErrorCode> {
    if values.is_empty() {
        return Err(WorksheetErrorCode::NA);
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let first = values[0];
    let last = values[values.len() - 1];
    if x < first || x > last {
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

    // Excel 16.0 b20625 (dc-j9k.589): exact hits on duplicate values take the first occurrence
    // (count of strictly smaller elements), while interpolation between distinct neighbors takes
    // the last occurrence of the lower neighbor and the first occurrence of the upper neighbor.
    let pos = values.partition_point(|&v| v < x);
    let base = if pos < values.len() && values[pos] == x {
        exact_rank(pos, values.len(), mode)
    } else {
        if pos == 0 || pos >= values.len() {
            return Err(WorksheetErrorCode::NA);
        }
        let lower = pos - 1;
        let upper = pos;
        let lower_x = values[lower];
        let upper_x = values[upper];
        // Excel 16.0.20625 (fuzz dc-j9k.771, PERCENTRANK.INC of {-MAX, 1e301} at 2^33): a neighbour
        // span beyond binary64 is #DIV/0!. Measured for the inclusive name only; the exclusive
        // and legacy names share the code.
        if (upper_x - lower_x).is_infinite() {
            return Err(WorksheetErrorCode::Div0);
        }
        // Excel 16.0.20625 (dc-j9k.716): the interpolated rank is `rank(lower) + fraction * step`
        // with the step `1 / (n + 1)` (exclusive) or `1 / (n - 1)` (inclusive), formed on the x87.
        let (first, den) = match mode {
            PercentRankMode::Inclusive => (lower as f64, values.len() as f64 - 1.0),
            PercentRankMode::Exclusive => (lower as f64 + 1.0, values.len() as f64 + 1.0),
        };
        crate::ported::excel_numeric::excel_x87_rank_interpolation(first, den, x, lower_x, upper_x)
    };
    publish_truncated(base, significance)
}

fn exact_rank(index: usize, len: usize, mode: PercentRankMode) -> f64 {
    match mode {
        PercentRankMode::Inclusive => index as f64 / (len as f64 - 1.0),
        PercentRankMode::Exclusive => (index as f64 + 1.0) / (len as f64 + 1.0),
    }
}

/// The rank truncated to `places` decimal places, as Excel publishes it (Excel 20527,
/// dc-j9k.310/.311/.312/.355/.356; 270 of 308 readings at 15 to 200 places on the stored rank, and
/// all at 1 to 14): the rank is read to 15 significant digits (the rounding functions' reading),
/// truncated at `places` decimals, and published as `N * POWER(10, places - k) / POWER(10, places)`
/// for the 15-digit integer `N` with `k` decimals, each operation stored to binary64. `places`
/// counts decimal places, not significant digits (301 of 301 PERCENTRANK readings in the
/// catalogue oracle's sheet dcj9k_statistics; PERCENTRANK.INC(...,5.93) is 0.037).
fn publish_truncated(value: f64, places: i64) -> Result<f64, WorksheetErrorCode> {
    use crate::decimal::{Direction, ExactDecimal};
    if value == 0.0 || !value.is_finite() {
        return Ok(value);
    }
    let places = places.min(308) as i32;
    let reading = ExactDecimal::fifteen_x87(value, true).unwrap_or_else(|| ExactDecimal::fifteen(value).0);
    let mut kept = reading.round_at(-places, Direction::TowardZero).unwrap_or(reading);
    // Pad to the 15 digits the reading carries.
    let length = kept.coefficient.digits().len() as i32;
    if length < 15 && kept.exponent - (15 - length) >= -places {
        kept.coefficient.times_pow10((15 - length) as u32);
        kept.exponent -= 15 - length;
    }
    let digits: f64 = kept.coefficient.digits().parse().unwrap_or(f64::NAN);
    let decimals = -kept.exponent;
    if decimals < 0 || !digits.is_finite() {
        return Ok(value);
    }
    let power = |exponent: i32| crate::ported::power_fn::power_kernel(10.0, f64::from(exponent));
    let numerator = if places > decimals {
        // The integer scaled by the 64-bit decimal chain the rounding functions publish with.
        let scaled = ExactDecimal { negative: false, coefficient: kept.coefficient.clone(), exponent: places - decimals };
        scaled.scaled_pc64_at_exponent().text().parse::<f64>().unwrap_or(f64::NAN)
    } else {
        digits
    };
    Ok(numerator / power(places)?)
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
        assert_eq!(percentrank(&mut values, b(0x41c0_0000_0000_0000), 3, PercentRankMode::Inclusive), Err(WorksheetErrorCode::Div0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_inc_seed_lane() {
        let mut values = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(
            percentrank(&mut values, 3.5, 3, PercentRankMode::Inclusive),
            Ok(0.625)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_exc_seed_lane() {
        let mut values = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(
            percentrank(&mut values, 3.5, 6, PercentRankMode::Exclusive),
            Ok(0.583333)
        );
    }

    /// Excel 16.0.20625 (Touchstone, fc11, dc-j9k.716): the interpolated rank is formed on the x87 (the
    /// lower rank and the scaled fraction stored, the sum stored again), so a 15-digit reading near a tie
    /// differs from the plain binary64 form by one digit. Five rows read at 110 places.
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
            let got = percentrank(&mut v, f64::from_bits(x), 110, PercentRankMode::Exclusive).unwrap();
            assert_eq!(got.to_bits(), excel);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn percentrank_truncates_default_significance_like_excel() {
        let mut values = vec![1.0, 2.0, 2.0, 4.0, 5.0];
        assert_eq!(
            percentrank(&mut values, 3.5, 3, PercentRankMode::Inclusive),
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
            percentrank(&mut v.clone(), 2.0, 3, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x3fd0_0000_0000_0000
        );
        assert_eq!(
            percentrank(&mut v.clone(), 3.0, 3, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x3fe8_0000_0000_0000
        );
        assert_eq!(
            percentrank(&mut v.clone(), 2.5, 3, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x3fe4_0000_0000_0000
        );
        assert_eq!(
            percentrank(&mut v.clone(), 2.0, 3, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fd5_4fdf_3b64_5a1d
        );
        assert_eq!(
            percentrank(&mut v.clone(), 3.0, 3, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fe5_4fdf_3b64_5a1d
        );
        assert_eq!(
            percentrank(&mut v.clone(), 2.5, 3, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fe2_a7ef_9db2_2d0e
        );
        let mut all2 = vec![2.0, 2.0, 2.0, 2.0];
        assert_eq!(
            percentrank(&mut all2.clone(), 2.0, 3, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x0000_0000_0000_0000
        );
        assert_eq!(
            percentrank(&mut all2, 2.0, 3, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fc9_9999_9999_999a
        );
        let mut v3 = vec![1.0, 2.0, 2.0, 2.0, 5.0];
        assert_eq!(
            percentrank(&mut v3.clone(), 3.0, 10, PercentRankMode::Inclusive).unwrap().to_bits(),
            0x3fea_aaaa_aaa6_15db
        );
        assert_eq!(
            percentrank(&mut v3, 3.0, 10, PercentRankMode::Exclusive).unwrap().to_bits(),
            0x3fe7_1c71_c719_63e7
        );
        let _ = &mut v;
    }
}
