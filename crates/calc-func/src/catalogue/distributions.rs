//! The probability distribution family fragment ported from OxFunc (functions/ at 6fca3518):
//! the normal and log-normal, chi-squared, F, t, beta, gamma, Weibull, exponential, binomial,
//! negative binomial, hypergeometric and Poisson distributions and their inverses, both the
//! current spellings and the legacy ones (NORMDIST, CHIDIST, TDIST and the like), GAMMA, GAMMALN,
//! GAUSS, PHI, the confidence intervals and the tests (CHISQ.TEST, F.TEST, T.TEST, Z.TEST). The
//! numeric kernels are OxFunc's ([`crate::ported`]); every argument is read by worksheet number
//! coercion, and a cumulative flag uses worksheet logical coercion.
//!
//! The error function is in this family too (ERF, ERF.PRECISE, ERFC, ERFC.PRECISE), since its
//! kernels are the distributions' own.

use super::aggregate::{Held, Origin, each_value, number_of};
use super::kit::{
    fail, flag, given, held_cells, none_past_range, num, num_as_stored, numbers, out, out_with_subnormal,
    paired_cell_error, reject_logical, arrays_first,
};
use crate::call::EvalServices;
use crate::kernel::{Site, Step};
use crate::ported::{self as k};
use crate::ported::{
    beta_gamma_stats_family as bg, chi_f_t_family as cft, confidence_test_family as ct,
    discrete_dist as dd, normal_log_family as nl, special_dist_family as sd,
    statistical_tests_family as st,
};
use crate::ported::real_policy::beyond_every_number;
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};

use calc_catalogue::ported::distributions::{CODE, ENTRIES as DECLARATIONS};

/// Argument `index` as the error function reads it: a number past the largest double is handed on
/// as the value past every finite one ([`beyond_every_number`]).
fn handed_on(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    Ok(beyond_every_number(super::kit::num_as_stored(site, a, index)?))
}

/// The first `count` arguments as [`num_as_stored`] reads them.
fn nums_as_stored<const N: usize>(site: &Site<'_>, a: &[CalcValue]) -> Step<[f64; N]> {
    let mut found = [0.0; N];
    for (index, slot) in found.iter_mut().enumerate() {
        *slot = num_as_stored(site, a, index)?;
    }
    Ok(found)
}

/// The first `count` arguments as numbers.
fn nums<const N: usize>(site: &Site<'_>, a: &[CalcValue]) -> Step<[f64; N]> {
    let mut found = [0.0; N];
    for (index, slot) in found.iter_mut().enumerate() {
        *slot = num(site, a, index)?;
    }
    Ok(found)
}

/// BETA.INV and BETAINV read every argument before judging a number past the double range
/// ([`none_past_range`]), as BETA.DIST does: with C1 = E1 = ROUND(8E+307*2,-308) and E5 = NA(),
/// `=BETA.INV(C1,2,3,"bad")` is #VALUE! and `=BETA.INV(E1,2,3,0,E5)` #N/A (cfr2 flag-261,
/// flag-250). Such a number in any argument, the bounds included, is then #NUM!. BETA.DIST hands
/// a bound like that to its kernel as NaN, and only its division by the width makes an upper one
/// #DIV/0!.
/// The inverse has no such division: a NaN bound passes [`bg::beta_inv_kernel`]'s interval
/// tests, scales the root to NaN and is published as #NUM!, and every error before that (p, the
/// shapes, the search) is #NUM! too. So judging the bounds here with the rest gives the answer
/// the BETA.DIST reading would give, for every call.
fn beta_inverse(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let [p, alpha, beta] = nums_as_stored::<3>(site, a)?;
    let lower = if given(a, 3) { num_as_stored(site, a, 3)? } else { 0.0 };
    let upper = if given(a, 4) { num_as_stored(site, a, 4)? } else { 1.0 };
    none_past_range(&[p, alpha, beta, lower, upper])?;
    out_with_subnormal(site, bg::beta_inv_kernel(p, alpha, beta, lower, upper))
}

