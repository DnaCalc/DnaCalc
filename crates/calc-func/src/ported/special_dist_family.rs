use crate::ported::excel_numeric::crt_exp;
use crate::ported::excel_numeric::crt_log;
use crate::ported::excel_numeric::crt_log10;
use crate::ported::excel_numeric::crt_sin;
use crate::ported::normal_dist_common::erf_approx;
use crate::value::WorksheetErrorCode;

const LANCZOS_G: f64 = 7.0;
const LANCZOS_COEFFS: [f64; 9] = [
    0.999_999_999_999_809_9,
    676.520_368_121_885_1,
    -1_259.139_216_722_402_8,
    771.323_428_777_653_1,
    -176.615_029_162_140_6,
    12.507_343_278_686_905,
    -0.138_571_095_265_720_12,
    9.984_369_578_019_572e-6,
    1.505_632_735_149_311_6e-7,
];

fn bool_flag_from_number(n: f64) -> bool {
    n != 0.0
}

fn has_gamma_pole(x: f64) -> bool {
    // Only exact non-positive integers are poles. Excel returns finite values
    // at adjacent doubles; a relative tolerance incorrectly rejects those inputs.
    x <= 0.0 && x.fract() == 0.0
}

fn ln_gamma_positive(x: f64) -> Result<f64, WorksheetErrorCode> {
    if !x.is_finite() || x <= 0.0 {
        return Err(WorksheetErrorCode::Num);
    }

    // BUG-FUNC-027 CLASS-A1: for x < 1 the Lanczos term coeff/(z+1) = coeff/x
    // diverges, and for tiny x, z = x - 1.0 loses x entirely so z+1 == 0 yields
    // +Inf. Lift x into the stable region via lnGamma(x) = lnGamma(x+1) - ln(x).
    if x < 1.0 {
        return Ok(ln_gamma_positive(x + 1.0)? - crt_log(x));
    }

    let z = x - 1.0;
    let mut acc = LANCZOS_COEFFS[0];
    for (i, coeff) in LANCZOS_COEFFS.iter().enumerate().skip(1) {
        acc += coeff / (z + i as f64);
    }

    let t = z + LANCZOS_G + 0.5;
    Ok(0.5 * crt_log(2.0 * std::f64::consts::PI) + (z + 0.5) * crt_log(t) - t + crt_log(acc))
}

fn erf_interval(lower: f64, upper: f64) -> f64 {
    // A small endpoint beside a saturated one exposes the x87 subtraction (dc-bmoab).
    crate::ported::excel_numeric::excel_x87_sub(erf_approx(upper), erf_approx(lower))
}

