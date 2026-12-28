use calc_value::SameBits as _;
use crate::ported::chi_f_t_family::chisq_dist_rt_kernel;
use crate::ported::excel_numeric::excel_sqrt_staged;
use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub};
use crate::ported::real_policy::{excel_stored_or_zero, excel_underflow_to_zero};
use crate::ported::special_math_common::bratio_checked;
use crate::value::WorksheetErrorCode;

// One stored step of the statistic built from the samples' moments: an x87 result stored to
// binary64, read back as 0 when it overflows or falls below the normal range (Excel 16.0.20625,
// sweep280 2026-12-16: an overflowing pooled sum `T.TEST({-7E+153,7E+153},{-7E+153,7E+153},2,2)`,
// an overflowing square of a Welch term `T.TEST({0,1E+154},{1E+154,0},2,3)` and an overflowing
// paired sum or doubled covariance are #DIV/0! through the zero standard error or Welch
// denominator; a subnormal pooled variance `T.TEST({0,4.2E-154},{0,0,0,0},2,2)`, Welch term
// `T.TEST({0,0,4E-77},{0,0,0},2,3)`, paired cross product `T.TEST({1E-154,2E-154,3E-154},
// {3E-154,2E-154,1E-154},2,1)` and beta argument `T.TEST({0,1},{3.5E+153,3.5E+153},2,1)` (0) read
// as 0; the edges sit where the stored step leaves the range).
fn add(a: f64, b: f64) -> f64 {
    excel_stored_or_zero(excel_x87_add(a, b))
}
fn mul(a: f64, b: f64) -> f64 {
    excel_stored_or_zero(excel_x87_mul(a, b))
}
fn div(a: f64, b: f64) -> f64 {
    excel_stored_or_zero(excel_x87_div(a, b))
}

/// The mean as Excel's T.TEST forms it: each addition and the division on the x87, each stored
/// (Excel 16.0.20625, lane fxd1 2026-12-11, as F.TEST's samples, dc-j9k.74).
fn sample_mean(values: &[f64]) -> Result<f64, WorksheetErrorCode> {
    if values.is_empty() {
        return Err(WorksheetErrorCode::Div0);
    }
    Ok(excel_x87_div(values.iter().copied().fold(0.0, excel_x87_add), values.len() as f64))
}

/// The sample variance about [`sample_mean`], each difference, square, addition and the division
/// on the x87, each stored. A stored square or variance below the normal range reads as zero, as
/// in F.TEST and Z.TEST (Excel 16.0.20625, sweep280: `T.TEST({1E-155,2E-155},{3E-155,4E-155},2,2)`
/// and the paired `T.TEST({1E-155,2E-155,4E-155},{3E-155,4E-155,7E-155},2,1)` are #DIV/0!).
fn sample_variance(values: &[f64]) -> Result<f64, WorksheetErrorCode> {
    if values.len() < 2 {
        return Err(WorksheetErrorCode::Div0);
    }
    let mean = sample_mean(values)?;
    Ok(excel_underflow_to_zero(crate::ported::variance_common::centered_variance_from_mean(
        values,
        mean,
        (values.len() - 1) as f64,
        excel_underflow_to_zero,
    )))
}