/// Argument `index`'s numbers by the aggregate rule.
fn sample(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<Vec<f64>> {
    numbers(site, a, index, index + 1, sv, Held::Numbers)
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    // The normal and log-normal distributions.
    1 norm_dist |s, a, sv| {
        let [x, m, sd_] = nums::<3>(s, a)?;
        out(s, nl::norm_dist_kernel(x, m, sd_, flag(s, a, 3)?))
    }
    2 normdist |s, a, sv| {
        let [x, m, sd_] = nums::<3>(s, a)?;
        out(s, nl::norm_dist_kernel(x, m, sd_, flag(s, a, 3)?))
    }
    3 norm_inv |s, a, sv| {
        let [p, m, sd_] = nums::<3>(s, a)?;
        out_with_subnormal(s, nl::norm_inv_kernel(p, m, sd_))
    }
    4 norminv |s, a, sv| {
        let [p, m, sd_] = nums::<3>(s, a)?;
        out_with_subnormal(s, nl::norm_inv_kernel(p, m, sd_))
    }
    5 norm_s_dist |s, a, sv| {
        let z = num(s, a, 0)?;
        out(s, nl::norm_s_dist_kernel(z, flag(s, a, 1)?))
    }
    6 normsdist |s, a, sv| {
        out(s, nl::norm_s_dist_kernel(num(s, a, 0)?, true))
    }
    7 norm_s_inv |s, a, sv| {
        out(s, nl::norm_s_inv_worksheet(num(s, a, 0)?))
    }
    8 normsinv |s, a, sv| {
        out(s, nl::norm_s_inv_worksheet(num(s, a, 0)?))
    }
    // LOGNORM.DIST, LOGNORMDIST, WEIBULL.DIST and WEIBULL read every argument before judging a
    // number past the double range ([`none_past_range`]).
    9 lognorm_dist |s, a, sv| {
        let [x, m, sd_] = nums_as_stored::<3>(s, a)?;
        let cumulative = flag(s, a, 3)?;
        none_past_range(&[x, m, sd_])?;
        out(s, nl::lognorm_dist_kernel(x, m, sd_, cumulative))
    }
    10 lognormdist |s, a, sv| {
        let [x, m, sd_] = nums_as_stored::<3>(s, a)?;
        none_past_range(&[x, m, sd_])?;
        out(s, nl::lognorm_dist_kernel(x, m, sd_, true))
    }
    11 lognorm_inv |s, a, sv| {
        let [p, m, sd_] = nums::<3>(s, a)?;
        out_with_subnormal(s, nl::lognorm_inv_kernel(p, m, sd_))
    }
    12 loginv |s, a, sv| {
        let [p, m, sd_] = nums::<3>(s, a)?;
        out_with_subnormal(s, nl::lognorm_inv_kernel(p, m, sd_))
    }
    13 confidence |s, a, sv| {
        let [alpha, sd_, n] = nums::<3>(s, a)?;
        out(s, nl::confidence_norm_kernel(alpha, sd_, n))
    }
    14 confidence_norm |s, a, sv| {
        let [alpha, sd_, n] = nums::<3>(s, a)?;
        out(s, nl::confidence_norm_kernel(alpha, sd_, n))
    }
    // CONFIDENCE.T reads every argument before judging a number past the double range
    // ([`none_past_range`]), as T.DIST, T.DIST.2T, TDIST, T.INV.2T and TINV do: with
    // A1 = ROUND(8E+307*2,-308), `=CONFIDENCE.T(A1,1,1/0)` is #DIV/0! (fx-fn-9ir-4).
    15 confidence_t |s, a, sv| {
        let [alpha, sd_, n] = nums_as_stored::<3>(s, a)?;
        none_past_range(&[alpha, sd_, n])?;
        out(s, ct::confidence_t_kernel(alpha, sd_, n))
    }
    16 gauss |s, a, sv| { out(s, k::gauss_fn::gauss_kernel(num(s, a, 0)?)) }
    17 phi |s, a, sv| { out(s, k::phi_fn::phi_kernel(num(s, a, 0)?)) }
    // Chi-squared.
    // CHISQ.DIST reads every argument before judging a number past the double range
    // ([`none_past_range`]), as CHISQ.INV, GAMMA.DIST, LOGNORM.DIST, T.DIST and WEIBULL.DIST do:
    // with A1 = ROUND(8E+307*2,-308), `=CHISQ.DIST(A1,2,"bad")` is #VALUE! (cfr2 flag-447).
    20 chisq_dist |s, a, sv| {
        let [x, df] = nums_as_stored::<2>(s, a)?;
        let cumulative = flag(s, a, 2)?;
        none_past_range(&[x, df])?;
        out(s, cft::chisq_dist_kernel(x, df, cumulative))
    }
    21 chisq_dist_rt |s, a, sv| {
        let [x, df] = nums::<2>(s, a)?;
        out_with_subnormal(s, cft::chisq_dist_rt_kernel(x, df))
    }
    22 chidist |s, a, sv| {
        let [x, df] = nums::<2>(s, a)?;
        out_with_subnormal(s, cft::chisq_dist_rt_kernel(x, df))
    }
    // CHISQ.INV reads every argument before judging a number past the double range
    // ([`none_past_range`]), as BETA.INV, F.INV, T.INV.2T and TINV do: with A1 =
    // ROUND(8E+307*2,-308), `=CHISQ.INV(A1,"bad")` is #VALUE! (cfr2 flag-447).
    23 chisq_inv |s, a, sv| {
        let [p, df] = nums_as_stored::<2>(s, a)?;
        none_past_range(&[p, df])?;
        out(s, cft::chisq_inv_kernel(p, df))
    }
    24 chisq_inv_rt |s, a, sv| {
        let [p, df] = nums::<2>(s, a)?;
        out(s, cft::chisq_inv_rt_kernel(p, df))
    }
    25 chiinv |s, a, sv| {
        let [p, df] = nums::<2>(s, a)?;
        out(s, cft::chisq_inv_rt_kernel(p, df))
    }
    // F.
    // F.DIST, F.DIST.RT and FDIST read every argument before the kernel judges a number past the
    // double range, which it reads as the NaN it is ([`cft::f_dist_kernel`]): an error or text in a
    // later argument decides first (Excel 16.0.20625, cfr2 flag-284, A1 = ROUND(8E+307*2,-308),
    // B1 = 1/0: `=F.DIST(1,A1,4,"bad")` #VALUE!, `=F.DIST(1,2,A1,B1)` and `=F.DIST.RT(A1,B1,4)`
    // #DIV/0!, `=FDIST(1,A1,"bad")` #VALUE!). The kernel decides which subnormal results it
    // publishes (a tail's unit-shape power, at d2 = 2 on the left and d1 = 2 on the right, dc-7me49)
    // and flushes the rest.
    30 f_dist |s, a, sv| {
        let [x, d1, d2] = nums_as_stored::<3>(s, a)?;
        let cumulative = flag(s, a, 3)?;
        out_with_subnormal(s, cft::f_dist_kernel(x, d1, d2, cumulative))
    }
    31 f_dist_rt |s, a, sv| {
        let [x, d1, d2] = nums_as_stored::<3>(s, a)?;
        out_with_subnormal(s, cft::f_dist_rt_kernel(x, d1, d2))
    }
    32 fdist |s, a, sv| {
        let [x, d1, d2] = nums_as_stored::<3>(s, a)?;
        out_with_subnormal(s, cft::f_dist_rt_kernel(x, d1, d2))
    }
    // F.INV, F.INV.RT and FINV read every argument before judging a number past the double range
    // ([`none_past_range`]), as BETA.INV, T.INV.2T and TINV do: with A1 = ROUND(8E+307*2,-308),
    // `=F.INV(A1,2,"bad")` is #VALUE! and `=F.INV.RT(A1,2,1/0)` is #DIV/0! (cfr2 flag-447).
    33 f_inv |s, a, sv| {
        let [p, d1, d2] = nums_as_stored::<3>(s, a)?;
        none_past_range(&[p, d1, d2])?;
        out(s, cft::f_inv_kernel(p, d1, d2))
    }
    34 f_inv_rt |s, a, sv| {
        let [p, d1, d2] = nums_as_stored::<3>(s, a)?;
        none_past_range(&[p, d1, d2])?;
        out(s, cft::f_inv_rt_kernel(p, d1, d2))
    }
    35 finv |s, a, sv| {
        let [p, d1, d2] = nums_as_stored::<3>(s, a)?;
        none_past_range(&[p, d1, d2])?;
        out(s, cft::f_inv_rt_kernel(p, d1, d2))
    }
    // t.
    // T.DIST reads every argument before judging a number past the double range
    // ([`none_past_range`]), as LOGNORM.DIST, GAMMA.DIST, WEIBULL.DIST and POISSON.DIST do:
    // with A1 = ROUND(8E+307*2,-308), `=T.DIST(A1,2,"bad")` is #VALUE! (fx-fn-9ir-4).
    40 t_dist |s, a, sv| {
        let [x, df] = nums_as_stored::<2>(s, a)?;
        let cumulative = flag(s, a, 2)?;
        none_past_range(&[x, df])?;
        let result = cft::t_dist_kernel(x, df, cumulative);
        // The density at 2 degrees of freedom is a stored power, published when subnormal (dc-7me49).
        if !cumulative && df.trunc() == 2.0 { out_with_subnormal(s, result) } else { out(s, result) }
    }
    // T.DIST.RT reads both arguments before judging a number past the double range
    // ([`none_past_range`]), as T.DIST, T.DIST.2T, TDIST, T.INV.2T and TINV do: with
    // A1 = ROUND(8E+307*2,-308), `=T.DIST.RT(A1,"bad")` is #VALUE! (fx-fn-9ir-4).
    41 t_dist_rt |s, a, sv| {
        let [x, df] = nums_as_stored::<2>(s, a)?;
        none_past_range(&[x, df])?;
        out(s, cft::t_dist_rt_kernel(x, df))
    }
    // T.DIST.2T reads both arguments before judging a number past the double range
    // ([`none_past_range`]), as T.DIST, T.INV.2T and TINV do: with A1 = ROUND(8E+307*2,-308),
    // `=T.DIST.2T(A1,1/0)` is #DIV/0! (fx-fn-9ir-4).
    42 t_dist_2t |s, a, sv| {
        let [x, df] = nums_as_stored::<2>(s, a)?;
        none_past_range(&[x, df])?;
        out(s, cft::t_dist_2t_kernel(x, df))
    }
    // TDIST reads every argument before judging a number past the double range
    // ([`none_past_range`]), as T.DIST, T.DIST.2T, T.INV.2T and TINV do: with
    // A1 = ROUND(8E+307*2,-308), `=TDIST(A1,2,"bad")` is #VALUE! (fx-fn-9ir-4).
    43 tdist |s, a, sv| {
        let [x, df, tails] = nums_as_stored::<3>(s, a)?;
        none_past_range(&[x, df, tails])?;
        out(s, cft::tdist_kernel(x, df, tails))
    }
    // T.INV reads both arguments before judging a number past the double range
    // ([`none_past_range`]), as T.INV.2T, TINV, BETA.INV, CHISQ.INV and F.INV do: with
    // A1 = ROUND(8E+307*2,-308), `=T.INV(A1,"bad")` is #VALUE! and `=T.INV(A1,1/0)` is #DIV/0!
    // (cfr2 flag-447, flag-448).
    44 t_inv |s, a, sv| {
        let [p, df] = nums_as_stored::<2>(s, a)?;
        none_past_range(&[p, df])?;
        out(s, cft::t_inv_kernel(p, df))
    }
    // T.INV.2T and TINV read both arguments before judging a number past the double range
    // ([`none_past_range`]), as BETA.DIST does: with A7 = ROUND(8E+307*2,-308), C2 =
    // ROUND(-8E+307*2,-308) and A4 = 1/0, `=T.INV.2T(A7,"bad")` and `=TINV(A7,"bad")` are #VALUE!,
    // `=T.INV.2T(A7,A4)` and `=TINV(C2,A4)` #DIV/0! (cfr2 flag-257, flag-259, flag-266..268).
    45 t_inv_2t |s, a, sv| {
        let [p, df] = nums_as_stored::<2>(s, a)?;
        none_past_range(&[p, df])?;
        out(s, cft::t_inv_2t_kernel(p, df))
    }
    46 tinv |s, a, sv| {
        let [p, df] = nums_as_stored::<2>(s, a)?;
        none_past_range(&[p, df])?;
        out(s, cft::t_inv_2t_kernel(p, df))
    }
    // Beta and gamma.
    // BETA.DIST and BETADIST read every argument before judging a number past the double range
    // ([`none_past_range`]): with C1 = ROUND(8E+307*2,-308), `=BETA.DIST(C1,2,3,"bad")` is
    // #VALUE! and `=BETA.DIST(C1,2,3,TRUE,#N/A)` #N/A (cfr2 rel-B06-10). Such a number in a shape
    // is #NUM!; in x or a bound it goes to [`bg::beta_dist_worksheet`] as the NaN it is stored as,
    // ordered by `value_order` (IEEE 754 total order, preserving sign and bit order):
    // `=BETADIST(C1,2,3,0,C1)` is 1.0 (flag-217), `=BETADIST(C2,2,3)` and `=BETADIST(0.5,2,3,C2,1)`
    // are #NUM!, and `=BETADIST(0.5,2,3,0,C1)` and `=BETADIST(5,2,3,0,C2)` are #DIV/0!
    // (fx-fn-c0k-3, fx-fn-c0k-4, fx-fn-q21-3; Excel's unary `-` preserves an overflow encoding's
    // sign bit, so `C2 = =-C1` is also positive).
    50 beta_dist |s, a, sv| {
        let [x, alpha, beta] = nums_as_stored::<3>(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let lower = if given(a, 4) { num_as_stored(s, a, 4)? } else { 0.0 };
        let upper = if given(a, 5) { num_as_stored(s, a, 5)? } else { 1.0 };
        none_past_range(&[alpha, beta])?;
        let result = bg::beta_dist_worksheet(x, alpha, beta, cumulative, lower, upper);
        // Excel preserves subnormal `exp(alpha * ln(z))` on the `beta = 1` cumulative arm
        // (`ww2 dc-iuwct.63-current-BETA.DIST.json` and ig5 Touchstone probes).
        if cumulative && beta == 1.0 {
            out_with_subnormal(s, result)
        } else {
            out(s, result.map(bg::flush_subnormal))
        }
    }
    51 betadist |s, a, sv| {
        let [x, alpha, beta] = nums_as_stored::<3>(s, a)?;
        let lower = if given(a, 3) { num_as_stored(s, a, 3)? } else { 0.0 };
        let upper = if given(a, 4) { num_as_stored(s, a, 4)? } else { 1.0 };
        none_past_range(&[alpha, beta])?;
        let result = bg::beta_dist_worksheet(x, alpha, beta, true, lower, upper);
        if beta == 1.0 {
            out_with_subnormal(s, result)
        } else {
            out(s, result.map(bg::flush_subnormal))
        }
    }
    52 beta_inv |s, a, sv| {
        beta_inverse(s, a)
    }
    53 betainv |s, a, sv| {
        beta_inverse(s, a)
    }
    // GAMMA.DIST and GAMMADIST read every argument before judging a number past the double range,
    // as LOGNORM.DIST and WEIBULL do ([`none_past_range`]).
    54 gamma_dist |s, a, sv| {
        let [x, alpha, beta] = nums_as_stored::<3>(s, a)?;
        let cumulative = flag(s, a, 3)?;
        none_past_range(&[x, alpha, beta])?;
        out(s, bg::gamma_dist_kernel(x, alpha, beta, cumulative))
    }
    55 gammadist |s, a, sv| {
        let [x, alpha, beta] = nums_as_stored::<3>(s, a)?;
        let cumulative = flag(s, a, 3)?;
        none_past_range(&[x, alpha, beta])?;
        out(s, bg::gamma_dist_kernel(x, alpha, beta, cumulative))
    }
    56 gamma_inv |s, a, sv| {
        let [p, alpha, beta] = nums::<3>(s, a)?;
        out(s, bg::gamma_inv_kernel(p, alpha, beta))
    }
    57 gammainv |s, a, sv| {
        let [p, alpha, beta] = nums::<3>(s, a)?;
        out(s, bg::gamma_inv_kernel(p, alpha, beta))
    }
    58 gamma |s, a, sv| { out(s, sd::gamma_kernel(num(s, a, 0)?)) }
    59 gammaln |s, a, sv| { out(s, sd::gammaln_kernel(num(s, a, 0)?)) }
    60 gammaln_precise |s, a, sv| {
        out(s, sd::gammaln_precise_kernel(num(s, a, 0)?))
    }
    61 weibull_dist |s, a, sv| {
        let [x, alpha, beta] = nums_as_stored::<3>(s, a)?;
        let cumulative = flag(s, a, 3)?;
        none_past_range(&[x, alpha, beta])?;
        let result = sd::weibull_dist_kernel(x, alpha, beta, cumulative);
        // The cumulative's subnormal results are Excel's own, negative ones included (dc-7me49).
        if cumulative { out_with_subnormal(s, result) } else { out(s, result) }
    }
    62 weibull |s, a, sv| {
        let [x, alpha, beta] = nums_as_stored::<3>(s, a)?;
        let cumulative = flag(s, a, 3)?;
        none_past_range(&[x, alpha, beta])?;
        let result = sd::weibull_kernel(x, alpha, beta, cumulative);
        if cumulative { out_with_subnormal(s, result) } else { out(s, result) }
    }
    63 expon_dist |s, a, sv| {
        let [x, lambda] = nums::<2>(s, a)?;
        out(s, dd::expon_dist_kernel(x, lambda, flag(s, a, 2)?))
    }
    64 expondist |s, a, sv| {
        let [x, lambda] = nums::<2>(s, a)?;
        out(s, dd::expon_dist_kernel(x, lambda, flag(s, a, 2)?))
    }
    // The discrete distributions.
    70 binom_dist |s, a, sv| {
        let [n, t, p] = nums::<3>(s, a)?;
        out_with_subnormal(s, dd::binom_dist_kernel(n, t, p, flag(s, a, 3)?))
    }
    71 binomdist |s, a, sv| {
        let [n, t, p] = nums::<3>(s, a)?;
        out_with_subnormal(s, dd::binom_dist_kernel(n, t, p, flag(s, a, 3)?))
    }
    72 binom_dist_range |s, a, sv| {
        let [t, p, n] = nums::<3>(s, a)?;
        let n2 = if given(a, 3) { Some(num(s, a, 3)?) } else { None };
        out_with_subnormal(s, dd::binom_dist_range_kernel(t, p, n, n2))
    }
    73 binom_inv |s, a, sv| {
        let [t, p, alpha] = nums::<3>(s, a)?;
        out(s, dd::binom_inv_kernel(t, p, alpha))
    }
    74 critbinom |s, a, sv| {
        let [t, p, alpha] = nums::<3>(s, a)?;
        out(s, dd::binom_inv_kernel(t, p, alpha))
    }
    // POISSON.DIST and POISSON read every argument before judging a number past the double range,
    // as GAMMA.DIST, LOGNORM.DIST and WEIBULL do ([`none_past_range`]): with B2 =
    // ROUND(8E+307*2,-308), A2 = "text", A4 = 1/0 and A5 = NA(), `=POISSON(B2,1,A4)` is #DIV/0!,
    // `=POISSON(1,B2,A2)` is #VALUE! and `=POISSON.DIST(B2,1,A5)` is #N/A (cfr2 flag-237..239).
    75 poisson_dist |s, a, sv| {
        let [x, m] = nums_as_stored::<2>(s, a)?;
        let cumulative = flag(s, a, 2)?;
        none_past_range(&[x, m])?;
        out_with_subnormal(s, dd::poisson_dist_kernel(x, m, cumulative))
    }
    76 poisson |s, a, sv| {
        let [x, m] = nums_as_stored::<2>(s, a)?;
        let cumulative = flag(s, a, 2)?;
        none_past_range(&[x, m])?;
        out_with_subnormal(s, dd::poisson_dist_kernel(x, m, cumulative))
    }
    // HYPGEOM.DIST and HYPGEOMDIST read every argument before judging a number past the double
    // range ([`none_past_range`]), as CHISQ.DIST, GAMMA.DIST, LOGNORM.DIST, POISSON.DIST, T.DIST
    // and WEIBULL.DIST do: with A1 = ROUND(8E+307*2,-308), `=HYPGEOM.DIST(A1,4,5,10,"bad")` is
    // #VALUE! and `=HYPGEOMDIST(A1,4,5,1/0)` is #DIV/0! (cfr2 flag-448).
    77 hypgeom_dist |s, a, sv| {
        let [ss, ns, ps, np] = nums_as_stored::<4>(s, a)?;
        let cumulative = flag(s, a, 4)?;
        none_past_range(&[ss, ns, ps, np])?;
        out(s, dd::hypergeom_dist_kernel(ss, ns, ps, np, cumulative))
    }
    78 hypgeomdist |s, a, sv| {
        let [ss, ns, ps, np] = nums_as_stored::<4>(s, a)?;
        none_past_range(&[ss, ns, ps, np])?;
        out(s, dd::hypergeom_dist_kernel(ss, ns, ps, np, false))
    }
    79 negbinom_dist |s, a, sv| {
        let [f, n, p] = nums::<3>(s, a)?;
        out_with_subnormal(s, dd::negbinom_dist_kernel(f, n, p, flag(s, a, 3)?))
    }
    80 negbinomdist |s, a, sv| {
        let [f, n, p] = nums::<3>(s, a)?;
        out_with_subnormal(s, dd::negbinom_dist_kernel(f, n, p, false))
    }
    // The error function.
    // The error function hands Excel's number past the largest double on, as the value past every
    // finite number ([`beyond_every_number`]): ERF(E1) is 1, ERF(E1,1) ERF(1) - 1, ERFC(E2) 2.
    90 erf |s, a, sv| {
        reject_logical(&a[0])?;
        let lower = handed_on(s, a, 0)?;
        // An upper limit written but left out is #N/A (Excel 16.0.20625, sweep280: `=ERF(1,)`).
        if a.get(1).is_some_and(CalcValue::is_missing) {
            return fail(WorksheetErrorCode::NA);
        }
        let upper = if a.len() > 1 {
            reject_logical(&a[1])?;
            Some(handed_on(s, a, 1)?)
        } else {
            None
        };
        // The difference between nearby endpoints can be subnormal (dc-jkw0c).
        out_with_subnormal(s, sd::erf_kernel(lower, upper))
    }
    91 erf_precise |s, a, sv| {
        reject_logical(&a[0])?;
        out(s, sd::erf_precise_kernel(handed_on(s, a, 0)?))
    }
    92 erfc |s, a, sv| {
        reject_logical(&a[0])?;
        out(s, sd::erfc_kernel(handed_on(s, a, 0)?))
    }
    93 erfc_precise |s, a, sv| {
        reject_logical(&a[0])?;
        out(s, sd::erfc_precise_kernel(handed_on(s, a, 0)?))
    }
    // The tests.
    100 chisq_test |s, a, sv| {
        chisq_test_of(s, a, sv)
    }
    101 chitest |s, a, sv| {
        chisq_test_of(s, a, sv)
    }
    102 f_test |s, a, sv| { f_test_of(s, a, sv) }
    103 ftest |s, a, sv| { f_test_of(s, a, sv) }
    104 t_test |s, a, sv| {
        t_test_of(s, a, sv)
    }
    105 ttest |s, a, sv| {
        t_test_of(s, a, sv)
    }
    106 z_test |s, a, sv| { z_test_of(s, a, sv) }
    107 ztest |s, a, sv| { z_test_of(s, a, sv) }
}

/// The numbers a T.TEST or F.TEST sample holds. The sample is read as an array even when it is
/// given directly: only numbers count, so text or a logical given directly is passed over rather
/// than coerced (Excel 16.0.20625, sweep280 grid: `T.TEST("abc",{2;3;5;6},2,2)`,
/// `T.TEST("",{2;3;5;6},2,2)`, `F.TEST("abc",{2,3,4})` and `F.TEST({1,2,3},"")` are #DIV/0!, a
/// sample of no numbers, where Z.TEST's coercing read gives #VALUE!). A reference an array of
/// references holds there is #NUM! (sweep280 stats r3 fu3: `=T.TEST({1;2;4},OFFSET(A1,{0;1;2},0),2,2)`
/// and `=TTEST({1;2;4},OFFSET(A1,{0;1;2},0),2,3)` are #NUM!, 3, 5, 8 in A1:A3).
fn array_sample(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<Vec<f64>> {
    let mut found = Vec::new();
    each_value(site, &a[index..=index], sv, &mut |_, origin, value| {
        let origin = if origin == Origin::Direct { Origin::Element } else { origin };
        // So is an array an array holds (a GROUPBY result's cell; sweep280 stats overflow:
        // `=F.TEST(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0),{1;2;4})` and
        // `=T.TEST({1;2;4},GROUPBY(..),2,3)` are #NUM!).
        if matches!(value.core_ref(), CoreRef::Reference(_) | CoreRef::Array(_)) {
            return fail(WorksheetErrorCode::Num);
        }
        if let Some(n) = number_of(site, Held::Numbers, index, origin, value)? {
            found.push(n);
        }
        Ok(())
    })?;
    Ok(found)
}

/// Independent samples propagate errors from the entire first range before
/// the second. Singleton and option checks precede this step (dc-17g7o).
fn independent_samples(
    site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>,
) -> Step<(Vec<f64>, Vec<f64>)> {
    let x = array_sample(site, a, 0, sv).map_err(paired_cell_error)?;
    let y = array_sample(site, a, 1, sv).map_err(paired_cell_error)?;
    Ok((x, y))
}

fn f_test_of(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    arrays_first(site, a, &[0, 1], sv)?;
    let (x, y) = independent_samples(site, a, sv)?;
    out(site, st::f_test_kernel(&x, &y))
}

fn chisq_test_of(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub};

    // Single-cell blanks and errors are checked in argument order before
    // comparing sample shapes or examining errors in multi-cell ranges.
    arrays_first(site, a, &[0, 1], sv)?;
    // Each range is read through the cells the sheet holds, each with its place in its rectangle,
    // so a range of whole columns costs what it holds; a place not held is a blank cell, which
    // pairs with nothing and holds no error.
    let actual = held_cells(site, a, 0, sv)?;
    let expected = held_cells(site, a, 1, sv)?;
    // Excel 20527 pairs the cells in row-major order when the counts agree, whatever the shapes,
    // and takes the degrees of freedom from the actual range.
    if actual.count != expected.count {
        return fail(WorksheetErrorCode::NA);
    }
    let df = if actual.rows > 1 && actual.cols > 1 {
        (actual.rows - 1) * (actual.cols - 1)
    } else if actual.rows == 1 {
        actual.cols - 1
    } else {
        actual.rows - 1
    };
    if df == 0 {
        return fail(WorksheetErrorCode::NA);
    }
    // Errors first (the actual range before the expected one), then pairs of numbers only; a zero
    // expected value is #DIV/0!, a negative one only enters the statistic.
    // Both samples must contain numbers. When none line up the statistic
    // stays zero and the right-tail probability is one (dc-kjhp9).
    let mut held_numbers = [Vec::new(), Vec::new()];
    for (sample, found) in [&actual.cells, &expected.cells].into_iter().zip(&mut held_numbers) {
        for (at, cell) in sample {
            match cell.core_ref() {
                CoreRef::Error(code) => return fail(code).map_err(paired_cell_error),
                // A reference or an array that a cell of the sample holds is #NUM! at its place in
                // this scan, as in T.TEST's and F.TEST's samples (Excel 16.0.20625, sweep280 T05:
                // `=CHITEST(VSTACK(OFFSET(K1,{0;1},0),2),{1;2;2})`; dist r12 CHIARR, a GROUPBY cell
                // holding {10;20}: #NUM! before a later #N/A, a zero expected value or text, and
                // `=CHITEST(VSTACK({#N/A,1},GROUPBY(..)),..)` is #N/A).
                CoreRef::Reference(_) | CoreRef::Array(_) => return fail(WorksheetErrorCode::Num),
                CoreRef::Number(n) => found.push((*at, n, cell)),
                _ => {}
            }
        }
    }
    let [actual, expected] = held_numbers;
    if actual.is_empty() || expected.is_empty() {
        return fail(WorksheetErrorCode::Div0);
    }
    // The places where both hold a number, in order.
    let mut expected_numbers = expected.iter().peekable();
    let mut statistic = 0.0;
    for &(at, x, _) in &actual {
        while expected_numbers.next_if(|(place, _, _)| *place < at).is_some() {}
        let Some(&(_, e, expected)) = expected_numbers.next_if(|(place, _, _)| *place == at) else { continue };
        // An expected value Excel's zero test passes is #DIV/0! at its pair: one that reads FALSE as
        // a logical (crate::coerce::logical), so 0, a positive one below 2^-1026 and a number past
        // the double range (Excel 16.0.20625, sweep280 stats overflow, B1 = ROUND(8E+307*2,-308):
        // `=CHISQ.TEST({1;2;4},VSTACK(1,B1,2))` and `=CHISQ.TEST({1;2},VSTACK(2^-1062,1))` are
        // #DIV/0!, `=CHISQ.TEST({1;2},VSTACK(2^-1023,1))` and `..VSTACK(-2^-1023,1))` #NUM!).
        if !crate::coerce::logical(expected).unwrap_or(true) {
            return fail(WorksheetErrorCode::Div0);
        }
        // One below the normal range that the test does not pass is no divisor either: #NUM! at its
        // pair, whatever the term (sweep280 stats, s = 1.5*2^-1022-2^-1022: `=CHISQ.TEST({0;2},
        // VSTACK(s,1))`, `=CHISQ.TEST({2;1},VSTACK(1,s))` and `=CHISQ.TEST({1;2;3},VSTACK(s,1,1))`).
        if e.is_subnormal() {
            return fail(WorksheetErrorCode::Num);
        }
        // Every step is an x87 operation stored to binary64: the difference, the square, the
        // term (dc-j9k.823) and the running sum (Excel 16.0.20625, lane fxd1 2026-12-11: fuzz
        // seeds 1211021 and 1211022, 6,810 of 6,810 rows, where a binary64 difference and square
        // read 5,435; 4 of 4 constructed rows where only the sum's double rounding decides).
        // Excel 16.0.20625 (dc-j9k.700/690): an overflowing square, term or running sum is #NUM! at its pair.
        let delta = excel_x87_sub(x, e);
        // A square below the normal range reads as zero (Excel 16.0.20625, sweep280:
        // CHISQ.TEST({1E-155,1},{1E-305,1}) is 1, the statistic 0).
        let square = crate::ported::real_policy::excel_underflow_to_zero(excel_x87_mul(delta, delta));
        let term = excel_x87_div(square, e);
        statistic = excel_x87_add(statistic, term);
        if !(square.is_finite() && term.is_finite() && statistic.is_finite()) {
            return fail(WorksheetErrorCode::Num);
        }
    }
    out_with_subnormal(site, cft::chisq_dist_rt_kernel(statistic, df as f64))
}

fn t_test_of(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    // Excel checks single-cell samples before scalar options; errors inside a
    // larger range are read only after both options have been validated.
    arrays_first(site, a, &[0, 1], sv)?;
    let option = |index| -> Step<i32> {
        let value = num(site, a, index)?;
        if !value.is_finite() {
            return fail(WorksheetErrorCode::Num);
        }
        Ok(crate::ported::text_kernels::date_integer_floor(value) as i32)
    };
    let tails = option(2)?;
    let kind = option(3)?;
    if !matches!(tails, 1 | 2) {
        return fail(WorksheetErrorCode::Num);
    }
    let result = match kind {
        1 => {
            // The samples are read as arrays here too: text given directly is passed over
            // (Excel 16.0.20625, sweep280: T.TEST("abc",5,2,1) and T.TEST(3,"abc",2,1) are #DIV/0!).
            let pairs = super::kit::pairs(site, a, 0, 1, sv)
                .map_err(paired_cell_error)?;
            st::t_test_paired_kernel(&pairs, tails)
        }
        2 | 3 => {
            let (x, y) = independent_samples(site, a, sv)?;
            if kind == 2 {
                st::t_test_equal_variance_kernel(&x, &y, tails)
            } else {
                st::t_test_unequal_variance_kernel(&x, &y, tails)
            }
        }
        _ => Err(WorksheetErrorCode::Num),
    };
    out(site, result)
}

fn z_test_of(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    // A sample given directly is read (text coerced, an error the answer) while binding the first
    // argument; references and arrays are read only after the scalar arguments have been
    // validated (Excel 16.0.20625, sweep280 grid: Z.TEST(#N/A,#DIV/0!) is #N/A,
    // Z.TEST(#DIV/0!,#N/A) #DIV/0!, ZTEST(#N/A,2,#DIV/0!) #N/A).
    // A LAMBDA is read with the references (Excel 16.0.20625, sweep280 2026-12-17:
    // Z.TEST(LAMBDA(t,t),#N/A) is #N/A).
    let deferred = matches!(a[0].core_ref(), CoreRef::Reference(_) | CoreRef::Array(_))
        || a[0].callable_value().is_some();
    let literal_sample = if !deferred {
        Some(sample(site, a, 0, sv)?)
    } else {
        None
    };
    let x = num_as_stored(site, a, 1)?;
    // A sigma written but left out is 0, #NUM! (Excel 16.0.20625: `=Z.TEST({1,2,3},2,)`).
    let sigma = if a.len() > 2 { Some(num_as_stored(site, a, 2)?) } else { None };
    let values = match literal_sample {
        Some(values) => values,
        None => sample(site, a, 0, sv)?,
    };
    out(site, ct::z_test_kernel(&values, x, sigma))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ExcelText, NumericMode};
    use crate::{FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke};

    struct SliceArgs<'a>(&'a [CalcValue]);
    impl PreparedArguments for SliceArgs<'_> {
        fn count(&self) -> usize {
            self.0.len()
        }
        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }

    fn call(name: &str, args: &[CalcValue]) -> Result<CalcValue, crate::FunctionFault> {
        let target = catalogue().resolve_surface(Notation::Call, name).unwrap();
        let mut prepared = SliceArgs(args);
        let mut services = EvalServices::new(&NumericMode::Fast);
        let mut scratch = FunctionCallScratch::default();
        invoke(target, &mut prepared, &mut services, &mut scratch)
    }

    /// Excel 16.0.20625 (cfr2 flag-237..239): POISSON and POISSON.DIST read every argument before
    /// judging a number past the double range, so a later argument's error or bad text wins over
    /// an earlier overflow NaN, while valid later arguments still produce #NUM!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn poisson_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("text"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let na = CalcValue::error(WorksheetErrorCode::NA);
        let one = CalcValue::number(1.0);

        assert_eq!(
            call("POISSON", &[overflow.clone(), one.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("POISSON", &[one.clone(), overflow.clone(), bad_text.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("POISSON.DIST", &[overflow.clone(), one.clone(), na])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::NA),
        );
        assert_eq!(
            call("POISSON", &[overflow.clone(), bad_text, CalcValue::logical(true)])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        for name in ["POISSON", "POISSON.DIST"] {
            assert_eq!(
                call(name, &[overflow.clone(), one.clone(), CalcValue::logical(true)])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Num),
            );
            assert_eq!(
                call(name, &[one.clone(), overflow.clone(), CalcValue::logical(false)])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (fx-fn-9ir-4): T.DIST reads every argument before judging a number past
    /// the double range, so a later argument's error or bad text wins over an earlier overflow
    /// NaN, while valid later arguments still produce #NUM! (including |df| < 1 until Excel
    /// answers whether `t_pdf`'s zero-df #DIV/0! precedes the overflow check).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_dist_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let two = CalcValue::number(2.0);
        let one = CalcValue::number(1.0);
        let zero = CalcValue::number(0.0);

        assert_eq!(
            call("T.DIST", &[overflow.clone(), two.clone(), bad_text.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("T.DIST", &[one.clone(), overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("T.DIST", &[overflow.clone(), div0.clone(), CalcValue::logical(false)])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("T.DIST", &[overflow.clone(), two.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        for (x, df, cumulative) in [
            (overflow.clone(), two.clone(), false),
            (overflow.clone(), two.clone(), true),
            (overflow.clone(), zero, false),
            (overflow.clone(), CalcValue::number(0.5), false),
            (overflow.clone(), CalcValue::number(-0.5), false),
            (one, overflow, false),
        ] {
            assert_eq!(
                call("T.DIST", &[x, df, CalcValue::logical(cumulative)])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (fx-fn-9ir-4): T.DIST.RT reads both arguments before judging a number past
    /// the double range, so `=T.DIST.RT(A1,"bad")` returns `#VALUE!` (not `#NUM!`), matching
    /// T.DIST, T.DIST.2T, TDIST, T.INV.2T and TINV.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_dist_rt_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let two = CalcValue::number(2.0);
        let one = CalcValue::number(1.0);

        assert_eq!(
            call("T.DIST.RT", &[overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("T.DIST.RT", &[overflow.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("T.DIST.RT", &[overflow.clone(), two])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Num),
        );
        assert_eq!(
            call("T.DIST.RT", &[one, overflow])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Num),
        );
    }

    /// Excel 16.0.20625 (fx-fn-9ir-4): T.DIST.2T reads both arguments before judging a number past
    /// the double range, so `=T.DIST.2T(A1,1/0)` returns `#DIV/0!` (not `#NUM!`), matching T.DIST,
    /// T.INV.2T and TINV.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_dist_2t_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let two = CalcValue::number(2.0);
        let one = CalcValue::number(1.0);

        assert_eq!(
            call("T.DIST.2T", &[overflow.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("T.DIST.2T", &[overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("T.DIST.2T", &[overflow.clone(), two])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Num),
        );
        assert_eq!(
            call("T.DIST.2T", &[one, overflow])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Num),
        );
    }

    /// Excel 16.0.20625 (fx-fn-9ir-4): TDIST reads every argument before judging a number past the
    /// double range, so `=TDIST(A1,2,"bad")` returns `#VALUE!` (not `#NUM!`), matching T.DIST,
    /// T.DIST.2T, T.INV.2T and TINV.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tdist_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let two = CalcValue::number(2.0);
        let one = CalcValue::number(1.0);

        assert_eq!(
            call("TDIST", &[overflow.clone(), two.clone(), bad_text.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("TDIST", &[one.clone(), overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("TDIST", &[overflow.clone(), div0.clone(), two.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("TDIST", &[overflow.clone(), two.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        for (x, df, tails) in [
            (overflow.clone(), two.clone(), one.clone()),
            (overflow.clone(), two.clone(), two.clone()),
            (one.clone(), overflow.clone(), two.clone()),
            (one, two, overflow),
        ] {
            assert_eq!(
                call("TDIST", &[x, df, tails]).unwrap().as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (fx-fn-9ir-4): CONFIDENCE.T reads every argument before judging a number
    /// past the double range, so `=CONFIDENCE.T(A1,1,1/0)` returns `#DIV/0!` (not `#NUM!`),
    /// matching T.DIST, T.DIST.2T, TDIST, T.INV.2T and TINV.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn confidence_t_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let alpha = CalcValue::number(0.05);
        let one = CalcValue::number(1.0);
        let ten = CalcValue::number(10.0);

        assert_eq!(
            call("CONFIDENCE.T", &[overflow.clone(), one.clone(), div0.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("CONFIDENCE.T", &[overflow.clone(), bad_text.clone(), ten.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("CONFIDENCE.T", &[alpha.clone(), overflow.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("CONFIDENCE.T", &[overflow.clone(), one.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        for (a, sd, n) in [
            (overflow.clone(), one.clone(), ten.clone()),
            (alpha.clone(), overflow.clone(), ten),
            (alpha, one.clone(), overflow.clone()),
            (overflow, one.clone(), one),
        ] {
            assert_eq!(
                call("CONFIDENCE.T", &[a, sd, n]).unwrap().as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (cfr2 flag-447): F.INV reads every argument before judging a number past
    /// the double range, so `=F.INV(A1,2,"bad")` returns `#VALUE!` (not `#NUM!`), matching
    /// BETA.INV, T.INV.2T and TINV.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_inv_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let half = CalcValue::number(0.5);
        let two = CalcValue::number(2.0);
        let four = CalcValue::number(4.0);

        assert_eq!(
            call("F.INV", &[overflow.clone(), two.clone(), bad_text.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("F.INV", &[half.clone(), overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("F.INV", &[overflow.clone(), div0.clone(), four.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("F.INV", &[overflow.clone(), two.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        for (p, d1, d2) in [
            (overflow.clone(), two.clone(), four.clone()),
            (half.clone(), overflow.clone(), four),
            (half, two, overflow),
        ] {
            assert_eq!(
                call("F.INV", &[p, d1, d2]).unwrap().as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (cfr2 flag-447): F.INV.RT and FINV read every argument before judging a
    /// number past the double range, so `=F.INV.RT(A1,2,1/0)` returns `#DIV/0!` (not `#NUM!`),
    /// matching F.INV, BETA.INV, T.INV.2T and TINV.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn f_inv_rt_and_finv_check_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let half = CalcValue::number(0.5);
        let two = CalcValue::number(2.0);
        let four = CalcValue::number(4.0);

        for name in ["F.INV.RT", "FINV"] {
            assert_eq!(
                call(name, &[overflow.clone(), two.clone(), div0.clone()])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Div0),
                "{name}"
            );
            assert_eq!(
                call(name, &[overflow.clone(), div0.clone(), four.clone()])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Div0),
                "{name}"
            );
            assert_eq!(
                call(name, &[overflow.clone(), two.clone(), bad_text.clone()])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Value),
                "{name}"
            );
            assert_eq!(
                call(name, &[half.clone(), overflow.clone(), bad_text.clone()])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Value),
                "{name}"
            );
            for (p, d1, d2) in [
                (overflow.clone(), two.clone(), four.clone()),
                (half.clone(), overflow.clone(), four.clone()),
                (half.clone(), two.clone(), overflow.clone()),
            ] {
                assert_eq!(
                    call(name, &[p, d1, d2]).unwrap().as_error(),
                    Some(WorksheetErrorCode::Num),
                    "{name}"
                );
            }
        }
    }

    /// Excel 16.0.20625 (cfr2 flag-447): CHISQ.INV reads every argument before judging a number
    /// past the double range, so `=CHISQ.INV(A1,"bad")` returns `#VALUE!` (not `#NUM!`), matching
    /// BETA.INV, F.INV, T.INV.2T and TINV.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_inv_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let half = CalcValue::number(0.5);
        let two = CalcValue::number(2.0);

        assert_eq!(
            call("CHISQ.INV", &[overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("CHISQ.INV", &[overflow.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        for (p, df) in [(overflow.clone(), two), (half, overflow)] {
            assert_eq!(
                call("CHISQ.INV", &[p, df]).unwrap().as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (cfr2 flag-447): CHISQ.DIST reads every argument before judging a number
    /// past the double range, so `=CHISQ.DIST(A1,2,"bad")` returns `#VALUE!` (not `#NUM!`),
    /// matching CHISQ.INV, GAMMA.DIST, LOGNORM.DIST, T.DIST and WEIBULL.DIST.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chisq_dist_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let one = CalcValue::number(1.0);
        let two = CalcValue::number(2.0);

        assert_eq!(
            call("CHISQ.DIST", &[overflow.clone(), two.clone(), bad_text.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("CHISQ.DIST", &[one.clone(), overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("CHISQ.DIST", &[overflow.clone(), div0.clone(), CalcValue::logical(true)])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("CHISQ.DIST", &[overflow.clone(), two.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        for (x, df, cumulative) in [
            (overflow.clone(), two.clone(), true),
            (overflow, two, false),
            (one.clone(), CalcValue::excel_overflow_number(f64::NAN).unwrap(), true),
            (one, CalcValue::excel_overflow_number(f64::NAN).unwrap(), false),
        ] {
            assert_eq!(
                call("CHISQ.DIST", &[x, df, CalcValue::logical(cumulative)])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (cfr2 flag-448): HYPGEOM.DIST reads every argument before judging a number
    /// past the double range, so `=HYPGEOM.DIST(A1,4,5,10,"bad")` returns `#VALUE!` (not `#NUM!`),
    /// matching CHISQ.DIST, GAMMA.DIST, LOGNORM.DIST, POISSON.DIST, T.DIST and WEIBULL.DIST.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hypgeom_dist_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let one = CalcValue::number(1.0);
        let four = CalcValue::number(4.0);
        let five = CalcValue::number(5.0);
        let ten = CalcValue::number(10.0);

        assert_eq!(
            call("HYPGEOM.DIST", &[overflow.clone(), four.clone(), five.clone(), ten.clone(), bad_text.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("HYPGEOM.DIST", &[one.clone(), overflow.clone(), five.clone(), ten.clone(), bad_text.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("HYPGEOM.DIST", &[overflow.clone(), four.clone(), five.clone(), ten.clone(), div0.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("HYPGEOM.DIST", &[overflow.clone(), div0, five.clone(), ten.clone(), CalcValue::logical(false)])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("HYPGEOM.DIST", &[one.clone(), four.clone(), five.clone(), overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        for (ss, ns, ps, np, cumulative) in [
            (overflow.clone(), four.clone(), five.clone(), ten.clone(), false),
            (overflow.clone(), four.clone(), five.clone(), ten.clone(), true),
            (one.clone(), overflow.clone(), five.clone(), ten.clone(), false),
            (one.clone(), four.clone(), overflow.clone(), ten.clone(), false),
            (one, four, five, overflow, true),
        ] {
            assert_eq!(
                call("HYPGEOM.DIST", &[ss, ns, ps, np, CalcValue::logical(cumulative)])
                    .unwrap()
                    .as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (cfr2 flag-448): HYPGEOMDIST reads every argument before judging a number
    /// past the double range, so `=HYPGEOMDIST(A1,4,5,1/0)` returns `#DIV/0!` (not `#NUM!`),
    /// matching HYPGEOM.DIST.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hypgeomdist_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let one = CalcValue::number(1.0);
        let four = CalcValue::number(4.0);
        let five = CalcValue::number(5.0);
        let ten = CalcValue::number(10.0);

        assert_eq!(
            call("HYPGEOMDIST", &[overflow.clone(), four.clone(), five.clone(), div0.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        assert_eq!(
            call("HYPGEOMDIST", &[overflow.clone(), four.clone(), five.clone(), bad_text.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("HYPGEOMDIST", &[one.clone(), overflow.clone(), five.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("HYPGEOMDIST", &[overflow.clone(), div0, five.clone(), ten.clone()])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        for (ss, ns, ps, np) in [
            (overflow.clone(), four.clone(), five.clone(), ten.clone()),
            (one.clone(), overflow.clone(), five.clone(), ten.clone()),
            (one.clone(), four.clone(), overflow.clone(), ten.clone()),
            (one, four, five, overflow),
        ] {
            assert_eq!(
                call("HYPGEOMDIST", &[ss, ns, ps, np]).unwrap().as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }

    /// Excel 16.0.20625 (cfr2 flag-447, flag-448): T.INV reads both arguments before judging a
    /// number past the double range, so `=T.INV(A1,"bad")` returns `#VALUE!` and `=T.INV(A1,1/0)`
    /// returns `#DIV/0!` (not `#NUM!`), matching T.INV.2T, TINV, BETA.INV, CHISQ.INV and F.INV.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn t_inv_checks_overflow_after_reading_all_arguments() {
        let overflow = CalcValue::excel_overflow_number(f64::NAN).unwrap();
        let bad_text = CalcValue::text(ExcelText::from_interop_assignment("bad"));
        let div0 = CalcValue::error(WorksheetErrorCode::Div0);
        let half = CalcValue::number(0.5);
        let two = CalcValue::number(2.0);

        assert_eq!(
            call("T.INV", &[overflow.clone(), bad_text])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Value),
        );
        assert_eq!(
            call("T.INV", &[overflow.clone(), div0])
                .unwrap()
                .as_error(),
            Some(WorksheetErrorCode::Div0),
        );
        for (p, df) in [(overflow.clone(), two), (half, overflow)] {
            assert_eq!(
                call("T.INV", &[p, df]).unwrap().as_error(),
                Some(WorksheetErrorCode::Num),
            );
        }
    }
}
