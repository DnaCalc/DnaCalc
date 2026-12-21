use crate::ported::special_dist_family::erfc_of_sqrt_half_x;
use crate::ported::special_math_common::bratio;
use crate::value::WorksheetErrorCode;

fn truncate_positive_integer(value: f64) -> Result<f64, WorksheetErrorCode> {
    let truncated = value.trunc();
    // Excel docs: #NUM! when deg_freedom > 1e10 (strictly greater); 1e10 itself is admitted.
    if !truncated.is_finite() || truncated < 1.0 || truncated > 1e10 {
        Err(WorksheetErrorCode::Num)
    } else {
        Ok(truncated)
    }
}

fn validate_probability_open_unit(probability: f64) -> Result<f64, WorksheetErrorCode> {
    if !probability.is_finite() || probability <= 0.0 || probability >= 1.0 {
        Err(WorksheetErrorCode::Num)
    } else {
        Ok(probability)
    }
}

fn validate_nonnegative_x(x: f64) -> Result<f64, WorksheetErrorCode> {
    if !x.is_finite() || x < 0.0 {
        Err(WorksheetErrorCode::Num)
    } else {
        Ok(x)
    }
}

pub fn chisq_pdf_kernel(x: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    let x = validate_nonnegative_x(x)?;
    let k = truncate_positive_integer(deg_freedom)?;
    if x == 0.0 {
        return if k == 1.0 {
            // CDF limit is finite but density diverges to +inf; Excel returns #NUM!
            Err(WorksheetErrorCode::Num)
        } else if k == 2.0 {
            Ok(0.5)
        } else {
            Ok(0.0)
        };
    }
    // Excel 20527: 513 paired controls, including overflowing direct gamma
    // normalizers, identify the same stored Poisson-mass density as GAMMA.DIST.
    crate::ported::beta_gamma_stats_family::gamma_dist_kernel(x, k / 2.0, 2.0, false)
}

pub fn chisq_dist_kernel(
    x: f64,
    deg_freedom: f64,
    cumulative: bool,
) -> Result<f64, WorksheetErrorCode> {
    let x = validate_nonnegative_x(x)?;
    let k = truncate_positive_integer(deg_freedom)?;
    if cumulative {
        // CHISQ.DIST(x, df, TRUE) is GAMMA.DIST(x, df/2, 2, TRUE) (live Excel 16.0 b20228: 88 of 88
        // across df in {1,2,3,4,5,6,8,10}; at df = 1 ERF.PRECISE(SQRT(x/2)) on 154 of 154, where the
        // stagings SQRT(x)/SQRT(2) and SQRT(x)*(1/SQRT(2)) fail; 1 - CHIDIST is not the CDF, 49 of 88),
        // a subnormal probability published as zero there.
        crate::ported::beta_gamma_stats_family::gamma_dist_kernel(x, k / 2.0, 2.0, true)
    } else {
        chisq_pdf_kernel(x, k)
    }
}

pub fn chisq_dist_rt_kernel(x: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    let x = validate_nonnegative_x(x)?;
    let k = truncate_positive_integer(deg_freedom)?;
    if k == 2.0 {
        // Excel 16.0 b20228 matched EXP(-x/2) on 68/68 rows. Excel 20625 also
        // retains subnormal EXP results at two degrees of freedom (dc-j9k.42).
        return Ok(crate::ported::excel_numeric::excel_exp(-(x / 2.0)));
    }
    let upper = if k == 1.0 {
        // Excel also matches the public ERFC.PRECISE(SQRT(x/2)) at one degree of freedom.
        erfc_of_sqrt_half_x(x)?
    } else {
        // The upper ratio Q(k/2, x/2) of the incomplete gamma kernel, its errors Excel's.
        crate::ported::special_math_common::gratio_checked(k / 2.0, x / 2.0)?.1
    };
    // The remaining branches publish subnormal upper tails as zero (dc-j9k.42).
    Ok(crate::ported::beta_gamma_stats_family::flush_subnormal(upper))
}

pub fn chisq_inv_kernel(probability: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    let k = truncate_positive_integer(deg_freedom)?;
    // Inverse-problem identity, live Excel 16.0 b20228: CHISQ.INV(p, df)
    // == GAMMA.INV(p, df/2, 2) on 63/63 interior pairs. Endpoints also
    // match: CHISQ.INV(0,2)=0 and CHISQ.INV(1,2)=#NUM!. CHIINV /
    // CHISQ.INV.RT is the right-tail inverse, not GAMMA.INV(1-p,...) (34/63).
    if !probability.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    crate::ported::beta_gamma_stats_family::gamma_inv_kernel(probability, k / 2.0, 2.0)
}