fn t_probability(abs_t: f64, df: f64, tails: i32) -> Result<f64, WorksheetErrorCode> {
    if !abs_t.is_finite() || abs_t < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel 20527 T.TEST uses the rounded complement of z=df/(df+t^2),
    // unlike the independently formed pair in T.DIST (dc-bc1o). Each step is
    // stored from the x87 (double rounding): t^2, df + t^2, the quotient and
    // the complement (Excel 16.0.20625.20174, dc-j9k.830: 1,849 of 1,849 T.TEST
    // rows of types 1-3; binary64 steps gave 1,812).
    let t2 = excel_x87_mul(abs_t, abs_t);
    // An overflowing square is #NUM!, as in T.DIST's tails (Excel 16.0.20625, sweep280: the paired
    // `T.TEST({0,1},{1E+154,1E+154},2,1)`, t = 2E+154).
    if !t2.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let den = excel_x87_add(df, t2);
    // A Welch df stored as 0 (its square of the summed terms overflowed) makes z = 0 / (0 + t^2):
    // #DIV/0! at t = 0, and #NUM! for the zero shape otherwise (Excel 16.0.20625, sweep280
    // 2026-12-16: T.TEST of {-a,a} against itself at a = 9.727E+76, type 3, is #DIV/0!; against
    // {a, 1E+76 - a} #NUM!).
    if den == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    if !(df > 0.0) {
        return Err(WorksheetErrorCode::Num);
    }
    let z = div(df, den);
    let two_tail = bratio_checked(df / 2.0, 0.5, z, excel_x87_sub(1.0, z))?.0;
    // The probability is stored too: below the normal range it reads as 0 (Excel 16.0.20625,
    // sweep280 2026-12-17: T.TEST({0,1},{4E+153,4E+153},2,2), two tails of 1.5625E-308, and
    // T.TEST({0,1},{4E+153,4E+153},1,2) are 0; at 3E+153 two tails, 2.78E-308, and at 2E+153 one
    // tail, 3.125E-308, are published).
    match tails {
        1 => Ok(div(two_tail, 2.0)),
        2 => Ok(excel_stored_or_zero(two_tail)),
        _ => Err(WorksheetErrorCode::Num),
    }
}

pub(crate) fn f_test_kernel(array1: &[f64], array2: &[f64]) -> Result<f64, WorksheetErrorCode> {
    // The samples' variances are T.TEST's (Excel 16.0.20625.20142, dc-j9k.74, Touchstone; a
    // subnormal square or variance is 0: fuzz seeds 1211073 of F.TEST and FTEST).
    let var1 = sample_variance(array1)?;
    let var2 = sample_variance(array2)?;
    // Excel 16.0.20625 (Touchstone, fzd2, dc-j9k.799): an overflowed variance (or mean) in either sample
    // is #NUM! ahead of a zero variance in the other, which is #DIV/0!.
    if !var1.is_finite() || !var2.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    if var1 == 0.0 || var2 == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    // Equal stored variances put the second sample's degrees of freedom first.
    let (ratio, df1, df2) = if var1 > var2 {
        (
            excel_x87_div(var1, var2),
            (array1.len() - 1) as f64,
            (array2.len() - 1) as f64,
        )
    } else {
        (
            excel_x87_div(var2, var1),
            (array2.len() - 1) as f64,
            (array1.len() - 1) as f64,
        )
    };
    if !ratio.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    // Two-tailed: 2 * min(P(F > f), P(F <= f)), not min(2 * P(F > f), 1) (dc-ymjf.6). Excel's
    // internal incomplete-beta call returns only the right tail `p = I_{d2/(d2+n)}(d2/2, d1/2)`
    // (`d2 / (d2 + n)` and `n / (d2 + n)` as in F.DIST.RT, dc-6332.8), and reflects `p > 0.5` as
    // `2 * (1 - p)` (Touchstone Probe 2 SHA-256 `91a3bbdee9b6e3b3`: 15/15 exact vs 0/15 for
    // `bratio`'s unrounded `[0.25, 0.5)` companion `q`, dc-7me49).
    let num = excel_x87_mul(df1, ratio);
    let den = excel_x87_add(df2, num);
    // An overflowing df1 * ratio is #NUM! (Excel 16.0.20625, lane fxd1 2026-12-11: FTEST fuzz seed
    // 1211073, 854 rows where the engine answered 0).
    if !den.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let small = excel_x87_div(df2, den);
    // A stored beta argument below the normal range reads as zero, as in F.DIST's tails
    // (dc-j9k.505): the right tail is then 0 (Excel 16.0.20625, lane fxd1 2026-12-11: F.TEST of
    // {-1E-307, -7.06E-145} and {1E10, 536870912} is 0).
    if small.is_subnormal() {
        return Ok(0.0);
    }
    let p = bratio_checked(df2 / 2.0, df1 / 2.0, small, excel_x87_div(num, den))?.0;
    // A subnormal tail is kept, but a two-tailed probability below the normal range is 0 (Excel
    // 16.0.20625, lane fxd1 2026-12-11: 2p = 1.0002 DBL_MIN is published, 0.996 DBL_MIN is 0).
    let two_tailed = 2.0 * p.smaller(1.0 - p);
    Ok(if two_tailed.is_subnormal() { 0.0 } else { two_tailed })
}

