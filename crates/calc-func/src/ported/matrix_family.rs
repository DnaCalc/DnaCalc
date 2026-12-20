use crate::catalogue::excel_hi16_zero;
use crate::ported::excel_numeric::{excel_x87_add, excel_x87_sub};
// Products and quotients are x87 operations stored to binary64, with a result below the normal
// range stored as +0 (dc-tfjbx, Excel 16.0.20625.20174 through Touchstone, lane
// fxo3, 2026-12-12: MMULT({1.2e-154,1.2e-154},{1e-154;1e-154}) is 0, not 2.4e-308, and
// MINVERSE of {4e300,-4,-3e-300;1e300,4,-4e10;-6e-10,-2e-300,0} matches cell for cell only so).
// Sums and differences keep such a result (Excel 16.0.20625, lane cf-stats:
// MMULT({1,1},{1.5;-1}*2^-1022) is 0x0008000000000000 and MMULT({1,1,1},{1.5;-1;1}*2^-1022)
// 0x0018000000000000).
use crate::ported::real_policy::{excel_stored_div as div, excel_stored_mul as mul};
use crate::value::WorksheetErrorCode;


/// A matrix function's answer is one #NUM! when any of its values overflows (dc-tfjbx: MMULT of
/// {-7e300,-2} and {-2e10,1e300,9e-300,-1e300;-2e-10,9,0,2e-300} is #NUM!, not three #NUM! cells
/// beside -63; MDETERM and MINVERSE of {1,1.5e308;1,-1.5e308} are #NUM!).
fn finite(value: f64) -> Result<f64, WorksheetErrorCode> {
    if value.is_finite() { Ok(value) } else { Err(WorksheetErrorCode::Num) }
}

/// MINVERSE and MDETERM share a Doolittle LU factorization with partial pivoting.
/// It stores the multipliers below the diagonal and U on and above it.
/// Subtraction in both elimination and substitution keeps subnormal differences.
/// With q = 2^-1022, MDETERM({2,q;2,1.5q}) multiplies q/2 by 2 to give q, and MINVERSE
/// can divide q/2 by q after a row swap (dc-4k8rg, Excel 16.0.20625.20206).
/// `on_pivot` can stop the factorization before the pivot column is eliminated.
fn factor<T>(
    a: &mut [Vec<f64>],
    piv: &mut [usize],
    mut on_pivot: impl FnMut(usize, f64) -> Option<Result<T, WorksheetErrorCode>>,
) -> Result<Option<T>, WorksheetErrorCode> {
    let n = a.len();
    for k in 0..n {
        let mut pivot_row = k;
        let mut pivot_abs = a[k][k].abs();
        for row in (k + 1)..n {
            let candidate = a[row][k].abs();
            // Excel tests the increase by its high word. An increase of
            // 2^-1026 changes the pivot, one binary64 step less keeps it (Excel 16.0.20625, stats
            // r4 neon-matrices: `=MINVERSE({q,1.95*2^1023;(1+2^-5)*q,0})` with q = 2^-1022 keeps
            // the first row, whose multiplier 33/32 overflows, #NUM!, while (1+2^-4)*q swaps and
            // gives {0,4.23E+307;0,0}... cell for cell as ours). A number past the double
            // range is larger than every other (`value_order`) and becomes the pivot (Excel
            // 16.0.20625, sweep280 stats overflow, B1 = ROUND(8E+307*2,-308):
            // `=MDETERM(VSTACK(HSTACK(0,1),HSTACK(B1,2)))` is #NUM!, not 0).
            if crate::ported::real_policy::value_order(candidate, pivot_abs).is_gt()
                && !excel_hi16_zero(excel_x87_sub(candidate, pivot_abs))
            {
                pivot_abs = candidate;
                pivot_row = row;
            }
        }
        if pivot_row != k {
            a.swap(pivot_row, k);
            piv.swap(pivot_row, k);
        }
        if let Some(done) = on_pivot(k, a[k][k]) {
            return done.map(Some);
        }
        let pivot = a[k][k];
        for row in (k + 1)..n {
            // Test the signed entry before division. Even the least negative
            // subnormal has a nonzero high word and can give a normal multiplier. An entry whose
            // high word is zero is eliminated as 0 (stats r4 neon-matrices: the 8 by 8 unit lower
            // matrix with -1 below the diagonal and 2^-1027 at row 8, column 7 has a 0 at row 8,
            // column 1 of its inverse, where keeping 2^-1027 would give -2^-1022).
            if excel_hi16_zero(a[row][k]) {
                a[row][k] = 0.0;
                continue;
            }
            // MDETERM can multiply by a subnormal pivot but cannot divide by it.
            if pivot.is_subnormal() {
                return Err(WorksheetErrorCode::Num);
            }
            let multiplier = finite(div(a[row][k], pivot))?;
            a[row][k] = multiplier;
            for col in (k + 1)..n {
                let product = finite(mul(multiplier, a[k][col]))?;
                a[row][col] = finite(excel_x87_sub(a[row][col], product))?;
            }
        }
    }
    Ok(None)
}