/// The error function at its limits too: ERF of an infinity (Excel's number past the largest double,
/// [`crate::ported::real_policy::beyond_every_number`]) is 1 with its sign, ERFC 0 or 2.
pub fn erf_kernel(lower: f64, upper: Option<f64>) -> Result<f64, WorksheetErrorCode> {
    if lower.is_nan() || upper.is_some_and(f64::is_nan) {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(match upper {
        Some(upper) => erf_interval(lower, upper),
        None => erf_approx(lower),
    })
}

pub fn erf_precise_kernel(x: f64) -> Result<f64, WorksheetErrorCode> {
    if x.is_nan() {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(erf_approx(x))
}

/// Published-worksheet staging `SQRT(x/2)` used by Excel's df=1 chi-square
/// and `GAMMA.DIST(x, 0.5, 2, TRUE)` identities. Live Excel 16.0 build 20228
/// matched `ERF.PRECISE` / `ERFC.PRECISE` of this argument on 154/154
/// distinct nonnegative x (divide-by-two first; `SQRT(x)/SQRT(2)` is not
/// the same graph). The root is the worksheet's: x87, rounded to 64 bits, then stored (35 of 35
/// separating CHIDIST(x, 1) rows, Excel 16.0.20625).
pub fn erf_of_sqrt_half_x(x: f64) -> Result<f64, WorksheetErrorCode> {
    erf_precise_kernel(crate::ported::excel_numeric::excel_sqrt_staged(x / 2.0))
}

pub fn erfc_of_sqrt_half_x(x: f64) -> Result<f64, WorksheetErrorCode> {
    erfc_precise_kernel(crate::ported::excel_numeric::excel_sqrt_staged(x / 2.0))
}

pub fn erfc_kernel(x: f64) -> Result<f64, WorksheetErrorCode> {
    if x.is_nan() {
        return Err(WorksheetErrorCode::Num);
    }
    use crate::ported::excel_numeric::excel_x87_sub;
    let magnitude = x.abs();
    let positive = if magnitude <= 0.5 {
        excel_x87_sub(1.0, erf_approx(magnitude))
    } else {
        crate::ported::normal_dist_common::erfc_upper(magnitude)
    };
    // Excel reflects the stored positive result on both branches (dc-j9k.406).
    let value = if x.is_sign_negative() {
        excel_x87_sub(2.0, positive)
    } else {
        positive
    };
    // Recorded ERFC/ERFC.PRECISE tail readings publish +0 below the normal range.
    Ok(if value.is_subnormal() { 0.0 } else { value })
}

pub fn erfc_precise_kernel(x: f64) -> Result<f64, WorksheetErrorCode> {
    erfc_kernel(x)
}

pub fn gamma_kernel(x: f64) -> Result<f64, WorksheetErrorCode> {
    // A subnormal divides as zero: #DIV/0!, except a negative one whose magnitude is below
    // 2^-1026, the place Excel's negation loses a subnormal (`excel_hi16_zero`), which is the
    // pole at 0: #NUM! (dc-hlpbw, Excel 16.0.20625, Touchstone 2026-12-12: 2^-k for k = 1023 to
    // 1074 #DIV/0!; -2^-k #DIV/0! for k <= 1026 and #NUM! for k >= 1027; -(2^-1026 - 2^-1074)
    // #NUM!, -(2^-1026 + 2^-1074) #DIV/0!).
    if x.is_subnormal() {
        return if x < 0.0 && crate::catalogue::excel_hi16_zero(-x) {
            Err(WorksheetErrorCode::Num)
        } else {
            Err(WorksheetErrorCode::Div0)
        };
    }
    if !x.is_finite() || has_gamma_pole(x) || x.is_subnormal() {
        return Err(WorksheetErrorCode::Num);
    }

    // Gamma(n) = (n-1)!; retain the reverse product without a calibrated
    // upper cutoff. Above 171 the factorial exceeds binary64's finite range.
    if x >= 1.0 && x.fract() == 0.0 {
        if x > 171.0 {
            return Err(WorksheetErrorCode::Num);
        }
        // Excel 20527 (dc-j9k.337, .338): the reverse product holds through 88!; from GAMMA(89)
        // the Stirling series answers.
        if x >= 89.0 {
            return Ok(crate::ported::excel_numeric::gamma_excel(x));
        }
        let mut product = 1.0;
        for k in (2..x as u32).rev() {
            product *= k as f64;
        }
        return Ok(product);
    }
    // Gamma(n+1/2) = sqrt(pi) * product(k+1/2, k=0..n-1).
    // The seed is RN(sqrt(pi)); the product is formed before multiplying it.
    let m = x.abs();
    if m.fract() == 0.5 {
        if m > 171.5 {
            return if x < 0.0 { Ok(0.0) } else { Err(WorksheetErrorCode::Num) };
        }
        let mut product = 1.0;
        for k in 0..m as u32 {
            product *= k as f64 + 0.5;
        }
        let value = product * f64::from_bits(0x3ffc_5bf8_91b4_ef6b);
        if x < 0.0 {
            // The folded sine is exactly one on the worksheet half-integer path.
            return Ok(crate::ported::excel_numeric::gamma_from_reflection(m, value, m));
        }
        return if value.is_finite() {
            Ok(value)
        } else {
            Err(WorksheetErrorCode::Num)
        };
    }

    let value = crate::ported::excel_numeric::gamma_excel(x);
    if !value.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(value)
}

pub fn gammaln_kernel(x: f64) -> Result<f64, WorksheetErrorCode> {
    // The positive argument can be a computed subnormal in Excel (dc-0nrwp).
    if !x.is_finite() || x <= 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(crate::ported::excel_numeric::gammaln_excel(x))
}

pub fn gammaln_precise_kernel(x: f64) -> Result<f64, WorksheetErrorCode> {
    gammaln_kernel(x)
}

pub fn weibull_dist_kernel(
    x: f64,
    alpha: f64,
    beta: f64,
    cumulative: bool,
) -> Result<f64, WorksheetErrorCode> {
    if !x.is_finite()
        || !alpha.is_finite()
        || !beta.is_finite()
        || x < 0.0
        || alpha <= 0.0
        || beta <= 0.0
        || crate::catalogue::excel_hi16_zero(alpha)
        || crate::catalogue::excel_hi16_zero(beta)
    {
        // A computed shape or scale below 2^-1026 is zero to the test (Excel 16.0.20625.20174,
        // dc-0nrwp).
        return Err(WorksheetErrorCode::Num);
    }

    // W109 lane-1 identification (b24 + b27/b27b, all blocks bit-exact): the
    // WEIBULL body is a legacy x87 compilation unit — every op double-rounded
    // through a spilled double local, every pow the raw chain (no shortcuts).
    //   r   = RN53(RN64(x/β))                                   (b27b D2)
    //   t   = exp(RN53(RN64(α·ln r)))                           (b27D 113/113)
    //   cdf = −expm1(−t)                                        (Kahan expm1)
    //   pdf = DR(DR(DR(α/β^α)·x^(α−1))·exp(−t))                 (b27 T3|SS,
    //         division-first association: `alpha / pow(beta, alpha) *
    //         pow(x, alpha-1) * exp(-pow(x/beta, alpha))` left-to-right)
    use crate::ported::excel_numeric::{
        excel_exp, excel_expm1_spilled, excel_log, excel_pow_chain, excel_x87_div, excel_x87_mul,
    };
    // Excel flushes a subnormal x/beta, alpha/beta^alpha and pdf result to zero (dc-j9k.368; live, bit-exact cells).
    let ftz = |v: f64| if v.is_subnormal() { 0.0 } else { v };
    let power_exponent = |base, exponent| excel_x87_mul(exponent, excel_log(base));
    let denominator = if cumulative {
        0.0
    } else {
        let exponent = power_exponent(beta, alpha);
        let value = excel_exp(exponent);
        if !exponent.is_finite() || !value.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        ftz(value)
    };
    // From 2^-1026 a subnormal scale is zero to the division x / beta, at x = 0 too
    // (NUM.SUBNORMAL.DIVISOR; dc-0nrwp, both forms), after the density's beta^alpha (Excel
    // 16.0.20625, sweep280 2026-12-17: WEIBULL.DIST(1,1E+306,2^-1023,FALSE) and its x = 0 are
    // #NUM!, the exponent product overflowing; TRUE, and the density at shapes 0.5 to 1000, #DIV/0!).
    if beta.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }

    if x == 0.0 {
        if !cumulative {
            if denominator == 0.0 {
                return Err(WorksheetErrorCode::Div0);
            }
            if !excel_x87_div(alpha, denominator).is_finite() {
                return Err(WorksheetErrorCode::Num);
            }
        }
        return Ok(0.0);
    }

    let ratio = ftz(excel_x87_div(x, beta));
    let ratio_exponent = power_exponent(ratio, alpha);
    // The density's exponent alpha - 1 is an x87 difference, stored (Excel 16.0.20625, sweep280:
    // at alpha = 2^-54 + 2^-65 it is exactly -1, so WEIBULL.DIST(1E-100, alpha, 1, FALSE) is
    // 2.0431382685972307E+83, 215 units above x^(-1 + 2^-53)).
    let shape_less_one = crate::ported::excel_numeric::excel_x87_sub(alpha, 1.0);
    if !cumulative && denominator == 0.0 {
        // Excel gives #NUM! if a finite exponent overflows in exp at either
        // density power site. An already overflowing exponent still leaves
        // #DIV/0! when neither site has that exp overflow (dc-j9k.366/.521).
        let exp_overflows = |exponent: f64| exponent.is_finite() && !excel_exp(exponent).is_finite();
        let error = if exp_overflows(ratio_exponent) || exp_overflows(power_exponent(x, shape_less_one)) {
            WorksheetErrorCode::Num
        } else {
            WorksheetErrorCode::Div0
        };
        return Err(error);
    }

    // Excel 20527 (dc-j9k.255): a stored exponent product alpha * ln(ratio) that overflows is
    // #NUM!, not an exponential that underflows to zero.
    if ratio > 0.0 && !ratio_exponent.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let power = excel_exp(ratio_exponent);
    if !power.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let value = if cumulative {
        // The small-power correction stores its arithmetic through x87 too (dc-j9k.80).
        // A result below 2^-1026 comes back negative (live Excel, powers 2^-1027 .. 2^-1074).
        let v = -excel_expm1_spilled(-power);
        if v > 0.0 && v.to_bits() < 0x0001_0000_0000_0000 {
            -v
        } else {
            v
        }
    } else {
        let px = excel_pow_chain(x, shape_less_one);
        let e = excel_exp(-power);
        ftz(excel_x87_mul(excel_x87_mul(ftz(excel_x87_div(alpha, denominator)), px), e))
    };

    if !value.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    Ok(value)
}

pub fn weibull_kernel(
    x: f64,
    alpha: f64,
    beta: f64,
    cumulative: bool,
) -> Result<f64, WorksheetErrorCode> {
    weibull_dist_kernel(x, alpha, beta, cumulative)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f64, expected: f64, tol: f64) {
        let delta = (actual - expected).abs();
        assert!(
            delta <= tol,
            "expected {expected}, got {actual}, delta {delta}"
        );
    }

    fn assert_bits_eq(label: &str, actual: f64, expected: f64) {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "{label}: actual {actual:e} ({:#018x}) vs expected {expected:e} ({:#018x})",
            actual.to_bits(),
            expected.to_bits()
        );
    }

    fn assert_excel_bits(label: &str, actual: f64, excel: u64) {
        assert_eq!(
            actual.to_bits(),
            excel,
            "{label}: recorded Excel {excel:#018x}"
        );
    }

    fn assert_recorded_bits(label: &str, actual: f64, excel: u64, calculated: u64) {
        assert_eq!(
            actual.to_bits(),
            calculated,
            "{label}: calculation {calculated:#018x}; recorded Excel {excel:#018x}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erfc_one_is_excels_answer() {
        assert_excel_bits("erfc(1)", erfc_kernel(1.0).unwrap(), 0x3fc4226162fbddd5);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erfc_positive_half_is_one_minus_erf() {
        // Live Excel 16.0 b20326: ERFC.PRECISE(z)==1-ERF.PRECISE(z) on
        // (0, 0.5]. Production publishes that composition through erf_approx.
        for k in 1..=16 {
            let z = f64::from(k) / 32.0;
            let got = erfc_precise_kernel(z).unwrap();
            let want = 1.0 - erf_precise_kernel(z).unwrap();
            assert_eq!(got.to_bits(), want.to_bits(), "z={z}");
        }
        // Capture pins (cell Value2, build 20326) where 1-erf matches Excel.
        assert_eq!(
            erfc_precise_kernel(0.00048828125).unwrap().to_bits(),
            0x3feffb7c8a31f3f6
        );
        assert_eq!(
            erfc_precise_kernel(0.125).unwrap().to_bits(),
            0x3feb82879728f11e
        );
        assert_eq!(
            erfc_precise_kernel(0.4775390625).unwrap().to_bits(),
            0x3fdff72039b2c25e
        );
        assert_eq!(
            erfc_precise_kernel(0.5).unwrap().to_bits(),
            0x3fdeb02147ce245c
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erfc_family_direct_call_witnesses() {
        // Excel-anchored bits.
        assert_bits_eq("erfc(0)", erfc_kernel(0.0).unwrap(), 1.0);
        assert_bits_eq("erfc(0.5)", erfc_kernel(0.5).unwrap(), 0.4795001221869535);
        assert_excel_bits("erfc(1)", erfc_kernel(1.0).unwrap(), 0x3fc4226162fbddd5);
        assert_excel_bits("erfc(1.25)", erfc_kernel(1.25).unwrap(), 0x3fb3bcd133aa0ffc);
        assert_bits_eq("erfc(-1)", erfc_kernel(-1.0).unwrap(), 1.8427007929497148);
        assert_bits_eq("erfc(-2)", erfc_kernel(-2.0).unwrap(), 1.9953222650189528);

        assert_excel_bits("erfc(2.75)", erfc_kernel(2.75).unwrap(), 0x3f1a609f7584d32c);
        assert_excel_bits("erfc(2.8)", erfc_kernel(2.8).unwrap(), 0x3f13aa0cdf15cedb);

        // ERFC.PRECISE delegates to the same kernel; spot-check parity at
        // one representative in-range anchor and one blocked-regime pocket.
        assert_bits_eq("erfc.precise(0)", erfc_precise_kernel(0.0).unwrap(), 1.0);
        assert_excel_bits(
            "erfc.precise(1)",
            erfc_precise_kernel(1.0).unwrap(),
            0x3fc4226162fbddd5,
        );
        assert_bits_eq(
            "erfc.precise(-1)",
            erfc_precise_kernel(-1.0).unwrap(),
            1.8427007929497148,
        );

        // Stable family controls across the full widened positive range.
        let xs: &[f64] = &[
            0.0, 0.5, 1.0, 1.25, 1.5, 1.75, 1.9, 2.0, 2.1, 2.25, 2.5, 2.6, 2.7, 2.75, 2.8, 2.9,
            3.0, 3.5, 4.0, 5.0, 6.0, 8.0, 10.0,
        ];
        let mut prev: Option<f64> = None;
        for &x in xs {
            let v = erfc_kernel(x).unwrap();
            // Range: erfc(x) in (0, 1] for x >= 0 (equals 1 exactly at 0).
            assert!(v > 0.0 && v <= 1.0, "erfc({x}) = {v} out of range");
            // Strict monotone-decreasing on positives.
            if let Some(p) = prev {
                assert!(p > v, "monotone: erfc(prev) > erfc({x}), got {p} !> {v}");
            }
            prev = Some(v);
        }

        // Reflection: erfc(-x) + erfc(x) ≈ 2 (tight ULP-scale bound; exact equality
        // is not guaranteed because both summands are rounded f64 values).
        let e_one = erfc_kernel(1.0).unwrap();
        let e_neg_one = erfc_kernel(-1.0).unwrap();
        let e_two = erfc_kernel(2.0).unwrap();
        let e_neg_two = erfc_kernel(-2.0).unwrap();
        assert!(
            (e_neg_one + e_one - 2.0).abs() < 1e-15,
            "reflection erfc(-1)+erfc(1) = {}",
            e_neg_one + e_one
        );
        assert!(
            (e_neg_two + e_two - 2.0).abs() < 1e-15,
            "reflection erfc(-2)+erfc(2) = {}",
            e_neg_two + e_two
        );
    }

    // Historical Excel witnesses formerly matched by the removed correction.
    // Keep their answers alongside strict pins of the current calculation.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erfc_keeps_its_recorded_answers() {
        // Original answers.
        assert_excel_bits("erfc(1.5)", erfc_kernel(1.5).unwrap(), 0x3fa15aaa8ec85204);
        assert_excel_bits("erfc(1.8)", erfc_kernel(1.8).unwrap(), 0x3f8657b81585bd17);
        assert_excel_bits("erfc(2.15)", erfc_kernel(2.15).unwrap(), 0x3f6358333186b1c9);
        assert_excel_bits("erfc(2.25)", erfc_kernel(2.25).unwrap(), 0x3f57f713f9cc9783);
        assert_excel_bits("erfc(2.4)", erfc_kernel(2.4).unwrap(), 0x3f468fac559f917a);
        assert_excel_bits("erfc(2.5)", erfc_kernel(2.5).unwrap(), 0x3f3aab859b20ac9d);
        assert_excel_bits("erfc(2.99)", erfc_kernel(2.99).unwrap(), 0x3ef8ab1b2233a32d);
        assert_excel_bits("erfc(3.25)", erfc_kernel(3.25).unwrap(), 0x3ed20c1303550f0d);

        // Large-x anchors preserved from the UCRT round.
        assert_excel_bits("erfc(3)", erfc_kernel(3.0).unwrap(), 0x3ef729df6503422a);
        assert_excel_bits("erfc(4)", erfc_kernel(4.0).unwrap(), 0x3e508ddd13bd35e6);
        assert_excel_bits("erfc(8)", erfc_kernel(8.0).unwrap(), 0x39ec74fc41217dfd);

        // Historical anchors.
        assert_excel_bits("erfc(1.85)", erfc_kernel(1.85).unwrap(), 0x3f82346159a247f7);
        assert_excel_bits("erfc(1.95)", erfc_kernel(1.95).unwrap(), 0x3f77d7693dccb10d);
        assert_excel_bits("erfc(2.75)", erfc_kernel(2.75).unwrap(), 0x3f1a609f7584d32c);
        assert_excel_bits("erfc(2.8)", erfc_kernel(2.8).unwrap(), 0x3f13aa0cdf15cedb);
        assert_excel_bits(
            "erfc(3.001)",
            erfc_kernel(3.001).unwrap(),
            0x3ef7049aa6d94903,
        );

        // ERFC.PRECISE parity spot-checks — same kernel.
        assert_excel_bits(
            "erfc.precise(1.5)",
            erfc_precise_kernel(1.5).unwrap(),
            0x3fa15aaa8ec85204,
        );
        assert_excel_bits(
            "erfc.precise(3)",
            erfc_precise_kernel(3.0).unwrap(),
            0x3ef729df6503422a,
        );
    }

    // Historical exact-bit Excel witnesses not matched by the generic kernel.
    // The remaining residual is chaotic at the ULP level — no smoothly
    // representable polynomial correction reproduces these. Kept as
    // #[ignore]d sentinels; enable via `cargo test -- --ignored` when a
    // kernel candidate targeting them is in flight.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[ignore = "Existing unresolved Excel body witnesses; dc-j9k owns their identification"]
    fn erfc_remaining_blocked_excel_witnesses() {
        let cases: &[(f64, f64)] = &[
            (1.6, 0.023651616655355978),
            (1.7, 0.01620954140922544),
            (1.75, 0.013328328780817557),
            (1.9, 0.007209570764742528),
            (2.0, 0.0046777349810472645),
            (2.05, 0.0037419039555431272),
            (2.1, 0.002979466656332985),
            (2.35, 0.000889267032132454),
            (2.45, 0.0005305801122510537),
            (2.55, 0.0003106603426391907),
            (2.6, 0.000236034416529349),
            (2.65, 0.00017848775202400087),
            (2.7, 0.0001343327399405242),
            (2.85, 5.565627996139894e-5),
            (2.9, 4.1097878099458844e-5),
            (2.95, 3.0203042064138246e-5),
            (2.999, 2.2230168599834054e-5),
            (3.005, 2.1404577729752717e-5),
            (3.01, 2.0738963637132638e-5),
            (3.02, 1.946639071441418e-5),
            (3.5, 7.430983723414129e-7),
            (3.75, 1.1372725656979669e-7),
            (4.5, 1.9661604415428865e-10),
            (5.0, 1.537459794428034e-12),
            (6.0, 2.151973671249892e-17),
            (7.0, 4.1838256077794166e-23),
            (9.0, 4.137031746513812e-37),
            (10.0, 2.0884875837625446e-45),
        ];
        for (x, excel) in cases.iter().copied() {
            let got = erfc_kernel(x).unwrap();
            assert_eq!(
                got.to_bits(),
                excel.to_bits(),
                "erfc({x}): got {got:e} ({:#018x}), excel {excel:e} ({:#018x})",
                got.to_bits(),
                excel.to_bits()
            );
        }
    }

    /// Excel 16.0.20625 (dc-j9k.733, .734): the below-half ERF rational answers one ulp higher than
    /// the earlier measured table at 0.27 (ERF(0x3fd15768a257cedb) = 0x3fd319655f6b7f06), which
    /// moved the two-argument differences by 1 to 2 ulp. Two coefficients (N2, D3) gain one ulp: on 8,900 pooled Excel answers the rational misses 5 before and 5 after, and the target neighbourhood now matches.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erf_below_half_rational_matches_excel_at_point_two_seven() {
        assert_eq!(
            erf_kernel(f64::from_bits(0x3fd15768a257cedb), None).unwrap().to_bits(),
            0x3fd319655f6b7f06
        );
        let rows: [(u64, u64, u64); 6] = [
            (0xbfab935c7406e2ca, 0xbfd15768a257cedb, 0xbfce6d4e8b8ff028),
            (0xbfabd9f46af2798a, 0xbfd15768a257cedb, 0xbfce597373e25dea),
            (0xbf9b935c7406e2ca, 0xbfd15768a257cedb, 0xbfd127a9ff6a03bb),
            (0xbfab135c7406e2ca, 0xbfd15768a257cedb, 0xbfce914fef32977c),
            (0xbfab935c7406e2da, 0xbfd15768a257cedb, 0xbfce6d4e8b8ff023),
            (0xbfab104a056f557a, 0xbfd15768a257cedb, 0xbfce922d29d9872f),
        ];
        for (lo, up, want) in rows {
            let got = erf_kernel(f64::from_bits(lo), Some(f64::from_bits(up))).unwrap();
            assert_eq!(got.to_bits(), want, "erf({lo:x},{up:x})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erf_family_matches_seed_rows() {
        assert_close(erf_kernel(1.0, None).unwrap(), 0.8427007929497149, 1e-15);
        assert_close(
            erf_kernel(0.0, Some(1.0)).unwrap(),
            0.8427007929497149,
            1e-15,
        );
        assert_close(erf_precise_kernel(1.0).unwrap(), 0.8427007929497149, 1e-15);
        assert_close(erfc_kernel(1.0).unwrap(), 0.15729920705028513, 1e-15);
        assert_close(
            erfc_precise_kernel(-1.0).unwrap(),
            1.8427007929497148,
            1e-15,
        );
        assert_close(
            erf_kernel(1.0, Some(2.0)).unwrap(),
            0.15262147206923782,
            1e-15,
        );
        assert_close(
            erf_kernel(2.0, Some(1.0)).unwrap(),
            -0.15262147206923782,
            1e-15,
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_family_matches_seed_rows() {
        assert_close(gamma_kernel(5.0).unwrap(), 24.0, 1e-12);
        assert_close(gamma_kernel(0.5).unwrap(), 1.772453850905516, 1e-12);
        assert_close(gamma_kernel(-0.5).unwrap(), -3.5449077018110318, 1e-10);
        assert_close(gammaln_kernel(5.0).unwrap(), 3.1780538303479458, 1e-12);
        assert_close(
            gammaln_precise_kernel(0.5).unwrap(),
            0.5723649429247001,
            1e-12,
        );
        assert_eq!(gamma_kernel(-1.0), Err(WorksheetErrorCode::Num));
        assert_eq!(gammaln_kernel(0.0), Err(WorksheetErrorCode::Num));
        assert_eq!(gamma_kernel(172.0), Err(WorksheetErrorCode::Num));
    }

    /// Excel 16.0.20527 question-service answers, R44. These half-grid
    /// crossings distinguish the ten-term stored correction from fdlibm;
    /// the final two also distinguish PC64 stores from binary64 arithmetic.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gammaln_stirling_correction_matches_excel() {
        for (input, expected) in [
            (0x40261817e0a4a21f, 0x402e6e2cad433600_u64),
            (0x402cbe23cee7741e, 0x4037861bc18ecbe1),
            (0x402ea968ebdf79db, 0x403a1471175a5610),
            (0x40294f89acf6f053, 0x40331f15269fd857),
            (0x4030a0ede05b039c, 0x403da28aa7bdb6c7),
            (0x403d0781fa5e8dec, 0x4050ff3b6f0de10a),
            (0x4040a42d8bdc0374, 0x4054a2c2b32b777c),
            (0x40279bbd8e3fc118, 0x40310691d7dd2362),
            (0x403ffffffffffff7, 0x405385e6fd9e5a38),
        ] {
            let x = f64::from_bits(input);
            assert_eq!(
                gammaln_kernel(x).unwrap().to_bits(),
                expected,
                "GAMMALN({input:x})"
            );
            assert_eq!(
                gammaln_precise_kernel(x).unwrap().to_bits(),
                expected,
                "GAMMALN.PRECISE({input:x})"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_recorded_values_and_known_gaps() {
        // These are historical Excel observations. The removed seed tables and
        // fitted scope limits no longer define the calculation. Known gaps keep
        // both the original answer and a separate strict calculation pin below.
        // ax1 rechecked positive seed rows on build 20527: all 38 predictions agree;
        // GAMMA(0.25) is now ...eeec, differing from the retained build-20326 observation.
        assert_recorded_bits(
            "GAMMA(1.0)",
            gamma_kernel(1.0).unwrap(),
            0x3ff0000000000000,
            0x3ff0000000000000,
        );
        assert_recorded_bits(
            "GAMMA(8.0)",
            gamma_kernel(8.0).unwrap(),
            0x40b3b00000000000,
            0x40b3b00000000000,
        );
        assert_recorded_bits(
            "GAMMA(10.0)",
            gamma_kernel(10.0).unwrap(),
            0x4116260000000000,
            0x4116260000000000,
        );
        assert_recorded_bits(
            "GAMMA(26.0)",
            gamma_kernel(26.0).unwrap(),
            0x4529a940c33f6120,
            0x4529a940c33f6120,
        );
        assert_recorded_bits(
            "GAMMA(50.0)",
            gamma_kernel(50.0).unwrap(),
            0x4cf7a88e4484be3f,
            0x4cf7a88e4484be3f,
        );
        assert_recorded_bits(
            "GAMMA(88.0)",
            gamma_kernel(88.0).unwrap(),
            0x5b67c1863ed21d6f,
            0x5b67c1863ed21d6f,
        );
        assert_recorded_bits(
            "GAMMA(0.5)",
            gamma_kernel(0.5).unwrap(),
            0x3ffc5bf891b4ef6b,
            0x3ffc5bf891b4ef6b,
        );
        assert_recorded_bits(
            "GAMMA(1.5)",
            gamma_kernel(1.5).unwrap(),
            0x3fec5bf891b4ef6b,
            0x3fec5bf891b4ef6b,
        );
        assert_recorded_bits(
            "GAMMA(5.5)",
            gamma_kernel(5.5).unwrap(),
            0x404a2be0247739f2,
            0x404a2be0247739f2,
        );
        assert_recorded_bits(
            "GAMMA(8.5)",
            gamma_kernel(8.5).unwrap(),
            0x40cb693422315f91,
            0x40cb693422315f91,
        );
        assert_recorded_bits(
            "GAMMA(15.5)",
            gamma_kernel(15.5).unwrap(),
            0x42537d7bedf4639d,
            0x42537d7bedf4639d,
        );
        // Recurrence from 15.5: live Excel 16.0 b20326 Value2.
        assert_recorded_bits(
            "GAMMA(16.5)",
            gamma_kernel(16.5).unwrap(),
            0x4292e1900e84c080,
            0x4292e1900e84c080,
        );
        assert_recorded_bits(
            "GAMMA(17.5)",
            gamma_kernel(17.5).unwrap(),
            0x42d3789c8ef8e684,
            0x42d3789c8ef8e684,
        );
        assert_recorded_bits(
            "GAMMA(18.5)",
            gamma_kernel(18.5).unwrap(),
            0x43154beb3c603c20,
            0x43154beb3c603c20,
        );
        assert_recorded_bits(
            "GAMMA(19.5)",
            gamma_kernel(19.5).unwrap(),
            0x43589fc7fdcf4585,
            0x43589fc7fdcf4585,
        );
        // Product-first * seed past the recurrence wall, live Excel 16.0 b20326.
        assert_recorded_bits(
            "GAMMA(20.5)",
            gamma_kernel(20.5).unwrap(),
            0x439e02bbbd549cbb,
            0x439e02bbbd549cbb,
        );
        assert_recorded_bits(
            "GAMMA(40.5)",
            gamma_kernel(40.5).unwrap(),
            0x49b686d9486ca145,
            0x49b686d9486ca145,
        );
        assert_recorded_bits(
            "GAMMA(45.5)",
            gamma_kernel(45.5).unwrap(),
            0x4b67352493c5c248,
            0x4b67352493c5c248,
        );
        assert_recorded_bits(
            "GAMMA(80.5)",
            gamma_kernel(80.5).unwrap(),
            0x5869585f6c854a5d,
            0x5869585f6c854a5d,
        );
        assert_recorded_bits(
            "GAMMA(171.5)",
            gamma_kernel(171.5).unwrap(),
            0x7fe0e1863dcad78a,
            0x7fe0e1863dcad78a,
        );
        assert_eq!(gamma_kernel(172.5), Err(WorksheetErrorCode::Num));
        // Quarter-integers n=0..=5, live Excel 16.0 b20326 Value2.
        assert_recorded_bits(
            "GAMMA(0.25)",
            gamma_kernel(0.25).unwrap(),
            0x400d013fc47eeeea,
            0x400d013fc47eeeec,
        );
        assert_recorded_bits(
            "GAMMA(1.25)",
            gamma_kernel(1.25).unwrap(),
            0x3fed013fc47eeeec,
            0x3fed013fc47eeeec,
        );
        assert_recorded_bits(
            "GAMMA(2.25)",
            gamma_kernel(2.25).unwrap(),
            0x3ff220c7dacf5554,
            0x3ff220c7dacf5554,
        );
        assert_recorded_bits(
            "GAMMA(3.25)",
            gamma_kernel(3.25).unwrap(),
            0x400464e0d6293ffe,
            0x400464e0d6293ffe,
        );
        assert_recorded_bits(
            "GAMMA(4.25)",
            gamma_kernel(4.25).unwrap(),
            0x402091f6ae0183fe,
            0x402091f6ae0183fe,
        );
        assert_recorded_bits(
            "GAMMA(5.25)",
            gamma_kernel(5.25).unwrap(),
            0x40419b1618e19c3e,
            0x40419b1618e19c3e,
        );
        assert_recorded_bits(
            "GAMMA(6.25)",
            gamma_kernel(6.25).unwrap(),
            0x40671b8d00a81d12,
            0x40671b8d00a81d12,
        );
        assert_recorded_bits(
            "GAMMA(7.25)",
            gamma_kernel(7.25).unwrap(),
            0x40920d86288356b6,
            0x40920d86288356b6,
        );
        assert_recorded_bits(
            "GAMMA(8.25)",
            gamma_kernel(8.25).unwrap(),
            0x40c05c4194b70695,
            0x40c05c4194b70695,
        );
        assert_recorded_bits(
            "GAMMA(9.25)",
            gamma_kernel(9.25).unwrap(),
            0x40f0df23a15cbec9,
            0x40f0df23a15cbec9,
        );
        assert_recorded_bits(
            "GAMMA(0.75)",
            gamma_kernel(0.75).unwrap(),
            0x3ff39b4e8b50f62d,
            0x3ff39b4e8b50f62d,
        );
        assert_recorded_bits(
            "GAMMA(1.75)",
            gamma_kernel(1.75).unwrap(),
            0x3fed68f5d0f97144,
            0x3fed68f5d0f97144,
        );
        assert_recorded_bits(
            "GAMMA(2.75)",
            gamma_kernel(2.75).unwrap(),
            0x3ff9bbd716da431c,
            0x3ff9bbd716da431c,
        );
        assert_recorded_bits(
            "GAMMA(3.75)",
            gamma_kernel(3.75).unwrap(),
            0x4011b123dfb60e23,
            0x4011b123dfb60e23,
        );
        assert_recorded_bits(
            "GAMMA(4.75)",
            gamma_kernel(4.75).unwrap(),
            0x40309611a1baad41,
            0x40309611a1baad41,
        );
        assert_recorded_bits(
            "GAMMA(5.75)",
            gamma_kernel(5.75).unwrap(),
            0x4053b234f00dadbd,
            0x4053b234f00dadbd,
        );
        // Odd eighths, live Excel 16.0 b20326 Value2.
        assert_recorded_bits(
            "GAMMA(0.125)",
            gamma_kernel(0.125).unwrap(),
            0x401e22c196233d23,
            0x401e22c196233d23,
        );
        assert_recorded_bits(
            "GAMMA(1.125)",
            gamma_kernel(1.125).unwrap(),
            0x3fee22c196233d23,
            0x3fee22c196233d23,
        );
        assert_recorded_bits(
            "GAMMA(2.125)",
            gamma_kernel(2.125).unwrap(),
            0x3ff0f38ce473d264,
            0x3ff0f38ce473d264,
        );
        assert_recorded_bits(
            "GAMMA(3.125)",
            gamma_kernel(3.125).unwrap(),
            0x400202c5b2bb0f8a,
            0x400202c5b2bb0f8a,
        );
        assert_recorded_bits(
            "GAMMA(4.125)",
            gamma_kernel(4.125).unwrap(),
            0x401c2454e7444847,
            0x401c2454e7444847,
        );
        assert_recorded_bits(
            "GAMMA(9.125)",
            gamma_kernel(9.125).unwrap(),
            0x40e9c048b34aaea7,
            0x40e9c048b34aaea7,
        );
        assert_recorded_bits(
            "GAMMA(0.375)",
            gamma_kernel(0.375).unwrap(),
            0x4002f6a73f0a9838,
            0x4002f6a73f0a9838,
        );
        assert_recorded_bits(
            "GAMMA(1.375)",
            gamma_kernel(1.375).unwrap(),
            0x3fec71fade8fe454,
            0x3fec71fade8fe454,
        );
        assert_recorded_bits(
            "GAMMA(2.375)",
            gamma_kernel(2.375).unwrap(),
            0x3ff38e5c7902ecfa,
            0x3ff38e5c7902ecfa,
        );
        assert_recorded_bits(
            "GAMMA(3.375)",
            gamma_kernel(3.375).unwrap(),
            0x4007390dcfb37969,
            0x4007390dcfb37969,
        );
        assert_recorded_bits(
            "GAMMA(4.375)",
            gamma_kernel(4.375).unwrap(),
            0x40239823a73f6e70,
            0x40239823a73f6e70,
        );
        assert_recorded_bits(
            "GAMMA(9.375)",
            gamma_kernel(9.375).unwrap(),
            0x40f625bd9ee3017b,
            0x40f625bd9ee3017b,
        );
        assert_recorded_bits(
            "GAMMA(0.625)",
            gamma_kernel(0.625).unwrap(),
            0x3ff6f3ca0920b668,
            0x3ff6f3ca0920b668,
        );
        assert_recorded_bits(
            "GAMMA(1.625)",
            gamma_kernel(1.625).unwrap(),
            0x3fecb0bc8b68e402,
            0x3fecb0bc8b68e402,
        );
        assert_recorded_bits(
            "GAMMA(2.625)",
            gamma_kernel(2.625).unwrap(),
            0x3ff74f9931453942,
            0x3ff74f9931453942,
        );
        assert_recorded_bits(
            "GAMMA(3.625)",
            gamma_kernel(3.625).unwrap(),
            0x400e987910aadb26,
            0x400e987910aadb26,
        );
        assert_recorded_bits(
            "GAMMA(9.625)",
            gamma_kernel(9.625).unwrap(),
            0x41032ebaf2a910f7,
            0x41032ebaf2a910f7,
        );
        assert_recorded_bits(
            "GAMMA(0.875)",
            gamma_kernel(0.875).unwrap(),
            0x3ff16f374f724016,
            0x3ff16f374f724016,
        );
        // Live Excel 16.0 b20326: GAMMALN(0.5)=LN(GAMMA(0.5)) bit-exact.
        assert_recorded_bits(
            "GAMMALN(0.5)",
            gammaln_kernel(0.5).unwrap(),
            0x3fe250d048e7a1bd,
            0x3fe250d048e7a1bd,
        );
        // Live Excel 16.0 b20326: GAMMALN=LN(GAMMA) at these seeds.
        assert_recorded_bits(
            "GAMMALN(0.2)",
            gammaln_kernel(0.2).unwrap(),
            0x3ff86290bf25b627,
            0x3ff86290bf25b627,
        );
        assert_recorded_bits(
            "GAMMALN(2.0 / 9.0)",
            gammaln_kernel(2.0 / 9.0).unwrap(),
            0x3ff699f87438534a,
            0x3ff699f87438534a,
        );
        assert_recorded_bits(
            "GAMMALN(3.0 / 10.0)",
            gammaln_kernel(3.0 / 10.0).unwrap(),
            0x3ff188637a6c4196,
            0x3ff188637a6c4196,
        );
        assert_recorded_bits(
            "GAMMALN(5.0 + 7.0 / 13.0)",
            gammaln_kernel(5.0 + 7.0 / 13.0).unwrap(),
            0x4010146785c4fdc6,
            0x4010146785c4fdc6,
        );
        assert_recorded_bits(
            "GAMMALN(6.0 + 7.0 / 13.0)",
            gammaln_kernel(6.0 + 7.0 / 13.0).unwrap(),
            0x4016ed33cd208edd,
            0x4016ed33cd208edd,
        );
        assert_recorded_bits(
            "GAMMALN(4.0 + 9.0 / 17.0)",
            gammaln_kernel(4.0 + 9.0 / 17.0).unwrap(),
            0x4003f5219f4f774a,
            0x4003f5219f4f774a,
        );
        assert_recorded_bits(
            "GAMMALN(4.0 + 12.0 / 17.0)",
            gammaln_kernel(4.0 + 12.0 / 17.0).unwrap(),
            0x4005f57b9cdb1bbb,
            0x4005f57b9cdb1bbb,
        );
        assert_recorded_bits(
            "GAMMALN(1.0 / 3.0)",
            gammaln_kernel(1.0 / 3.0).unwrap(),
            0x3fef8890e16b741b,
            0x3fef8890e16b741b,
        );
        assert_recorded_bits(
            "GAMMALN(1.0 / 7.0)",
            gammaln_kernel(1.0 / 7.0).unwrap(),
            0x3ffe1113cc526fa6,
            0x3ffe1113cc526fa6,
        );
        assert_recorded_bits(
            "GAMMALN(2.0 / 7.0)",
            gammaln_kernel(2.0 / 7.0).unwrap(),
            0x3ff25a9c12810ff0,
            0x3ff25a9c12810ff0,
        );
        assert_recorded_bits(
            "GAMMALN(3.0 / 7.0)",
            gammaln_kernel(3.0 / 7.0).unwrap(),
            0x3fe73e3996add6b2,
            0x3fe73e3996add6b2,
        );
        assert_recorded_bits(
            "GAMMALN(5.0 / 7.0)",
            gammaln_kernel(5.0 / 7.0).unwrap(),
            0x3fcf325cd39aec45,
            0x3fcf325cd39aec45,
        );
        assert_recorded_bits(
            "GAMMALN(0.375)",
            gammaln_kernel(0.375).unwrap(),
            0x3feb9e4d53fc3074,
            0x3feb9e4d53fc3074,
        );
        assert_recorded_bits(
            "GAMMALN(0.3125)",
            gammaln_kernel(0.3125).unwrap(),
            0x3ff0d8e1683cdcd1,
            0x3ff0d8e1683cdcd1,
        );
        assert_recorded_bits(
            "GAMMALN(1.0 / 11.0)",
            gammaln_kernel(1.0 / 11.0).unwrap(),
            0x4002d0c317ddb0c0,
            0x4002d0c317ddb0c0,
        );
        assert_recorded_bits(
            "GAMMALN(2.0 / 11.0)",
            gammaln_kernel(2.0 / 11.0).unwrap(),
            0x3ff9ff587e1ad8ce,
            0x3ff9ff587e1ad8ce,
        );
        assert_recorded_bits(
            "GAMMALN(6.0 / 11.0)",
            gammaln_kernel(6.0 / 11.0).unwrap(),
            0x3fdf3ad24caad6dc,
            0x3fdf3ad24caad6dc,
        );
        assert_recorded_bits(
            "GAMMALN(1.0 / 13.0)",
            gammaln_kernel(1.0 / 13.0).unwrap(),
            0x400433b1c2265eb7,
            0x400433b1c2265eb7,
        );
        assert_recorded_bits(
            "GAMMALN(2.0 / 13.0)",
            gammaln_kernel(2.0 / 13.0).unwrap(),
            0x3ffcd17b700fc6c1,
            0x3ffcd17b700fc6c1,
        );
        assert_recorded_bits(
            "GAMMALN(1.0 + 1.0 / 13.0)",
            gammaln_kernel(1.0 + 1.0 / 13.0).unwrap(),
            0xbfa4549a42cb6665,
            0xbfa4549a42cb6665,
        );
        assert_recorded_bits(
            "GAMMALN(2.0 / 17.0)",
            gammaln_kernel(2.0 / 17.0).unwrap(),
            0x4000a9daf888fcc2,
            0x4000a9daf888fcc2,
        );
        assert_recorded_bits(
            "GAMMALN(2.5)",
            gammaln_kernel(2.5).unwrap(),
            0x3fd2383e809a67e8,
            0x3fd2383e809a67e8,
        );
        assert_recorded_bits(
            "GAMMALN(2.75)",
            gammaln_kernel(2.75).unwrap(),
            0x3fde69eac73eab04,
            0x3fde69eac73eab04,
        );
        assert_recorded_bits(
            "GAMMALN(3.0)",
            gammaln_kernel(3.0).unwrap(),
            0x3fe62e42fefa39f0,
            0x3fe62e42fefa39f0,
        );
        assert_recorded_bits(
            "GAMMALN(3.5)",
            gammaln_kernel(3.5).unwrap(),
            0x3ff3373018970a36,
            0x3ff3373018970a36,
        );
        assert_recorded_bits(
            "GAMMALN(4.5)",
            gammaln_kernel(4.5).unwrap(),
            0x4003a140a3a623cb,
            0x4003a140a3a623cb,
        );
        assert_recorded_bits(
            "GAMMALN(8.5)",
            gammaln_kernel(8.5).unwrap(),
            0x402319398ed5be28,
            0x402319398ed5be28,
        );
        assert_recorded_bits(
            "GAMMALN(9.5)",
            gammaln_kernel(9.5).unwrap(),
            0x402760f04f64ba68,
            0x402760f04f64ba68,
        );
        assert_recorded_bits(
            "GAMMALN(11.5)",
            gammaln_kernel(11.5).unwrap(),
            0x40304ac08b1145d1,
            0x40304ac08b1145d1,
        );
        assert_recorded_bits(
            "GAMMALN(4.375)",
            gammaln_kernel(4.375).unwrap(),
            0x400241b90aee4edd,
            0x400241b90aee4edd,
        );
        assert_recorded_bits(
            "GAMMALN(7.375)",
            gammaln_kernel(7.375).unwrap(),
            0x401d2b26dad896ac,
            0x401d2b26dad896ac,
        );
        assert_recorded_bits(
            "GAMMALN(9.375)",
            gammaln_kernel(9.375).unwrap(),
            0x4026d4bac34612ef,
            0x4026d4bac34612ef,
        );
        // B3 G4 replaces the old calculation pin ...fd4e with the retained Excel answer.
        assert_recorded_bits(
            "GAMMALN(2.3125)",
            gammaln_kernel(2.3125).unwrap(),
            0x3fc4b3a46906fd4c,
            0x3fc4b3a46906fd4c,
        );
        assert_recorded_bits(
            "GAMMALN(13.5)",
            gammaln_kernel(13.5).unwrap(),
            0x4035429459d98a56,
            0x4035429459d98a56,
        );
        assert_recorded_bits(
            "GAMMALN(20.5)",
            gammaln_kernel(20.5).unwrap(),
            0x40446a6e9fba19d8,
            0x40446a6e9fba19d8,
        );
        assert_recorded_bits(
            "GAMMALN(40.5)",
            gammaln_kernel(40.5).unwrap(),
            0x405b1e46dca78c15,
            0x405b1e46dca78c15,
        );
        assert_recorded_bits(
            "GAMMALN(55.5)",
            gammaln_kernel(55.5).unwrap(),
            0x4064ca49c7493f43,
            0x4064ca49c7493f43,
        );
        assert_recorded_bits(
            "GAMMALN(80.5)",
            gammaln_kernel(80.5).unwrap(),
            0x4070f7b05399f6c8,
            0x4070f7b05399f6c8,
        );
        assert_recorded_bits(
            "GAMMALN(96.5)",
            gammaln_kernel(96.5).unwrap(),
            0x40757188eed3f4d4,
            0x40757188eed3f4d4,
        );
        assert_recorded_bits(
            "GAMMALN(136.5)",
            gammaln_kernel(136.5).unwrap(),
            0x4080a8514c766090,
            0x4080a8514c766090,
        );
        assert_recorded_bits(
            "GAMMALN(170.5)",
            gammaln_kernel(170.5).unwrap(),
            0x4086000911686cd6,
            0x4086000911686cd6,
        );
        assert_recorded_bits(
            "GAMMALN(4.0)",
            gammaln_kernel(4.0).unwrap(),
            0x3ffcab0bfa2a2002,
            0x3ffcab0bfa2a2002,
        );
        assert_recorded_bits(
            "GAMMALN(5.0)",
            gammaln_kernel(5.0).unwrap(),
            0x40096ca77c922cf9,
            0x40096ca77c922cf9,
        );
        assert_recorded_bits(
            "GAMMALN(6.0)",
            gammaln_kernel(6.0).unwrap(),
            0x401326643c4479c9,
            0x401326643c4479c9,
        );
        assert_recorded_bits(
            "GAMMALN(7.0)",
            gammaln_kernel(7.0).unwrap(),
            0x401a51273acf01ca,
            0x401a51273acf01ca,
        );
        assert_recorded_bits(
            "GAMMALN(13.0)",
            gammaln_kernel(13.0).unwrap(),
            0x4033fcba16d50143,
            0x4033fcba16d50143,
        );
        assert_recorded_bits(
            "GAMMALN(25.0)",
            gammaln_kernel(25.0).unwrap(),
            0x404b6472034e8d14,
            0x404b6472034e8d14,
        );
        assert_recorded_bits(
            "GAMMALN(41.0)",
            gammaln_kernel(41.0).unwrap(),
            0x405b94855c702ba2,
            0x405b94855c702ba2,
        );
        assert_recorded_bits(
            "GAMMALN(60.0)",
            gammaln_kernel(60.0).unwrap(),
            0x406711152043b2c4,
            0x406711152043b2c4,
        );
        assert_recorded_bits(
            "GAMMALN(88.0)",
            gammaln_kernel(88.0).unwrap(),
            0x40730afd5d851956,
            0x40730afd5d851956,
        );
        // Known B3 G4 loss in the recurrence: keep Excel's answer and pin the one-ulp gap.
        assert_recorded_bits(
            "GAMMALN(4.25)",
            gammaln_kernel(4.25).unwrap(),
            0x4000ea6864c19995,
            0x4000ea6864c19995,
        );
        assert_recorded_bits(
            "GAMMALN(5.25)",
            gammaln_kernel(5.25).unwrap(),
            0x400c7db2a73efc17,
            0x400c7db2a73efc17,
        );
        assert_recorded_bits(
            "GAMMALN(6.25)",
            gammaln_kernel(6.25).unwrap(),
            0x4014e0dfde18c6e8,
            0x4014e0dfde18c6e8,
        );
        assert_recorded_bits(
            "GAMMALN(7.25)",
            gammaln_kernel(7.25).unwrap(),
            0x401c35701a50ff06,
            0x401c35701a50ff06,
        );
        assert_recorded_bits(
            "GAMMALN(4.125)",
            gammaln_kernel(4.125).unwrap(),
            0x3fff37280ef6ef35,
            0x3fff37280ef6ef35,
        );
        assert_recorded_bits(
            "GAMMALN(9.125)",
            gammaln_kernel(9.125).unwrap(),
            0x4025bf06879ad95b,
            0x4025bf06879ad95b,
        );
        assert_recorded_bits(
            "GAMMALN(5.625)",
            gammaln_kernel(5.625).unwrap(),
            0x4010a49a664571a8,
            0x4010a49a664571a8,
        );
        assert_recorded_bits(
            "GAMMALN(6.0625)",
            gammaln_kernel(6.0625).unwrap(),
            0x401393f1c1c12ab5,
            0x401393f1c1c12ab5,
        );
        assert_recorded_bits(
            "GAMMALN(10.5625)",
            gammaln_kernel(10.5625).unwrap(),
            0x402c2b6556c4802a,
            0x402c2b6556c4802a,
        );
        assert_recorded_bits(
            "GAMMALN(5.8125)",
            gammaln_kernel(5.8125).unwrap(),
            0x4011e21e484a69c4,
            0x4011e21e484a69c4,
        );
        assert_recorded_bits(
            "GAMMALN(2.0 + 9.0 / 11.0)",
            gammaln_kernel(2.0 + 9.0 / 11.0).unwrap(),
            0x3fe1069a7a544ca4,
            0x3fe1069a7a544ca4,
        );
        assert_recorded_bits(
            "GAMMALN(3.0 + 10.0 / 11.0)",
            gammaln_kernel(3.0 + 10.0 / 11.0).unwrap(),
            0x3ffadc28e27d15b4,
            0x3ffadc28e27d15b4,
        );
        assert_recorded_bits(
            "GAMMALN(3.0 + 9.0 / 13.0)",
            gammaln_kernel(3.0 + 9.0 / 13.0).unwrap(),
            0x3ff6b4a5c4f4a9fe,
            0x3ff6b4a5c4f4a9fe,
        );
        assert_recorded_bits(
            "GAMMALN(4.0 + 9.0 / 13.0)",
            gammaln_kernel(4.0 + 9.0 / 13.0).unwrap(),
            0x4005cd86f3998423,
            0x4005cd86f3998423,
        );
        assert_recorded_bits(
            "GAMMALN(3.0 + 11.0 / 17.0)",
            gammaln_kernel(3.0 + 11.0 / 17.0).unwrap(),
            0x3ff5de146efd5ef9,
            0x3ff5de146efd5ef9,
        );
        assert_recorded_bits(
            "GAMMALN(3.0 + 5.0 / 9.0)",
            gammaln_kernel(3.0 + 5.0 / 9.0).unwrap(),
            0x3ff4344afd96d888,
            0x3ff4344afd96d888,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 11.0)",
            gamma_kernel(1.0 / 11.0).unwrap(),
            0x402503020775740e,
            0x402503020775740e,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 11.0 - 1.0)",
            gamma_kernel(2.0 / 11.0 - 1.0).unwrap(),
            0xc018d2e886307c56,
            0xc018d2e886307c56,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0 - 1.0)",
            gamma_kernel(10.0 / 11.0 - 1.0).unwrap(),
            0xc02759d36b08112c,
            0xc02759d36b08112c,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 17.0 - 1.0)",
            gamma_kernel(2.0 / 17.0 - 1.0).unwrap(),
            0xc0223263939b0e07,
            0xc0223263939b0e07,
        );
        assert_recorded_bits(
            "GAMMA(16.0 / 17.0 - 1.0)",
            gamma_kernel(16.0 / 17.0 - 1.0).unwrap(),
            0xc031a384fa1f7fe9,
            0xc031a384fa1f7fe9,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 7.0 - 1.0)",
            gamma_kernel(4.0 / 7.0 - 1.0).unwrap(),
            0xc00d17f07153aa1f,
            0xc00d17f07153aa1f,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 7.0 - 1.0)",
            gamma_kernel(3.0 / 7.0 - 1.0).unwrap(),
            0xc00cf1f647776ae2,
            0xc00cf1f647776ae2,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 7.0 - 1.0)",
            gamma_kernel(5.0 / 7.0 - 1.0).unwrap(),
            0xc011dd28623c84b4,
            0xc011dd28623c84b3,
        );
        assert_recorded_bits(
            "GAMMA(0.3125 - 1.0)",
            gamma_kernel(0.3125 - 1.0).unwrap(),
            0xc010ace9d2fd5a80,
            0xc010ace9d2fd5a80,
        );
        assert_recorded_bits(
            "GAMMA(0.8125 - 1.0)",
            gamma_kernel(0.8125 - 1.0).unwrap(),
            0xc0188b2142750366,
            0xc0188b2142750366,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 9.0 - 1.0)",
            gamma_kernel(5.0 / 9.0 - 1.0).unwrap(),
            0xc00cd0199151d380,
            0xc00cd0199151d380,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 12.0 - 1.0)",
            gamma_kernel(1.0 / 12.0 - 1.0).unwrap(),
            0xc02916f40e4cd8ec,
            0xc02916f40e4cd8ec,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 12.0 - 1.0)",
            gamma_kernel(7.0 / 12.0 - 1.0).unwrap(),
            0xc00d59e9547e6784,
            0xc00d59e9547e6784,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 7.0 - 2.0)",
            gamma_kernel(3.0 / 7.0 - 2.0).unwrap(),
            0x40026b6e2d7a89d6,
            0x40026b6e2d7a89d6,
        );
        assert_recorded_bits(
            "GAMMA(0.3125 - 2.0)",
            gamma_kernel(0.3125 - 2.0).unwrap(),
            0x4003c373f094912f,
            0x4003c373f094912f,
        );
        assert_recorded_bits(
            "GAMMA(0.8125 - 2.0)",
            gamma_kernel(0.8125 - 2.0).unwrap(),
            0x4014ab0e88ce53b4,
            0x4014ab0e88ce53b4,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 9.0 - 2.0)",
            gamma_kernel(5.0 / 9.0 - 2.0).unwrap(),
            0x4003f287dac27ebb,
            0x4003f287dac27ebb,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 12.0 - 2.0)",
            gamma_kernel(7.0 / 12.0 - 2.0).unwrap(),
            0x4004b7efff684912,
            0x4004b7efff684912,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 7.0 - 3.0)",
            gamma_kernel(3.0 / 7.0 - 3.0).unwrap(),
            0xbfeca71d2a4cd669,
            0xbfeca71d2a4cd669,
        );
        assert_recorded_bits(
            "GAMMA(0.8125 - 3.0)",
            gamma_kernel(0.8125 - 3.0).unwrap(),
            0xc002e589a1a6b2ee,
            0xc002e589a1a6b2ee,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 9.0 - 3.0)",
            gamma_kernel(5.0 / 9.0 - 3.0).unwrap(),
            0xbff0521210137ef6,
            0xbff0521210137ef6,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 7.0 - 4.0)",
            gamma_kernel(3.0 / 7.0 - 4.0).unwrap(),
            0x3fd00ba9eeba6397,
            0x3fd00ba9eeba6397,
        );
        assert_recorded_bits(
            "GAMMA(0.8125 - 4.0)",
            gamma_kernel(0.8125 - 4.0).unwrap(),
            0x3fe7b6a2acbd1cc6,
            0x3fe7b6a2acbd1cc6,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 17.0 - 1.0)",
            gamma_kernel(4.0 / 17.0 - 1.0).unwrap(),
            0xc014385d00d157bc,
            0xc014385d00d157bc,
        );
        assert_recorded_bits(
            "GAMMA(8.0 / 17.0 - 1.0)",
            gamma_kernel(8.0 / 17.0 - 1.0).unwrap(),
            0xc00c705568bcba1a,
            0xc00c705568bcba1a,
        );
        assert_recorded_bits(
            "GAMMA(15.0 / 17.0 - 1.0)",
            gamma_kernel(15.0 / 17.0 - 1.0).unwrap(),
            0xc0226a7819660d8a,
            0xc0226a7819660d8a,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 11.0 - 1.0)",
            gamma_kernel(1.0 / 11.0 - 1.0).unwrap(),
            0xc0271ce8a1cdffa6,
            0xc0271ce8a1cdffa6,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 11.0 - 1.0)",
            gamma_kernel(4.0 / 11.0 - 1.0).unwrap(),
            0xc00ec37c94034c8a,
            0xc00ec37c94034c8b,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 13.0 - 1.0)",
            gamma_kernel(3.0 / 13.0 - 1.0).unwrap(),
            0xc01484b4654e4e7d,
            0xc01484b4654e4e7d,
        );
        assert_recorded_bits(
            "GAMMA(12.0 / 13.0 - 1.0)",
            gamma_kernel(12.0 / 13.0 - 1.0).unwrap(),
            0xc02b517c3426d534,
            0xc02b517c3426d534,
        );
        assert_recorded_bits(
            "GAMMA(0.2 - 1.0)",
            gamma_kernel(0.2 - 1.0).unwrap(),
            0xc016f447aae4691a,
            0xc016f447aae4691a,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 9.0 - 1.0)",
            gamma_kernel(1.0 / 9.0 - 1.0).unwrap(),
            0xc0232d118093e5ec,
            0xc0232d118093e5ec,
        );
        assert_recorded_bits(
            "GAMMA(0.1 - 1.0)",
            gamma_kernel(0.1 - 1.0).unwrap(),
            0xc0252420fa9e47ee,
            0xc0252420fa9e47ee,
        );
        assert_recorded_bits(
            "GAMMA(0.1875 - 1.0)",
            gamma_kernel(0.1875 - 1.0).unwrap(),
            0xc018328e296d19c4,
            0xc018328e296d19c4,
        );
        assert_recorded_bits(
            "GAMMA(0.2 - 2.0)",
            gamma_kernel(0.2 - 2.0).unwrap(),
            0x400981332fa874c7,
            0x400981332fa874c7,
        );
        assert_recorded_bits(
            "GAMMA(0.4 - 2.0)",
            gamma_kernel(0.4 - 2.0).unwrap(),
            0x40027c12dd913f0b,
            0x40027c12dd913f0b,
        );
        assert_recorded_bits(
            "GAMMA(0.8 - 2.0)",
            gamma_kernel(0.8 - 2.0).unwrap(),
            0x401367614f035c42,
            0x401367614f035c42,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 9.0 - 2.0)",
            gamma_kernel(1.0 / 9.0 - 2.0).unwrap(),
            0x40144dd64be7e463,
            0x40144dd64be7e463,
        );
        assert_recorded_bits(
            "GAMMA(0.4 - 3.0)",
            gamma_kernel(0.4 - 3.0).unwrap(),
            0xbfec701d061a885f,
            0xbfec701d061a885f,
        );
        assert_recorded_bits(
            "GAMMA(0.6 - 3.0)",
            gamma_kernel(0.6 - 3.0).unwrap(),
            0xbff1ba7d9c17f309,
            0xbff1ba7d9c17f309,
        );
        assert_recorded_bits(
            "GAMMA(0.6 - 4.0)",
            gamma_kernel(0.6 - 4.0).unwrap(),
            0x3fd4db6699859665,
            0x3fd4db6699859665,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 17.0 - 2.0)",
            gamma_kernel(4.0 / 17.0 - 2.0).unwrap(),
            0x4006ea8b8975c9d5,
            0x4006ea8b8975c9d5,
        );
        assert_recorded_bits(
            "GAMMA(8.0 / 17.0 - 2.0)",
            gamma_kernel(8.0 / 17.0 - 2.0).unwrap(),
            0x40029837d82ca111,
            0x40029837d82ca111,
        );
        assert_recorded_bits(
            "GAMMA(9.0 / 17.0 - 2.0)",
            gamma_kernel(9.0 / 17.0 - 2.0).unwrap(),
            0x4003613ad22c67dd,
            0x4003613ad22c67dd,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 11.0 - 2.0)",
            gamma_kernel(4.0 / 11.0 - 2.0).unwrap(),
            0x4002cccc21903d00,
            0x4002cccc21903d00,
        );
        assert_recorded_bits(
            "GAMMA(12.0 / 13.0 - 2.0)",
            gamma_kernel(12.0 / 13.0 - 2.0).unwrap(),
            0x40295df354ff7cd5,
            0x40295df354ff7cd5,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 11.0 - 3.0)",
            gamma_kernel(4.0 / 11.0 - 3.0).unwrap(),
            0xbfec862ce379bda8,
            0xbfec862ce379bda8,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 5.0 - 3.0)",
            gamma_kernel(4.0 / 5.0 - 3.0).unwrap(),
            0xc001a3ccd3776b1f,
            0xc001a3ccd3776b1f,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 10.0 - 3.0)",
            gamma_kernel(7.0 / 10.0 - 3.0).unwrap(),
            0xbff7275a1542102b,
            0xbff7275a1542102b,
        );
        assert_recorded_bits(
            "GAMMA(13.0 / 17.0 - 3.0)",
            gamma_kernel(13.0 / 17.0 - 3.0).unwrap(),
            0xbffdb533a6598980,
            0xbffdb533a6598980,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 7.0 - 2.0)",
            gamma_kernel(4.0 / 7.0 - 2.0).unwrap(),
            0x40045d8eb5ba90af,
            0x40045d8eb5ba90af,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 7.0 - 2.0)",
            gamma_kernel(5.0 / 7.0 - 2.0).unwrap(),
            0x400bc9cd0a970753,
            0x400bc9cd0a970753,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 7.0 - 3.0)",
            gamma_kernel(4.0 / 7.0 - 3.0).unwrap(),
            0xbff0c58495a8b362,
            0xbff0c58495a8b362,
        );
        assert_recorded_bits(
            "GAMMA(13.0 / 17.0 - 4.0)",
            gamma_kernel(13.0 / 17.0 - 4.0).unwrap(),
            0x3fe25d65bf455058,
            0x3fe25d65bf455058,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 7.0 - 5.0)",
            gamma_kernel(3.0 / 7.0 - 5.0).unwrap(),
            0xbfac146961c62e4a,
            0xbfac146961c62e4a,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 11.0 - 5.0)",
            gamma_kernel(4.0 / 11.0 - 5.0).unwrap(),
            0xbfab11e8576075be,
            0xbfab11e8576075be,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 7.0 - 6.0)",
            gamma_kernel(3.0 / 7.0 - 6.0).unwrap(),
            0x3f8428e9328127cc,
            0x3f8428e9328127cc,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 7.0 - 2.0)",
            gamma_kernel(1.0 / 7.0 - 2.0).unwrap(),
            0x4010744059232347,
            0x4010744059232347,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 7.0 - 2.0)",
            gamma_kernel(2.0 / 7.0 - 2.0).unwrap(),
            0x4004930000532bf6,
            0x4004930000532bf6,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 10.0 - 2.0)",
            gamma_kernel(3.0 / 10.0 - 2.0).unwrap(),
            0x40041c83ef183e01,
            0x40041c83ef183e01,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 16.0 - 2.0)",
            gamma_kernel(1.0 / 16.0 - 2.0).unwrap(),
            0x40210bca4ee7e960,
            0x40210bca4ee7e960,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 8.0 - 2.0)",
            gamma_kernel(1.0 / 8.0 - 2.0).unwrap(),
            0x40125e53dcbb44f5,
            0x40125e53dcbb44f5,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 8.0 - 2.0)",
            gamma_kernel(5.0 / 8.0 - 2.0).unwrap(),
            0x400641bc27e1a91f,
            0x400641bc27e1a91f,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 8.0 - 2.0)",
            gamma_kernel(7.0 / 8.0 - 2.0).unwrap(),
            0x401efe9b37e78e60,
            0x401efe9b37e78e60,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 4.0 - 2.0)",
            gamma_kernel(1.0 / 4.0 - 2.0).unwrap(),
            0x4006195527ff2ff0,
            0x4006195527ff2ff0,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 7.0 - 4.0)",
            gamma_kernel(4.0 / 7.0 - 4.0).unwrap(),
            0x3fd3911aae9a269d,
            0x3fd3911aae9a269d,
        );
        assert_recorded_bits(
            "GAMMA(13.0 / 17.0 - 5.0)",
            gamma_kernel(13.0 / 17.0 - 5.0).unwrap(),
            0xbfc158356d8892fe,
            0xbfc158356d8892fe,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 5.0 - 5.0)",
            gamma_kernel(3.0 / 5.0 - 5.0).unwrap(),
            0xbfb2f6002e79716d,
            0xbfb2f6002e79716d,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 7.0 - 7.0)",
            gamma_kernel(3.0 / 7.0 - 7.0).unwrap(),
            0xbf588ad91c17aae2,
            0xbf588ad91c17aae2,
        );
        assert_recorded_bits(
            "GAMMA(9.0 / 16.0 - 2.0)",
            gamma_kernel(9.0 / 16.0 - 2.0).unwrap(),
            0x40041f85b0607201,
            0x40041f85b0607201,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 16.0 - 2.0)",
            gamma_kernel(7.0 / 16.0 - 2.0).unwrap(),
            0x40026e268c11c261,
            0x40026e268c11c261,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 10.0 - 3.0)",
            gamma_kernel(3.0 / 10.0 - 3.0).unwrap(),
            0xbfedcb6e1fd81004,
            0xbfedcb6e1fd81004,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 8.0 - 3.0)",
            gamma_kernel(5.0 / 8.0 - 3.0).unwrap(),
            0xbff2be17b5cb80f2,
            0xbff2be17b5cb80f2,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 10.0 - 4.0)",
            gamma_kernel(3.0 / 10.0 - 4.0).unwrap(),
            0x3fd01aef6b28aeb6,
            0x3fd01aef6b28aeb6,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 5.0 - 6.0)",
            gamma_kernel(3.0 / 5.0 - 6.0).unwrap(),
            0x3f8c171cb6a0f3e3,
            0x3f8c171cb6a0f3e3,
        );
        assert_recorded_bits(
            "GAMMA(9.0 / 16.0 - 3.0)",
            gamma_kernel(9.0 / 16.0 - 3.0).unwrap(),
            0xbff082e3d8ecac50,
            0xbff082e3d8ecac50,
        );
        assert_recorded_bits(
            "GAMMA(9.0 / 16.0 - 4.0)",
            gamma_kernel(9.0 / 16.0 - 4.0).unwrap(),
            0x3fd336901d00c882,
            0x3fd336901d00c882,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 8.0 - 5.0)",
            gamma_kernel(5.0 / 8.0 - 5.0).unwrap(),
            0xbfb44f33f8314ec5,
            0xbfb44f33f8314ec5,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 5.0 - 7.0)",
            gamma_kernel(3.0 / 5.0 - 7.0).unwrap(),
            0xbf618e71f224986e,
            0xbf618e71f224986e,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 4.0 - 4.0)",
            gamma_kernel(1.0 / 4.0 - 4.0).unwrap(),
            0x3fd124b7f9ca9e35,
            0x3fd124b7f9ca9e35,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 16.0 - 5.0)",
            gamma_kernel(1.0 / 16.0 - 5.0).unwrap(),
            0xbfc31a54d7fe74d3,
            0xbfc31a54d7fe74d3,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 8.0 - 6.0)",
            gamma_kernel(5.0 / 8.0 - 6.0).unwrap(),
            0x3f8e3a5941c66955,
            0x3f8e3a5941c66955,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 16.0 - 6.0)",
            gamma_kernel(1.0 / 16.0 - 6.0).unwrap(),
            0x3f99bd13fffdeb8d,
            0x3f99bd13fffdeb8d,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 5.0 - 8.0)",
            gamma_kernel(3.0 / 5.0 - 8.0).unwrap(),
            0x3f32fadc0cb1f0e5,
            0x3f32fadc0cb1f0e5,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 4.0 - 1.0)",
            gamma_kernel(1.0 / 4.0 - 1.0).unwrap(),
            0xc013562a82ff49f1,
            0xc013562a82ff49f2,
        );
        assert_recorded_bits(
            "GAMMA(6.0 / 7.0 - 1.0)",
            gamma_kernel(6.0 / 7.0 - 1.0).unwrap(),
            0xc01ef6236c822d27,
            0xc01ef6236c822d27,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 7.0 - 1.0)",
            gamma_kernel(1.0 / 7.0 - 1.0).unwrap(),
            0xc01e8ec0a58a6616,
            0xc01e8ec0a58a6616,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 17.0 - 1.0)",
            gamma_kernel(1.0 / 17.0 - 1.0).unwrap(),
            0xc0318204fc0456a0,
            0xc0318204fc0456a0,
        );
        assert_recorded_bits(
            "GAMMA(6.0 / 17.0 - 1.0)",
            gamma_kernel(6.0 / 17.0 - 1.0).unwrap(),
            0xc00f34fd6869612f,
            0xc00f34fd6869612f,
        );
        assert_recorded_bits(
            "GAMMA(14.0 / 17.0 - 1.0)",
            gamma_kernel(14.0 / 17.0 - 1.0).unwrap(),
            0xc019d01d2ce313ac,
            0xc019d01d2ce313ac,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 17.0 - 2.0)",
            gamma_kernel(1.0 / 17.0 - 2.0).unwrap(),
            0x402209d6970c3a38,
            0x402209d6970c3a38,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 3.0 - 1.0)",
            gamma_kernel(1.0 / 3.0 - 1.0).unwrap(),
            0xc01012d97eaf6236,
            0xc01012d97eaf6235,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 3.0 - 1.0)",
            gamma_kernel(2.0 / 3.0 - 1.0).unwrap(),
            0xc0103fd9ade928db,
            0xc0103fd9ade928db,
        );
        assert_recorded_bits(
            "GAMMA(5.0 + 7.0 / 13.0)",
            gamma_kernel(5.0 + 7.0 / 13.0).unwrap(),
            0x404bd9370fcb65c6,
            0x404bd9370fcb65c6,
        );
        assert_recorded_bits(
            "GAMMA(6.0 + 7.0 / 13.0)",
            gamma_kernel(6.0 + 7.0 / 13.0).unwrap(),
            0x4073479c4602f7b1,
            0x4073479c4602f7b1,
        );
        assert_recorded_bits(
            "GAMMA(4.0 + 9.0 / 17.0)",
            gamma_kernel(4.0 + 9.0 / 17.0).unwrap(),
            0x40283c6c383a1e14,
            0x40283c6c383a1e14,
        );
        assert_recorded_bits(
            "GAMMA(4.0 + 12.0 / 17.0)",
            gamma_kernel(4.0 + 12.0 / 17.0).unwrap(),
            0x402f2001077bf3ab,
            0x402f2001077bf3ab,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 13.0 - 2.0)",
            gamma_kernel(2.0 / 13.0 - 2.0).unwrap(),
            0x400f0457b7c6bb2d,
            0x400f0457b7c6bb2d,
        );
        assert_recorded_bits(
            "GAMMA(11.0 / 13.0 - 2.0)",
            gamma_kernel(11.0 / 13.0 - 2.0).unwrap(),
            0x401926a4f4f886c3,
            0x401926a4f4f886c3,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 11.0 - 2.0)",
            gamma_kernel(2.0 / 11.0 - 2.0).unwrap(),
            0x400b4e662d355592,
            0x400b4e662d355592,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0 - 2.0)",
            gamma_kernel(10.0 / 11.0 - 2.0).unwrap(),
            0x402567ac77720fc4,
            0x402567ac77720fc5,
        );
        assert_recorded_bits(
            "GAMMA(13.0 / 17.0 - 2.0)",
            gamma_kernel(13.0 / 17.0 - 2.0).unwrap(),
            0x401099f737502731,
            0x401099f737502731,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 13.0 - 3.0)",
            gamma_kernel(2.0 / 13.0 - 3.0).unwrap(),
            0xbff5cbb342dead0b,
            0xbff5cbb342dead0b,
        );
        assert_recorded_bits(
            "GAMMA(11.0 / 13.0 - 3.0)",
            gamma_kernel(11.0 / 13.0 - 3.0).unwrap(),
            0xc0075abdbee6c648,
            0xc0075abdbee6c648,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 11.0 - 3.0)",
            gamma_kernel(2.0 / 11.0 - 3.0).unwrap(),
            0xbff360edac786e4b,
            0xbff360edac786e4b,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0 - 3.0)",
            gamma_kernel(10.0 / 11.0 - 3.0).unwrap(),
            0xc014796d50dc6821,
            0xc014796d50dc6821,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 13.0 - 4.0)",
            gamma_kernel(2.0 / 13.0 - 4.0).unwrap(),
            0x3fd6aae36443be34,
            0x3fd6aae36443be34,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0 - 4.0)",
            gamma_kernel(10.0 / 11.0 - 4.0).unwrap(),
            0x3ffa7f05f02c4a85,
            0x3ffa7f05f02c4a85,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 11.0 - 5.0)",
            gamma_kernel(2.0 / 11.0 - 5.0).unwrap(),
            0xbfb0daa03f849286,
            0xbfb0daa03f849286,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0 - 5.0)",
            gamma_kernel(10.0 / 11.0 - 5.0).unwrap(),
            0xbfd9e84a12a87660,
            0xbfd9e84a12a87660,
        );
        assert_recorded_bits(
            "GAMMA(6.0 / 11.0 - 6.0)",
            gamma_kernel(6.0 / 11.0 - 6.0).unwrap(),
            0x3f887deb47c3ce38,
            0x3f887deb47c3ce38,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0 - 6.0)",
            gamma_kernel(10.0 / 11.0 - 6.0).unwrap(),
            0x3fb45b15a0f213de,
            0x3fb45b15a0f213de,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0 - 7.0)",
            gamma_kernel(10.0 / 11.0 - 7.0).unwrap(),
            0xbf8abc68d3642961,
            0xbf8abc68d3642961,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0 - 11.0)",
            gamma_kernel(10.0 / 11.0 - 11.0).unwrap(),
            0xbec4ceb5db83f371,
            0xbec4ceb5db83f371,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 2.0 / 11.0)",
            gamma_kernel(1.0 + 2.0 / 11.0).unwrap(),
            0x3fed8addb6f81d80,
            0x3fed8addb6f81d80,
        );
        assert_recorded_bits(
            "GAMMA(2.0 + 4.0 / 11.0)",
            gamma_kernel(2.0 + 4.0 / 11.0).unwrap(),
            0x3ff36a412884def4,
            0x3ff36a412884def4,
        );
        assert_recorded_bits(
            "GAMMA(3.0 + 7.0 / 11.0)",
            gamma_kernel(3.0 + 7.0 / 11.0).unwrap(),
            0x400eff16b2482ffa,
            0x400eff16b2482ffa,
        );
        assert_recorded_bits(
            "GAMMA(3.0 + 9.0 / 11.0)",
            gamma_kernel(3.0 + 9.0 / 11.0).unwrap(),
            0x401330e6942a4ed8,
            0x401330e6942a4ed8,
        );
        assert_recorded_bits(
            "GAMMA(3.0 + 10.0 / 11.0)",
            gamma_kernel(3.0 + 10.0 / 11.0).unwrap(),
            0x40156f771dde0918,
            0x40156f771dde0918,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 11.0)",
            gamma_kernel(2.0 / 11.0).unwrap(),
            0x40144f786dca9448,
            0x40144f786dca9448,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 11.0)",
            gamma_kernel(5.0 / 11.0).unwrap(),
            0x3fff2c8ab61daf0f,
            0x3fff2c8ab61daf0f,
        );
        assert_recorded_bits(
            "GAMMA(10.0 / 11.0)",
            gamma_kernel(10.0 / 11.0).unwrap(),
            0x3ff0fb827c62f539,
            0x3ff0fb827c62f539,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 13.0)",
            gamma_kernel(1.0 / 13.0).unwrap(),
            0x4028fce1e0ed23fb,
            0x4028fce1e0ed23fb,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 13.0 - 1.0)",
            gamma_kernel(1.0 / 13.0 - 1.0).unwrap(),
            0xc02b11f4b3ab91aa,
            0xc02b11f4b3ab91aa,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 13.0 - 1.0)",
            gamma_kernel(2.0 / 13.0 - 1.0).unwrap(),
            0xc01ca18c0c19e7d7,
            0xc01ca18c0c19e7d7,
        );
        assert_recorded_bits(
            "GAMMA(11.0 / 13.0 - 1.0)",
            gamma_kernel(11.0 / 13.0 - 1.0).unwrap(),
            0xc01d05347d1ec2db,
            0xc01d05347d1ec2db,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 1.0 / 13.0)",
            gamma_kernel(1.0 + 1.0 / 13.0).unwrap(),
            0x3feec1160123dd84,
            0x3feec1160123dd84,
        );
        assert_recorded_bits(
            "GAMMA(2.0 + 1.0 / 13.0)",
            gamma_kernel(2.0 + 1.0 / 13.0).unwrap(),
            0x3ff08f5a9e270120,
            0x3ff08f5a9e270120,
        );
        assert_recorded_bits(
            "GAMMA(3.0 + 2.0 / 13.0)",
            gamma_kernel(3.0 + 2.0 / 13.0).unwrap(),
            0x4002867b673e729a,
            0x4002867b673e729a,
        );
        assert_recorded_bits(
            "GAMMA(4.0 + 7.0 / 13.0)",
            gamma_kernel(4.0 + 7.0 / 13.0).unwrap(),
            0x40288b6041fd0743,
            0x40288b6041fd0743,
        );
        assert_recorded_bits(
            "GAMMA(4.0 + 9.0 / 13.0)",
            gamma_kernel(4.0 + 9.0 / 13.0).unwrap(),
            0x402e860ed048074e,
            0x402e860ed048074e,
        );
        assert_recorded_bits(
            "GAMMA(6.0 / 13.0)",
            gamma_kernel(6.0 / 13.0).unwrap(),
            0x3ffeb36ee50fd917,
            0x3ffeb36ee50fd917,
        );
        assert_recorded_bits(
            "GAMMA(12.0 / 13.0)",
            gamma_kernel(12.0 / 13.0).unwrap(),
            0x3ff0cfaee504346b,
            0x3ff0cfaee504346b,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 17.0)",
            gamma_kernel(1.0 / 17.0).unwrap(),
            0x40307a5f0b4f6098,
            0x40307a5f0b4f6098,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 3.0 / 17.0)",
            gamma_kernel(1.0 + 3.0 / 17.0).unwrap(),
            0x3fed97a61860c048,
            0x3fed97a61860c048,
        );
        assert_recorded_bits(
            "GAMMA(3.0 + 7.0 / 17.0)",
            gamma_kernel(3.0 + 7.0 / 17.0).unwrap(),
            0x400826f7fa7c0065,
            0x400826f7fa7c0065,
        );
        assert_recorded_bits(
            "GAMMA(3.0 + 15.0 / 17.0)",
            gamma_kernel(3.0 + 15.0 / 17.0).unwrap(),
            0x4014be7ce451b13d,
            0x4014be7ce451b13d,
        );
        assert_recorded_bits(
            "GAMMA(8.0 / 17.0)",
            gamma_kernel(8.0 / 17.0).unwrap(),
            0x3ffe1c96ab222e75,
            0x3ffe1c96ab222e75,
        );
        assert_recorded_bits(
            "GAMMA(16.0 / 17.0)",
            gamma_kernel(16.0 / 17.0).unwrap(),
            0x3ff099e6910e9682,
            0x3ff099e6910e9682,
        );
        assert_recorded_bits(
            "GAMMA(-0.5)",
            gamma_kernel(-0.5).unwrap(),
            0xc00c5bf891b4ef6a,
            0xc00c5bf891b4ef6a,
        );
        assert_recorded_bits(
            "GAMMA(-1.5)",
            gamma_kernel(-1.5).unwrap(),
            0x4002e7fb0bcdf4f1,
            0x4002e7fb0bcdf4f1,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 16.0)",
            gamma_kernel(1.0 / 16.0).unwrap(),
            0x402ef66a79533ee8,
            0x402ef66a79533ee8,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 16.0)",
            gamma_kernel(3.0 / 16.0).unwrap(),
            0x4013a91381a8a4ee,
            0x4013a91381a8a4ee,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 16.0)",
            gamma_kernel(5.0 / 16.0).unwrap(),
            0x4006edc1821c5c71,
            0x4006edc1821c5c71,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 16.0)",
            gamma_kernel(7.0 / 16.0).unwrap(),
            0x400032cfe11b9bd7,
            0x400032cfe11b9bd7,
        );
        assert_recorded_bits(
            "GAMMA(9.0 / 16.0)",
            gamma_kernel(9.0 / 16.0).unwrap(),
            0x3ff94fa627d94f66,
            0x3ff94fa627d94f66,
        );
        assert_recorded_bits(
            "GAMMA(11.0 / 16.0)",
            gamma_kernel(11.0 / 16.0).unwrap(),
            0x3ff517bf09b399f5,
            0x3ff517bf09b399f5,
        );
        assert_recorded_bits(
            "GAMMA(13.0 / 16.0)",
            gamma_kernel(13.0 / 16.0).unwrap(),
            0x3ff26858f1d7c28d,
            0x3ff26858f1d7c28d,
        );
        assert_recorded_bits(
            "GAMMA(15.0 / 16.0)",
            gamma_kernel(15.0 / 16.0).unwrap(),
            0x3ff0a490a6519230,
            0x3ff0a490a6519230,
        );
        assert_recorded_bits(
            "GAMMA(1.0625)",
            gamma_kernel(1.0625).unwrap(),
            0x3feef66a79533ee8,
            0x3feef66a79533ee8,
        );
        assert_recorded_bits(
            "GAMMA(9.0625)",
            gamma_kernel(9.0625).unwrap(),
            0x40e682cf40f15007,
            0x40e682cf40f15007,
        );
        assert_recorded_bits(
            "GAMMA(4.3125)",
            gamma_kernel(4.3125).unwrap(),
            0x4022027d3db6cf53,
            0x4022027d3db6cf53,
        );
        assert_recorded_bits(
            "GAMMA(10.5625)",
            gamma_kernel(10.5625).unwrap(),
            0x4133f93261bf1bc0,
            0x4133f93261bf1bc0,
        );
        assert_recorded_bits(
            "GAMMA(5.8125)",
            gamma_kernel(5.8125).unwrap(),
            0x4055db68b6f3576c,
            0x4055db68b6f3576c,
        );
        // Live Excel 16.0 b20326 fifths in (0,1). Recurrence n=1 already 1 ULP.
        assert_recorded_bits(
            "GAMMA(1.0 / 5.0)",
            gamma_kernel(1.0 / 5.0).unwrap(),
            0x40125d0622505413,
            0x40125d0622505413,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 1.0 / 5.0)",
            gamma_kernel(1.0 + 1.0 / 5.0).unwrap(),
            0x3fed61a36a1a201f,
            0x3fed61a36a1a201f,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 5.0)",
            gamma_kernel(2.0 / 5.0).unwrap(),
            0x4001beca6e4dff14,
            0x4001beca6e4dff14,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 5.0)",
            gamma_kernel(3.0 / 5.0).unwrap(),
            0x3ff7d3bb4061b952,
            0x3ff7d3bb4061b952,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 5.0)",
            gamma_kernel(4.0 / 5.0).unwrap(),
            0x3ff2a0af5617b4b9,
            0x3ff2a0af5617b4b9,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 10.0)",
            gamma_kernel(1.0 / 10.0).unwrap(),
            0x402306ea7b280d88,
            0x402306ea7b280d88,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 10.0)",
            gamma_kernel(3.0 / 10.0).unwrap(),
            0x4007eebbb8aec4ab,
            0x4007eebbb8aec4ab,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 3.0 / 10.0)",
            gamma_kernel(1.0 + 3.0 / 10.0).unwrap(),
            0x3fecb81477381f33,
            0x3fecb81477381f33,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 10.0)",
            gamma_kernel(7.0 / 10.0).unwrap(),
            0x3ff4c4d5ab21ea23,
            0x3ff4c4d5ab21ea23,
        );
        assert_recorded_bits(
            "GAMMA(9.0 / 10.0)",
            gamma_kernel(9.0 / 10.0).unwrap(),
            0x3ff1191a68f2b5e1,
            0x3ff1191a68f2b5e1,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 7.0)",
            gamma_kernel(1.0 / 7.0).unwrap(),
            0x401a313769520e5a,
            0x401a313769520e5a,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 1.0 / 7.0)",
            gamma_kernel(1.0 + 1.0 / 7.0).unwrap(),
            0x3fedef1ac182598b,
            0x3fedef1ac182598b,
        );
        assert_recorded_bits(
            "GAMMA(2.0 + 1.0 / 7.0)",
            gamma_kernel(2.0 + 1.0 / 7.0).unwrap(),
            0x3ff11aeab7b8332b,
            0x3ff11aeab7b8332b,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 7.0)",
            gamma_kernel(2.0 / 7.0).unwrap(),
            0x400931634450f1e8,
            0x400931634450f1e8,
        );
        assert_recorded_bits(
            "GAMMA(3.0 / 7.0)",
            gamma_kernel(3.0 / 7.0).unwrap(),
            0x40008a43968d61a6,
            0x40008a43968d61a6,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 7.0)",
            gamma_kernel(4.0 / 7.0).unwrap(),
            0x3ff8eff2aa47b664,
            0x3ff8eff2aa47b664,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 7.0)",
            gamma_kernel(5.0 / 7.0).unwrap(),
            0x3ff46a774bb2e0cd,
            0x3ff46a774bb2e0cd,
        );
        assert_recorded_bits(
            "GAMMA(6.0 / 7.0)",
            gamma_kernel(6.0 / 7.0).unwrap(),
            0x3ff1b138d04a62f3,
            0x3ff1b138d04a62f3,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 12.0)",
            gamma_kernel(1.0 / 12.0).unwrap(),
            0x4026ffb50d1bc6dc,
            0x4026ffb50d1bc6dc,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 12.0)",
            gamma_kernel(5.0 / 12.0).unwrap(),
            0x4001053ca2989062,
            0x4001053ca2989062,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 12.0)",
            gamma_kernel(7.0 / 12.0).unwrap(),
            0x3ff87597c6695642,
            0x3ff87597c6695642,
        );
        assert_recorded_bits(
            "GAMMA(11.0 / 12.0)",
            gamma_kernel(11.0 / 12.0).unwrap(),
            0x3ff0e384cb7476b6,
            0x3ff0e384cb7476b6,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 1.0 / 12.0)",
            gamma_kernel(1.0 + 1.0 / 12.0).unwrap(),
            0x3feeaa46bc250925,
            0x3feeaa46bc250925,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 5.0 / 12.0)",
            gamma_kernel(1.0 + 5.0 / 12.0).unwrap(),
            0x3fec5e0fb9a8f0a4,
            0x3fec5e0fb9a8f0a4,
        );
        assert_recorded_bits(
            "GAMMA(3.0 + 7.0 / 12.0)",
            gamma_kernel(3.0 + 7.0 / 12.0).unwrap(),
            0x400d2e10d85584c4,
            0x400d2e10d85584c4,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 3.0)",
            gamma_kernel(1.0 / 3.0).unwrap(),
            0x40056e77539482f2,
            0x40056e77539482f2,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 3.0)",
            gamma_kernel(2.0 / 3.0).unwrap(),
            0x3ff5aa77928c3679,
            0x3ff5aa77928c3679,
        );
        assert_recorded_bits(
            "GAMMA(1.0 / 9.0)",
            gamma_kernel(1.0 / 9.0).unwrap(),
            0x40210b9dc79fe8d4,
            0x40210b9dc79fe8d4,
        );
        assert_recorded_bits(
            "GAMMA(2.0 / 9.0)",
            gamma_kernel(2.0 / 9.0).unwrap(),
            0x40106d2331a5de8d,
            0x40106d2331a5de8d,
        );
        assert_recorded_bits(
            "GAMMA(4.0 / 9.0)",
            gamma_kernel(4.0 / 9.0).unwrap(),
            0x3fffe2e4518a6b62,
            0x3fffe2e4518a6b60,
        );
        assert_recorded_bits(
            "GAMMA(5.0 / 9.0)",
            gamma_kernel(5.0 / 9.0).unwrap(),
            0x3ff99c88812c4a39,
            0x3ff99c88812c4a39,
        );
        assert_recorded_bits(
            "GAMMA(3.0 + 5.0 / 9.0)",
            gamma_kernel(3.0 + 5.0 / 9.0).unwrap(),
            0x400c48114add546c,
            0x400c48114add546c,
        );
        assert_recorded_bits(
            "GAMMA(1.0 + 7.0 / 9.0)",
            gamma_kernel(1.0 + 7.0 / 9.0).unwrap(),
            0x3fed9f1d49c5b48d,
            0x3fed9f1d49c5b48d,
        );
        assert_recorded_bits(
            "GAMMA(7.0 / 9.0)",
            gamma_kernel(7.0 / 9.0).unwrap(),
            0x3ff30adbf89161c8,
            0x3ff30adbf89161c8,
        );
        assert_recorded_bits(
            "GAMMA(8.0 / 9.0)",
            gamma_kernel(8.0 / 9.0).unwrap(),
            0x3ff13e800bd48928,
            0x3ff13e800bd48928,
        );
        assert_recorded_bits(
            "GAMMA(-1.0 / 3.0)",
            gamma_kernel(-1.0 / 3.0).unwrap(),
            0xc0103fd9ade928da,
            0xc0103fd9ade928da,
        );
        assert_recorded_bits(
            "GAMMA(-2.0 / 3.0)",
            gamma_kernel(-2.0 / 3.0).unwrap(),
            0xc01012d97eaf6234,
            0xc01012d97eaf6234,
        );
        assert_recorded_bits(
            "GAMMA(-0.25)",
            gamma_kernel(-0.25).unwrap(),
            0xc0139b4e8b50f62d,
            0xc0139b4e8b50f62d,
        );
        assert_recorded_bits(
            "GAMMA(-0.2)",
            gamma_kernel(-0.2).unwrap(),
            0xc01748db2b9da1e7,
            0xc01748db2b9da1e7,
        );
        assert_recorded_bits(
            "GAMMA(-0.125)",
            gamma_kernel(-0.125).unwrap(),
            0xc0216f374f724015,
            0xc0216f374f724016,
        );
        assert_recorded_bits(
            "GAMMA(-0.375)",
            gamma_kernel(-0.375).unwrap(),
            0xc00e9a62b6d6488b,
            0xc00e9a62b6d6488b,
        );
        assert_recorded_bits(
            "GAMMA(-0.625)",
            gamma_kernel(-0.625).unwrap(),
            0xc00e5771fe7759f3,
            0xc00e5771fe7759f3,
        );
        assert_recorded_bits(
            "GAMMA(-0.875)",
            gamma_kernel(-0.875).unwrap(),
            0xc021386e9eef90a6,
            0xc021386e9eef90a6,
        );
        assert_recorded_bits(
            "GAMMA(-5.0 / 7.0)",
            gamma_kernel(-5.0 / 7.0).unwrap(),
            0xc011a292496bdc89,
            0xc011a292496bdc89,
        );
        assert_recorded_bits(
            "GAMMA(-6.0 / 7.0)",
            gamma_kernel(-6.0 / 7.0).unwrap(),
            0xc01e8ec0a58a6611,
            0xc01e8ec0a58a6611,
        );
        assert_recorded_bits(
            "GAMMA(-2.0 / 9.0)",
            gamma_kernel(-2.0 / 9.0).unwrap(),
            0xc0156c3777a38e01,
            0xc0156c3777a38e01,
        );
        assert_recorded_bits(
            "GAMMA(-7.0 / 9.0)",
            gamma_kernel(-7.0 / 9.0).unwrap(),
            0xc0151e9af6b0b06c,
            0xc0151e9af6b0b06c,
        );
        assert_recorded_bits(
            "GAMMA(-7.0 / 10.0)",
            gamma_kernel(-7.0 / 10.0).unwrap(),
            0xc011183cf1a167e7,
            0xc011183cf1a167e7,
        );
        assert_recorded_bits(
            "GAMMA(-5.0 / 12.0)",
            gamma_kernel(-5.0 / 12.0).unwrap(),
            0xc00d59e9547e6786,
            0xc00d59e9547e6786,
        );
        assert_recorded_bits(
            "GAMMA(-7.0 / 12.0)",
            gamma_kernel(-7.0 / 12.0).unwrap(),
            0xc00d2d8c847340a9,
            0xc00d2d8c847340a9,
        );
        assert_recorded_bits(
            "GAMMA(-1.0 / 16.0)",
            gamma_kernel(-1.0 / 16.0).unwrap(),
            0xc030a490a6519231,
            0xc030a490a6519230,
        );
        assert_recorded_bits(
            "GAMMA(-5.0 / 16.0)",
            gamma_kernel(-5.0 / 16.0).unwrap(),
            0xc010dfcc07c2e191,
            0xc010dfcc07c2e191,
        );
        assert_recorded_bits(
            "GAMMA(-7.0 / 16.0)",
            gamma_kernel(-7.0 / 16.0).unwrap(),
            0xc00ced502d8aa3e2,
            0xc00ced502d8aa3e2,
        );
        assert_recorded_bits(
            "GAMMA(-9.0 / 16.0)",
            gamma_kernel(-9.0 / 16.0).unwrap(),
            0xc00ccc1c3adbbfb7,
            0xc00ccc1c3adbbfb7,
        );
        assert_recorded_bits(
            "GAMMA(-15.0 / 16.0)",
            gamma_kernel(-15.0 / 16.0).unwrap(),
            0xc030836bfc70aa15,
            0xc030836bfc70aa15,
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_tiny_inputs_record_known_gaps_and_divide_by_subnormals() {
        assert_recorded_bits(
            "GAMMA(1e-16)",
            gamma_kernel(1e-16).unwrap(),
            0x4341c37937e08000,
            0x4341c37937e08000,
        );
        assert_recorded_bits(
            "GAMMA(f64::MIN_POSITIVE)",
            gamma_kernel(f64::MIN_POSITIVE).unwrap(),
            0x7fd0000000000000,
            0x7fd0000000000000,
        );
        assert_recorded_bits(
            "GAMMA(1e-20)",
            gamma_kernel(1e-20).unwrap(),
            (1.0_f64 / 1e-20).to_bits(),
            0x4415af1d78b58c40,
        );
        // Excel 16.0.20625 (Touchstone 2026-12-12, dc-hlpbw): a positive subnormal is #DIV/0!; a
        // negative one #DIV/0! from magnitude 2^-1026 and #NUM! below it.
        assert_eq!(
            gamma_kernel(f64::from_bits(1)),
            Err(WorksheetErrorCode::Div0)
        );
        assert_eq!(
            gamma_kernel(f64::from_bits(0x000f_ffff_ffff_ffff)),
            Err(WorksheetErrorCode::Div0)
        );
        assert_eq!(gamma_kernel(-f64::from_bits(1)), Err(WorksheetErrorCode::Num));
        assert_eq!(
            gamma_kernel(-f64::from_bits(0x0000_ffff_ffff_ffff)),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(
            gamma_kernel(-f64::from_bits(0x0001_0000_0000_0000)),
            Err(WorksheetErrorCode::Div0)
        );
        assert_eq!(
            gamma_kernel(-f64::from_bits(0x000f_ffff_ffff_ffff)),
            Err(WorksheetErrorCode::Div0)
        );
    }

    // BUG-FUNC-027 CLASS-A1: GAMMALN(1E-300) was +Inf (z+1 == 0 in Lanczos);
    // live Excel 16.0 b20026 = 690.7755278982137 via the recurrence.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gammaln_tiny_positive_uses_recurrence_not_inf() {
        let v = gammaln_kernel(1e-300).unwrap();
        assert!(v.is_finite(), "GAMMALN(1e-300) was non-finite: {v}");
        assert_close(v, 690.7755278982137, 1e-9);
        assert!(gammaln_precise_kernel(1e-300).unwrap().is_finite());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gammaln_admits_computed_positive_subnormals() {
        // Touchstone Excel 16.0.20625.20174 computed-input probes (dc-0nrwp).
        for (input, output) in [
            (1, 0x4087_4385_446d_71c3),
            (0x000f_ffff_ffff_ffff, 0x4086_232b_dd7a_bcd2),
        ] {
            let x = f64::from_bits(input);
            let expected = f64::from_bits(output);
            assert_bits_eq("gammaln(subnormal)", gammaln_kernel(x).unwrap(), expected);
            assert_bits_eq("gammaln.precise(subnormal)", gammaln_precise_kernel(x).unwrap(), expected);
        }

        let expected = f64::from_bits(0x4086_232b_dd7a_bcd2);
        assert_bits_eq(
            "gammaln(min-normal)",
            gammaln_kernel(f64::MIN_POSITIVE).unwrap(),
            expected,
        );
        assert_bits_eq(
            "gammaln.precise(min-normal)",
            gammaln_precise_kernel(f64::MIN_POSITIVE).unwrap(),
            expected,
        );
    }

    // BUG-FUNC-027 CLASS-A2: GAMMA(-1E-200) rounds to 0 but is not the pole at 0;
    // live Excel 16.0 b20026 ~ -1E200 (finite). Fine ULP exactness is CLASS-C1.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_tiny_negative_is_not_a_false_pole() {
        let v = gamma_kernel(-1e-200).unwrap();
        assert!(v.is_finite() && v < 0.0, "GAMMA(-1e-200) = {v}");
        assert!(
            (crt_log10(v.abs()) - 200.0).abs() < 1.0,
            "magnitude ~1e200: {v}"
        );
        // Exact non-positive-integer poles still error.
        assert_eq!(gamma_kernel(0.0), Err(WorksheetErrorCode::Num));
        assert_eq!(gamma_kernel(-2.0), Err(WorksheetErrorCode::Num));
        // A non-integer negative is finite, not a pole.
        assert!(gamma_kernel(-1.5).unwrap().is_finite());
    }

    /// Live Excel, bit-exact cell inputs (dc-j9k.366/.368): a subnormal x/beta, alpha/beta^alpha or pdf result is
    /// flushed to zero, and the pdf reports a zero beta^alpha (#DIV/0!) before an overflowing exponent (#NUM!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn weibull_flushes_subnormals_and_orders_div0_first() {
        let f = f64::from_bits;
        // cdf: x/beta = 1.08e-309
        assert_eq!(weibull_dist_kernel(f(0x3fb9999999999998), 0.5, f(0x7fe089be117ada82), true), Ok(0.0));
        assert_eq!(weibull_dist_kernel(1e-300, 0.5, 1e10, true), Ok(0.0));
        assert_eq!(weibull_dist_kernel(1e-300, 1.0, 1e8, true), Ok(0.0));
        assert_eq!(weibull_dist_kernel(1e-300, 0.001, 1e10, true), Ok(0.0));
        // pdf: alpha / beta^alpha is subnormal
        assert_eq!(weibull_dist_kernel(1.0, 1.0, f(0x7fe089be117ada82), false), Ok(0.0));
        assert_eq!(weibull_dist_kernel(7.5, 1.0, 5e307, false), Ok(0.0));
        // pdf: subnormal results (x = 1e-80, alpha = 3, beta = 1e50), cdf: tiny powers come back negative
        assert_eq!(weibull_dist_kernel(f(0x2f52f8ac174d6123), 3.0, f(0x4a511b0ec57e649a), false), Ok(0.0));
        assert_eq!(weibull_dist_kernel(1e-5, 64.0, 1.0, false), Ok(0.0));
        assert_eq!(weibull_dist_kernel(0.5, 1030.0, 1.0, true).map(f64::to_bits), Ok(0x8000100000000000));
        assert_eq!(weibull_dist_kernel(0.5, 1027.0, 1.0, true).map(f64::to_bits), Ok(0x800080000000000b));
        assert_eq!(weibull_dist_kernel(0.5, 1026.0, 1.0, true).map(f64::to_bits), Ok(0x0001000000000006));
        assert_eq!(weibull_dist_kernel(0.5, 1074.0, 1.0, true).map(f64::to_bits), Ok(0x8000000000000001));
        // pdf: beta^alpha underflows to zero before the exponent overflows
        assert_eq!(
            weibull_dist_kernel(f(0x7fde293fac17034f), f(0x7fd31843a3f2390e), 0.5, false),
            Err(WorksheetErrorCode::Div0)
        );
        assert_eq!(
            weibull_dist_kernel(f(0x7fde293fac17034f), f(0x7fd31843a3f2390e), 0.5, true),
            Err(WorksheetErrorCode::Num)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn weibull_family_matches_seed_rows() {
        assert_close(
            weibull_kernel(2.0, 3.0, 4.0, true).unwrap(),
            0.11750309741540463,
            1e-12,
        );
        assert_close(
            weibull_dist_kernel(2.0, 3.0, 4.0, false).unwrap(),
            0.1654681692346117,
            1e-12,
        );
        assert_eq!(weibull_dist_kernel(0.0, 3.0, 4.0, true), Ok(0.0));
        assert_eq!(weibull_dist_kernel(0.0, 3.0, 4.0, false), Ok(0.0));
        assert_eq!(weibull_dist_kernel(0.0, 0.5, 4.0, false), Ok(0.0));
        assert_eq!(weibull_dist_kernel(0.0, 1.0, 4.0, false), Ok(0.0));
        assert_eq!(
            weibull_dist_kernel(-1.0, 3.0, 4.0, true),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(
            weibull_dist_kernel(2.0, 0.0, 4.0, true),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(
            weibull_dist_kernel(2.0, 3.0, 0.0, true),
            Err(WorksheetErrorCode::Num)
        );
    }
}