pub(crate) fn t_test_paired_kernel(
    pairs: &[(f64, f64)],
    tails: i32,
) -> Result<f64, WorksheetErrorCode> {
    if pairs.len() < 2 {
        return Err(WorksheetErrorCode::Div0);
    }
    // Excel 16.0.20625 (lx5, dc-j9k.329): the paired statistic is built from the two samples'
    // own moments, not from the differences: the difference of the two stored means over
    // `sqrt(((vx - 2 cov) + vy) / n)`, `vx`, `vy` the sample variances and `cov` the centered
    // cross sum over `n - 1`. 5,991 of 6,000 fresh random rows (integer and double data,
    // n = 3, 5, 6); the mean and variance of the differences held 4,700. With the later kernel work
    // 330 fresh paired rows of the same kinds all agree (sweep280 dist r9 TTP9, TTP9b, TTP9c).
    let xs: Vec<f64> = pairs.iter().map(|p| p.0).collect();
    let ys: Vec<f64> = pairs.iter().map(|p| p.1).collect();
    let n = xs.len() as f64;
    // Every step is an x87 operation stored to binary64 (Excel 16.0.20625, lane fxd1 2026-12-11:
    // the sweep rows of TTEST with a constant first sample).
    let (mx, my) = (sample_mean(&xs)?, sample_mean(&ys)?);
    let (vx, vy) = (sample_variance(&xs)?, sample_variance(&ys)?);
    if !(mx.is_finite() && my.is_finite() && vx.is_finite() && vy.is_finite()) {
        return Err(WorksheetErrorCode::Num);
    }
    let cross = xs.iter().zip(&ys).fold(0.0, |sum, (x, y)| {
        add(sum, mul(excel_x87_sub(*x, mx), excel_x87_sub(*y, my)))
    });
    let cov = div(cross, n - 1.0);
    // The one step whose overflow is #NUM!, not 0, is the variance less twice the covariance
    // (Excel 16.0.20625, sweep280 2026-12-16: for {-a,a} against {a,-a}, vx - 2 cov = 6a^2,
    // #NUM! from a = 5.5E+153 to 6.68E+153; #DIV/0! where only the sum 8a^2 overflows, from
    // 4.75E+153, or the doubled covariance 4a^2, from 6.72E+153).
    let less_cov = excel_x87_sub(vx, mul(2.0, cov));
    if less_cov.is_infinite() {
        return Err(WorksheetErrorCode::Num);
    }
    let var = add(excel_underflow_to_zero(less_cov), vy).larger(0.0);
    let mean = excel_x87_sub(mx, my);
    let se = excel_sqrt_staged(div(var, n));
    if se == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    t_probability(excel_x87_div(mean, se).abs(), (xs.len() - 1) as f64, tails)
}

/// The two independent samples' means and variances, in the order Excel checks them: a sample of
/// no number is #DIV/0!, then the moments of both samples are formed and one past the double range
/// is #NUM!, and only then is a sample of one number #DIV/0! (its moments, the number itself and a
/// zero sum of squares, are always finite). Excel 16.0.20625, sweep280 stats r6 ttest1, ttest2
/// (2026-12-18): with A1:A2 = 1E+308, -1E+308 and A5 = 1, `=T.TEST(A5,A1:A2,2,2)`,
/// `=T.TEST(A1:A2,A5,2,3)`, `=T.TEST({1},{1E+154,-1E+154},2,2)` and the sum's overflow
/// `=T.TEST(A5,B1:B2,2,3)` (B1:B2 = 1E+308, 1E+308) are #NUM!; with "a" in A4, `=T.TEST(A4,A1:A2,2,2)`
/// and `=T.TEST(A1:A2,A4,2,3)` are #DIV/0!, as is `=TTEST({-1E+15},{-1E+154,-8.34},2,3)` (no overflow).
fn independent_moments(array1: &[f64], array2: &[f64]) -> Result<[(f64, f64); 2], WorksheetErrorCode> {
    if array1.is_empty() || array2.is_empty() {
        return Err(WorksheetErrorCode::Div0);
    }
    let mut moments = [(0.0, 0.0); 2];
    for (slot, values) in moments.iter_mut().zip([array1, array2]) {
        let mean = sample_mean(values)?;
        let variance = if values.len() < 2 { 0.0 } else { sample_variance(values)? };
        if !(mean.is_finite() && variance.is_finite()) {
            return Err(WorksheetErrorCode::Num);
        }
        *slot = (mean, variance);
    }
    if array1.len() < 2 || array2.len() < 2 {
        return Err(WorksheetErrorCode::Div0);
    }
    Ok(moments)
}