/// MDETERM: the product of [`factor`]'s pivots, multiplied in as each is found, negated for an
/// odd number of row swaps (Excel 16.0.20625.20174, dc-xwpw8 and dc-tfjbx: the 5x5 Hilbert matrix
/// as typed is 0x3d907d54bf0d02b1 only with these x87 sites). A zero pivot ends it at 0, a product
/// that overflows first is #NUM! (the 6x6 of dc-tfjbx whose last pivot is 0), and a product below
/// the normal range is 0.
pub(crate) fn determinant_kernel(matrix: &[Vec<f64>]) -> Result<f64, WorksheetErrorCode> {
    let n = matrix.len();
    if n == 0 || matrix.iter().any(|row| row.len() != n) {
        return Err(WorksheetErrorCode::Value);
    }
    let mut work = matrix.to_vec();
    let mut piv: Vec<usize> = (0..n).collect();
    // The determinant starts as the first pivot and takes each later one as a stored product, so
    // a 1 by 1 determinant is its cell as it is (Excel 16.0.20625, sweep280 stats r3 review3/fu3:
    // `=MDETERM(C1)` over 1.5*2^-1022-2^-1022 is 0x0008000000000000, over
    // (1+2^-40)*2^-1022-2^-1022 0x0000000000001000, while `=MDETERM(N1:O2)` over {C1,0;0,1} is 0).
    // Every later pivot, a zero one too, is multiplied in: a product that is not finite is #NUM!,
    // and a zero pivot then ends the determinant at 0. So a first pivot past the double range
    // followed by a zero one is #NUM! (Excel 16.0.20625, sweep280 stats r11 s06, A1 =
    // ROUND(8E+307*2,-308): `=MDETERM(VSTACK(HSTACK(A1,1),HSTACK(0,0)))` is #NUM!, while
    // `=MDETERM(VSTACK(HSTACK(1,A1),HSTACK(0,0)))`, whose pivots are 1 and 0, is 0).
    let mut det = None;
    let stopped = factor(&mut work, &mut piv, |_, pivot| {
        // The first pivot is taken as it is, one past the double range too (sweep280 stats
        // overflow: `=MDETERM(B1)` is B1).
        let Some(prior) = det else {
            det = Some(pivot);
            return (pivot == 0.0).then_some(Ok(0.0));
        };
        let product = mul(prior, pivot);
        det = Some(product);
        if !product.is_finite() {
            return Some(Err(WorksheetErrorCode::Num));
        }
        (pivot == 0.0).then_some(Ok(0.0))
    })?;
    let det = det.unwrap_or(1.0);
    if let Some(zero) = stopped {
        return Ok(zero);
    }
    Ok(if odd_permutation(&piv) { -det } else { det })
}