pub fn chisq_inv_rt_kernel(probability: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::beta_gamma_stats_family::flush_subnormal;
    // The right-tail inverse takes a probability in (0, 1] and degrees of at least one, and checks
    // both before it looks at the shape: CHIINV(0,6E+307) is #NUM! and CHIINV(0.5,-6E+307) is #NUM!,
    // where the huge shapes would be #DIV/0! (sweep280 cfr2 05, Excel 16.0.20625). Its zero end
    // (q = 1) is the answer 0. GAMMA.INV differs: its infinite end p = 1 is refused only after the
    // huge shapes (GAMMA.INV(1,6E+307,2.85) is #DIV/0!).
    if !(probability > 0.0 && probability <= 1.0) {
        return Err(WorksheetErrorCode::Num);
    }
    let k = deg_freedom.trunc();
    if !(k >= 1.0) {
        return Err(WorksheetErrorCode::Num);
    }
    let p = probability;
    if p == 1.0 {
        return Ok(0.0);
    }
    if k == 1.0 {
        // Excel 20527 (cb6, dc-j9k.60): df == 1 folds q via comp(q) = 0.5 + (0.5 - q),
        // rejects comp(q) >= 1.0 with #NUM!, and evaluates 2 * erfinv(comp(q))^2.
        use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul, excel_x87_sub};
        let p_lower = excel_x87_add(0.5, excel_x87_sub(0.5, p));
        if p_lower >= 1.0 {
            return Err(WorksheetErrorCode::Num);
        }
        let unit = crate::ported::normal_log_family::gamma_inv_half_unit(p_lower);
        return Ok(flush_subnormal(excel_x87_mul(2.0, unit)));
    }
    if k == 2.0 {
        use crate::ported::excel_numeric::{excel_log, excel_log1p_times};
        // Exponential right inverse, preserving p rather than first taking
        // 1-p. The near-one arm shares the measured distribution logarithm.
        return Ok(flush_subnormal(if p > 0.625 {
            excel_log1p_times(-2.0, p - 1.0)
        } else {
            -2.0 * excel_log(p)
        }));
    }
    // df >= 3: invert Q(k/2, x/2) = p directly via Excel's damped Halley solver,
    // switching to P(k/2, x/2) = comp(p) strictly above 0.9999.
    let unit = flush_subnormal(crate::ported::beta_gamma_stats_family::gamma_halley_unit(
        p,
        k / 2.0,
        true,
    )?);
    let res = crate::ported::excel_numeric::excel_x87_mul(2.0, unit);
    if res.is_finite() {
        Ok(flush_subnormal(res))
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

pub fn f_pdf_kernel(x: f64, deg1: f64, deg2: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::discrete_dist::stirling_error;
    use crate::ported::excel_numeric::{
        excel_exp_running_over, excel_log, excel_log1p_times,
        excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub,
    };
    let x = validate_nonnegative_x(x)?;
    let d1 = truncate_positive_integer(deg1)?;
    let d2 = truncate_positive_integer(deg2)?;
    let mx = excel_x87_mul(d1, x);
    if !mx.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    // A subnormal x, even below 2^-1026, is zero to the density's division by x (dc-0nrwp).
    if x.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    if x == 0.0 {
        return if d1 < 2.0 {
            // Density diverges to +inf; Excel returns #NUM!
            Err(WorksheetErrorCode::Num)
        } else if d1 == 2.0 {
            Ok(1.0)
        } else {
            Ok(0.0)
        };
    }
    let a = 0.5 * d1;
    let b = 0.5 * d2;
    let ab = excel_x87_add(a, b);
    // At `d1 x == d2` Excel takes the second arm (46 of 46 such rows of fc12's 1,000, dc-j9k.73).
    let (r0, rx, tx) = if mx > d2 {
        (
            excel_x87_div(d2, d1),
            excel_x87_div(d2, mx),
            -excel_x87_mul(b, excel_log(x)),
        )
    } else {
        (
            excel_x87_div(d1, d2),
            excel_x87_div(mx, d2),
            excel_x87_mul(a, excel_log(x)),
        )
    };
    let tlop = excel_x87_mul(
        ab,
        excel_x87_sub(
            excel_log1p_times(1.0, r0),
            excel_log1p_times(1.0, rx),
        ),
    );
    let exponent = excel_x87_add(tx, tlop);
    // The constant, read from the 80 x 80 grid of degrees of freedom at x = 1, where the exponent
    // above is zero (dc-j9k.73, Excel 16.0.20625, 6,400 of 6,400 rows): starting from zero, the
    // three Stirling errors leave one by one, then `ln(2 sqrt(pi))` as a double, then the stored normalizer
    // `0.5 ln(1 + lo/hi) - 0.5 LN(d_lo)` of the smaller and larger half degrees of freedom. A
    // regression of Excel's error on the rounding errors of candidate stored terms named the two
    // logarithms: -0.494 on `LN(d_lo)` and 0.489 on the internal `ln(1 + lo/hi)`.
    const LN_2_SQRT_PI: f64 = 1.2655121234846454;
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let norm = excel_x87_add(
        -excel_log(2.0 * lo) / 2.0,
        excel_log1p_times(0.5, excel_x87_div(lo, hi)),
    );
    // The stored exponent joins last: with it first, 4,131 of 5,020 rows away from x = 1 matched
    // the exact model then, with it last 4,995 (64 pairs of adjacent x 1,759 of 1,760, large degrees
    // of freedom 980 of 980). The later correction factor (`excel_exp_running_over`) closed the rest:
    // bank F.DIST 5,764 of 5,764, and fresh calls 110 of 110 (sweep280 stats r7 fdist1) and 24 densities
    // of 24 (dist r9 FD9).
    let density = excel_exp_running_over(
        0.0,
        &[
            stirling_error(a),
            stirling_error(b),
            -stirling_error(ab),
            LN_2_SQRT_PI,
            norm,
            -exponent,
        ],
        x,
    );
    if density.is_finite() {
        Ok(density)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

/// Both tails of the F distribution, `(right, left)`, from one incomplete beta call.
///
/// With `n = d1 f` and `r` the ratio of `n` and `d2` that is at least 1, the smaller beta argument
/// is `1 / (1 + r)` and the larger `r / (1 + r)`, each stage stored, and the kernel is called with
/// the smaller one first: `I_small(d2 / 2, d1 / 2)` when `n > d2`, and otherwise
/// `I_small(d1 / 2, d2 / 2)`, whose complement output is the right tail.
///
/// Read from Excel 16.0.20527 (dc-6332.8, dc-j9k.652). Where the power series runs on the smaller argument,
/// FDIST equals Excel's own BETA.DIST there on 411 of 411 and (as a complement) 1,200 of 1,200
/// calls. Where the recurrence takes both arguments FDIST is not BETA.DIST at either one (about
/// half of 1,043 calls, even when the two sum to one exactly); with the larger argument as
/// `r / (1 + r)` and the switch strictly above `n = d2` (`TDIST(1, 1, 2) = 0x3fe0000000000001` vs
/// `FDIST(1, 1, 1) = F.DIST.RT(1, 1, 1) = 0x3fdffffffffffffe`) this kernel matches all 512 fresh
/// calls of the arms it has and all 12 `d1 * f == d2` bank controls exactly, and with
/// `1 / (1 + 1 / r)` or `1 - small` it does not. The orientation shows
/// in the unit-shape arms: at `d1 = 2` and `n < d2` Excel's answer is that of the arm for a
/// first shape of 1 on 154 of 200 calls, 144 for the other.
fn f_tails(x: f64, d1: f64, d2: f64) -> Result<(f64, f64), WorksheetErrorCode> {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul};
    use crate::ported::special_math_common::bratio_checked;
    // `d1 x` is stored once. Past the range, or subnormal (zero to the ratio's division,
    // NUM.SUBNORMAL.DIVISOR), it is #DIV/0! (Excel 16.0.20625.20174, dc-0nrwp: F.DIST, F.DIST.RT and
    // FDIST at subnormal x, both sides of 2^-1026, with d1 from 1 to 1000; `6 x` normal at the
    // largest subnormal x answers the tail).
    let n = excel_x87_mul(d1, x);
    if !n.is_finite() || n.is_subnormal() {
        return Err(WorksheetErrorCode::Div0);
    }
    if n == 0.0 {
        return Ok((1.0, 0.0));
    }
    let (numerator, denominator) = if n > d2 { (n, d2) } else { (d2, n) };
    // The ratio `d2 / (d1 x)` past the binary64 range is #NUM! (Excel 20625: F.DIST(x, 2, 2000, TRUE)
    // is #NUM! below x = 5.5626846462680035e-306, where 2000 / (2 x) passes the largest double,
    // dc-j9k.505).
    let r = excel_x87_div(numerator, denominator);
    if !r.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let one_plus = excel_x87_add(1.0, r);
    let (small, large) = (excel_x87_div(1.0, one_plus), excel_x87_div(r, one_plus));
    if n > d2 {
        // The same stored-argument rule as below (Excel 20625, dc-j9k.800: FDIST(4e307, d1, d2) is 0 at the
        // five pairs where 1 / (1 + d1 x / d2) is subnormal).
        if small.is_subnormal() {
            return Ok((0.0, 1.0));
        }
        bratio_checked(d2 / 2.0, d1 / 2.0, small, large)
    } else {
        // A stored beta argument below the normal range reads as zero (Excel 20625:
        // F.DIST(1e-305, 2, 2000, TRUE) and F.DIST(1e-307, 1, 10, TRUE) are 0, dc-j9k.505).
        if small.is_subnormal() {
            return Ok((1.0, 0.0));
        }
        let (left, right) = bratio_checked(d1 / 2.0, d2 / 2.0, small, large)?;
        Ok((right, left))
    }
}

/// The F distribution's admission, shared by F.DIST, F.DIST.RT and FDIST: a negative x is #NUM!,
/// and each degree of freedom is truncated to a whole number from 1 to 1E+10. Excel's number past
/// the double range is a NaN ([`crate::value::CalcValue::is_excel_overflow`]), which the comparison
/// with zero does not hold for and the degrees of freedom do not admit: in x, of either sign, it
/// reaches `d1 x`, whose overflow the tails give as #DIV/0! and the density as #NUM! (Excel
/// 16.0.20625, cfr2 flag-284, A1 = ROUND(8E+307*2,-308), A2 = ROUND(-8E+307*2,-308):
/// `=F.DIST(A2,2,4,TRUE)` and `=F.DIST.RT(A2,2,4)` are #DIV/0!, `=F.DIST(A2,2,4,FALSE)` #NUM!,
/// `=F.DIST.RT(A1,1E+11,4)` and `=F.DIST.RT(1,2,A1)` #NUM!).
fn f_arguments(x: f64, deg1: f64, deg2: f64) -> Result<(f64, f64), WorksheetErrorCode> {
    if x < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    Ok((truncate_positive_integer(deg1)?, truncate_positive_integer(deg2)?))
}

pub fn f_dist_kernel(
    x: f64,
    deg1: f64,
    deg2: f64,
    cumulative: bool,
) -> Result<f64, WorksheetErrorCode> {
    let (d1, d2) = f_arguments(x, deg1, deg2)?;
    if cumulative {
        // The left tail's unit shape is d2 / 2 (1,593 subnormal answers in 3,000 rows, dc-7me49).
        Ok(f_tail_published(f_tails(x, d1, d2)?.1, d2))
    } else {
        f_pdf_kernel(x, d1, d2).map(crate::ported::beta_gamma_stats_family::flush_subnormal)
    }
}

pub fn f_dist_rt_kernel(x: f64, deg1: f64, deg2: f64) -> Result<f64, WorksheetErrorCode> {
    let (d1, d2) = f_arguments(x, deg1, deg2)?;
    // The right tail's unit shape is d1 / 2.
    Ok(f_tail_published(f_tails(x, d1, d2)?.0, d1))
}

/// A tail as Excel publishes it: the incomplete beta's unit-shape arm (the tail's own shape
/// `df / 2` is 1) is a stored power, whose subnormal value Excel keeps; every other arm's subnormal
/// result is stored as zero. At `df = 2`, probes at the smallest normal x also return zero or a
/// normal value when the ratio fits.
fn f_tail_published(tail: f64, df: f64) -> f64 {
    if df == 2.0 { tail } else { crate::ported::beta_gamma_stats_family::flush_subnormal(tail) }
}

/// Both F quantiles use the lower-probability beta coordinate. The four
/// logarithms are accumulated by the distribution exponential before publication.
///
/// A #NUM! of the beta quantile is the F quantile's answer (Excel 16.0.20625, dc-6wdee: F.INV(p, 1,
/// 1e9) for p from DBL_MIN to 1e-287 is #NUM!, as BETAINV(p, 0.5, 5e8) is: 10 of 10 rows).
fn f_inverse_beta(p: f64, d1: f64, d2: f64, right: bool) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::{
        excel_exp_running, excel_log, excel_log1p_times, excel_x87_sub,
    };
    let (q, right) = if p > 0.5 {
        (1.0 - p, !right)
    } else {
        (p, right)
    };
    let (a, b) = if right {
        (d2 / 2.0, d1 / 2.0)
    } else {
        (d1 / 2.0, d2 / 2.0)
    };
    let z = crate::ported::beta_gamma_stats_family::beta_inv_unit_root(q, a, b)?;
    let y = excel_x87_sub(1.0, z);
    let lz = if y < 0.375 {
        excel_log1p_times(1.0, -y)
    } else {
        excel_log(z)
    };
    let lc = excel_log1p_times(1.0, -z);
    let (ln_num, ln_den) = if right { (lc, lz) } else { (lz, lc) };
    let f = excel_exp_running(excel_log(d2), &[-ln_num, excel_log(d1), ln_den]);
    // An overflowing conversion of the beta root is #NUM!. The last
    // overflowing probability can be adjacent to one returning a finite F.
    if !f.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    // Excel 16.0.20625 (dc-6wdee): the beta root is read unflushed, so with d1 = 2 and p next to
    // DBL_MIN the quantile is p less the chain's 36 to 655 ulp (F.INV(0x0010000000100000, 2, 100) =
    // 0x00100000000fffdc); a quantile that stores below the normal range is published as 0.
    Ok(crate::ported::beta_gamma_stats_family::flush_subnormal(f))
}

pub fn f_inv_kernel(probability: f64, deg1: f64, deg2: f64) -> Result<f64, WorksheetErrorCode> {
    let p = if probability == 0.0 {
        0.0
    } else {
        validate_probability_open_unit(probability)?
    };
    let d1 = truncate_positive_integer(deg1)?;
    let d2 = truncate_positive_integer(deg2)?;
    if p == 0.0 {
        return Ok(0.0);
    }
    f_inverse_beta(p, d1, d2, false)
}

pub fn f_inv_rt_kernel(probability: f64, deg1: f64, deg2: f64) -> Result<f64, WorksheetErrorCode> {
    let p = if probability == 1.0 {
        1.0
    } else {
        validate_probability_open_unit(probability)?
    };
    let d1 = truncate_positive_integer(deg1)?;
    let d2 = truncate_positive_integer(deg2)?;
    if p == 1.0 {
        return Ok(0.0);
    }
    f_inverse_beta(p, d1, d2, true)
}

fn t_pdf(x: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::{
        excel_exp, excel_log, excel_sqrt_staged, excel_x87_add, excel_x87_div, excel_x87_mul,
        excel_x87_sub,
    };
    // Density admits finite degrees above the CDF's 1e10 ceiling. A zero
    // truncated degree reaches the density's division before its domain error.
    let v = deg_freedom.trunc();
    if v == 0.0 {
        return Err(WorksheetErrorCode::Div0);
    }
    let x2 = excel_x87_mul(x, x);
    if !v.is_finite() || !x2.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    // The denominator v + x² can vanish even for negative degrees. Excel
    // checks this before the domain error, using the stored x87 square
    // (dc-ubnev, 40 squares separating the two roundings, both signs).
    if v == -x2 {
        return Err(WorksheetErrorCode::Div0);
    }
    if v < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    if v == 1.0 {
        // Live Excel 16.0 b20326: T.DIST(x,1,FALSE)=1/(PI()*(1+x*x)) 20/20.
        // 1/PI()/(1+x*x) is 12/20; 1/(PI()+PI()*x*x) is 18/20.
        // Excel 16.0.20625.20142 (dc-7me49): an overflowing denominator is #DIV/0! (x from
        // 7.57e153 to the overflow of x^2) and a subnormal quotient is 0 (x from 3.8e153).
        // Touchstone 16.0.20625.20206, dc-ubnev. The square, addition,
        // product and reciprocal each round through x87 then binary64.
        let denominator = excel_x87_mul(std::f64::consts::PI, excel_x87_add(1.0, x2));
        if !denominator.is_finite() {
            return Err(WorksheetErrorCode::Div0);
        }
        let density = excel_x87_div(1.0, denominator);
        return Ok(if density.is_subnormal() { 0.0 } else { density });
    }
    if v == 2.0 {
        // Live Excel 16.0 b20326: T.DIST(x,2,FALSE)=POWER(2+x*x,-1.5) 15/15.
        // 1/EXP(1.5*LN) is 15/15 in Excel but only 10/15 via spilled excel_exp/log.
        // excel_pow_chain is 15/15 including |x|=4,8.
        return Ok(crate::ported::excel_numeric::excel_pow_chain(
            excel_x87_add(2.0, x2),
            -1.5,
        ));
    }
    use crate::ported::discrete_dist::{deviance, stirling_error};
    // Subtract the defining Stirling expansions before exponentiating:
    // log(C_v * sqrt(2*pi)) = s(a+1/2) - s(a) - D(a,a+1/2), a=v/2.
    // For x^2/v < 1 (bisected on Excel 16.0.20527 to 1 ± 2^-52 at v=900, 961),
    // Excel evaluates -a * ln(1 + x^2/v) via Loader's deviance(a, a + x^2/2) - x^2/2
    // (dc-iuwct.65: shares the exact deviance rounding of POISSON.DIST).
    // From x^2/v = 1, base = 1 + x^2/v >= 2 has no cancellation and Excel uses a * LN(base): where x^2
    // is v exactly the density is 0 at the largest degrees, where the deviance's sum v + x^2 would be
    // #NUM! (sweep280 money r5 TBIG2: T.DIST(1.1E+154,A1,FALSE) with A1 = 1.1E+154*1.1E+154 is 0, and
    // #NUM! with x one unit lower).
    let a = v / 2.0;
    let b = (v + 1.0) / 2.0;
    let normalizer = excel_x87_sub(
        excel_x87_sub(stirling_error(b), stirling_error(a)),
        deviance(a, b),
    );
    let ratio = excel_x87_div(x2, v);
    let base = excel_x87_add(1.0, ratio);
    let exponent = if ratio < 1.0 {
        let half_x2 = excel_x87_mul(0.5, x2);
        // np is half the stored sum v + x^2, and a sum past the largest double is #NUM! (Excel
        // 16.0.20625, sweep280 money r5 TBIG: T.DIST(9.5E+153,1E+308,FALSE) is #NUM! where 8E+153 is
        // 0, and so is every x from 1E+150 at the largest double's degrees, while T.DIST(1,DBL_MAX,
        // FALSE) computes; at x^2 > v the logarithm below takes no sum: 1E+154 at 1E+308 is 0).
        let sum = excel_x87_add(v, x2);
        if !sum.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        let np = excel_x87_mul(0.5, sum);
        let u = excel_x87_sub(half_x2, deviance(a, np));
        excel_x87_sub(normalizer, u)
    } else {
        excel_x87_sub(normalizer, excel_x87_mul(a, excel_log(base)))
    };
    let factor = excel_x87_div(
        crate::ported::normal_dist_common::INV_SQRT_2PI,
        excel_sqrt_staged(base),
    );
    // From 3 degrees of freedom a subnormal density is 0 (Excel 16.0.20625.20142, 40 rows at each
    // of 3, 5, 30, 1000 and 100,000 degrees, dc-7me49); at 2 degrees the stored power is published.
    let density = excel_x87_mul(excel_exp(exponent), factor);
    Ok(if density.is_subnormal() { 0.0 } else { density })
}

/// Excel's stored beta arguments retain the two quotients, but an argument
/// rounded to one publishes the endpoint even when the other quotient is nonzero.
fn t_two_tail(x: f64, v: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul};
    let t2 = excel_x87_mul(x, x);
    if !t2.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    let den = excel_x87_add(v, t2);
    let z = excel_x87_div(v, den);
    // The beta argument underflows before the tail is evaluated. At v = 1
    // the tail itself is still normal just above |x| = 2^511 (dc-qznz4).
    if z.is_subnormal() {
        return Ok(0.0);
    }
    if z == 1.0 {
        return Ok(1.0);
    }
    let tail = bratio(v / 2.0, 0.5, z, excel_x87_div(t2, den)).0;
    if tail.is_finite() {
        Ok(tail)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

fn t_cdf(x: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    let v = truncate_positive_integer(deg_freedom)?;
    let half = 0.5 * t_two_tail(x, v)?;
    // A subnormal lower tail is zero (Excel 16.0.20625.20142 at 2, 3, 7, 40, 2001, 2002 and
    // 2500 degrees of freedom, dc-7me49).
    Ok(if x >= 0.0 {
        // The x87 difference, stored once (6 of 6 rows separating it from a binary64 one, dc-7me49).
        crate::ported::excel_numeric::excel_x87_sub(1.0, half)
    } else if half.is_subnormal() {
        0.0
    } else {
        half
    })
}

pub fn t_dist_kernel(
    x: f64,
    deg_freedom: f64,
    cumulative: bool,
) -> Result<f64, WorksheetErrorCode> {
    if cumulative {
        t_cdf(x, deg_freedom)
    } else {
        t_pdf(x, deg_freedom)
    }
}

pub fn t_dist_rt_kernel(x: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    let v = truncate_positive_integer(deg_freedom)?;
    let half = 0.5 * t_two_tail(x, v)?;
    let result = if x >= 0.0 { half } else { crate::ported::excel_numeric::excel_x87_sub(1.0, half) };
    // Excel's right tails publish a subnormal as zero (20527 up to 2001 degrees of freedom;
    // 20625 at 2002 and 2500 as well, dc-7me49). At one degree the tail stays above 1E-155: x
    // whose square overflows is #NUM! (Excel 16.0.20625, sweep280: T.DIST.RT(1E+307,1)).
    Ok(if result.is_subnormal() { 0.0 } else { result })
}

pub fn t_dist_2t_kernel(x: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    let x = validate_nonnegative_x(x)?;
    let v = truncate_positive_integer(deg_freedom)?;
    let result = t_two_tail(x, v)?;
    // A subnormal two-tailed probability is zero from two degrees of freedom, as the right tail's
    // (Excel 16.0.20625, sweep280: T.DIST.2T and TDIST(x, v, 2) are 0 across the subnormal range
    // at 2002, 2500, 4000, 1E4, 1E5 and 1E10 degrees, 60 rows).
    Ok(if result.is_subnormal() { 0.0 } else { result })
}

pub fn tdist_kernel(x: f64, deg_freedom: f64, tails: f64) -> Result<f64, WorksheetErrorCode> {
    // The legacy name rejects negative x even with one tail. Its tails slot
    // uses the same tolerant integer boundary as Excel's date/count slots:
    // all three fresh edges at 1, 2 and 3 are exactly 2^-22 + 2^-33 below.
    let x = validate_nonnegative_x(x)?;
    let tails = crate::ported::text_kernels::date_integer_floor(tails);
    match tails as i32 {
        1 => t_dist_rt_kernel(x, deg_freedom),
        2 => t_dist_2t_kernel(x, deg_freedom),
        _ => Err(WorksheetErrorCode::Num),
    }
}

/// `T.INV(p, df)`: the left-tail quantile, `-t(p)` below one half and `t(1 - p)` above it, with
/// `t` the quantile of the upper-tail probability ([`t_upper_quantile`]). Forming the smaller tail
/// directly keeps a tiny p (Excel 20527: 524 of 524 signed one- and two-tail pairs). A computed
/// subnormal p below 2^-1026 is zero to the test (Excel 16.0.20625.20174, dc-0nrwp); from 2^-1026
/// it is kept, so T.INV(3*2^-1025, 1) is #DIV/0! (pi p is subnormal) and T.INV(2^-1023, 2) #NUM!
/// (2p is) (sweep280 cfr2 T04).
pub fn t_inv_kernel(probability: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    if !probability.is_finite() || probability < 0.0 || probability >= 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    let v = truncate_positive_integer(deg_freedom)?;
    let probability = if crate::catalogue::excel_hi16_zero(probability) { 0.0 } else { probability };
    if probability < 0.5 {
        Ok(-t_upper_quantile(probability, v)?)
    } else {
        t_upper_quantile(1.0 - probability, v)
    }
}

/// `T.INV.2T(p, df)` and `TINV`: the quantile of the upper-tail probability p / 2, halved as the x87
/// stores it, a subnormal half flushed to zero before any check of p's sign or range (Excel 20527,
/// dc-j9k.286-288, dc-shqi1): every finite p with |p / 2| < DBL_MIN is #DIV/0! at one degree of
/// freedom and #NUM! above it.
pub fn t_inv_2t_kernel(probability: f64, deg_freedom: f64) -> Result<f64, WorksheetErrorCode> {
    let v = truncate_positive_integer(deg_freedom)?;
    let half = crate::ported::beta_gamma_stats_family::flush_subnormal(probability / 2.0);
    t_upper_quantile(half, v)
}

/// The t quantile whose upper tail is `q`, at `v` whole degrees of freedom; above one half the
/// quantile of `1 - q`, negated.
fn t_upper_quantile(q: f64, v: f64) -> Result<f64, WorksheetErrorCode> {
    if !q.is_finite() || q < 0.0 || q >= 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    if q == 0.5 {
        return Ok(0.0);
    }
    // Reflect before forming the Cauchy cotangent; the stored angular argument above one half is
    // not equivalent.
    let (q, sign) = if q > 0.5 { (1.0 - q, -1.0) } else { (q, 1.0) };
    if v == 1.0 {
        // The cotangent of the stored pi q: the stored tangent's reciprocal, divided at x87 precision
        // and then stored (0x7fb45f306dc9c883 at 2^-1022 - 2^-1074, dc-shqi1). At q = 1/4 the stored
        // tangent is 1 - 2^-53; its 64-bit reciprocal 1 + 2^-53 ties back to 1 when stored, as Excel
        // answers. A zero or subnormal angle leaves a tangent that is zero to the reciprocal's
        // division: the pole, #DIV/0! (dc-0nrwp).
        let arg = crate::ported::excel_numeric::excel_x87_mul(std::f64::consts::PI, q);
        if arg == 0.0 || arg.is_subnormal() {
            return Err(WorksheetErrorCode::Div0);
        }
        return Ok(sign * crate::ported::excel_numeric::excel_x87_recip(crate::ported::tan::tan_kernel(arg)));
    }
    // Above one degree of freedom the beta quantile solves the two-tail probability 2q, #NUM! below
    // the normal range. Excel 20527: the direct coordinate is used through 2q = 0.9, the
    // complementary coordinate above it; the latter preserves tiny roots.
    let p = 2.0 * q;
    if p < f64::MIN_POSITIVE {
        return Err(WorksheetErrorCode::Num);
    }
    use crate::ported::excel_numeric::{
        excel_sqrt_staged, excel_x87_div, excel_x87_mul, excel_x87_sub,
    };
    let t = if p <= 0.9 {
        let z = crate::ported::beta_gamma_stats_family::beta_inv_kernel(p, v / 2.0, 0.5, 0.0, 1.0)?;
        excel_sqrt_staged(excel_x87_mul(v, excel_x87_sub(excel_x87_div(1.0, z), 1.0)))
    } else {
        let y = crate::ported::beta_gamma_stats_family::beta_inv_kernel(
            1.0 - p,
            0.5,
            v / 2.0,
            0.0,
            1.0,
        )?;
        excel_sqrt_staged(excel_x87_div(excel_x87_mul(v, y), excel_x87_sub(1.0, y)))
    };
    Ok(sign * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// dc-j9k.506 scan: F.DIST(x, d1, d2, TRUE) whose left tail falls below the normal range is 0 in Excel
    /// (62 of 62 rows with d1 in 100..3000, d2 in 100..1e5, x in 0.003..0.2, Excel 16.0.20625.20142, Touchstone
    /// 2026-12-05); the kernel returned the subnormal and the catalogue refused it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_dist_cumulative_left_tail_below_the_normal_range_is_zero() {
        let rows: [(u64, u64, u64); 4] = [
            (0x3fc3125d0c73e023, 0x40953c0000000000, 0x40ef856000000000),
            (0x3fc22e35e2b68f38, 0x4094480000000000, 0x40f69bf000000000),
            (0x3fa2fc4e464802eb, 0x4083180000000000, 0x40f03b3000000000),
            (0x3fa5929f6d9c92d1, 0x4085000000000000, 0x40f678d000000000),
        ];
        for (x, d1, d2) in rows {
            let got = f_dist_kernel(f64::from_bits(x), f64::from_bits(d1), f64::from_bits(d2), true);
            assert_eq!(got.map(f64::to_bits), Ok(0), "F.DIST({x:#018x}, {d1:#018x}, {d2:#018x}, TRUE)");
        }
    }

    /// Excel 16.0.20625 (dc-j9k.800; the "NaN" cell 0x7fcbf3de117baba6 is a finite 4e307): FDIST(x, d1, d2) with
    /// d1 x finite and a stored beta argument 1 / (1 + d1 x / d2) below the normal range reads as zero, as
    /// in the d1 x < d2 arm. 30 readings: 0 at the pairs below, the others unchanged.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_800_fdist_huge_x_subnormal_argument_is_zero() {
        let x = f64::from_bits(0x7fcb_f3de_117b_aba6);
        // All 30 Excel readings: d1 in 1,2,3,4,6 x d2 in 1,2,3,4,6,50; d1 = 6 overflows d1 x to #DIV/0!.
        let special = [(1.0, 1.0, 0x1ff5_cbfe_ffb8_05c2_u64), (1.0, 2.0, 0x0012_5114_5fbf_a593), (2.0, 2.0, 0x0012_5114_5fbf_a4c2)];
        for d1 in [1.0, 2.0, 3.0, 4.0, 6.0] {
            for d2 in [1.0, 2.0, 3.0, 4.0, 6.0, 50.0] {
                let got = f_dist_rt_kernel(x, d1, d2).map(f64::to_bits);
                let want = if d1 == 6.0 {
                    Err(WorksheetErrorCode::Div0)
                } else {
                    Ok(special.iter().find(|r| r.0 == d1 && r.1 == d2).map_or(0, |r| r.2))
                };
                assert_eq!(got, want, "FDIST({x}, {d1}, {d2})");
            }
        }
    }

    /// Full-bank rows (Excel 16.0.20527) where Excel publishes the correctly rounded root and the
    /// lattice search on the binary64 forward was one unit off; the double-double polish matches.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn large_shape_inverses_publish_the_correctly_rounded_root() {
        let chi = [
            (0.05949171, f64::from_bits(0x4052_0000_0000_0001), 0x4056_e618_a857_ec13_u64),
            (0.42169944, 100.0, 0x4059_8927_f500_71cc),
        ];
        for (p, df, excel) in chi {
            assert_eq!(chisq_inv_rt_kernel(p, df).unwrap().to_bits(), excel, "CHIINV({p}, {df})");
        }
        let unit = crate::ported::beta_gamma_stats_family::gamma_inv_kernel(
            f64::from_bits(0x3fbb_c819_39e8_ff40),
            100.0,
            f64::from_bits(0x3fe1_4a8f_0049_03dc),
        );
        assert_eq!(unit.unwrap().to_bits(), 0x4047_bc14_af00_45bc);
    }

    /// Excel 16.0.20527 full-bank rows (dc-6332.18) at degrees 8.9e10 to 3.4e22 where Excel publishes
    /// Goldstein's approximation and the old route refused with #NUM!, then fresh Touchstone answers
    /// (2026-11-17, fn9) at non-integer degrees 9e10 to 1.6e17, which Excel truncates.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn large_degree_right_tail_is_goldsteins_approximation() {
        for (p, df, excel) in [
            (0.11070131_f64, 0x43fa_85f8_1b35_198c_u64, 0x43fa_87c6_2b7b_7a57_u64),
            (f64::from_bits(0x3f65_4b16_7c9e_eb00), 0x4341_fc91_497f_ccf2, 0x4341_fdca_ad94_65e9),
            (f64::from_bits(0x3fd5_8281_8955_c26e), 0x4402_5663_9601_09c8, 0x4402_57a3_0b0a_6480),
            (f64::from_bits(0x3fda_a23c_4870_5910), 0x449c_ec8e_37ce_60c0, 0x449c_ee86_1aa8_cf0d),
            (f64::from_bits(0x3f76_4ee1_b26e_3a80), 0x43e5_4ccd_792a_4678, 0x43e5_4e40_8adf_a4db),
            (f64::from_bits(0x3fb8_d71b_e79b_41d8), 0x4397_13b9_1ee5_b028, 0x4397_154b_2684_5777),
            (f64::from_bits(0x3fc8_a5d5_ba5d_f914), 0x4448_9108_2ade_fcc8, 0x4448_92b4_2430_8042),
            (f64::from_bits(0x3fd8_cdc7_eddc_570a), 0x43d1_3b91_ce4c_21a6, 0x43d1_3cbe_045b_5c58),
            (f64::from_bits(0x3fda_b73e_2bf5_86bc), 0x43e4_246f_50ec_f36c, 0x43e4_25ce_3744_d962),
            (f64::from_bits(0x3fea_2137_c1fa_f303), 0x4387_4e58_7cfc_85d8, 0x4387_4fee_7fad_833c),
            (f64::from_bits(0x3fe0_4834_c6d4_b9b8), 0x4234_a8a1_cbb6_2890, 0x4234_aa09_8caa_8d7b),
            (f64::from_bits(0x3fef_b953_ca59_65e5), 0x4235_68a8_776c_72db, 0x4235_6a0d_d880_08e5),
            (f64::from_bits(0x3fef_5a9c_3e49_81cf), 0x4238_dc09_67c2_e0f9, 0x4238_ddac_06f4_acef),
            (f64::from_bits(0x3fad_8482_bc0e_5cb1), 0x4243_1017_ae29_a0e8, 0x4243_116a_a6c6_5319),
            (f64::from_bits(0x3fa3_86c6_b5fc_af84), 0x425e_a996_05ef_015c, 0x425e_abb3_22dd_c316),
            (f64::from_bits(0x3f6c_5f21_fafb_ae3c), 0x42b1_a6f4_4253_98de, 0x42b1_a828_c7d6_9637),
            (f64::from_bits(0x3fbb_4143_b3a2_169c), 0x4376_410b_84d9_c2fa, 0x4376_428f_3738_0314),
        ] {
            let df = f64::from_bits(df);
            assert_eq!(chisq_inv_rt_kernel(p, df).unwrap().to_bits(), excel, "CHISQ.INV.RT({p}, {df})");
        }
    }

    /// F.DIST(x, d1, 2, TRUE) is the unit-shape arm of the incomplete beta, a stored power, and
    /// Excel publishes it when it is subnormal, as F.DIST.RT does at `d1 = 2`; the other shapes'
    /// subnormal left tails are zero. Excel 16.0.20625.20142 through Touchstone (dc-7me49, lane
    /// fbl5, 2026-12-06): 3,000 rows with the power between e^-760 and e^-690 (d1 2..4000): 1,593
    /// subnormal answers, 1,406 -> 2,999 rows matched; 2,000 rows at d2 = 4: all zero below the
    /// normal range, unchanged.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_dist_left_tail_publishes_the_subnormal_unit_shape_power() {
        let rows: &[(u64, f64, u64)] = &[
            (0x3f504733a4d1712a, 2553.0, 0x000000000000000a), // 4.9e-323
            (0x3f4b7fa7032a0b8e, 1570.0, 0x0000000011f308b2), // 1.5e-315
            (0x3f5215b654261bb4, 3346.0, 0x000000002c2da63a), // 3.7e-315
            (0x3f509157025307cd, 2733.0, 0x0000000000000002), // 9.9e-324
            (0x3f52677f3c6041a5, 3561.0, 0x0000000169061fe8), // 3.0e-314
            (0x3f52482d56df15b9, 3736.0, 0x000000000003c0d7), // 1.2e-318
            (0x3f523088a77f086b, 3066.0, 0x000dac7cf8541553), // 1.9e-308
        ];
        for &(x, d1, expected) in rows {
            let got = f_dist_kernel(f64::from_bits(x), d1, 2.0, true).unwrap().to_bits();
            assert_eq!(got, expected, "F.DIST({x:#018x}, {d1}, 2, TRUE): got {got:#018x}");
        }
        // A second shape other than 1 flushes: F.DIST(1e-4, 1000, 4, TRUE) is far below DBL_MIN.
        assert_eq!(f_dist_kernel(1.0e-4, 1000.0, 4.0, true), Ok(0.0));
    }

    /// FDIST and F.DIST on either side of `d1 f = d2`, in the series and recurrence arms and with
    /// a unit shape: Excel 16.0.20527's answers (the Excel answer service, 2026-11-12; dc-6332.8).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_tails_match_excel() {
        let rows = [
            (
                1.3,
                5.0,
                6.0,
                0x3fd7f771c9bb0b34_u64,
                0x3fe404471b227a66_u64,
            ),
            (0.7, 5.0, 6.0, 0x3fe49996497df1d1, 0x3fd6ccd36d041c5e),
            (2.5, 4.0, 9.0, 0x3fbde107cdec13bc, 0x3fec43df06427d88),
            (0.9, 3.0, 5.0, 0x3fe01749ebfa7d62, 0x3fdfd16c280b053b),
            (1.0, 6.0, 8.0, 0x3fdf0e2c0bbdd318, 0x3fe078e9fa211674),
            (0.5, 7.0, 2.0, 0x3fe96bef85edc1ae, 0x3fca5041e848f949),
            (3.0, 2.0, 7.0, 0x3fbd53f30c889855, 0x3fec55819e6eecf6),
            (1.1, 4.0, 4.0, 0x3fddb74ca74b539e, 0x3fe12459ac5a5631),
        ];
        for (f, d1, d2, right, left) in rows {
            let rt = f_dist_rt_kernel(f, d1, d2).unwrap();
            assert_eq!(rt.to_bits(), right, "FDIST({f}, {d1}, {d2})");
            let cdf = f_dist_kernel(f, d1, d2, true).unwrap();
            assert_eq!(cdf.to_bits(), left, "F.DIST({f}, {d1}, {d2}, TRUE)");
        }
    }
    use crate::value::WorksheetErrorCode;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_90qmz_chidist_one_degree_and_odd_degrees() {
        // Excel 16.0.20625.20142 (Touchstone, 2026-12-05). Rows chosen where the x87 root
        // (rounded to 64 bits, then stored) and the correctly rounded root differ.
        // CHIDIST(x, 1) = ERFC.PRECISE(SQRT(x / 2)): (x, Excel).
        let one_degree: [(u64, u64); 8] = [
            (0x401745223b6a8a35, 0x3f903f889fe95abc),
            (0x401c60c55956ff07, 0x3f7fabaac090f37b),
            (0x404bf53bbc9b895a, 0x3d354a5ba1626e57),
            (0x401464b94d132297, 0x3f9885f01f8f51b9),
            (0x3ff02cd68cde6448, 0x3fd423a7516a4c31),
            (0x40018ec4668e1713, 0x3fc1b9e23d5247ba),
            (0x3fd9ac303d9dc4fa, 0x3fe0d91eba40d2e4),
            (0x404ca41a8ea9f81b, 0x3d25418db0596c8f),
        ];
        for (x, expected) in one_degree {
            let x = f64::from_bits(x);
            assert_eq!(chisq_dist_rt_kernel(x, 1.0).unwrap().to_bits(), expected, "CHIDIST({x}, 1)");
        }
        // CHIDIST(x, df), df odd from 3 to 39 and x / 2 at most 30: the finite sum starts from
        // ERFC.PRECISE(SQRT(x / 2)). (x, df, Excel).
        let odd_degrees: [(u64, u64, u64); 6] = [
            (0x4030534ce3576e06, 0x4008000000000000, 0x3f4fdd5ee64c1ea9),
            (0x40418cd7020a8489, 0x4008000000000000, 0x3e7f2503767f76c2),
            (0x4043b89013618ab5, 0x4008000000000000, 0x3e4e0b7945ce094b),
            (0x4040815ebb0113e8, 0x4008000000000000, 0x3e95806249edb8c5),
            (0x4032eebdb983c6f6, 0x4008000000000000, 0x3f32807923e5cf9c),
            (0x4034020c17d008ca, 0x4008000000000000, 0x3f2629ead3c20c24),
        ];
        for (x, df, expected) in odd_degrees {
            let (x, df) = (f64::from_bits(x), f64::from_bits(df));
            assert_eq!(chisq_dist_rt_kernel(x, df).unwrap().to_bits(), expected, "CHIDIST({x}, {df})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_df1_matches_published_erf_erfc_sqrt_half_x() {
        use crate::ported::special_dist_family::{erf_of_sqrt_half_x, erfc_of_sqrt_half_x};
        for x in [0.0, 0.25, 0.5, 1.0, 2.0, 3.841458820694124, 10.0, 20.0] {
            let rt = chisq_dist_rt_kernel(x, 1.0).unwrap();
            let cdf = chisq_dist_kernel(x, 1.0, true).unwrap();
            assert_eq!(
                rt.to_bits(),
                erfc_of_sqrt_half_x(x).unwrap().to_bits(),
                "rt x={x}"
            );
            assert_eq!(
                cdf.to_bits(),
                erf_of_sqrt_half_x(x).unwrap().to_bits(),
                "cdf x={x}"
            );
        }
        // Exact publication at zero does not depend on the ERFC body.
        assert_eq!(
            chisq_dist_rt_kernel(0.0, 1.0).unwrap().to_bits(),
            0x3ff0000000000000
        );
        // Live Excel 16.0 b20228 CHIDIST(1,1) is 0x3fd44ed0bb7cb209.
        // The current ERFC.PRECISE body is still one ULP off that witness;
        // the df=1 dispatch only claims the composition, not the ERFC body.
        for x in [0.0, 0.125, 0.5, 1.0, 2.0, 8.0, 16.0, 40.0] {
            let rt = chisq_dist_rt_kernel(x, 2.0).unwrap();
            let exp = crate::ported::excel_numeric::excel_exp(-(x / 2.0));
            assert_eq!(rt.to_bits(), exp.to_bits(), "df=2 rt x={x}");
            let cdf = chisq_dist_kernel(x, 2.0, true).unwrap();
            let expon =
                crate::ported::discrete_dist::expon_dist_kernel(x / 2.0, 1.0, true).unwrap();
            assert_eq!(cdf.to_bits(), expon.to_bits(), "df=2 cdf x={x}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn even_df_chidist_matches_poisson_cdf_identity() {
        // Live Excel 16.0 b20228: CHIDIST(x, 2(k+1)) == POISSON.DIST(k, x/2, TRUE).
        // After the Poisson CDF dispatch, OxFunc reproduces that identity.
        for i in 1..40 {
            let x = 0.5 * f64::from(i);
            let chi4 = chisq_dist_rt_kernel(x, 4.0).unwrap();
            let pois1 =
                crate::ported::discrete_dist::poisson_dist_kernel(1.0, x / 2.0, true).unwrap();
            assert_eq!(chi4.to_bits(), pois1.to_bits(), "df=4 x={x}");
            let chi6 = chisq_dist_rt_kernel(x, 6.0).unwrap();
            let pois2 =
                crate::ported::discrete_dist::poisson_dist_kernel(2.0, x / 2.0, true).unwrap();
            assert_eq!(chi6.to_bits(), pois2.to_bits(), "df=6 x={x}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_cdf_matches_gamma_scale_two_identity() {
        for df in [1.0, 2.0, 3.0, 4.0, 5.0, 10.0] {
            for x in [0.0, 0.5, 1.0, 2.0, 8.0, 20.0] {
                let chi = chisq_dist_kernel(x, df, true).unwrap();
                let gam = crate::ported::beta_gamma_stats_family::gamma_dist_kernel(
                    x,
                    df / 2.0,
                    2.0,
                    true,
                )
                .unwrap();
                assert_eq!(chi.to_bits(), gam.to_bits(), "df={df} x={x}");
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_inv_matches_gamma_inv_scale_two_identity() {
        for df in [1.0, 2.0, 3.0, 4.0, 5.0, 10.0] {
            for p in [0.01, 0.05, 0.25, 0.5, 0.9, 0.99] {
                let chi = chisq_inv_kernel(p, df).unwrap();
                let gam =
                    crate::ported::beta_gamma_stats_family::gamma_inv_kernel(p, df / 2.0, 2.0)
                        .unwrap();
                assert_eq!(chi.to_bits(), gam.to_bits(), "df={df} p={p}");
            }
        }
        assert_eq!(chisq_inv_kernel(0.0, 2.0), Ok(0.0));
        assert_eq!(chisq_inv_kernel(1.0, 2.0), Err(WorksheetErrorCode::Num));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_dist_rt_df2_matches_live_excel_exp_pins() {
        // Live Excel 16.0 b20326: CHISQ.DIST.RT(x,2)=EXP(-x/2) 7/7.
        assert_eq!(
            chisq_dist_rt_kernel(1.0, 2.0).unwrap().to_bits(),
            0x3fe368b2fc6f960a
        );
        assert_eq!(
            chisq_dist_rt_kernel(2.0, 2.0).unwrap().to_bits(),
            0x3fd78b56362cef38
        );
        assert_eq!(
            chisq_dist_rt_kernel(10.0, 2.0).unwrap().to_bits(),
            0x3f7b993fe00d5376
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_inv_2t_df1_matches_live_excel_tan_pins() {
        // Excel 16.0 build 20326 / CV2, Value2 cell-ref injection, Windows x64, AMD Ryzen 7 4800H.
        // T.INV.2T(p,1)=1/TAN(PI()*p/2), with p=0.5 published as exact 1.
        use crate::ported::excel_numeric::x87_cpu::AMD_RYZEN_7_4800H;
        if !AMD_RYZEN_7_4800H.compares_on_active_backend() {
            return;
        }
        let rows: [(f64, u64); 9] = [
            (0.001_f64, 0x4083e4f438b2cde9),
            (0.01_f64, 0x404fd410182c3c38),
            (0.02_f64, 0x403fd20d55634e2e),
            (0.05_f64, 0x40296993aacc4d25),
            (0.1_f64, 0x4019414813ba662c),
            (0.2_f64, 0x40089f188bdcd7b0),
            (0.3_f64, 0x3fff66da45fee3f1),
            (0.4_f64, 0x3ff605a90c73ab79),
            (0.5_f64, 0x3ff0000000000000),
        ];
        for (p, bits) in rows {
            assert_eq!(
                t_inv_2t_kernel(p, 1.0).unwrap().to_bits(),
                bits,
                "T.INV.2T({p},1)"
            );
        }
    }

    /// Live Excel 16.0.20625.20108 (dc-j9k.169, Touchstone 2026-11-25): near p=0.5 the reciprocal of
    /// the stored tangent is the double-rounded x87 reciprocal (as COT); 48 of 100 random p within 1e-12
    /// of 0.5 ended one unit high with a plain binary64 division.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_inv_2t_df1_near_half_uses_the_double_rounded_reciprocal() {
        for (p, excel) in [
            (0x3fdfffffffffed52_u64, 0x3ff0000000000eac_u64),
            (0x3fdfffffffffc7f8_u64, 0x3ff0000000002c02_u64),
            (0x3fdfffffffffea98_u64, 0x3ff00000000010d0_u64),
            (0x3fdfffffffffdce6_u64, 0x3ff0000000001b92_u64),
            (0x3fdfffffffffdb93_u64, 0x3ff0000000001c9c_u64),
            (0x3fdfffffffffd791_u64, 0x3ff0000000001fc2_u64),
            (0x3fdfffffffffdfa4_u64, 0x3ff000000000196a_u64),
            (0x3fdffffffffff394_u64, 0x3ff00000000009c2_u64),
            (0x3fdffffffffffc12_u64, 0x3ff0000000000316_u64),
        ] {
            assert_eq!(
                t_inv_2t_kernel(f64::from_bits(p), 1.0).unwrap().to_bits(),
                excel,
                "T.INV.2T({p:#018x},1)"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_inv_df1_matches_two_tail_double_prob() {
        for p in [0.6, 0.75, 0.9, 0.95, 0.99, 0.995] {
            let one = t_inv_kernel(p, 1.0).unwrap();
            let two = t_inv_2t_kernel(2.0 * (1.0 - p), 1.0).unwrap();
            assert_eq!(one.to_bits(), two.to_bits(), "T.INV({p},1) vs 2T");
            let neg = t_inv_kernel(1.0 - p, 1.0).unwrap();
            assert_eq!(one.to_bits(), (-neg).to_bits(), "T.INV oddness p={p}");
        }
        // Live Excel 16.0 b20326 Value2 T.INV(p,1)
        let pins: [(f64, u64); 8] = [
            (0.55, 0x3fc445f0fbb1cf9c),
            (0.6, 0x3fd4cb7bfb4961b0),
            (0.75, 0x3ff0000000000000),
            (0.9, 0x40089f188bdcd7b1),
            (0.95, 0x4019414813ba6625),
            (0.975, 0x40296993aacc4d1e),
            (0.99, 0x403fd20d55634e26),
            (0.995, 0x404fd410182c3c30),
        ];
        for (p, bits) in pins {
            assert_eq!(
                t_inv_kernel(p, 1.0).unwrap().to_bits(),
                bits,
                "T.INV({p},1)"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_family_matches_known_rows() {
        assert!((chisq_dist_kernel(0.5, 1.0, true).unwrap() - 0.520_499_88).abs() < 1e-8);
        assert!(
            (chisq_dist_kernel(2.0, 3.0, false).unwrap() - 0.207_553_748_710_297).abs() < 1e-10
        );
        assert!((chisq_dist_rt_kernel(18.307, 10.0).unwrap() - 0.050_000_589_130_671).abs() < 1e-8);
        assert!((chisq_inv_rt_kernel(0.0500006, 10.0).unwrap() - 18.307).abs() < 1e-4);
    }

    /// Excel 16.0.20625 (sweep280 cfr2 05 and fx-fn-6sx-1): CHIINV(0,6E+307) is #NUM!, the
    /// probability checked before the huge shape; CHIINV(1,3) is 0 and CHIINV(0,10) is #NUM!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_inv_rt_checks_probability_before_huge_shape() {
        assert_eq!(chisq_inv_rt_kernel(0.0, 6e307), Err(WorksheetErrorCode::Num));
        assert_eq!(chisq_inv_rt_kernel(0.0, 10.0), Err(WorksheetErrorCode::Num));
        assert_eq!(chisq_inv_rt_kernel(1.0, 3.0), Ok(0.0));
        assert_eq!(chisq_inv_rt_kernel(1.0, 6e307), Ok(0.0));
        assert_eq!(chisq_inv_rt_kernel(0.5, -6e307), Err(WorksheetErrorCode::Num));
    }

    /// Excel 16.0.20625 (dc-j9k.155, sweep280): huge-shape CHIINV / CHISQ.INV.RT reaches the
    /// Goldstein start (`df * A0^3`), the `2 * pi * (df / 2)` density `#DIV/0!` boundary, and the
    /// `1.1 * (2 * x)` `#NUM!` boundary directly inside `gamma_halley_unit` with no pre-entry guard.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_inv_rt_huge_shape_boundaries_flow_through_halley() {
        use crate::ported::excel_numeric::excel_x87_mul;
        let a0_cubed = f64::from_bits(0x3ff0_0116_bc77_4cb6);
        let b = f64::from_bits;
        let expected_5_7 = excel_x87_mul(2.0, excel_x87_mul(5.7e307 / 2.0, a0_cubed));
        for p in [1e-300, 0.5, 1.0 - 1e-15] {
            assert_eq!(
                chisq_inv_rt_kernel(p, 5.7e307).map(f64::to_bits),
                Ok(expected_5_7.to_bits()),
                "p={p}"
            );
            assert_eq!(chisq_inv_rt_kernel(p, 5.8e307), Err(WorksheetErrorCode::Div0), "p={p}");
            assert_eq!(chisq_inv_rt_kernel(p, f64::MAX), Err(WorksheetErrorCode::Num), "p={p}");
        }
        assert!(chisq_inv_rt_kernel(0.5, 2.0 * b(0x7fc4_5f30_6dc9_c882)).is_ok());
        assert_eq!(
            chisq_inv_rt_kernel(0.5, 2.0 * b(0x7fc4_5f30_6dc9_c883)),
            Err(WorksheetErrorCode::Div0)
        );
        assert_eq!(
            chisq_inv_rt_kernel(0.5, 2.0 * b(0x7fdd_154b_28e7_6972)),
            Err(WorksheetErrorCode::Div0)
        );
        assert_eq!(
            chisq_inv_rt_kernel(0.5, 2.0 * b(0x7fdd_154b_28e7_6973)),
            Err(WorksheetErrorCode::Num)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_family_matches_known_rows() {
        assert!((f_dist_kernel(15.2069, 6.0, 4.0, true).unwrap() - 0.99).abs() < 5e-5);
        assert!((f_dist_kernel(15.2069, 6.0, 4.0, false).unwrap() - 0.001_223_8).abs() < 5e-7);
        assert!((f_inv_rt_kernel(0.01, 6.0, 4.0).unwrap() - 15.20686).abs() < 1e-4);
        assert!((f_inv_kernel(0.99, 6.0, 4.0).unwrap() - 15.20686).abs() < 1e-4);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_dist_df2_pdf_matches_live_excel_pow_chain_pins() {
        let pins = [
            (-8.0_f64, 0x3f5e8e78c21b35f0u64),
            (-4.0, 0x3f8ad1536fff177d),
            (-2.0, 0x3fb16b28f55d72d3),
            (-1.0, 0x3fc8a2345cc04426),
            (-0.5, 0x3fd2f684bda12f68),
            (0.0, 0x3fd6a09e667f3bcd),
            (0.5, 0x3fd2f684bda12f68),
            (1.0, 0x3fc8a2345cc04426),
            (2.0, 0x3fb16b28f55d72d3),
            (4.0, 0x3f8ad1536fff177d),
            (8.0, 0x3f5e8e78c21b35f0),
            (0.1, 0x3fd67571ae3ae506),
            (3.0, 0x3f9c11662a4daec1),
            (10.0, 0x3f4fcf18ff68ff16),
            (0.25, 0x3fd59b52a2911afa),
        ];
        for (x, bits) in pins {
            assert_eq!(
                t_dist_kernel(x, 2.0, false).unwrap().to_bits(),
                bits,
                "x={x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_dist_df1_pdf_matches_live_excel_pins() {
        assert_eq!(
            t_dist_kernel(0.0, 1.0, false).unwrap().to_bits(),
            0x3fd45f306dc9c883
        );
        assert_eq!(
            t_dist_kernel(1.0, 1.0, false).unwrap().to_bits(),
            0x3fc45f306dc9c883
        );
        assert_eq!(
            t_dist_kernel(0.5, 1.0, false).unwrap().to_bits(),
            0x3fd04c26be3b06cf
        );
        assert_eq!(
            t_dist_kernel(-2.0, 1.0, false).unwrap().to_bits(),
            0x3fb04c26be3b06cf
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_family_matches_known_rows() {
        assert!((t_dist_kernel(60.0, 1.0, true).unwrap() - 0.994_695_33).abs() < 1e-8);
        assert!((t_dist_kernel(8.0, 3.0, false).unwrap() - 0.000_736_91).abs() < 1e-8);
        assert!((t_dist_2t_kernel(1.959_999_998, 60.0).unwrap() - 0.054_644_93).abs() < 1e-7);
        assert!((t_dist_rt_kernel(1.959_999_998, 60.0).unwrap() - 0.027_322_465).abs() < 1e-8);
        assert!((t_inv_2t_kernel(0.054_644_93, 60.0).unwrap() - 1.959_999_998).abs() < 1e-6);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn compatibility_aliases_follow_modern_functions() {
        assert!((chisq_dist_rt_kernel(18.307, 10.0).unwrap() - 0.050_000_589_130_671).abs() < 1e-8);
        assert!((f_dist_rt_kernel(15.2069, 6.0, 4.0).unwrap() - 0.01).abs() < 5e-5);
        assert!((t_dist_2t_kernel(1.959_999_998, 60.0).unwrap() - 0.054_644_93).abs() < 1e-7);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn invalid_domains_return_num_errors() {
        assert_eq!(
            chisq_dist_kernel(-1.0, 1.0, true),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(
            f_dist_kernel(-1.0, 1.0, 1.0, true),
            Err(WorksheetErrorCode::Num)
        );
        // Excel 16.0.20625, cfr2 S21-FDIST: F.DIST(ROUND(8E+307*2,-308),2,4,TRUE) is #DIV/0!,
        // the overflow of `d1 x` that F.DIST(1E+305,10000,10,TRUE) gives too; the density #NUM!.
        assert_eq!(f_dist_kernel(f64::INFINITY, 2.0, 4.0, true), Err(WorksheetErrorCode::Div0));
        // Excel's overflow number is a NaN, of either sign (cfr2 flag-284, A2 =
        // ROUND(-8E+307*2,-308)): `=F.DIST(A2,2,4,TRUE)` and `=F.DIST.RT(A2,2,4)` are #DIV/0!,
        // `=F.DIST(A2,2,4,FALSE)` #NUM!, `=F.DIST.RT(1,2,A1)` #NUM!.
        let overflow = -f64::NAN;
        assert_eq!(f_dist_kernel(overflow, 2.0, 4.0, true), Err(WorksheetErrorCode::Div0));
        assert_eq!(f_dist_rt_kernel(overflow, 2.0, 4.0), Err(WorksheetErrorCode::Div0));
        assert_eq!(f_dist_kernel(overflow, 2.0, 4.0, false), Err(WorksheetErrorCode::Num));
        assert_eq!(f_dist_rt_kernel(1.0, 2.0, overflow), Err(WorksheetErrorCode::Num));
        assert_eq!(f_dist_rt_kernel(overflow, 1e11, 4.0), Err(WorksheetErrorCode::Num));
        assert_eq!(f_dist_kernel(1e305, 10000.0, 10.0, true), Err(WorksheetErrorCode::Div0));
        assert_eq!(f_dist_kernel(1e305, 10000.0, 10.0, false), Err(WorksheetErrorCode::Num));
        assert_eq!(t_dist_2t_kernel(-1.0, 10.0), Err(WorksheetErrorCode::Num));
        assert_eq!(
            t_dist_rt_kernel(-1.0, 10.0).unwrap().to_bits(),
            0x3fea8bb3a4954e72
        );
    }

    // BUG-FUNC-039 item 1: x=0 divergence published as #NUM!, not +inf.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_pdf_x0_df1_returns_num_not_inf() {
        assert_eq!(chisq_pdf_kernel(0.0, 1.0), Err(WorksheetErrorCode::Num));
        // df=2 at x=0 is finite (0.5); must not be broken by the fix.
        assert!((chisq_pdf_kernel(0.0, 2.0).unwrap() - 0.5).abs() < 1e-15);
        // df=3 at x=0 is 0.0.
        assert_eq!(chisq_pdf_kernel(0.0, 3.0), Ok(0.0));
    }

    // BUG-FUNC-039 item 1: F.DIST(0, d1<2, d2, FALSE) -> #NUM!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_pdf_x0_d1lt2_returns_num_not_inf() {
        assert_eq!(f_pdf_kernel(0.0, 1.0, 5.0), Err(WorksheetErrorCode::Num));
        // d1=2 at x=0 is finite (1.0); must not be broken.
        assert!((f_pdf_kernel(0.0, 2.0, 5.0).unwrap() - 1.0).abs() < 1e-15);
        // d1=3 at x=0 is 0.0.
        assert_eq!(f_pdf_kernel(0.0, 3.0, 5.0), Ok(0.0));
    }

    /// Native and browser: a density whose gamma products overflow (half a degree of freedom
    /// past 171.6) is Excel's value, not #NUM!. Excel 16.0.20527 answers, full bank
    /// (bank2-answers-f.dist-scalar and -more); approximate to 1e-11 relative.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_pdf_with_overflowing_gamma_products_is_excel_s_value() {
        for (x, d1, d2, excel) in [
            (0.5, 365.0, 99.99999999999999, 0.0001292901188392102),
            (0.2013488237563844, 365.0, 95.9095690893189, 2.376064077949561e-26),
            (0.8522290673604944, 365.0, 9297.0, 0.7309842359669733),
            (6.112281326421112, 1.0, 449.4636342633071, 0.007696945090318107),
            (25.36225418055301, 365.0, 1.7203751039703308, 0.0030601731998629957),
            (515.6770269176984, 365.0, 88.00000000000001, 3.3021894813670246e-101),
            (2343.0, 365.0, 75.99999999999999, 2.863476397231786e-112),
            (1.0, 365.0, 947.0, 4.576463474759765),
        ] {
            let got = f_pdf_kernel(x, d1, d2).expect("a finite density");
            assert!(((got - excel) / excel).abs() < 1e-11, "F.DIST({x},{d1},{d2},0) = {got}, Excel {excel}");
        }
    }

    /// The density's correction is EXP of the dropped part (dc-2ay1o, lane fxd1, Excel 16.0.20625
    /// through Touchstone, recorded rows of the cs2 bank): at these x the dropped part is exactly
    /// 2^-53 + 2^-64 and the stored `1 + dropped` double-rounded to 1, 1 or 2 ulp low.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_density_correction_is_exp_of_the_dropped_part() {
        for (x, excel) in [
            (0x3feffc45ab4e3392_u64, 0x4009f5a5a2069748_u64),
            (0x3feffc45ab4e33d0, 0x4009f5a5a206967a),
            (0x3feffc45ab4e33d9, 0x4009f5a5a206974b),
            (0x3feffc45ab4e33ef, 0x4009f5a5a206972e),
            (0x3feffc45ab4e33f8, 0x4009f5a5a20696ad),
            (0x3feffc45ab4e3417, 0x4009f5a5a2069761),
            (0x3feffc45ab4e3455, 0x4009f5a5a2069776),
            (0x3feffc45ab4e345e, 0x4009f5a5a2069611),
        ] {
            let got = f_pdf_kernel(f64::from_bits(x), 215.0, 345.0).expect("a finite density").to_bits();
            assert_eq!(got, excel, "F.DIST({x:#018x}, 215, 345, FALSE) = {got:#018x}, Excel {excel:#018x}");
        }
    }

    // BUG-FUNC-039 item 2: df exactly 1e10 must be admitted; df > 1e10 rejected.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn df_boundary_at_1e10_is_admitted() {
        // df = 1e10 exactly: should succeed (just needs to parse without error).
        assert!(chisq_dist_kernel(1.0, 1e10, false).is_ok());
        // df = 1e10 + 1 (next representable float above 1e10): must be rejected.
        let above = 1e10 + 1.0;
        assert_eq!(
            chisq_dist_kernel(1.0, above, false),
            Err(WorksheetErrorCode::Num)
        );
        // F family too.
        assert!(f_dist_kernel(1.0, 1e10, 1e10, false).is_ok());
        assert_eq!(
            f_dist_kernel(1.0, above, 1e10, false),
            Err(WorksheetErrorCode::Num)
        );
    }

    /// Excel 16.0.20527 (cb6, dc-j9k.60): df == 1 `erfinv(comp(q))^2` closed form,
    /// strict `q > 0.9999` complement switch, tiny upper `q` (`z = -NORM.S.INV(q)`),
    /// and `CHISQ.INV` holdout witnesses.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb6_chisq_inv_rt_df1_complement_switch_and_tiny_upper_q() {
        let rt_rows: [(u64, u64, u64); 11] = [
            // df == 1 near-1 fold + fractional-df truncation holdouts.
            (0x3feffffffffffffe, 0x3ff0000000000000, 0x397921fb54442d19),
            (0x3fefffffffffffff, 0x3ff0000000000000, 0x395921fb54442d19),
            (0x3fefffffffffd7c9, 0x3ff3a152dd339d50, 0x3b03d8b07b1da78c),
            (0x3fefffffffffff70, 0x3ffbc7cce19b1d35, 0x3a3fcf0216a64913),
            // Strict q > 0.9999 complement switch: df = 4 across 0.9999 / 0.9999+1u and df = 2000 (Temme).
            (0x3fefff2e48e8a71e, 0x4010000000000000, 0x3f9d19bb9717c1b8),
            (0x3fefff2e48e8a71f, 0x4010000000000000, 0x3f9d19bb9717bc64),
            (0x3fefff2e48e8a71f, 0x409f400000000000, 0x409bb52fa3ae47dd),
            // Tiny upper q (where 1 - q == 1.0) and df >= 3 frozen holdouts.
            (0x38bb38f0ef960dc8, 0x4034000000000000, 0x406b5a6d411f57e1),
            (0x3d35d7924095522a, 0x4030000000000000, 0x4058883618de595b),
            (0x3fef13614fc4170d, 0x40435dce4a74a3be, 0x4037445ebe498e44),
            (0x3fef595e5de11e6c, 0x4046800000000000, 0x403bc4a1ff79a362),
        ];
        for (q, df, expected) in rt_rows {
            let got = chisq_inv_rt_kernel(f64::from_bits(q), f64::from_bits(df)).unwrap();
            assert_eq!(got.to_bits(), expected, "CHISQ.INV.RT({q:#x}, {df:#x})");
        }
        // Excel 16.0.20527 returns 0x4050d163896118e4 for CHISQ.INV.RT(0x3fefffffe9457792, 139), as
        // does Excel 16.0.20625 (sweep280 2026-12-17, p = 1 - 381323374 * 2^-53).
        let got_139 = chisq_inv_rt_kernel(
            f64::from_bits(0x3fefffffe9457792),
            f64::from_bits(0x4061600000000000),
        )
        .unwrap();
        assert_eq!(got_139.to_bits(), 0x4050d163896118e4, "CHISQ.INV.RT(0x3fefffffe9457792, 139)");
        // df == 1 where comp(q) rounds to 1.0 -> #NUM!.
        assert_eq!(chisq_inv_rt_kernel(1e-20, 1.0), Err(WorksheetErrorCode::Num));

        let inv_rows: [(u64, u64, u64); 4] = [
            (0x3472bafced8d0a8e, 0x3ff174d95c369aae, 0x290138a4bd28394a),
            (0x3fe25565b97f7e19, 0x403e4b07dbe00c39, 0x403ec3943d55c9ed),
            (0x3feef9d11402353a, 0x404d800000000000, 0x40542ac639a8a117),
            (0x3fefffffff18b680, 0x406d000000000000, 0x4077ec71d6fe5247),
        ];
        for (p, df, expected) in inv_rows {
            let got = chisq_inv_kernel(f64::from_bits(p), f64::from_bits(df)).unwrap();
            assert_eq!(got.to_bits(), expected, "CHISQ.INV({p:#x}, {df:#x})");
        }
    }

    /// Excel 16.0.20527.20196 frozen unseen holdouts (Carbon cb13, dc-j9k.83):
    /// saddle-point `f_pdf_kernel` (large-df sawtooth, df > 1_048_576, general grid,
    /// exact x=1 symmetry) and signed `lam` in `excel_beta_fraction` (`sm + lg = 1 + 2^-52`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb13_f_pdf_saddle_point_and_bfrac_signed_lam_match_excel() {
        let pdf_rows: [(u64, u64, u64, u64); 14] = [
            // holdout_fpdf_sawtooth_large (d1=31247, d2=9413; baseline off 133..9,190 ULP)
            (0x3fe8b86bcf8e4edf, 0x40de83c000000000, 0x40c2628000000000, 0x34e27fdbf453f313),
            (0x3fe8b86bcf8e4ee1, 0x40de83c000000000, 0x40c2628000000000, 0x34e27fdbf453d752),
            (0x3fe8b86bcf8e4ee2, 0x40de83c000000000, 0x40c2628000000000, 0x34e27fdbf4540ed1),
            (0x3fe8b86bcf8e4ee3, 0x40de83c000000000, 0x40c2628000000000, 0x34e27fdbf45400f0),
            // holdout_fpdf_huge_df_num (df in 2.5e6..1e9; baseline returned #NUM!)
            (0x3ff5eb851eb851ec, 0x414312d000000000, 0x4014000000000000, 0x3fd97d5769dc73a7),
            (0x3ff1eb851eb851ec, 0x415312d000000000, 0x4028000000000000, 0x3fea88393db6be01),
            (0x3fe3d70a3d70a3d7, 0x4008000000000000, 0x4187d78400000000, 0x3fe49bbee997445d),
            (0x3ff9c28f5c28f5c3, 0x4187d78400000000, 0x4008000000000000, 0x3fcfc6f3b5e9b73b),
            // holdout_fpdf_general_grid (small/medium df; baseline off 1..49 ULP)
            (0x3fc0a3d70a3d70a4, 0x3ff0000000000000, 0x3ff0000000000000, 0x3fe90025a3f21faf),
            (0x3fd7ae147ae147ae, 0x3ff0000000000000, 0x4014000000000000, 0x3fe01ec4b4f897e4),
            (0x3ff30a3d70a3d70a, 0x3ff0000000000000, 0x4031000000000000, 0x3fc9172bdb51c900),
            (0x400dae147ae147ae, 0x3ff0000000000000, 0x4050400000000000, 0x3fa0ea9249b8b347),
            // holdout_fpdf_sym_and_recip (exact x=1 symmetry; baseline off 26..27 ULP)
            (0x3ff0000000000000, 0x4008000000000000, 0x401c000000000000, 0x3fd89791e889395b),
            (0x3ff0000000000000, 0x401c000000000000, 0x4008000000000000, 0x3fd89791e889395b),
        ];
        for (x, d1, d2, expected) in pdf_rows {
            let got = f_dist_kernel(f64::from_bits(x), f64::from_bits(d1), f64::from_bits(d2), false)
                .unwrap();
            assert_eq!(
                got.to_bits(),
                expected,
                "F.DIST({x:#018x}, {d1:#018x}, {d2:#018x}, FALSE)"
            );
        }

        // holdout_bfrac_signed_lam (sm + lg = 1 + 2^-52; baseline before dc-j9k.83 off 20..40 ULP).
        // Under Excel's Eq. (2.8) Modified-Lentz bfrac (cb18 / dc-j9k.89). These rows were 1, 3 and
        // 5 ULP off when the prefactor was still open (dc-j9k.44 / dc-j9k.55); they are exact now.
        let got_sl1 = f_dist_kernel(
            f64::from_bits(0x3ff0000000000001),
            f64::from_bits(0x4064c00000000000),
            f64::from_bits(0x4068a00000000000),
            true,
        )
        .unwrap()
        .to_bits();
        assert!(
            got_sl1.abs_diff(0x3fe00ddf7fa2d126) == 0,
            "holdout_bfrac_signed_lam #1: got {got_sl1:#018x}, expected 0x3fe00ddf7fa2d126"
        );
        let got_sl2 = f_dist_kernel(
            f64::from_bits(0x3fefffffffffffff),
            f64::from_bits(0x407cf00000000000),
            f64::from_bits(0x407ee00000000000),
            true,
        )
        .unwrap()
        .to_bits();
        assert!(
            got_sl2.abs_diff(0x3fe0033aa6341574) == 0,
            "holdout_bfrac_signed_lam #2: got {got_sl2:#018x}, expected 0x3fe0033aa6341574"
        );
        let got_sl3 = f_dist_rt_kernel(
            f64::from_bits(0x3fefffffffffffff),
            f64::from_bits(0x407cf00000000000),
            f64::from_bits(0x407ee00000000000),
        )
        .unwrap()
        .to_bits();
        assert!(
            got_sl3.abs_diff(0x3fdff98ab397d517) == 0,
            "holdout_bfrac_signed_lam #3: got {got_sl3:#018x}, expected 0x3fdff98ab397d517"
        );
    }

    /// Excel 16.0.20527 (dc-iuwct.53 / ww2): F.DIST(..., FALSE) admits degrees through 1e10
    /// (returning #NUM! at 1e10 + 1) and matches Excel's saddle-point density across the
    /// formerly structural degree controls and gross mass rows without gross/structural errors.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_iuwct_53_f_dist_pdf_matches_excel_across_degrees_and_masses() {
        let rows: [(u64, u64, u64, u64); 11] = [
            // Large d2 > 1_048_576 (formerly #NUM!) through d2 = 1e10 and swapped d1 > 1_048_576.
            (0x3fe749edb3026b93, 0x4014000000000000, 0x41a8f3fad2000000, 0x3fe7f18a473e4dd9),
            (0x3fe749edb3026b93, 0x4014000000000000, 0x4130000100000000, 0x3fe7f1873eda1937),
            (0x3fe749edb3026b93, 0x4014000000000000, 0x4202a05f20000000, 0x3fe7f18a4b12067c),
            (0x3fe749edb3026b93, 0x41a8f3fad2000000, 0x4014000000000000, 0x3fe74f02dab6e564),
            // Small-gamma gross row ($[2812], d1=2, d2=329) and large-degree mass rows.
            (0x3fb1c35a0f314f38, 0x4000000000000000, 0x4074900000000000, 0x3fedd7be14e7951e),
            (0x3feae517bf442825, 0x40d8f84000000000, 0x40c1428000000000, 0x3ba2cb2c8ee6d2a7),
            (0x3fdb9af843d2bf10, 0x40c0948000000000, 0x40b8f00000000000, 0x059300786b2a69e0),
            (0x3fdfecdefeed1315, 0x40bbec0000000000, 0x40b9250000000000, 0x1b9b459c13b59e94),
            (0x3fe66c65ade4194a, 0x40d8f84000000000, 0x40b4610000000000, 0x32e44803a69ef6c6),
            // Adjacent-x discriminant controls (r < 0.375 vs r >= 0.375).
            (0x3fefffffffffffff, 0x4076d00000000000, 0x40e5f90000000000, 0x40157600e86856ab),
            (0x3fdb9af843d2bf10, 0x40c0950000000000, 0x40b8f00000000000, 0x0592315d8d4f2157),
        ];
        for (x_bits, d1_bits, d2_bits, excel) in rows {
            let got = f_dist_kernel(
                f64::from_bits(x_bits),
                f64::from_bits(d1_bits),
                f64::from_bits(d2_bits),
                false,
            )
            .expect("finite F.DIST PDF");
            let diff = got.to_bits().abs_diff(excel);
            assert!(
                diff == 0,
                "F.DIST({x_bits:#018x}, {d1_bits:#018x}, {d2_bits:#018x}, FALSE) got {:#018x}, Excel {excel:#018x} ({diff} ULP)",
                got.to_bits()
            );
        }
        // d2 = 1e10 + 1 -> #NUM! (ww2 confirmed all 26 degree controls return #NUM! above 1e10).
        assert_eq!(
            f_dist_kernel(f64::from_bits(0x3fe749edb3026b93), 5.0, 1e10 + 1.0, false),
            Err(WorksheetErrorCode::Num)
        );
    }

    /// Excel 16.0.20527 (dc-iuwct.65 / ww2 `dc-iuwct.65-current-T.DIST.json` & ig5 Touchstone):
    /// For `x^2/v <= 1` (bisected to `1 ± 2^-52` at `v = 900, 961`), Excel evaluates
    /// `-v/2 * ln(1 + x^2/v)` via Loader's `deviance(v/2, v/2 + x^2/2) - x^2/2`, sharing the
    /// exact `deviance` rounding of `POISSON.DIST`; above `x^2/v = 1`, it uses `(v/2) * LN(1 + x^2/v)`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_iuwct_65_t_pdf_uses_deviance_matching_excel() {
        let rows: &[(&str, u64, u64, u64)] = &[
            ("45000-offset-0 ($[886])", 0x4041fc4a06ca6808, 0x40e5f90000000000, 0x0656002062a89fa6),
            ("45000-offset-1", 0x4041fc4a06ca6809, 0x40e5f90000000000, 0x0656002062a89a26),
            ("45000-offset-2", 0x4041fc4a06ca680a, 0x40e5f90000000000, 0x0656002062a891e6),
            ("40000-offset--1", 0x4041fc4a06ca6807, 0x40e3880000000000, 0x0670c668a82ce91c),
            ("40000-offset-0", 0x4041fc4a06ca6808, 0x40e3880000000000, 0x0670c668a82ce703),
            ("44999-offset-0", 0x4041fc4a06ca6808, 0x40e5f8e000000000, 0x0656013eeb91bd82),
            ("45001-offset-0", 0x4041fc4a06ca6808, 0x40e5f92000000000, 0x0655ff01eb85481f),
            ("50000-offset-0", 0x4041fc4a06ca6808, 0x40e86a0000000000, 0x0641f6bac21d24a9),
            ("100000-offset--1", 0x4041fc4a06ca6807, 0x40f86a0000000000, 0x05e391cdaef8a620),
            // Exact x^2/v = 1 ± 2^-52 crossover (ig5 Touchstone probes).
            ("x2v-900-m1", 0x403dffffffffffff, 0x408c200000000000, 0x23b20c8eb1e9d004),
            ("x2v-900-p1", 0x403e000000000001, 0x408c200000000000, 0x23b20c8eb1e9cdc1),
            ("x2v-961-m1", 0x403effffffffffff, 0x408e080000000000, 0x21c98691f613467e),
            ("x2v-933-0.999", 0x403e879f2937aa3a, 0x408d280000000000, 0x22b01ed4ec333a26),
            ("x2v-933-1.05", 0x403f4ca2ec6cbcf1, 0x408d280000000000, 0x21a06bdc9d05ffa3),
            // Large x^2/v >> 1 controls.
            ("x=1e10 v=3", 1e10_f64.to_bits(), 3.0_f64.to_bits(), 0x37bcd106f2052352),
            ("x=1e4 v=100", 1e4_f64.to_bits(), 100.0_f64.to_bits(), 0x00f176ee675588ee),
        ];
        for &(label, x_bits, v_bits, excel) in rows {
            let got = t_dist_kernel(f64::from_bits(x_bits), f64::from_bits(v_bits), false)
                .unwrap()
                .to_bits();
            assert_eq!(
                got, excel,
                "T.DIST({x_bits:#018x}, {v_bits:#018x}, FALSE) [{label}] got {got:#018x}, expected {excel:#018x}"
            );
        }
    }

    /// Excel 16.0.20625.20142, cb21-student-t-bup-2. The direct control (`df = 33`)
    /// matches with the extended bgrat normalizer (dc-7me49, re-read through
    /// Touchstone). The shifted control (`df = 3`) includes the twenty-term sum.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_dist_rt_bgrat_direct_and_shifted_tails_match_excel() {
        for (x, df, excel) in [
            (0x4002_9eb9_4db8_b7d0_u64, 33.0, 0x3f8a_d91e_5b36_4b6a_u64),
            (0x3ff0_3c63_cda4_df44_u64, 3.0, 0x3fc8_a307_e4b0_8257_u64),
        ] {
            let tail = t_dist_rt_kernel(f64::from_bits(x), df).unwrap();
            let got = tail.to_bits();
            assert_eq!(got, excel, "x={x:#018x}, df={df}");
        }
    }

    /// Excel 16.0.20625.20174 (dc-rb5rt, lane fzb1's deep fuzzer, confirmed alone):
    /// T.DIST.RT(-2.9741810598950114e-05, 2216397) is 0.5000118652644034. The swapped `bpser` tail is
    /// 2.37e-5 and `1 - w1` is formed as `0.5 + (0.5 - w1)` on the x87, each step rounded to 64 bits
    /// and then stored: `0.5 - w1` sits 2^-67 below a binary64 midpoint, which the 64-bit rounding
    /// lands on, and the binary64 steps gave one ulp more.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_dist_rt_reflects_the_small_shape_tail_through_the_x87_complement() {
        let tail = t_dist_rt_kernel(f64::from_bits(0xbeff_2fc1_a95a_c16f), 2_216_397.0).unwrap();
        assert_eq!(tail.to_bits(), 0x3fe0_0018_e21d_85b4);
    }

    /// Excel 16.0.20527 (dc-iuwct.66 / ww2 `dc-iuwct.66-current-TDIST.json` & `T.DIST.RT`/`2T`):
    /// Exact nonzero-to-zero `bgrat` underflow boundaries (`|u * s_no| < DBL_MIN && total < 2^-970`)
    /// across all four narrowed degrees (`45,000`, `1,048,576`, `209,321,321`, `10,000,000,000`),
    /// including the formerly gross `$[240]` row and adjacent double pair at `df = 209,321,321`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_iuwct_66_tdist_underflow_boundaries_match_excel() {
        // Original gross row: ax2/beta-log-TDIST-answers.jsonl $[240]
        assert_eq!(
            tdist_kernel(
                f64::from_bits(0x40426b4ddb278a93),
                f64::from_bits(0x41a8f3fad2000000),
                1.0,
            )
            .unwrap()
            .to_bits(),
            0
        );
        // Narrowed nonzero (tails=2) vs zero (tails=1) boundaries from ww2 dc-iuwct.66-current-TDIST.json.
        let pairs: &[(&str, f64, u64, u64, u64)] = &[
            ("df=45000", 45_000.0, 0x4042c4d2d5569580, 0x0108955210adaf05, 0x4042c4d2d55695ef),
            ("df=1048576", 1_048_576.0, 0x40428ba15d780000, 0x019a8d0ed3608066, 0x40428ba15d7c3030),
            ("df=209321321", 209_321_321.0, 0x4042654a2f0588cf, 0x0290a7835704f3c6, 0x4042654a2f0588d0),
            ("df=1e10", 10_000_000_000.0, 0x40424a3db8ac9dd4, 0x0342fdd448f27ca9, 0x40424a3db8ac9dee),
        ];
        for &(label, df, x_nz, exp_nz_2t, x_zr) in pairs {
            let got_nz_2t = tdist_kernel(f64::from_bits(x_nz), df, 2.0)
                .unwrap()
                .to_bits();
            assert!(
                got_nz_2t != 0 && got_nz_2t.abs_diff(exp_nz_2t) == 0,
                "TDIST({x_nz:#018x}, {df}, 2) [{label}] got {got_nz_2t:#018x}, expected {exp_nz_2t:#018x}"
            );
            let got_zr_1t = tdist_kernel(f64::from_bits(x_zr), df, 1.0)
                .unwrap()
                .to_bits();
            let got_zr_2t = tdist_kernel(f64::from_bits(x_zr), df, 2.0)
                .unwrap()
                .to_bits();
            assert_eq!(got_zr_1t, 0, "TDIST({x_zr:#018x}, {df}, 1) [{label}]");
            assert_eq!(got_zr_2t, 0, "TDIST({x_zr:#018x}, {df}, 2) [{label}]");
            // Modern aliases T.DIST.RT and T.DIST.2T agree at the same zero boundary.
            assert_eq!(t_dist_rt_kernel(f64::from_bits(x_zr), df).unwrap().to_bits(), 0);
            assert_eq!(t_dist_2t_kernel(f64::from_bits(x_zr), df).unwrap().to_bits(), 0);
        }
    }

    /// Excel 16.0.20527 (dc-j9k.44.1 / nx13 Touchstone probes `probe_44_45`, `bpser_ftz`,
    /// `probe_44_45_edge`, `probe_44_45_edge2`, `probe_44_45_edge3`):
    /// - All 24 `F.DIST.RT` early-zero probe controls from `dc-j9k.44.1` return `0.0` in Excel.
    /// - Direct `bpser` flushes a subnormal `scaled = exp(hi) * sum` to `0.0` before multiplying
    ///   by `1 + dropped`, verified to 1 ULP across `b <= 1` (`a = 401.5, 973.5, 777.0, b = 0.5`)
    ///   and `b > 1` (`a = 112.5, b = 1.5`; `a = 104.5, b = 2.5`).
    /// - In `bup_160` (`w = bup + bpser`), a subnormal `bpser` term still contributes to a normal
    ///   recurrence sum (`a = 900.5, b = 2.5`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_44_1_f_dist_rt_early_zero_and_bpser_ftz_match_excel() {
        use crate::ported::beta_gamma_stats_family::{beta_dist_kernel, flush_subnormal};

        // All 24 F.DIST.RT controls from dc-j9k.44.1 (all verified 0.0 on Excel 16.0.20527).
        let f_controls: &[(&str, u64, u64, u64)] = &[
            ("zero[12]", 0x40547f27fe8f8c70, 0x408f400000000000, 0x407b400000000000),
            ("zero[20]", 0x4063d50f6540b3bd, 0x4034000000000000, 0x408f400000000000),
            ("zero[21]", 0x4063d510b1fba2fe, 0x4034000000000000, 0x408f400000000000),
            ("zero[22]", 0x4063da231f774b78, 0x4034000000000000, 0x408f400000000000),
            ("zero[23]", 0x406407d4ab62a10e, 0x4034000000000000, 0x408f400000000000),
            ("zero[56]", 0x4664795b7f5df80b, 0x408f400000000000, 0x4034000000000000),
            ("zero[68]", 0x408086e229b5eb1d, 0x4018000000000000, 0x408f400000000000),
            ("zero[69]", 0x408086e33efc5d29, 0x4018000000000000, 0x408f400000000000),
            ("zero[70]", 0x40808b1d44e3698e, 0x4018000000000000, 0x408f400000000000),
            ("zero[71]", 0x4080b131397cdb8b, 0x4018000000000000, 0x408f400000000000),
            ("wide[0]",  0x40a2b53c279b7f3d, 0x40a7900000000000, 0x406a200000000000),
            ("wide[8]",  0x40593818cf3d9be7, 0x402c000000000000, 0x411e053000000000),
            ("wide[9]",  0x4059381a7658f0ff, 0x402c000000000000, 0x411e053000000000),
            ("wide[10]", 0x40593e8d920205c8, 0x402c000000000000, 0x411e053000000000),
            ("wide[11]", 0x405978a86ae9bebe, 0x402c000000000000, 0x411e053000000000),
            ("wide[32]", 0x3ff935b351a10343, 0x40cfc70000000000, 0x40eb3c2000000000),
            ("wide[36]", 0x4664a5ae852f11d3, 0x4080000000000000, 0x4034000000000000),
            ("wide[40]", 0x409bfde9f2186c47, 0x40b2a70000000000, 0x406b400000000000),
            ("wide[52]", 0x40ba280a821e8aa4, 0x40969c0000000000, 0x4066c00000000000),
            ("wide[60]", 0x598589f5803b6cfb, 0x4165a41a40000000, 0x4014000000000000),
            ("one[0]",   0x40ae08e31d64f677, 0x3ff0000000000000, 0x4089180000000000),
            ("one[4]",   0x40a029350b53724a, 0x3ff0000000000000, 0x409e6c0000000000),
            ("one[20]",  0x40a1ee4beb803f02, 0x3ff0000000000000, 0x4098480000000000),
            ("one[24]",  0x40ac6955ca95e1c4, 0x3ff0000000000000, 0x408a680000000000),
        ];
        for &(label, x_bits, d1_bits, d2_bits) in f_controls {
            let got = f_dist_rt_kernel(
                f64::from_bits(x_bits),
                f64::from_bits(d1_bits),
                f64::from_bits(d2_bits),
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, 0, "F.DIST.RT dc-j9k.44.1 control {label} got {got:#018x}, expected 0");
        }

        // 1-ULP adjacent-double direct bpser FTZ boundaries (b <= 1 and b > 1).
        let bpser_rows: &[(&str, u64, f64, f64, u64)] = &[
            ("a401.5_d+0",      0x3fc61dc23827ac17, 401.5, 0.5, 0x0000000000000000),
            ("a401.5_d+1",      0x3fc61dc23827ac18, 401.5, 0.5, 0x001000000000022c),
            ("a973.5_d+0",      0x3fdf07ec6d6b49eb, 973.5, 0.5, 0x0000000000000000),
            ("a973.5_d+1",      0x3fdf07ec6d6b49ec, 973.5, 0.5, 0x001000000000024c),
            ("a777.0_d+0",      0x3fd9d6a43a0711a4, 777.0, 0.5, 0x0000000000000000),
            ("a777.0_d+1",      0x3fd9d6a43a0711a5, 777.0, 0.5, 0x001000000000024a),
            ("a112.5_b1.5_k-1", 0x3f5d857e34284f35, 112.5, 1.5, 0x0000000000000000),
            ("a112.5_b1.5_k0",  0x3f5d857e34284f36, 112.5, 1.5, 0x00100000000002cf),
            ("a104.5_b2.5_k-1", 0x3f517a8a5b4a674d, 104.5, 2.5, 0x0000000000000000),
            ("a104.5_b2.5_k0",  0x3f517a8a5b4a674e, 104.5, 2.5, 0x00100000000001ae),
        ];
        for &(label, x_bits, a, b, expected) in bpser_rows {
            let got = flush_subnormal(
                beta_dist_kernel(f64::from_bits(x_bits), a, b, true, 0.0, 1.0).unwrap(),
            )
            .to_bits();
            assert_eq!(
                got, expected,
                "BETADIST({x_bits:#018x}, {a}, {b}) [{label}] got {got:#018x}, expected {expected:#018x}"
            );
        }

        // In bup_160 (w = bup + bpser), normal-side bpser matches Excel bit-for-bit, and
        // subnormal bpser still contributes to the normal recurrence sum (not dropped to 0).
        let bup160_exact: &[(&str, u64, f64, f64, u64)] = &[
            ("C3_k-1_b2.5",     0x3fdd430dc14eae85, 900.5, 2.5, 0x0133857fecefaa09),
            ("C3_k+0_b2.5",     0x3fdd430dc14eae86, 900.5, 2.5, 0x0133857fecefb159),
            ("C3_k-1_b3.5",     0x3fdd430dc14eae85, 900.5, 3.5, 0x01adeda7149d8f9e),
            ("a401p5_d+1_b4.5", 0x3fc61dc23827ac18, 401.5, 4.5, 0x01fc3dfc5041c419),
            ("a973p5_d+1_b2.5", 0x3fdf07ec6d6b49ec, 973.5, 2.5, 0x01348c56c9fcc92c),
            ("a777p0_d+1_b2.5", 0x3fd9d6a43a0711a5, 777.0, 2.5, 0x01318b3ba29490c6),
        ];
        for &(label, x_bits, a, b, expected) in bup160_exact {
            let got = beta_dist_kernel(f64::from_bits(x_bits), a, b, true, 0.0, 1.0)
                .unwrap()
                .to_bits();
            assert_eq!(
                got, expected,
                "bup_160 BETADIST({x_bits:#018x}, {a}, {b}) [{label}] got {got:#018x}, expected {expected:#018x}"
            );
        }
        // When bpser's scaled term is subnormal inside bup_160, the subnormal series is retained
        // (flushing it would lose ~1.7e10 ULP); the answer is Excel's exactly.
        let sub_bup160 = beta_dist_kernel(
            f64::from_bits(0x3fdd3fd2ea0810a8),
            900.5,
            2.5,
            true,
            0.0,
            1.0,
        )
        .unwrap()
        .to_bits();
        assert!(
            sub_bup160.abs_diff(0x012a7e15d83900e8) == 0,
            "bup_160 subnormal bpser, Excel 0x012a7e15d83900e8, got {sub_bup160:#018x}"
        );
    }

    /// Excel 16.0.20527 (dc-i2wk3 / ww2 `dc-iuwct.66-current-{TDIST,T.DIST.RT,T.DIST.2T,BETA.DIST}.json`):
    /// `bratio_bgrat` evaluates `g` without `v1 - b` cancellation via `excel_rlog1(b/a)` and keeps
    /// `exp(g)`, `u = r * exp(g)`, `j = q / r`, and the asymptotic series in x87 80-bit extended
    /// precision (storing `u * summ` before adding `w`), matching Excel bit-for-bit across all
    /// 139 formerly 1–2 ULP rows.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_i2wk3_bgrat_ext80_and_rlog1_match_excel() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;

        let tdist_rows: &[(&str, u64, u64, f64, u64)] = &[
            ("45000:36:1", 0x4042000000000000, 0x40e5f90000000000, 1.0, 0x05ed2b43c9233587),
            ("45000:36:2", 0x4042000000000000, 0x40e5f90000000000, 2.0, 0x05fd2b43c9233587),
            ("181323-671.56-1", 0x40425bb8aebfbd1c, 0x4106225800000000, 1.0, 0x02f8a802a41e974d),
            ("181323-671.56-2", 0x40425bb8aebfbd1c, 0x4106225800000000, 2.0, 0x0308a802a41e974d),
            ("1048576:36:1", 0x4042000000000000, 0x4130000000000000, 1.0, 0x05229228674ae3fb),
            ("1048576:36:2", 0x4042000000000000, 0x4130000000000000, 2.0, 0x05329228674ae3fb),
            ("104660660-667-1", 0x4042431517114a4b, 0x4198f3fad0000000, 1.0, 0x036270cadad7f9fe),
            ("104660660-667-2", 0x4042431517114a4b, 0x4198f3fad0000000, 2.0, 0x037270cadad7f9fe),
            ("209321321-671.56-1", 0x404253074dd1d515, 0x41a8f3fad2000000, 1.0, 0x02f89c574c15191c),
            ("209321321-671.56-2", 0x404253074dd1d515, 0x41a8f3fad2000000, 2.0, 0x03089c574c15191c),
            ("1e10:36.5:1", 0x4042400000000000, 0x4202a05f20000000, 1.0, 0x0376223df28de89c),
            ("1e10:36.5:2", 0x4042400000000000, 0x4202a05f20000000, 2.0, 0x0386223df28de89c),
            // Narrowed nonzero boundaries (exact, formerly <= 2 ULP).
            ("df=45000 nz", 0x4042c4d2d5569580, 0x40e5f90000000000, 2.0, 0x0108955210adaf05),
            ("df=1048576 nz", 0x40428ba15d780000, 0x4130000000000000, 2.0, 0x019a8d0ed3608066),
            ("df=209321321 nz", 0x4042654a2f0588cf, 0x41a8f3fad2000000, 2.0, 0x0290a7835704f3c6),
            ("df=1e10 nz", 0x40424a3db8ac9dd4, 0x4202a05f20000000, 2.0, 0x0342fdd448f27ca9),
        ];
        for &(label, x_bits, df_bits, tails, excel) in tdist_rows {
            let got = tdist_kernel(f64::from_bits(x_bits), f64::from_bits(df_bits), tails)
                .unwrap()
                .to_bits();
            assert_eq!(
                got, excel,
                "TDIST({x_bits:#018x}, {df_bits:#018x}, {tails}) [{label}] got {got:#018x}, expected {excel:#018x}"
            );
        }

        let t_modern_rows: &[(&str, u64, u64, u64, u64)] = &[
            ("45000-667", 0x404265ee0ba875e2, 0x40e5f90000000000, 0x036293d5232b2e41, 0x037293d5232b2e41),
            ("181323-671.56", 0x40425bb8aebfbd1c, 0x4106225800000000, 0x02f8a802a41e974d, 0x0308a802a41e974d),
            ("104660660-667", 0x4042431517114a4b, 0x4198f3fad0000000, 0x036270cadad7f9fe, 0x037270cadad7f9fe),
            ("209321321-671.56", 0x404253074dd1d515, 0x41a8f3fad2000000, 0x02f89c574c15191c, 0x03089c574c15191c),
        ];
        for &(label, x_bits, df_bits, exp_rt, exp_2t) in t_modern_rows {
            let got_rt = t_dist_rt_kernel(f64::from_bits(x_bits), f64::from_bits(df_bits))
                .unwrap()
                .to_bits();
            assert_eq!(
                got_rt, exp_rt,
                "T.DIST.RT({x_bits:#018x}, {df_bits:#018x}) [{label}] got {got_rt:#018x}, expected {exp_rt:#018x}"
            );
            let got_2t = t_dist_2t_kernel(f64::from_bits(x_bits), f64::from_bits(df_bits))
                .unwrap()
                .to_bits();
            assert_eq!(
                got_2t, exp_2t,
                "T.DIST.2T({x_bits:#018x}, {df_bits:#018x}) [{label}] got {got_2t:#018x}, expected {exp_2t:#018x}"
            );
        }

        let beta_rows: &[(&str, u64, u64, u64, u64)] = &[
            ("45000-684.47", 0x3fef0a8b63ff648b, 0x40d5f90000000000, 0x3fe0000000000000, 0x01dfd9cb257f7b42),
            ("181323-684.47", 0x3fefc262aea1e5e2, 0x40f6225800000000, 0x3fe0000000000000, 0x01dfab6b0ed357d2),
            ("104660660-676", 0x3fefffe4e8c77a83, 0x4188f3fad0000000, 0x3fe0000000000000, 0x02a284c3cf693692),
            ("209321321-671.56", 0x3feffff28b2762fc, 0x4198f3fad2000000, 0x3fe0000000000000, 0x03089c574ed828e2),
        ];
        for &(label, x_bits, a_bits, b_bits, excel) in beta_rows {
            let got = beta_dist_kernel(
                f64::from_bits(x_bits),
                f64::from_bits(a_bits),
                f64::from_bits(b_bits),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                got, excel,
                "BETA.DIST({x_bits:#018x}, {a_bits:#018x}, {b_bits:#018x}, TRUE) [{label}] got {got:#018x}, expected {excel:#018x}"
            );
        }
    }

    /// Excel 16.0.20625 (dc-shqi1): direct subnormal probabilities flush p/2 to 0 in t_inv_2t_kernel
    /// (#DIV/0! at df=1, #NUM! at df>=2) instead of returning +inf.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_inv_2t_kernel_flushes_half_subnormal_probabilities() {
        for bits in [
            0x0000_0000_0000_0001_u64,
            0x000f_ffff_ffff_ffff,
            0x0010_0000_0000_0000,
            0x001f_ffff_ffff_fffe,
            0x8000_0000_0000_0001,
            0x800f_ffff_ffff_ffff,
        ] {
            let p = f64::from_bits(bits);
            assert_eq!(t_inv_2t_kernel(p, 1.0), Err(WorksheetErrorCode::Div0), "p={bits:#018x} df=1");
            assert_eq!(t_inv_2t_kernel(p, 2.0), Err(WorksheetErrorCode::Num), "p={bits:#018x} df=2");
        }
        assert_eq!(
            t_inv_2t_kernel(f64::from_bits(0x001f_ffff_ffff_ffff), 1.0).map(f64::to_bits),
            Ok(0x7fb4_5f30_6dc9_c883)
        );
    }

    /// Excel 16.0.20625 (dc-j9k.529 sibling check): CHISQ.INV with a huge df is #NUM!, not the
    /// GAMMA.INV #DIV/0! band, for p = 0.5 and p = 1.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_inv_huge_df_is_num() {
        for p in [0.5, 1.0] {
            for df in [1e307, 6e307, 1.2e308, 1.6e308] {
                assert_eq!(chisq_inv_kernel(p, df), Err(WorksheetErrorCode::Num), "{p} {df}");
            }
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_570_chisq_dist_gratio_series_matches_excel_stop_epsilon() {
        // Live Excel 16.0 b20625 (Touchstone ng6): gratio_series stops at
        // c / ans <= f64::EPSILON (2^-52), not 2^-53.
        assert_eq!(
            chisq_dist_kernel(
                f64::from_bits(0x404b_7eb8_51eb_851b),
                f64::from_bits(0x405a_c000_0000_0001),
                true,
            )
            .unwrap()
            .to_bits(),
            0x3ede_6ea1_c0cd_3ea7
        );
        assert_eq!(
            chisq_dist_kernel(
                f64::from_bits(0x404b_7fff_ffff_fffc),
                f64::from_bits(0x405a_c000_0000_0001),
                true,
            )
            .unwrap()
            .to_bits(),
            0x3ede_94e9_d2a7_6179
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_652_fdist_cluster_and_equal_ratio_orientation() {
        // All 11 archived witnesses from FDIST seed 1992977196130309481 (state 00003400):
        // 9 large-d2 bup rows (resolved by lb1 4b0af1900) and 2 equal-ratio FDIST(1, 1, 1)
        // rows where d1 * f == d2 takes the left-primary orientation (n > d2, not n >= d2).
        let cases: &[(u64, u64, u64, u64)] = &[
            (0x4000_0000_0000_0000, 0x4039_0000_0000_0000, 0x4202_a05f_2000_0000, 0x3f61_7559_7f10_3181),
            (0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0000, 0x3fdf_ffff_ffff_fffe),
            (0x4024_0000_0000_0000, 0x4024_0000_0000_0000, 0x4202_a05f_2000_0000, 0x3c8f_6a57_a2a2_fc44),
            (0x4000_0000_0000_0000, 0x4038_fd70_a3d7_0a3d, 0x4202_a05f_2000_0000, 0x3f64_ad7b_d780_c755),
            (0x4024_0000_0000_0000, 0x4023_ffff_fca5_01ad, 0x4202_a05f_2000_0000, 0x3cdd_5426_b055_f4d3),
            (0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0000, 0x3ff0_0000_1ad7_f29b, 0x3fdf_ffff_ffff_fffe),
            (0x4000_0000_0000_0000, 0x4038_ffbe_76c8_b439, 0x4202_a05f_2000_0000, 0x3f64_ad7b_d780_c755),
            (0x4000_0000_0000_0000, 0x4039_0000_0000_0000, 0x4202_a05f_1fff_fcee, 0x3f61_7559_7f10_31d6),
            (0x4000_0000_0000_0000, 0x4038_ffff_ffff_ffff, 0x4202_a05f_2000_0000, 0x3f64_ad7b_d780_c755),
            (0x4000_0418_9374_bc6a, 0x4039_0000_0000_0000, 0x4202_a05f_2000_0000, 0x3f61_3658_949b_99ad),
            (0x4024_0083_126e_978d, 0x4024_0000_0000_0000, 0x4202_a05f_2000_0000, 0x3c8f_455d_a5b4_c04f),
        ];
        for &(x, d1, d2, excel) in cases {
            let got = f_dist_rt_kernel(f64::from_bits(x), f64::from_bits(d1), f64::from_bits(d2))
                .unwrap()
                .to_bits();
            assert_eq!(
                got, excel,
                "FDIST({x:#018x}, {d1:#018x}, {d2:#018x}) got {got:#018x}, expected {excel:#018x}"
            );
        }
        assert_eq!(
            f_dist_kernel(1.0, 1.0, 1.0, true).unwrap().to_bits(),
            0x3fe0_0000_0000_0001
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_621_basym_x87_statement_stores_match_excel() {
        // Large-shape near-median incomplete-beta asymptotic arm (`bratio_basym`,
        // min(a0, b0) > 10_000 and lambda <= 0.03 * min_ab): archived witnesses from
        // FDIST seed 3021470577776706471 (dc-j9k.621, dc-j9k.622) and F.DIST.RT seed
        // 2199956880560526117.
        let cases: &[(u64, u64, u64, u64)] = &[
            (0x3ff0_28f5_c28f_5c29, 0x413d_0263_0000_0000, 0x4127_f726_0000_0000, 0x3e75_6731_5fd5_1072),
            (0x3ff0_0000_0000_0000, 0x413d_0263_0000_0000, 0x4127_f726_0000_0000, 0x3fe0_00db_bf9e_1893),
            (0x3ff0_0000_0000_0291, 0x413d_0263_0000_0000, 0x4127_f726_0000_0000, 0x3fe0_00db_bf99_e1cf),
            (0x3ff0_0000_0000_0000, 0x4202_a05f_2000_0000, 0x4202_a05f_2000_0000, 0x3fe0_0000_0000_0000),
            (0x3ff0_0000_0000_0000, 0x4202_a05f_1fff_fe9b, 0x4202_a05f_2000_0000, 0x3fdf_ffff_ffff_fffe),
        ];
        for &(x, d1, d2, excel) in cases {
            let got = f_dist_rt_kernel(f64::from_bits(x), f64::from_bits(d1), f64::from_bits(d2))
                .unwrap()
                .to_bits();
            assert_eq!(
                got, excel,
                "F.DIST.RT/FDIST({x:#018x}, {d1:#018x}, {d2:#018x}) got {got:#018x}, expected {excel:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_649_finv_cluster_resolved_rows_match_excel() {
        // Both 5..32ulp archived rows from FINV seed 4863917340318405495 (state 00003357),
        // resolved by backward bup summation (4b0af1900) inside beta_newton_lower.
        let cases: &[(u64, u64, u64, u64)] = &[
            (0x3fd3_f53e_8230_17ca, 0x4028_0000_0000_0000, 0x4059_90cc_cccc_cccd, 0x3ff2_c82c_729e_eaef),
            (0x3fd3_f51e_8230_17ca, 0x4028_0000_0000_0000, 0x4059_5000_0000_0000, 0x3ff2_c916_d16b_0d93),
        ];
        for &(p, d1, d2, excel) in cases {
            let got = f_inv_rt_kernel(f64::from_bits(p), f64::from_bits(d1), f64::from_bits(d2))
                .unwrap()
                .to_bits();
            assert_eq!(
                got, excel,
                "FINV({p:#018x}, {d1:#018x}, {d2:#018x}) got {got:#018x}, expected {excel:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_567_f_inv_rt_near_dbl_min_matches_excel() {
        // Excel 16.0.20625 (dc-j9k.567, dc-iqqk2): F.INV.RT(p, 1e10, 1e10) near DBL_MIN.
        let d = 0x4202_a05f_2000_0000_u64; // 1e10
        let cases: &[(u64, u64)] = &[
            (0x0010_0000_0000_0000, 0x3ff0_0312_eda2_3c40),
            (0x0010_0000_0000_0003, 0x3ff0_0312_eda2_3c40),
            (0x0010_0000_000f_4240, 0x3ff0_0312_eda2_3c40),
            (0x0010_0100_0000_0000, 0x3ff0_0312_ed99_4a5e),
        ];
        for &(p, excel) in cases {
            let got = f_inv_rt_kernel(f64::from_bits(p), f64::from_bits(d), f64::from_bits(d))
                .unwrap()
                .to_bits();
            assert_eq!(
                got, excel,
                "F.INV.RT({p:#018x}, 1e10, 1e10) got {got:#018x}, expected {excel:#018x}"
            );
        }
    }

    /// Excel 16.0.20625.20142 (dc-j9k.791, sweep cluster F.INV-3019229585627106712): F.INV at degrees of
    /// freedom of 1e6 and more. The beta root moves through the cdf's large-shape expansion, whose
    /// leading term is the stored `EXP(z0^2) * ERFC(z0)` (dc-7me49, d8e23dcc9: seven rows were 6 ulp
    /// off before it); the eighth row is dc-6wdee's. Fresh rows at d1, d2 in 1e5..5e6: 300 of 300.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_791_f_inv_large_degrees_match_excel() {
        let rows: &[(u64, u64, u64, u64)] = &[
            (0x3fb402bcbc837c88, 0x4144831000000000, 0x413378a200000000, 0x3fefee5ea9387ee4),
            (0x3fb402bcbc837c88, 0x414483100020c49c, 0x413378a200000000, 0x3fefee5ea9387ee4),
            (0x3fb402bcbc837c88, 0x4144831000000000, 0x413378a2028f5c29, 0x3fefee5ea9387ee4),
            (0x3fb402bcbc837c88, 0x4144831000000000, 0x413378a200000004, 0x3fefee5ea9387ee4),
            (0x3fb402bcbc837c88, 0x4144831000000001, 0x413378a200000000, 0x3fefee5ea9387ee4),
            (0x3fb402bcbc837c88, 0x4144831000000000, 0x413378a240000000, 0x3fefee5ea9387ee4),
            (0x3fb402bcbc837c88, 0x4144831000000000, 0x413378a200000026, 0x3fefee5ea9387ee4),
            (0x0010000000000003, 0x4000000000000000, 0x4059000000000000, 0x0000000000000000),
            (0x3fc89e0d35937d58, 0x4145beb180000000, 0x411e54bc00000000, 0x3feff08b4ad28ac4),
        ];
        for &(p, d1, d2, excel) in rows {
            let got = f_inv_kernel(f64::from_bits(p), f64::from_bits(d1), f64::from_bits(d2)).map(f64::to_bits);
            assert_eq!(got, Ok(excel), "p={p:#x} d1={d1:#x} d2={d2:#x}");
        }
    }


    /// Excel 16.0.20625.20142 through Touchstone (dc-6wdee, lanes fzn3 and fbl2, 2026-12-04). F.INV(p, 2,
    /// d2) with p next to DBL_MIN reads the beta root p / (d2 / 2) as the stored subnormal: the
    /// quantile is p less 36 to 655 ulp of the logarithm chain, and 0 once it stores below the normal
    /// range. A #NUM! of the beta quantile is the answer (F.INV(p, 1, 1e9); `None`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_6wdee_f_inv_reads_the_unflushed_beta_root() {
        let rows: &[(u64, u64, u64, Option<u64>)] = &[
            (0x0010000000000003, 0x4000000000000000, 0x4059000000000000, Some(0x0000000000000000)),
            (0x0010000000000003, 0x4000000000000000, 0x4024000000000000, Some(0x0000000000000000)),
            (0x0010000000000000, 0x4000000000000000, 0x4059000000000000, Some(0x0000000000000000)),
            (0x0010000000000000, 0x4000000000000000, 0x4024000000000000, Some(0x0000000000000000)),
            (0x0010000000000001, 0x4000000000000000, 0x4059000000000000, Some(0x0000000000000000)),
            (0x0010000000000001, 0x4000000000000000, 0x4024000000000000, Some(0x0000000000000000)),
            (0x0010000000000010, 0x4000000000000000, 0x4059000000000000, Some(0x0000000000000000)),
            (0x0010000000000010, 0x4000000000000000, 0x4024000000000000, Some(0x0000000000000000)),
            (0x0010000000100000, 0x4000000000000000, 0x4059000000000000, Some(0x00100000000fffdc)),
            (0x0010000000100000, 0x4000000000000000, 0x4024000000000000, Some(0x00100000000fffb0)),
            (0x0018000000000000, 0x4000000000000000, 0x4059000000000000, Some(0x0017ffffffffffae)),
            (0x0018000000000000, 0x4000000000000000, 0x4024000000000000, Some(0x0017ffffffffff6c)),
            (0x0020000000000000, 0x4000000000000000, 0x4059000000000000, Some(0x001ffffffffffdc9)),
            (0x0020000000000000, 0x4000000000000000, 0x4024000000000000, Some(0x001ffffffffffd71)),
            (0x0030000000000000, 0x4000000000000000, 0x4059000000000000, Some(0x002fffffffffffdb)),
            (0x0030000000000000, 0x4000000000000000, 0x4024000000000000, Some(0x002fffffffffff83)),
            (0x0100000000000000, 0x4000000000000000, 0x4059000000000000, Some(0x00fffffffffffeb4)),
            (0x0100000000000000, 0x4000000000000000, 0x4024000000000000, Some(0x00fffffffffffe5c)),
            (0x0014b4aa41d34973, 0x3ff0000000000000, 0x41cdcd6500000000, None),
            (0x0011e85b05188d31, 0x3ff0000000000000, 0x41cdcd6500000000, None),
            (0x0018869fd082764c, 0x3ff0000000000000, 0x41cdcd6500000000, None),
            (0x0023057964eb49c0, 0x3ff0000000000000, 0x41cdcd6500000000, None),
        ];
        let mut bad = Vec::new();
        for &(p, d1, d2, excel) in rows {
            let got = f_inv_kernel(f64::from_bits(p), f64::from_bits(d1), f64::from_bits(d2));
            let ok = match excel {
                Some(bits) => got.is_ok_and(|v| v.to_bits() == bits),
                None => got == Err(WorksheetErrorCode::Num),
            };
            if !ok {
                bad.push(format!("p={p:#x} d1={d1:#x} d2={d2:#x} excel={excel:x?} ours={:x?}", got.map(f64::to_bits)));
            }
        }
        assert!(bad.is_empty(), "{} of {} rows differ\n{}", bad.len(), rows.len(), bad.join("\n"));
    }


    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_f_inverse_beta_upper_log1p_matches_excel() {
        // Paired witness-bank controls (ax2/f-inverse-coordinates + ax2/f-inverse-images +
        // ax2/beta-log-F.INV*): when z > 0.625 (1 - z < 0.375), f_inverse_beta evaluates
        // ln(z) = ln(1 - (1 - z)) via excel_log1p_times(1.0, -(1 - z)), matching brcomp's
        // symmetric 0.375 endpoint log1p switch (177/186 -> 186/186 exact on paired rows).
        let rt_cases: &[(u64, u64, u64, u64)] = &[
            (0x3fcb_2fcc_864f_4070, 0x3ff0_0000_0000_0000, 0x4059_0000_0000_0000, 0x3ff9_3384_8f9f_15c4), // $[1157]
            (0x3fd8_7f4f_4744_b45e, 0x4040_0000_0000_0000, 0x4055_4000_0000_0000, 0x3ff1_3c4a_1b5a_0515), // $[1198]
            (0x3fdb_0603_43f1_83b4, 0x4059_0000_0000_0000, 0x407b_4000_0000_0000, 0x3ff0_6a20_01d9_fde5), // $[159]
            (0x3fe8_c652_43e8_be79, 0x4058_4000_0000_0000, 0x4047_8000_0000_0000, 0x3fea_b565_86d3_1807), // $[415]
            (0x3fbb_0e95_83f3_3ba5, 0x3ff0_0000_0000_0000, 0x401c_0000_0000_0000, 0x400b_95aa_901f_82b7), // FINV $[414]
        ];
        for &(p, d1, d2, excel) in rt_cases {
            let got = f_inv_rt_kernel(f64::from_bits(p), f64::from_bits(d1), f64::from_bits(d2))
                .unwrap()
                .to_bits();
            assert_eq!(
                got, excel,
                "F.INV.RT({p:#018x}, {d1:#018x}, {d2:#018x}) got {got:#018x}, expected {excel:#018x}"
            );
        }
        let lt_cases: &[(u64, u64, u64, u64)] = &[
            (0x3fd3_eec1_c4d4_87cd, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000, 0x3fe5_b23d_30e9_5c3f), // $[407]
            (0x3fe1_d338_6156_9362, 0x3ff0_0000_0000_0000, 0x4020_0000_0000_0000, 0x3fe4_d7bd_96cc_4515), // $[741]
            (0x3fe8_364e_d128_50b2, 0x4056_4000_0000_0000, 0x406c_e000_0000_0000, 0x3ff1_fdd0_e73a_7e27), // $[788]
        ];
        for &(p, d1, d2, excel) in lt_cases {
            let got = f_inv_kernel(f64::from_bits(p), f64::from_bits(d1), f64::from_bits(d2))
                .unwrap()
                .to_bits();
            assert_eq!(
                got, excel,
                "F.INV({p:#018x}, {d1:#018x}, {d2:#018x}) got {got:#018x}, expected {excel:#018x}"
            );
        }
    }

    /// T.INV.2T(p, 1) and T.INV(p, 1) in Excel (fx-fn-b0i-2, 2026-12-20): the stored tangent's x87
    /// reciprocal, with no case at the quarter. T.INV.2T(0.5, 1) and T.INV(0.75, 1) are exactly 1.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn one_degree_of_freedom_is_the_stored_tangents_x87_reciprocal() {
        let two_tailed: [(f64, u64); 8] = [
            (0.5, 0x3ff0000000000000),
            (0.5 + f64::EPSILON, 0x3feffffffffffffa),
            (0.5 - f64::EPSILON / 2.0, 0x3ff0000000000002),
            (0.25, 0x4003504f333f9de6),
            (0.05, 0x40296993aacc4d25),
            (0.37, 0x3ff85b90664097eb),
            (0.005, 0x405fd490c6d6345a),
            (1.7, 0xbfff66da45fee3ef),
        ];
        for (p, excel) in two_tailed {
            let got = t_inv_2t_kernel(p, 1.0).unwrap().to_bits();
            assert_eq!(got, excel, "T.INV.2T({p}, 1) got {got:#018x}, expected {excel:#018x}");
        }
        assert_eq!(t_inv_kernel(0.75, 1.0), Ok(1.0));
        assert_eq!(t_inv_kernel(0.25, 1.0), Ok(-1.0));
        assert_eq!(t_inv_kernel(0.9, 1.0).unwrap().to_bits(), 0x40089f188bdcd7b1);
    }
}