pub(crate) fn t_test_equal_variance_kernel(
    array1: &[f64],
    array2: &[f64],
    tails: i32,
) -> Result<f64, WorksheetErrorCode> {
    let [(mean1, var1), (mean2, var2)] = independent_moments(array1, array2)?;
    let df = (array1.len() + array2.len() - 2) as f64;
    let (n1, n2) = (array1.len() as f64, array2.len() as f64);
    let pooled = div(add(mul(n1 - 1.0, var1), mul(n2 - 1.0, var2)), df);
    let se = excel_sqrt_staged(mul(pooled, add(div(1.0, n1), div(1.0, n2))));
    if se == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    t_probability(excel_x87_div(excel_x87_sub(mean1, mean2), se).abs(), df, tails)
}

pub(crate) fn t_test_unequal_variance_kernel(
    array1: &[f64],
    array2: &[f64],
    tails: i32,
) -> Result<f64, WorksheetErrorCode> {
    let [(mean1, var1), (mean2, var2)] = independent_moments(array1, array2)?;
    let term1 = div(var1, array1.len() as f64);
    let term2 = div(var2, array2.len() as f64);
    let sum = add(term1, term2);
    let se = excel_sqrt_staged(sum);
    if se == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    let denom = add(
        div(mul(term1, term1), (array1.len() - 1) as f64),
        div(mul(term2, term2), (array2.len() - 1) as f64),
    );
    if denom == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    let df = div(mul(sum, sum), denom);
    t_probability(excel_x87_div(excel_x87_sub(mean1, mean2), se).abs(), df, tails)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Excel 16.0.20625 (lane fxd1, 2026-12-11): the t and F statistics are formed on the x87,
    /// each step stored. Sweep rows: TTEST paired with a constant first sample (2 ulp), F.TEST
    /// (sweep F.TEST-3434677749009163674, 11 ulp; F.TEST-13200574825615938024, 4 ulp).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_and_f_statistics_are_formed_on_the_x87() {
        let b = f64::from_bits;
        let ys = [0xc07ead45ff6de2c6, 0x4068dafd5325a798, 0xc0465ff16f99d840].map(b);
        let pairs: Vec<(f64, f64)> = ys.iter().map(|y| (1.0, *y)).collect();
        assert_eq!(t_test_paired_kernel(&pairs, 1).map(f64::to_bits), Ok(0x3fd434362780a894));
        assert_eq!(t_test_paired_kernel(&pairs, 2).map(f64::to_bits), Ok(0x3fe434362780a894));
        let a = [0xbf0a4a68b9eff834, 0xc096247e0b35f7b8, 0xc0915055fd0496b0, 0xbfccab057dfa9530].map(b);
        let c = [0xc06d4c80c51233bf, 0xbf8c8a1c1b61cd89, 0xbf5818c8b34b9803, 0xc021debdb09b51b3, 0x3f6fd81fde25512a, 0x40495c0e719cc811].map(b);
        assert_eq!(f_test_kernel(&a, &c).map(f64::to_bits), Ok(0x3f45370ed7e52fd7));
        let d = [0xc08e9f0e521bcc38, 0x407bf57c3e6c2040].map(b);
        let e = [0x408847409e1f391c, 0x407b7e3235e49fb0, 0xc088400876340ef9, 0xc0670f03be8bb7c4, 0xc058965773841328, 0x4064de31832ed868, 0xc080f7de4d6f5e93].map(b);
        assert_eq!(f_test_kernel(&d, &e).map(f64::to_bits), Ok(0x3fcc927ce305e971));
    }

    /// Excel 16.0.20625 (fuzz seeds 1211073 of F.TEST and FTEST, 5,670 rows): subnormal squares and
    /// a subnormal stored variance are +0 (#DIV/0!), an overflowing df1 * ratio is #NUM!, and a
    /// subnormal beta argument df2 / (df2 + df1 * ratio) answers 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_test_flushes_tiny_variances_and_beta_arguments() {
        let b = f64::from_bits;
        let big = [0x4202a05f20000000, 0x41c0000000000000].map(b);
        assert_eq!(f_test_kernel(&[0x8031fa182c40c60d, 0x9e66a09e667f3bd5].map(b), &big), Err(WorksheetErrorCode::Div0));
        assert_eq!(f_test_kernel(&[0x8031fa182c40c60d, 0xa201a05f20000009].map(b), &big), Ok(0.0));
        let six = |first: u64| [first, 0x3f847ae147ae147b, 0x3ff0000000000000, 0x4000000000000000, 0x3fb999999999999a, 0x3fe0000000000000].map(b);
        let tiny = |last: u64| [0x8031fa182c40c60d, 0x0010000000000000, last].map(b);
        assert_eq!(f_test_kernel(&six(0xbff000000006df38), &tiny(0x2011836dc6155977)), Err(WorksheetErrorCode::Num));
        assert_eq!(f_test_kernel(&six(0xbddb7cdfd9d7bdbb), &tiny(0x1ff5c773b449da82)), Err(WorksheetErrorCode::Div0));
    }

    /// Excel 16.0.20625 (lane fxd1, 2026-12-11, Touchstone): a two-tailed probability below the
    /// normal range is 0, but a subnormal tail whose double is normal is kept (FTEST fuzz seed
    /// 1211073's two refused rows; a scan of 61 rows {-k, 0, k} against {0, 0, 0, 1, -1}: 45 equal
    /// down to 1.0002 DBL_MIN, 16 below it are 0).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_test_publishes_a_subnormal_probability_as_zero() {
        let b = f64::from_bits;
        let second = [0.0, 0.0, 0.0, 1.0, -1.0];
        let first = |k: u64| [-b(k), 0.0, b(k)];
        assert_eq!(f_test_kernel(&first(0x4feae832cc27deaa), &second).map(f64::to_bits), Ok(0x0010_0102_d0aa_0b50));
        assert_eq!(f_test_kernel(&first(0x4feaef6134d22d1d), &second), Ok(0.0));
        let a = [0x3fb999999999999a, 0xbf1a36e2eb1c432d, 0x54b249ad2594c37d].map(b);
        let c = [0xbddb7cdfd9d7bdbb, 0x8010000000000000, 0xbf1a36e2eb1c432d, 0x3cd203af9ee75616].map(b);
        assert_eq!(f_test_kernel(&a, &c), Ok(0.0));
        let a = [0xbff0000000000000, 0x3cd203af9ee75616, 0x54b249ad2594c37d].map(b);
        let c = [0xab2bff2ee48e0530, 0x2b2bff2ee48e0530, 0x3ddb7cdfd9d7bdbb, 0x3e7ad7f29abcaf48].map(b);
        assert_eq!(f_test_kernel(&a, &c), Ok(0.0));
    }

    /// Excel 16.0.20625 (fuzz seeds 1211061 and 1211062, 2,902 rows): a mean or variance beyond
    /// binary64 in either sample is #NUM!, where the engine had answered t = 0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_test_overflowing_moments_are_num() {
        let b = f64::from_bits;
        let x = [0xbfa63864208e53c5, 0x3efbcc15288955b3, 0x40266e9f7f2d252c, 0xe06344cf2e179c4d, 0x3f5c35447e7bb690, 0x3f5b968da249bfae].map(b);
        let y = [0x3f448c9428b219c0, 0x3ef7c86865e6f7af, 0x4089d3b59318736d, 0x3f58404d7d61327b, 0xc00daf0d90c14850, 0xbf11be34c45a567c].map(b);
        assert_eq!(t_test_equal_variance_kernel(&x, &y, 1), Err(WorksheetErrorCode::Num));
        assert_eq!(t_test_unequal_variance_kernel(&x, &y, 2), Err(WorksheetErrorCode::Num));
        let pairs: Vec<(f64, f64)> = x.iter().copied().zip(y.iter().copied()).collect();
        assert_eq!(t_test_paired_kernel(&pairs, 1), Err(WorksheetErrorCode::Num));
    }

    /// Excel 20228, answers-ftest-wrapper-heldout-v1.json, ft-wrapper-ho-010-equal-forward.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn pro10_equal_variance_uses_second_sample_first() {
        let a = [-1.0, -1.0, 0.0, 1.0, 1.0];
        let b = [-1.0, -1.0, -1.0, -1.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        assert_eq!(f_test_kernel(&a, &b).unwrap().to_bits(), 0x3fed7f7926fabb86);
    }

    /// Excel's F.TEST answers (build 20228, `work/w109/G3-06-ftest-variance/
    /// answers-ftest-wrapper-heldout-v1.json`) for equal variances with unequal sizes, where the
    /// right tail of the larger-first ratio exceeds 1/2; the old `min(2 * p, 1)` returned 1.0.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_test_two_tailed_takes_the_smaller_tail() {
        let rows: [(&[f64], &[f64], u64); 5] = [
            (&[-1.0, -1.0, 0.0, 1.0, 1.0], &[-1.0, 0.0, 1.0], 0x3fec71c71c71c71c),
            (&[-1.0, -1.0, -1.0, 0.0, 1.0, 1.0, 1.0], &[-1.0, 0.0, 1.0], 0x3feb000000000001),
            (
                &[-1.0, -1.0, -1.0, 0.0, 1.0, 1.0, 1.0],
                &[-1.0, -1.0, 0.0, 1.0, 1.0],
                0x3fee69ad42c3c9ee,
            ),
            (
                &[-1.0, -1.0, -1.0, -1.0, 0.0, 1.0, 1.0, 1.0, 1.0],
                &[-1.0, 0.0, 1.0],
                0x3fea36e2eb1c432e,
            ),
            (
                &[-1.0, -1.0, -1.0, -1.0, -1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0],
                &[-1.0, 0.0, 1.0],
                0x3fe9b85cb5339f15,
            ),
        ];
        for (a, b, bits) in rows {
            assert_eq!(f_test_kernel(a, b).unwrap().to_bits(), bits, "{a:?} {b:?}");
        }
        // ft-0 and oc3 (same source family), right tail below 1/2: unchanged.
        let ft0 = f_test_kernel(&[6.0, 7.0, 9.0, 15.0, 21.0], &[20.0, 28.0, 31.0, 38.0, 40.0]);
        assert_eq!(ft0.unwrap().to_bits(), 0x3fe4bf0511ab8322);
        let oc3 = f_test_kernel(&[100.0, 101.0, 102.0], &[50.0, 60.0, 70.0, 80.0]);
        assert_eq!(oc3.unwrap().to_bits(), 0x3f88742515bcb009);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_641_and_333_f_test_unit_first_shape_complement() {
        let fb = |xs: &[u64]| -> Vec<f64> { xs.iter().copied().map(f64::from_bits).collect() };
        // Archived witnesses from F.TEST seed 7853805235027157711 (dc-j9k.641, 5..32ulp),
        // F.TEST seed 9078013143000418418 (dc-j9k.333 / dc-j9k.332), and ft-wrapper-ho-000.
        let cases: &[(&str, &[u64], &[u64], u64)] = &[
            (
                "ft-wrapper-ho-000",
                &[0xbff0_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000],
                &[
                    0xbff0_0000_0000_0000,
                    0xbff0_0000_0000_0000,
                    0x0000_0000_0000_0000,
                    0x3ff0_0000_0000_0000,
                    0x3ff0_0000_0000_0000,
                ],
                0x3fec_71c7_1c71_c71e,
            ),
            (
                "641-00004",
                &[0xc079_9979_73c6_d596, 0x408b_6902_45f2_d70c],
                &[0xc07a_eb3c_d6b2_63e2, 0xc085_4b55_abeb_5dcf, 0x4025_995d_5c1d_9980],
                0x3fcf_30ef_0e13_6b20,
            ),
            (
                "641-00005",
                &[0xc079_2641_fce6_c4ac, 0xc083_d0b2_ef6e_5b74, 0xc084_0656_00a0_547f],
                &[0xc050_1059_d002_ed58, 0x4083_6945_806a_5fbc],
                0x3fc1_fdc8_2c49_7f38,
            ),
            (
                "641-00006",
                &[0xc079_9979_73c6_d596, 0x408b_6902_45f2_d70c],
                &[0xc07a_eb3c_d6b2_62b1, 0xc085_4b55_abeb_5dcf, 0x4025_995d_5c1d_9980],
                0x3fcf_30ef_0e13_6ae0,
            ),
            (
                "641-00008",
                &[0xc079_9979_73c6_d596, 0x408b_6902_45f2_d70c],
                &[0xc07a_eb3c_d6b2_63e2, 0xc085_4b6a_26cc_a57d, 0x4025_995d_5c1d_9980],
                0x3fcf_311a_3185_2a58,
            ),
            (
                "332-00001",
                &[0xc07c_36db_fffa_6dd4, 0x407b_84eb_71f2_5974],
                &[
                    0xc086_4db6_8115_8b17,
                    0x4059_dbb0_4541_2118,
                    0x4072_4fb6_d0d7_8c98,
                    0x4082_7aef_4c05_173a,
                ],
                0x3fe5_d723_f06e_93d6,
            ),
            (
                "333-00002",
                &[
                    0xc07b_0230_7b95_519c,
                    0x408a_2717_3ec1_2a60,
                    0x408a_16ee_5d7e_9c52,
                    0xc08d_79f0_8426_1f7a,
                    0x4086_e9cb_b2f8_1218,
                    0x408a_0c6a_952a_5a3a,
                    0x4072_5265_b923_95ac,
                ],
                &[0xc08a_5d3a_c22c_4dea, 0x4061_c78a_77d6_59b8, 0x407f_302e_c830_1c44],
                0x3fec_8466_ed19_35ea,
            ),
        ];
        for &(label, a1, a2, excel) in cases {
            let v1 = fb(a1);
            let v2 = fb(a2);
            let got = f_test_kernel(&v1, &v2).unwrap().to_bits();
            assert_eq!(got, excel, "{label}: got {got:#018x}, expected {excel:#018x}");
        }
    }

    /// Excel 16.0.20625 (lx5, dc-j9k.329), `T.TEST(x, y, 2, 1)` on random samples where the
    /// statistic built from the differences missed by 1 to 15 ULP: Excel forms the difference
    /// of the two means over `sqrt(((vx - 2 cov) + vy) / n)`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn paired_statistic_uses_the_samples_own_moments() {
        let rows: [(&[f64], &[f64], u64); 8] = [
        (&[f64::from_bits(0xc03f2698052e88a0), f64::from_bits(0xc0485d50b591bb7a), f64::from_bits(0xc03c58e3dfb051f0)], &[f64::from_bits(0xc03487fbb3cef8b8), f64::from_bits(0x404175e5e541478c), f64::from_bits(0xc035b9e5702fdafa)], 0x3fd3eca992f311d0),
        (&[f64::from_bits(0x4039f3448fc662d4), f64::from_bits(0xc02580b05a102518), f64::from_bits(0x4036d55825ce8c2c)], &[f64::from_bits(0x40424c26761d0ce8), f64::from_bits(0xc03f77b8009874bf), f64::from_bits(0xc043ff8d7ef3e22c)], 0x3fd7ccb7c9061676),
        (&[f64::from_bits(0x4024000000000000), f64::from_bits(0x4020000000000000), f64::from_bits(0xc036000000000000), f64::from_bits(0xc034000000000000), f64::from_bits(0x4024000000000000)], &[f64::from_bits(0xc010000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0xc030000000000000), f64::from_bits(0x4018000000000000), f64::from_bits(0x403a000000000000)], 0x3fe0a85ac914d20d),
        (&[f64::from_bits(0x4024000000000000), f64::from_bits(0x4022000000000000), f64::from_bits(0x0000000000000000), f64::from_bits(0x403c000000000000), f64::from_bits(0x4028000000000000)], &[f64::from_bits(0x4024000000000000), f64::from_bits(0x4014000000000000), f64::from_bits(0xc01c000000000000), f64::from_bits(0x402a000000000000), f64::from_bits(0xbff0000000000000)], 0x3fa8e60fe007260c),
        (&[f64::from_bits(0xc02273fff8809a28), f64::from_bits(0xc00f6704b5240ae0), f64::from_bits(0x403501990763fb1c), f64::from_bits(0xc03965d9b461069c), f64::from_bits(0xc040eac59659a2d4), f64::from_bits(0xc038f4bbb1f280ad)], &[f64::from_bits(0xc02adf975278e5ec), f64::from_bits(0x40070e34da2472c0), f64::from_bits(0x4034c21f289d7130), f64::from_bits(0x40318cb768a26e30), f64::from_bits(0x40454eb8b1960f24), f64::from_bits(0x40397f8d687b6734)], 0x3fb5a047baebdc1f),
        (&[f64::from_bits(0xc04062e9d05b4c86), f64::from_bits(0xc033796c9b506907), f64::from_bits(0x40316253b9bf0694), f64::from_bits(0xc020679fd1c2e768), f64::from_bits(0xc03355cd8adc5ceb), f64::from_bits(0xc025c88b012e28b0)], &[f64::from_bits(0xbff5e5b2da1ea7e0), f64::from_bits(0x4033044c8e16c49c), f64::from_bits(0x4046a0ddc10f99ce), f64::from_bits(0x403ba1eb568d2210), f64::from_bits(0xc04177b637c50b06), f64::from_bits(0x402e5b015d72c658)], 0x3fa06423d44353a7),
        (&[f64::from_bits(0xc024000000000000), f64::from_bits(0xc03a000000000000), f64::from_bits(0xc02e000000000000)], &[f64::from_bits(0x403e000000000000), f64::from_bits(0x403e000000000000), f64::from_bits(0x4031000000000000)], 0x3f9ae6c98fe2913d),
        (&[f64::from_bits(0x4010000000000000), f64::from_bits(0x403d000000000000), f64::from_bits(0x4038000000000000)], &[f64::from_bits(0xc039000000000000), f64::from_bits(0xc035000000000000), f64::from_bits(0xc018000000000000)], 0x3fa13b5d774db15d),
        ];
        for (x, y, bits) in rows {
            let pairs: Vec<(f64, f64)> = x.iter().copied().zip(y.iter().copied()).collect();
            assert_eq!(t_test_paired_kernel(&pairs, 2).unwrap().to_bits(), bits, "{x:?} {y:?}");
        }
    }

    /// Excel 16.0.20625.20142 via Touchstone (cx13 frozen Probe 2, SHA-256 `91a3bbdee9b6e3b3`,
    /// 15/15 exact vs 0/15 for dual-output `bratio.1`) and witness-bank rows `ft-wrapper-ho-002`
    /// and `ft-wrapper-ho-006` (`dc-7me49`): `F.TEST` evaluates the single-output right tail
    /// `p = I_x(df2/2, df1/2)` and reflects `p > 0.5` as `2 * (1 - p)` rather than reading an
    /// unrounded `[0.25, 0.5)` companion output.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_f_test_two_tail_single_output_one_minus_p() {
        let a3 = [-1.0, 0.0, 1.0];
        let a7 = [-1.0, -1.0, -1.0, 0.0, 1.0, 1.0, 1.0];
        let a11 = [-1.0, -1.0, -1.0, -1.0, -1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        assert_eq!(f_test_kernel(&a3, &a7).unwrap().to_bits(), 0x3feb_0000_0000_0000);
        assert_eq!(f_test_kernel(&a3, &a11).unwrap().to_bits(), 0x3fe9_b85c_b533_9f14);

        for &(label, b, c_bits, expected) in &[
            ("FT_b2_k1", 2usize, 0x3ff0_0000_0000_1000_u64, 0x3fec_71c7_1c71_ed08_u64),
            ("FT_b3_k1", 3,      0x3ff0_0000_0000_1000,     0x3feb_0000_0000_2880),
            ("FT_b5_k5", 5,      0x3ff0_0000_0000_5000,     0x3fe9_b85c_b534_7568),
            ("FT_b6_k2", 6,      0x3ff0_0000_0000_2000,     0x3fe9_6164_dbad_8ebc),
        ] {
            let c = f64::from_bits(c_bits);
            let mut a2 = vec![-c; b];
            a2.push(0.0);
            a2.extend(std::iter::repeat_n(c, b));
            let got = f_test_kernel(&a3, &a2).unwrap().to_bits();
            assert_eq!(got, expected, "{label}: got {got:#018x}, expected {expected:#018x}");
        }
    }
}