/// Whether the row permutation `piv` is odd.
fn odd_permutation(piv: &[usize]) -> bool {
    let mut seen = vec![false; piv.len()];
    let mut odd = false;
    for start in 0..piv.len() {
        let mut at = start;
        let mut length = 0;
        while !seen[at] {
            seen[at] = true;
            at = piv[at];
            length += 1;
        }
        if length > 0 && length % 2 == 0 {
            odd = !odd;
        }
    }
    odd
}

// Excel MINVERSE runs a Doolittle LU with partial pivoting, then solves the inverse one
// column at a time against a permuted unit vector: forward substitution through the unit
// lower factor (no division), then division-form back substitution through the upper
// factor. Every arithmetic site publishes through the Excel x87 PC64-to-PC53 double-round
// boundary: multiplier division, elimination multiply/subtract, forward and backward solve
// multiply/subtract, and final division. The output array canonicalizes numeric zero to +0.
// The graph is exact on 607 banked cells, 576 refinement cells, and a disjoint 416-cell
// current-build publication check; that final check independently discriminates all eight
// x87 sites and the signed-zero publication rule.
pub(crate) fn inverse_kernel(matrix: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, WorksheetErrorCode> {
    let n = matrix.len();
    if n == 0 || matrix.iter().any(|row| row.len() != n) {
        return Err(WorksheetErrorCode::Value);
    }
    let mut a = matrix.to_vec();
    let mut piv: Vec<usize> = (0..n).collect();
    // Excel rejects a pivot below the normal range even when elimination produced it.
    factor(&mut a, &mut piv, |_, pivot| {
        (pivot.abs() < f64::MIN_POSITIVE).then_some(Err::<(), _>(WorksheetErrorCode::Num))
    })?;

    // Solve A·x = e_j for each column j of the inverse, using the stored LU and the row
    // permutation. Forward: L·y = P·e_j (unit lower). Back: U·x = y (plain division).
    let mut inverse = vec![vec![0.0_f64; n]; n];
    for j in 0..n {
        let mut y = vec![0.0_f64; n];
        for i in 0..n {
            let mut s = if piv[i] == j { 1.0 } else { 0.0 };
            for kk in 0..i {
                let product = finite(mul(a[i][kk], y[kk]))?;
                s = finite(excel_x87_sub(s, product))?;
            }
            y[i] = s;
        }

        let mut x = vec![0.0_f64; n];
        for i in (0..n).rev() {
            let mut s = y[i];
            for kk in (i + 1)..n {
                let product = finite(mul(a[i][kk], x[kk]))?;
                s = finite(excel_x87_sub(s, product))?;
            }
            x[i] = finite(div(s, a[i][i]))?;
        }

        for (i, value) in x.into_iter().enumerate() {
            inverse[i][j] = if value == 0.0 { 0.0 } else { value };
        }
    }
    Ok(inverse)
}

pub(crate) fn mmult_kernel(
    left: &[Vec<f64>],
    right: &[Vec<f64>],
) -> Result<Vec<Vec<f64>>, WorksheetErrorCode> {
    if left.is_empty() || right.is_empty() {
        return Err(WorksheetErrorCode::Value);
    }
    let left_cols = left.first().map_or(0, Vec::len);
    let right_cols = right.first().map_or(0, Vec::len);
    if left.iter().any(|row| row.len() != left_cols)
        || right.iter().any(|row| row.len() != right_cols)
    {
        return Err(WorksheetErrorCode::Value);
    }
    if left_cols != right.len() {
        return Err(WorksheetErrorCode::Value);
    }

    let mut result = Vec::with_capacity(left.len());
    for left_row in left {
        let mut row = Vec::with_capacity(right_cols);
        for col_idx in 0..right_cols {
            // Each product is the x87 double-rounded RN53(RN64(a*b)) and each running sum is stored
            // the same way: 1700 of 1700 random Excel 16.0.20625 readings (inner 1 to 8) match
            // this; binary64 accumulation misses one inner-4 row (dc-j9k.806, dc-e771p).
            let mut acc = 0.0;
            for inner_idx in 0..left_cols {
                let term = finite(mul(left_row[inner_idx], right[inner_idx][col_idx]))?;
                acc = if inner_idx == 0 { term } else { finite(excel_x87_add(acc, term))? };
            }
            row.push(acc);
        }
        result.push(row);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_minverse_cell(matrix_bits: &[&[u64]], row: usize, col: usize, expected_bits: u64) {
        let matrix: Vec<Vec<f64>> = matrix_bits
            .iter()
            .map(|values| values.iter().map(|bits| f64::from_bits(*bits)).collect())
            .collect();
        let inverse = inverse_kernel(&matrix).expect("MINVERSE should return an array");
        assert_eq!(inverse[row][col].to_bits(), expected_bits);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn mmult_single_inner_term_is_the_x87_double_rounded_product() {
        // Excel 16.0.20625 (sweep seed 7360957237878052281): -1.1103... * -12.4936... reads ...a09e;
        // the binary64 product is ...a09d.
        let left = vec![vec![f64::from_bits(0xbff1_c2d4_d469_54b9)]];
        let right = vec![vec![f64::from_bits(0xc028_7e9c_3700_f653)]];
        let out = mmult_kernel(&left, &right).unwrap();
        assert_eq!(out[0][0].to_bits(), 0x402b_30ca_f350_a09e);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn mmult_inner_sum_is_an_x87_store_per_operation_sum() {
        // dc-e771p: Excel 16.0.20625 read 1x4 * 4x1 below as ...dce2 (binary64 accumulation: ...dce1).
        let row: Vec<f64> = [0xc032_ebb6_9259_77ea, 0x3fcc_1747_d87f_9580, 0x4030_ffa5_860b_25aa, 0x402a_48e3_65ed_55a4]
            .iter()
            .map(|b| f64::from_bits(*b))
            .collect();
        let col: Vec<Vec<f64>> = [0xc01f_71da_9153_358e, 0x4031_4e54_f2a3_2db0, 0xc02a_2083_30a5_630c, 0x4020_3335_9700_bef4]
            .iter()
            .map(|b| vec![f64::from_bits(*b)])
            .collect();
        let out = mmult_kernel(&[row], &col).unwrap();
        assert_eq!(out[0][0].to_bits(), 0x4042_76f6_fa42_dce2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn minverse_full_x87_publication_graph_exact_pins() {
        // One fresh build-20228/CV2 NoCache discriminator per arithmetic site,
        // followed by the independently selected +0 publication witness.
        assert_minverse_cell(
            &[
                &[0x4003_4846_3058_f9c4, 0xc005_6605_08a6_2bed],
                &[0xc019_c907_fe00_7922, 0x4005_5a34_5bda_f0a9],
            ],
            1,
            1,
            0xbfcc_8a8c_66e7_c011,
        );
        assert_minverse_cell(
            &[
                &[
                    0xc002_2269_2454_97cd,
                    0x0000_0000_0000_0000,
                    0x0000_0000_0000_0000,
                ],
                &[
                    0x3fd7_cfa3_af17_fc9a,
                    0x4006_4335_da4c_47c0,
                    0x0000_0000_0000_0000,
                ],
                &[
                    0xc00a_fbb8_6050_2392,
                    0xc00f_e04b_d340_f1f2,
                    0x4013_9a68_ea9d_61ef,
                ],
            ],
            1,
            2,
            0x0000_0000_0000_0000,
        );
        assert_minverse_cell(
            &[
                &[0x3d80_0000_000c_2fdb, 0xc015_76d2_a0cf_03df],
                &[0x4006_e628_4234_0ce7, 0xc010_fcac_3dad_b044],
            ],
            1,
            0,
            0xbfc7_da8d_d3a1_426d,
        );
        assert_minverse_cell(
            &[
                &[
                    0xc020_0000_0000_0000,
                    0x3ff0_0000_0000_0000,
                    0x4022_0000_0000_0000,
                    0xc010_0000_0000_0000,
                ],
                &[
                    0xc010_0000_0000_0000,
                    0x4022_0000_0000_0000,
                    0x4020_0000_0000_0000,
                    0xc020_0000_0000_0000,
                ],
                &[
                    0x4020_0000_0000_0000,
                    0xc000_0000_0000_0000,
                    0xc01c_0000_0000_0000,
                    0x0000_0000_0000_0000,
                ],
                &[
                    0x401c_0000_0000_0000,
                    0x4022_0000_0000_0000,
                    0x3ff0_0000_0000_0000,
                    0x4014_0000_0000_0000,
                ],
            ],
            2,
            3,
            0x3fbb_fa67_84e5_6bb8,
        );
        assert_minverse_cell(
            &[
                &[
                    0x4020_0000_0000_0000,
                    0x4008_0000_0000_0000,
                    0x401c_0000_0000_0000,
                    0x4010_0000_0000_0000,
                ],
                &[
                    0xc022_0000_0000_0000,
                    0x4008_0000_0000_0000,
                    0xc018_0000_0000_0000,
                    0xc000_0000_0000_0000,
                ],
                &[
                    0xc01c_0000_0000_0000,
                    0xc022_0000_0000_0000,
                    0xc020_0000_0000_0000,
                    0xc000_0000_0000_0000,
                ],
                &[
                    0x401c_0000_0000_0000,
                    0xc020_0000_0000_0000,
                    0x3ff0_0000_0000_0000,
                    0x4010_0000_0000_0000,
                ],
            ],
            1,
            1,
            0x3fc0_f0f0_f0f0_f0ec,
        );
        assert_minverse_cell(
            &[
                &[
                    0xc01f_aa3a_69fc_19b5,
                    0x3ff3_10d3_9dc5_798c,
                    0xc002_ce56_c460_6f51,
                ],
                &[
                    0xbfee_b3cf_ae57_09d4,
                    0x3fdc_d439_29f4_0a74,
                    0xc00e_dcfe_0f54_118b,
                ],
                &[
                    0x400f_bd84_c716_d36b,
                    0x4006_f3d0_8c4d_2e61,
                    0xc001_5fe3_a453_2caf,
                ],
            ],
            0,
            1,
            0x3fa7_aa39_bab6_6cda,
        );
        assert_minverse_cell(
            &[
                &[
                    0x3ff0_0000_0000_05bf,
                    0xbd59_c48b_eccd_f026,
                    0xbd4e_5336_a5a8_baef,
                ],
                &[
                    0xbd56_1e4e_9f2c_d5ef,
                    0x3ff0_0000_0000_08d1,
                    0x3d7e_bc65_241c_b50f,
                ],
                &[
                    0x3d7b_fd45_ca17_36d3,
                    0x3d56_5979_7981_2e9b,
                    0x3fef_ffff_ffff_e9bb,
                ],
            ],
            0,
            1,
            0x3d59_c48b_eccd_d367,
        );
        assert_minverse_cell(
            &[
                &[0x3ff0_0000_0000_c070, 0xbd7b_f5e9_c250_7848],
                &[0x3d71_29bd_ebc3_c9b3, 0x3fef_ffff_ffff_1417],
            ],
            0,
            1,
            0x3d7b_f5e9_c24f_f61e,
        );
        assert_minverse_cell(
            &[
                &[0x3fd8_80d9_cde9_9b2b, 0xc018_7fb6_be08_1b2e],
                &[0x0000_0000_0000_0000, 0xc01b_587d_2cea_ea89],
            ],
            1,
            0,
            0x0000_0000_0000_0000,
        );
    }
}
