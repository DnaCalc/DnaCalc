//! The probability distribution family fragment ported from OxFunc (functions/ at 6fca3518):
//! the normal and log-normal, chi-squared, F, t, beta, gamma, Weibull, exponential, binomial,
//! negative binomial, hypergeometric and Poisson distributions and their inverses, both the
//! current spellings and the legacy ones (NORMDIST, CHIDIST, TDIST and the like), GAMMA, GAMMALN,
//! GAUSS, PHI, the confidence intervals and the tests (CHISQ.TEST, F.TEST, T.TEST, Z.TEST). The
//! numeric kernels are OxFunc's ([`crate::ported`]); every argument is read by worksheet number
//! coercion, and a cumulative flag uses worksheet logical coercion.
//!
//! Every distribution reads all its arguments before it judges a number past the double range
//! ([`super::kit::Read`]); each entry below says only what differs from that.
//!
//! The error function is in this family too (ERF, ERF.PRECISE, ERFC, ERFC.PRECISE), since its
//! kernels are the distributions' own.

use super::aggregate::{Held, Origin, each_value, number_of};
use super::kit::{
    Read, fail, flag, given, held_cells, num, num_as_stored, numbers, out, out_with_subnormal, read, read_given,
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

/// BETA.INV and BETAINV: a bound past the double range is #NUM! as a shape is, where BETA.DIST's
/// division by the width makes an upper one #DIV/0! (Excel 16.0.20625, E1 = ROUND(8E+307*2,-308),
/// E5 = NA(): `=BETA.INV(E1,2,3,"bad")` #VALUE!, `=BETA.INV(E1,2,3,0,E5)` #N/A; cfr2 flag-261,
/// flag-250).
fn beta_inverse(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let numbers = read(site, a)?;
    let bounds = read_given(site, a, 3, [0.0, 1.0])?;
    let ([p, alpha, beta], [lower, upper]) = (numbers.judged()?, bounds.judged()?);
    out_with_subnormal(site, bg::beta_inv_kernel(p, alpha, beta, lower, upper))
}

/// GAMMA.INV and GAMMAINV: a shape or scale past the double range is a positive one as long as the
/// answer does not need it, at a probability of 0, where the negative one is #NUM! as any negative is
/// (Excel 16.0.20625.20232, dc-51lkt, A1 = ROUND(8E+307*2,-308), A2 = ROUND(-8E+307*2,-308):
/// `=GAMMA.INV(0,A1,2)`, `(0,2,A1)` and `(0,A1,A1)` are 0, `(0,A2,2)`, `(0,2,A2)`, `(0,A1,-1)` and
/// `(0,A1,0)` #NUM!, and at every other probability either is #NUM!; 70 calls at 0 and 8 elsewhere).
fn gamma_inverse(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let numbers = read::<3>(site, a)?;
    let [p, alpha, beta] = numbers.stored();
    if p == 0.0 && [alpha, beta].into_iter().all(|n| beyond_every_number(n) > 0.0) {
        return out(site, Ok(0.0));
    }
    let [p, alpha, beta] = numbers.judged()?;
    out(site, bg::gamma_inv_kernel(p, alpha, beta))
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
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [x, m, sd_] = numbers.judged()?;
        out(s, nl::norm_dist_kernel(x, m, sd_, cumulative))
    }
    2 normdist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [x, m, sd_] = numbers.judged()?;
        out(s, nl::norm_dist_kernel(x, m, sd_, cumulative))
    }
    3 norm_inv |s, a, sv| {
        let [p, m, sd_] = read(s, a)?.judged()?;
        out_with_subnormal(s, nl::norm_inv_kernel(p, m, sd_))
    }
    4 norminv |s, a, sv| {
        let [p, m, sd_] = read(s, a)?.judged()?;
        out_with_subnormal(s, nl::norm_inv_kernel(p, m, sd_))
    }
    5 norm_s_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 1)?;
        let [z] = numbers.judged()?;
        out(s, nl::norm_s_dist_kernel(z, cumulative))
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
    9 lognorm_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [x, m, sd_] = numbers.judged()?;
        out(s, nl::lognorm_dist_kernel(x, m, sd_, cumulative))
    }
    10 lognormdist |s, a, sv| {
        let [x, m, sd_] = read(s, a)?.judged()?;
        out(s, nl::lognorm_dist_kernel(x, m, sd_, true))
    }
    11 lognorm_inv |s, a, sv| {
        let [p, m, sd_] = read(s, a)?.judged()?;
        out_with_subnormal(s, nl::lognorm_inv_kernel(p, m, sd_))
    }
    12 loginv |s, a, sv| {
        let [p, m, sd_] = read(s, a)?.judged()?;
        out_with_subnormal(s, nl::lognorm_inv_kernel(p, m, sd_))
    }
    13 confidence |s, a, sv| {
        let [alpha, sd_, n] = read(s, a)?.judged()?;
        out(s, nl::confidence_norm_kernel(alpha, sd_, n))
    }
    14 confidence_norm |s, a, sv| {
        let [alpha, sd_, n] = read(s, a)?.judged()?;
        out(s, nl::confidence_norm_kernel(alpha, sd_, n))
    }
    15 confidence_t |s, a, sv| {
        let [alpha, sd_, n] = read(s, a)?.judged()?;
        out(s, ct::confidence_t_kernel(alpha, sd_, n))
    }
    16 gauss |s, a, sv| { out(s, k::gauss_fn::gauss_kernel(num(s, a, 0)?)) }
    17 phi |s, a, sv| { out(s, k::phi_fn::phi_kernel(num(s, a, 0)?)) }
    // Chi-squared.
    20 chisq_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 2)?;
        let [x, df] = numbers.judged()?;
        out(s, cft::chisq_dist_kernel(x, df, cumulative))
    }
    21 chisq_dist_rt |s, a, sv| {
        let [x, df] = read(s, a)?.judged()?;
        out_with_subnormal(s, cft::chisq_dist_rt_kernel(x, df))
    }
    22 chidist |s, a, sv| {
        let [x, df] = read(s, a)?.judged()?;
        out_with_subnormal(s, cft::chisq_dist_rt_kernel(x, df))
    }
    23 chisq_inv |s, a, sv| {
        let [p, df] = read(s, a)?.judged()?;
        out(s, cft::chisq_inv_kernel(p, df))
    }
    24 chisq_inv_rt |s, a, sv| {
        let [p, df] = read(s, a)?.judged()?;
        out(s, cft::chisq_inv_rt_kernel(p, df))
    }
    25 chiinv |s, a, sv| {
        let [p, df] = read(s, a)?.judged()?;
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
        let [x, d1, d2] = read(s, a)?.stored();
        let cumulative = flag(s, a, 3)?;
        out_with_subnormal(s, cft::f_dist_kernel(x, d1, d2, cumulative))
    }
    31 f_dist_rt |s, a, sv| {
        let [x, d1, d2] = read(s, a)?.stored();
        out_with_subnormal(s, cft::f_dist_rt_kernel(x, d1, d2))
    }
    32 fdist |s, a, sv| {
        let [x, d1, d2] = read(s, a)?.stored();
        out_with_subnormal(s, cft::f_dist_rt_kernel(x, d1, d2))
    }
    33 f_inv |s, a, sv| {
        let [p, d1, d2] = read(s, a)?.judged()?;
        out(s, cft::f_inv_kernel(p, d1, d2))
    }
    34 f_inv_rt |s, a, sv| {
        let [p, d1, d2] = read(s, a)?.judged()?;
        out(s, cft::f_inv_rt_kernel(p, d1, d2))
    }
    35 finv |s, a, sv| {
        let [p, d1, d2] = read(s, a)?.judged()?;
        out(s, cft::f_inv_rt_kernel(p, d1, d2))
    }
    // t.
    40 t_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 2)?;
        // The density judges the degrees of freedom before it uses x: with A1 =
        // ROUND(8E+307*2,-308), T.DIST(A1,0,FALSE) and T.DIST(A1,-0.5,FALSE) are #DIV/0!, as
        // T.DIST(1,0,FALSE) is, and T.DIST(A1,1,FALSE) and T.DIST(A1,-1,FALSE) #NUM! (Excel
        // 16.0.20625, dc-6tn5f).
        let [x, df] = if cumulative { numbers.judged()? } else { numbers.stored() };
        let result = cft::t_dist_kernel(x, df, cumulative);
        // The density at 2 degrees of freedom is a stored power, published when subnormal (dc-7me49).
        if !cumulative && df.trunc() == 2.0 { out_with_subnormal(s, result) } else { out(s, result) }
    }
    41 t_dist_rt |s, a, sv| {
        let [x, df] = read(s, a)?.judged()?;
        out(s, cft::t_dist_rt_kernel(x, df))
    }
    42 t_dist_2t |s, a, sv| {
        let [x, df] = read(s, a)?.judged()?;
        out(s, cft::t_dist_2t_kernel(x, df))
    }
    43 tdist |s, a, sv| {
        let [x, df, tails] = read(s, a)?.judged()?;
        out(s, cft::tdist_kernel(x, df, tails))
    }
    44 t_inv |s, a, sv| {
        let [p, df] = read(s, a)?.judged()?;
        out(s, cft::t_inv_kernel(p, df))
    }
    45 t_inv_2t |s, a, sv| {
        let [p, df] = read(s, a)?.judged()?;
        out(s, cft::t_inv_2t_kernel(p, df))
    }
    46 tinv |s, a, sv| {
        let [p, df] = read(s, a)?.judged()?;
        out(s, cft::t_inv_2t_kernel(p, df))
    }
    // Beta and gamma.
    // BETA.DIST and BETADIST: past the double range a shape is #NUM!, and x or a bound goes to
    // [`bg::beta_dist_worksheet`] as the NaN it is stored as, ordered by `value_order` (IEEE 754
    // total order, preserving sign and bit order): with C1 = ROUND(8E+307*2,-308),
    // `=BETADIST(C1,2,3,0,C1)` is 1.0 (flag-217), `=BETADIST(C2,2,3)` and `=BETADIST(0.5,2,3,C2,1)`
    // are #NUM!, and `=BETADIST(0.5,2,3,0,C1)` and `=BETADIST(5,2,3,0,C2)` are #DIV/0!
    // (fx-fn-c0k-3, fx-fn-c0k-4, fx-fn-q21-3; Excel's unary `-` preserves an overflow encoding's
    // sign bit, so `C2 = =-C1` is also positive).
    50 beta_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [lower, upper] = read_given(s, a, 4, [0.0, 1.0])?.stored();
        let ([x, _, _], [alpha, beta]) = (numbers.stored(), numbers.last().judged()?);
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
        let numbers = read(s, a)?;
        let [lower, upper] = read_given(s, a, 3, [0.0, 1.0])?.stored();
        let ([x, _, _], [alpha, beta]) = (numbers.stored(), numbers.last().judged()?);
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
    54 gamma_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [x, alpha, beta] = numbers.judged()?;
        out(s, bg::gamma_dist_kernel(x, alpha, beta, cumulative))
    }
    55 gammadist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [x, alpha, beta] = numbers.judged()?;
        out(s, bg::gamma_dist_kernel(x, alpha, beta, cumulative))
    }
    56 gamma_inv |s, a, sv| {
        gamma_inverse(s, a)
    }
    57 gammainv |s, a, sv| {
        gamma_inverse(s, a)
    }
    58 gamma |s, a, sv| { out(s, sd::gamma_kernel(num(s, a, 0)?)) }
    59 gammaln |s, a, sv| { out(s, sd::gammaln_kernel(num(s, a, 0)?)) }
    60 gammaln_precise |s, a, sv| {
        out(s, sd::gammaln_precise_kernel(num(s, a, 0)?))
    }
    61 weibull_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [x, alpha, beta] = numbers.judged()?;
        let result = sd::weibull_dist_kernel(x, alpha, beta, cumulative);
        // The cumulative's subnormal results are Excel's own, negative ones included (dc-7me49).
        if cumulative { out_with_subnormal(s, result) } else { out(s, result) }
    }
    62 weibull |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [x, alpha, beta] = numbers.judged()?;
        let result = sd::weibull_kernel(x, alpha, beta, cumulative);
        if cumulative { out_with_subnormal(s, result) } else { out(s, result) }
    }
    63 expon_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 2)?;
        let [x, lambda] = numbers.judged()?;
        out(s, dd::expon_dist_kernel(x, lambda, cumulative))
    }
    64 expondist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 2)?;
        let [x, lambda] = numbers.judged()?;
        out(s, dd::expon_dist_kernel(x, lambda, cumulative))
    }
    // The discrete distributions.
    70 binom_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [n, t, p] = numbers.judged()?;
        out_with_subnormal(s, dd::binom_dist_kernel(n, t, p, cumulative))
    }
    71 binomdist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [n, t, p] = numbers.judged()?;
        out_with_subnormal(s, dd::binom_dist_kernel(n, t, p, cumulative))
    }
    72 binom_dist_range |s, a, sv| {
        // The second count left out is the first.
        let numbers = read(s, a)?;
        let last = given(a, 3).then(|| read_given(s, a, 3, [0.0])).transpose()?;
        let [t, p, n] = numbers.judged()?;
        let n2 = last.map(Read::judged).transpose()?.map(|[n2]| n2);
        out_with_subnormal(s, dd::binom_dist_range_kernel(t, p, n, n2))
    }
    73 binom_inv |s, a, sv| {
        let [t, p, alpha] = read(s, a)?.judged()?;
        out(s, dd::binom_inv_kernel(t, p, alpha))
    }
    74 critbinom |s, a, sv| {
        let [t, p, alpha] = read(s, a)?.judged()?;
        out(s, dd::binom_inv_kernel(t, p, alpha))
    }
    75 poisson_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 2)?;
        let [x, m] = numbers.judged()?;
        out_with_subnormal(s, dd::poisson_dist_kernel(x, m, cumulative))
    }
    76 poisson |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 2)?;
        let [x, m] = numbers.judged()?;
        out_with_subnormal(s, dd::poisson_dist_kernel(x, m, cumulative))
    }
    77 hypgeom_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 4)?;
        let [ss, ns, ps, np] = numbers.judged()?;
        out(s, dd::hypergeom_dist_kernel(ss, ns, ps, np, cumulative))
    }
    78 hypgeomdist |s, a, sv| {
        let [ss, ns, ps, np] = read(s, a)?.judged()?;
        out(s, dd::hypergeom_dist_kernel(ss, ns, ps, np, false))
    }
    79 negbinom_dist |s, a, sv| {
        let numbers = read(s, a)?;
        let cumulative = flag(s, a, 3)?;
        let [f, n, p] = numbers.judged()?;
        out_with_subnormal(s, dd::negbinom_dist_kernel(f, n, p, cumulative))
    }
    80 negbinomdist |s, a, sv| {
        let [f, n, p] = read(s, a)?.judged()?;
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
    let options: [f64; 2] = read_given(site, a, 2, [0.0, 0.0])?.judged()?;
    let [tails, kind] = options.map(|value| crate::ported::text_kernels::date_integer_floor(value) as i32);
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
    /// NaN, while valid later arguments still produce #NUM!, except that the density's division by
    /// its truncated degrees of freedom comes first (dc-6tn5f).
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
        for (x, df, cumulative, expected) in [
            (overflow.clone(), two.clone(), false, WorksheetErrorCode::Num),
            (overflow.clone(), two.clone(), true, WorksheetErrorCode::Num),
            (overflow.clone(), zero.clone(), true, WorksheetErrorCode::Num),
            (overflow.clone(), zero, false, WorksheetErrorCode::Div0),
            (overflow.clone(), CalcValue::number(0.5), false, WorksheetErrorCode::Div0),
            (overflow.clone(), CalcValue::number(-0.5), false, WorksheetErrorCode::Div0),
            (overflow.clone(), CalcValue::number(-1.0), false, WorksheetErrorCode::Num),
            (one, overflow, false, WorksheetErrorCode::Num),
        ] {
            assert_eq!(
                call("T.DIST", &[x, df, CalcValue::logical(cumulative)])
                    .unwrap()
                    .as_error(),
                Some(expected),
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
