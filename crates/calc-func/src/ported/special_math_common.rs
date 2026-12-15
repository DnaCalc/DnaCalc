use crate::ported::excel_numeric::crt_log;
use crate::ported::excel_numeric::crt_pow;
use crate::ported::excel_numeric::crt_sin;
use crate::value::WorksheetErrorCode;
pub fn ln_gamma(z: f64) -> f64 {
    const COEFFS: [f64; 9] = [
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
    const G: f64 = 7.0;

    if z < 0.5 {
        return crt_log(std::f64::consts::PI)
            - crt_log(crt_sin(std::f64::consts::PI * z))
            - ln_gamma(1.0 - z);
    }

    let x = COEFFS
        .iter()
        .enumerate()
        .skip(1)
        .fold(COEFFS[0], |acc, (i, coeff)| {
            acc + coeff / (z - 1.0 + i as f64)
        });
    let t = z - 1.0 + G + 0.5;
    0.5 * crt_log(2.0 * std::f64::consts::PI) + (z - 0.5) * crt_log(t) - t + crt_log(x)
}

pub fn gamma(z: f64) -> f64 {
    if z.is_sign_negative() && z.fract() == 0.0 {
        return f64::NAN;
    }
    if z < 0.5 {
        return std::f64::consts::PI / (crt_sin(std::f64::consts::PI * z) * gamma(1.0 - z));
    }
    crate::ported::excel_numeric::excel_exp(ln_gamma(z))
}

// ---------------------------------------------------------------------------
// SOURCE: A. R. DiDonato and A. H. Morris Jr., "Computation of the incomplete gamma function
// ratios and their inverse", ACM Transactions on Mathematical Software 12(4), 1986, Algorithm
// 654 (gratio, NSWC library), as distributed in scipy's cdflib (scipy v0.14, DCDFLIB by Brown,
// Lovato and Russell). Translated from that Fortran into Rust; kept (owner, 2026-10-30).
//
// GRATIO: faithful port of the DCDFLIB / NSWC incomplete-gamma-ratio kernel
// (TOMS 654, DiDonato & Morris; Alfred H. Morris Jr.), transcribed from the
// scipy v0.14 cdflib Fortran sources via the validated Python reference at
// smart-fuzzer/work/w109/G3-01-dist/cdflib_py.py.
//
// Live-Excel identification (W109) proved this is Excel's actual algorithm for
// the incomplete-gamma family (CHIDIST / GAMMA.DIST / GAMMADIST / CHISQ.*),
// Most of its body stores binary64 arithmetic; measured final-series and Temme
// corrections use the shared x87 arithmetic. This kernel replaces the
// previous Newton-Raphson-style series/continued-fraction pair, collapsing the
// catastrophic ULP drift (up to ~6224 ULP) those exhibited versus Excel.
//
// IDENTIFICATION-DRIVEN DEVIATIONS FROM VANILLA NSWC (do not "restore"):
//   1. The `a == 0.5` dispatch to erf/erfc (gratio.f statement 390) is OMITTED:
//      live-Excel proof shows Excel routes a = 0.5 through the general a < 1
//      branches (Excel's ERF.PRECISE *is* that path). So a = 0.5 flows into the
//      a < 1 code below.
//   2. The half-integer closed-form branch (statement 220) needs erfc1(0, sqrt(x)).
//      Excel's erfc IS gratio(0.5, z^2).q, so erfc1(0, sqrt(x)) == Q(0.5, x); we
//      implement it as a depth-1 recursive call `gratio(0.5, x).1`.
//   3. Consequently erf_nswc / erfc1 are not ported. The Temme a >= big branch's
//      single scaled-erfc need (erfc1(1, sqrt(y)) == exp(y)*Q(0.5, y)) is likewise
//      wired through the recursion, keeping the structure complete without an
//      erf implementation. R24's current corpus reaches the Temme branch; its
//      final correction retains PC64 arithmetic through the final product.
// ---------------------------------------------------------------------------

// 1 / sqrt(pi) to binary64 for the half-integer finite sum (cb7 / dc-j9k.63).
const GRATIO_INV_RTPI: f64 = f64::from_bits(0x3fe2_0dd7_5042_9b6d);
// 1 / sqrt(2*pi) to binary64 for the Temme correction term.
const TEMME_RT2PIN: f64 = f64::from_bits(0x3fd9_8845_33d4_3651);
const GRATIO_SPMPAR3: f64 = 1.7976931348623157e308;

// Temme's f_m (N. M. Temme, "A set of algorithms for the incomplete gamma functions", 1994):
// eta / (lambda - 1) = sum f_m eta^m with eta^2 / 2 = lambda - 1 - ln(lambda). Each is the exact
// rational rounded to binary64 (dc-j9k.743).
const TEMME_FM: [u64; 27] = [
    0x3ff0000000000000, // f_0 = 1
    0xbfd5555555555555, // f_1 = -1/3
    0x3fb5555555555555, // f_2 = 1/12
    0xbf8e573ac901e574, // f_3 = -2/135
    0x3f52f684bda12f68, // f_4 = 1/864
    0x3f371de3a556c734, // f_5 = 1/2835
    0xbf276e06fec7273b, // f_6 = -139/777600
    0x3f048c5892f7cd83, // f_7 = 1/25515
    0xbec255370652afc1, // f_8 = -571/261273600
    0xbebf1b22f594c6b5, // f_9 = -281/151559100
    0x3eabd6d21e4b4109, // f_10 = 163879/197522841600
    0xbe87b5f9a2d0465c, // f_11 = -5221/29554024500
    0x3e3ccf5ceb7f0d9f, // f_12 = 5246819/782190452736000
    0x3e46097d55c37c1c, // f_13 = 5459/531972441000
    0xbe32d2197c7a2faa, // f_14 = -534703531/122021710626816000
    0x3e0f6e66d24d5c8a, // f_15 = 91207079/99704934754425000
    0xbdbc0d9b6edf2b0b, // f_16 = -4483131259/175711263302615040000
    0xbdd0070a87340428, // f_17 = -2650986803/45465450248017800000
    0x3dbac9475c463659, // f_18 = 432261921612371/17743323368298066739200000
    0xbd961ca701fd754a, // f_19 = -6171801683/1227567156696480600000
    0x3d3ef98008f5eec2, // f_20
    0x3d57ba0759769d7c, // f_21
    0xbd43989bebb193c0, // f_22
    0x3d20104fc4369a3c, // f_23
    0xbcc283fe7950ad7b, // f_24
    0xbce1ca914d71a27c, // f_25
    0x3ccd2e7d5ca48b90, // f_26
];

// RN53(1/k!), k = 0..19. R35: each adjacent coefficient load is separated
// by an original Excel question, conditional on the other loads and EXP.
const GRATIO_RECIP_FACTORIAL: [u64; 20] = [
    0x3ff0000000000000, 0x3ff0000000000000, 0x3fe0000000000000,
    0x3fc5555555555555, 0x3fa5555555555555, 0x3f81111111111111,
    0x3f56c16c16c16c17, 0x3f2a01a01a01a01a, 0x3efa01a01a01a01a,
    0x3ec71de3a556c734, 0x3e927e4fb7789f5c, 0x3e5ae64567f544e4,
    0x3e21eed8eff8d898, 0x3de6124613a86d09, 0x3da93974a8c07c9d,
    0x3d6ae7f3e733b81f, 0x3d2ae7f3e733b81f, 0x3ce952c77030ad4a,
    0x3ca6827863b97d97, 0x3c62f49b46814157,
];

// RN53(2^(k+1) / (2k+1)!!), k = 0..19, for half-integer shapes a = ii + 0.5 (1 <= ii <= 19)
// in the unified finite-sum domain a < x <= 30.0 (dc-j9k.63).
const GRATIO_HALF_RECIP: [u64; 20] = [
    0x4000_0000_0000_0000, 0x3ff5_5555_5555_5555, 0x3fe1_1111_1111_1111,
    0x3fc3_8138_1381_3814, 0x3fa1_566a_bc01_1567, 0x3f79_37e1_1175_f095,
    0x3f4f_09b2_8ba4_d955, 0x3f20_8db4_8ebe_51c7, 0x3eef_28db_670b_e53b,
    0x3eba_3d5a_71b9_2cd3, 0x3e83_fdfb_c45c_52ea, 0x3e4b_d0ac_3296_b624,
    0x3e11_cd3b_01a8_22a6, 0x3dd5_1929_7d39_0c9f, 0x3d97_47e7_2912_d023,
    0x3d58_0828_6c76_8445, 0x3d17_4dba_97b8_be52, 0x3cd5_4e61_74c6_2a5a,
    0x3c92_6d4d_5e13_2b8c, 0x3c4e_3d36_c1c3_8faa,
];

/// `1 - v` as the incomplete gamma forms it: `0.5 + (0.5 - v)` on the x87, each step rounded to
/// 64 bits and then stored (dc-t2t9m). It differs from the binary64 form on about one answer in
/// two thousand of those near 1: 44 of 44 separating rows over the finite sums, the asymptotic
/// sum, the continued fraction and the series (Excel 16.0.20625).
fn gratio_complement(v: f64) -> f64 {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_sub};
    excel_x87_add(0.5, excel_x87_sub(0.5, v))
}

fn gratio_integer_sum(a: usize, x: f64) -> f64 {
    use crate::ported::excel_numeric::{excel_exp, excel_x87_add, excel_x87_mul};
    let mut polynomial = f64::from_bits(GRATIO_RECIP_FACTORIAL[a - 1]);
    for &coefficient in GRATIO_RECIP_FACTORIAL[..a - 1].iter().rev() {
        polynomial = excel_x87_add(excel_x87_mul(polynomial, x), f64::from_bits(coefficient));
    }
    excel_x87_mul(excel_exp(-x), polynomial)
}

/// Half-integer finite sum for `a = ii + 0.5` (`1 <= ii <= 19`, `a < x <= 30.0`, Excel 16.0.20527).
/// Stored x87 Horner over `GRATIO_HALF_RECIP[0..ii]` scaled by `exp(-x - 0.5*ln(x)) * (1/sqrt(pi)) * x`,
/// added to `ERFC.PRECISE(sqrt(x))` (65/65 0-ULP on cb7 frozen holdout, 60/60 0-ULP on nx6 holdout).
fn gratio_half_integer_sum(ii: usize, x: f64) -> f64 {
    use crate::ported::excel_numeric::{
        excel_exp, excel_log, excel_x87_add, excel_x87_mul, excel_x87_sub,
    };
    // The x87 root, stored (6 of 6 separating CHIDIST rows at odd degrees, Excel 16.0.20625).
    let root = crate::ported::excel_numeric::excel_sqrt_staged(x);
    let e0 = crate::ported::special_dist_family::erfc_precise_kernel(root)
        .unwrap_or_else(|_| gratio(0.5, x).1);
    let ex = excel_exp(excel_x87_sub(-x, excel_x87_mul(0.5, excel_log(x))));
    let t = excel_x87_mul(ex, GRATIO_INV_RTPI);
    let mut polynomial = f64::from_bits(GRATIO_HALF_RECIP[ii - 1]);
    for &coefficient in GRATIO_HALF_RECIP[..ii - 1].iter().rev() {
        polynomial = excel_x87_add(excel_x87_mul(polynomial, x), f64::from_bits(coefficient));
    }
    excel_x87_add(e0, excel_x87_mul(t, excel_x87_mul(x, polynomial)))
}

/// CR-quality normalizer Gamma(a) for the gratio prefactor. Identification
/// (W109 agent-B normalizer sweep): Excel divides exp(t1) by a value equal to
/// the correctly-rounded double Gamma(a) to within 1 ULP (= exp of its
/// internal lgamma), decisively NOT the NSWC gamma routine (+22..+33 ULP).
/// Integer a: exact factorial. Half-integer a: exact odd double-factorial
/// times sqrt(pi-double), one rounding. Generic a: exp(ln_gamma) fallback.
fn gratio_norm_gamma(a: f64) -> f64 {
    if a >= 1.0 && a <= 22.0 && a == a.floor() {
        let mut f = 1.0f64;
        let mut k = 2.0f64;
        while k < a {
            f *= k;
            k += 1.0;
        }
        return f;
    }
    let n_half = a - 0.5;
    if a >= 0.5 && a <= 22.0 && n_half == n_half.floor() {
        let n = n_half as i32;
        let mut df = 1.0f64; // (2n-1)!! exact below 2^53 for n <= 21
        let mut m = 1.0f64;
        for _ in 0..n {
            df *= m;
            m += 2.0;
        }
        let sqrt_pi = std::f64::consts::PI.sqrt();
        return df * sqrt_pi / f64::powi(2.0, n);
    }
    crate::ported::excel_numeric::gamma_excel(a)
}

/// exparg(l) of exparg.f (specialized to this x86_64 host's double range).
fn gratio_exparg(l: i32) -> f64 {
    let lnb = 0.69314718055995;
    if l != 0 {
        let m = -1021 - 1;
        0.99999 * (m as f64 * lnb)
    } else {
        let m = 1024;
        0.99999 * (m as f64 * lnb)
    }
}

/// gam1.f: computation of 1/gamma(a+1) - 1 for -0.5 <= a <= 1.5, with stored PC64
/// `excel_x87_*` Horner and rational ops (cb11 / dc-j9k.67).
fn gratio_gam1(a: f64) -> f64 {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub};
    const P: [f64; 7] = [
        0.577215664901533e+00,
        -0.409078193005776e+00,
        -0.230975380857675e+00,
        0.597275330452234e-01,
        0.766968181649490e-02,
        -0.514889771323592e-02,
        0.589597428611429e-03,
    ];
    const Q: [f64; 5] = [
        0.100000000000000e+01,
        0.427569613095214e+00,
        0.158451672430138e+00,
        0.261132021441447e-01,
        0.423244297896961e-02,
    ];
    const R: [f64; 9] = [
        -0.422784335098468e+00,
        -0.771330383816272e+00,
        -0.244757765222226e+00,
        0.118378989872749e+00,
        0.930357293360349e-03,
        -0.118290993445146e-01,
        0.223047661158249e-02,
        0.266505979058923e-03,
        -0.132674909766242e-03,
    ];
    const S1: f64 = 0.273076135303957e+00;
    const S2: f64 = 0.559398236957378e-01;
    let mut t = a;
    let d = excel_x87_sub(a, 0.5);
    if d > 0.0 {
        t = excel_x87_sub(d, 0.5);
    }
    if t == 0.0 {
        return 0.0;
    }
    if t > 0.0 {
        let mut top = P[6];
        for &coeff in P[..6].iter().rev() {
            top = excel_x87_add(excel_x87_mul(top, t), coeff);
        }
        let mut bot = Q[4];
        for &coeff in Q[..4].iter().rev() {
            bot = excel_x87_add(excel_x87_mul(bot, t), coeff);
        }
        // Excel 16.0.20625 (cx7, dc-7me49 / dc-j9k.5; frozen out-of-sample 4/120 -> 120/120):
        // in the two 0 < a < 1 arms (where 1.0 is not added or subtracted from top / bot),
        // C's left-to-right `*` and `/` evaluate `(a * top) / bot` (0 < a < 0.5) and
        // `((t / a) * top) / bot` (0.5 < a < 1.0) with binary64 x87 stores rather than
        // forming `w = top / bot` first.
        if d > 0.0 {
            let w = excel_x87_div(top, bot);
            excel_x87_mul(
                excel_x87_div(t, a),
                excel_x87_sub(excel_x87_sub(w, 0.5), 0.5),
            )
        } else {
            excel_x87_div(excel_x87_mul(a, top), bot)
        }
    } else {
        let mut top = R[8];
        for &coeff in R[..8].iter().rev() {
            top = excel_x87_add(excel_x87_mul(top, t), coeff);
        }
        let bot = excel_x87_add(
            excel_x87_mul(excel_x87_add(excel_x87_mul(S2, t), S1), t),
            1.0,
        );
        if d > 0.0 {
            excel_x87_div(excel_x87_mul(excel_x87_div(t, a), top), bot)
        } else {
            let w = excel_x87_div(top, bot);
            excel_x87_mul(a, excel_x87_add(excel_x87_add(w, 0.5), 0.5))
        }
    }
}

// ---- exp_rd: round-toward-zero exp (W109 chopped-exp identification) -------
// Excel's series-path r = exp(t1)/G publishes a TRUNCATED exp, not nearest:
// floor(true exp) scores 38/45 on the implied-exp corpus vs CR 25/45 and
// fdlibm 28/45 (every real 2010-era MSVC CRT exp refuted by direct binary
// probes: 32-bit SSE2 rounds one-sided HIGH, x87 and x64-AMD are CR here).
// Corpus effect at the series call site: +26/306 training, +3/111 held-out
// b20 (fractional-a normalizer noise caps the held-out margin).
// Implementation: the x87 exponential with a chopping binary64 store (`excel_exp_rz`) (dc-8dg:
// one chain on every target; off x86_64 the software x87 runs it).

pub fn exp_rd(x: f64) -> f64 {
    // W109 F2XM1 identification: the series-site chop is RZ53 of the x87 exponential
    // chain (the hardware on x86_64, the software x87 elsewhere).
    crate::ported::excel_numeric::excel_exp_rz(x)
}

/// gamma_fort.f (Morris's GAMMA): the un-normalized gamma used as the gratio
/// normalizer via r = exp(a*ln x - x) / gamma(a).
#[allow(dead_code)] // superseded by gratio_norm_gamma (identification: Excel != NSWC gamma)
fn gratio_gamma_nswc(a: f64) -> f64 {
    const PI: f64 = 3.1415926535898;
    const D: f64 = 0.41893853320467274178;
    const P: [f64; 7] = [
        0.539637273585445e-03,
        0.261939260042690e-02,
        0.204493667594920e-01,
        0.730981088720487e-01,
        0.279648642639792e+00,
        0.553413866010467e+00,
        1.0,
    ];
    const Q: [f64; 7] = [
        -0.832979206704073e-03,
        0.470059485860584e-02,
        0.225211131035340e-01,
        -0.170458969313360e+00,
        -0.567902761974940e-01,
        0.113062953091122e+01,
        1.0,
    ];
    const R1: f64 = 0.820756370353826e-03;
    const R2: f64 = -0.595156336428591e-03;
    const R3: f64 = 0.793650663183693e-03;
    const R4: f64 = -0.277777777770481e-02;
    const R5: f64 = 0.833333333333333e-01;
    let mut x = a;
    let mut s = 0.0;
    if a.abs() < 15.0 {
        let mut t = 1.0;
        let m = (a as i64) - 1;
        if m >= 0 {
            for _ in 0..m {
                x -= 1.0;
                t = x * t;
            }
            x -= 1.0;
        } else {
            t = a;
            if a <= 0.0 {
                let mm = -m - 1;
                for _ in 0..mm {
                    x += 1.0;
                    t = x * t;
                }
                x = (x + 0.5) + 0.5;
                t = x * t;
                if t == 0.0 {
                    return 0.0;
                }
            }
            if t.abs() < 1e-30 {
                if t.abs() * GRATIO_SPMPAR3 <= 1.0001 {
                    return 0.0;
                }
                return 1.0 / t;
            }
        }
        let mut top = P[0];
        let mut bot = Q[0];
        for i in 1..7 {
            top = P[i] + x * top;
            bot = Q[i] + x * bot;
        }
        let g = top / bot;
        return if a < 1.0 { g / t } else { g * t };
    }
    // |a| >= 15
    if a.abs() >= 1e3 {
        return 0.0;
    }
    if a <= 0.0 {
        x = -a;
        let n = x as i64;
        let mut tt = x - n as f64;
        if tt > 0.9 {
            tt = 1.0 - tt;
        }
        s = crt_sin(PI * tt) / PI;
        if n % 2 == 0 {
            s = -s;
        }
        if s == 0.0 {
            return 0.0;
        }
    }
    let t = 1.0 / (x * x);
    let mut g = ((((R1 * t + R2) * t + R3) * t + R4) * t + R5) / x;
    let lnx = crt_log(x);
    let z = x;
    g = (D + g) + (z - 0.5) * (lnx - 1.0);
    let w = g;
    let tail = g - w;
    if w > 0.99999 * gratio_exparg(0) {
        return 0.0;
    }
    let mut gam = crate::ported::excel_numeric::excel_exp(w) * (1.0 + tail);
    if a < 0.0 {
        gam = (1.0 / (gam * s)) / x;
    }
    gam
}

/// The central expansion avoids the Poisson mass and its deviance denominator.
pub(crate) fn gratio_uses_temme(a: f64, x: f64) -> bool {
    let l = crate::ported::excel_numeric::excel_x87_div(x, a);
    l > 0.7 && l < 1.3
}

/// Excel's incomplete-gamma-ratio kernel returning `(P(a,x), Q(a,x))` or a worksheet error.
/// `#DIV/0!` follows overflow of the fractional gamma or Poisson normalizer.
pub(crate) fn gratio_checked(a: f64, x: f64) -> Result<(f64, f64), WorksheetErrorCode> {
    if a < 0.0 || x < 0.0 || (a == 0.0 && x == 0.0) {
        return Err(WorksheetErrorCode::Num);
    }
    if a == 0.0 || x == 0.0 {
        return Ok(if x <= a { (0.0, 1.0) } else { (1.0, 0.0) });
    }
    // Excel 16.0.20625 (dc-j9k.703, Touchstone): for a > 1.1 the ratio x / a above 2^1022 is #NUM!
    // (POISSON.DIST(2, m) at m > 1.5 * 2^1023, GAMMA.DIST(x, 3, 1) between 1.34e308 and 1.35e308,
    // shapes 1.5 and 2); a <= 1 answers (the exponential and a < 1 arms). Up to a = 1.1 the Poisson
    // prefactor is the compensated exponential, whose dropped part a LN(x) overflows past
    // LN(DBL_MAX): #NUM! there, 1 below it (lane fxd1, 2026-12-12, fuzz clusters of seed 1212841:
    // GAMMA.DIST(x, 1 + 2^-10, DBL_MIN) is 1 up to x / beta = 2 * 2^1022 and #NUM! from 2.6 * 2^1022).
    if a > 1.1 && x / a > f64::from_bits(0x7fd0_0000_0000_0000) {
        return Err(WorksheetErrorCode::Num);
    }
    use crate::ported::discrete_dist::{poisson_mass, poisson_mass_checked};
    if a == 1.0 {
        // Excel dispatches a == 1 to the exponential CDF (W109: proven by the
        // a = 1+2^-20 contradiction probe; emulator race a=1 slice 179/205
        // with this wrapper). Nearest-rounded exp/expm1 — the chopped series
        // exp does NOT apply on this path.
        return Ok((
            -crate::ported::excel_numeric::excel_expm1_internal(-x),
            crate::ported::excel_numeric::excel_exp(-x),
        ));
    }

    if a < 1.0 {
        // DEVIATION 1: no a == 0.5 special dispatch; 0.5 flows into these
        // general a < 1 branches.
        if x < 1.1 {
            // statement 160 / 200 (Carbon cb20 + cb23 / dc-j9k.5 + dc-j9k.71 + dc-j9k.95):
            // inclusive `a - x <= 0.25` for `x > 0.5`; `!go200` routes to Modified-Lentz
            // `gratio_cf_lower`. Inside `go200`, Excel runs direct `k = 1..` alternating
            // `j(a, x)` with `-c * (x / k)` and subnormal term flush, spilled Kahan
            // `l = excel_expm1_spilled(z)`, direct `w = excel_exp(z)`, and direct division
            // by `denom_g = a * excel_exp(gammaln_excel(a))` for all `a < 1` (no threshold).
            use crate::ported::beta_gamma_stats_family::flush_subnormal;
            use crate::ported::excel_numeric::{
                excel_exp, excel_expm1_spilled, excel_log, excel_x87_add, excel_x87_div,
                excel_x87_mul, excel_x87_sub, gammaln_excel,
            };
            const NEG_LN2: f64 = f64::from_bits(0xbfe6_2e42_fefa_39ef); // -ln(2)
            // Near x = 1, a * LN(x) can be subnormal even when a is normal.
            // Flush it before EXPM1 or it shifts the small upper tail. Measured
            // through BETA.DIST with z on either side of 1 (dc-ua443).
            let z = flush_subnormal(excel_x87_mul(a, excel_log(x)));
            let go200 = if x <= 0.5 {
                z >= NEG_LN2
            } else {
                excel_x87_sub(a, x) <= 0.25
            };
            if !go200 {
                let pm = poisson_mass(a, x);
                return if pm.is_finite() {
                    Ok(gratio_cf_lower(a, x, pm))
                } else {
                    Err(WorksheetErrorCode::Num)
                };
            }
            // statement 200 (cb23 / dc-j9k.5 + dc-j9k.71 + dc-j9k.95 + dc-ymjf.2.156)
            let mut c = excel_x87_mul(a, x);
            let mut s = flush_subnormal(excel_x87_div(c, excel_x87_add(a, 1.0)));
            if s != 0.0 {
                let mut k = 1.0_f64;
                loop {
                    k += 1.0;
                    c = -excel_x87_mul(c, excel_x87_div(x, k));
                    let t = flush_subnormal(excel_x87_div(c, excel_x87_add(a, k)));
                    let ns = excel_x87_add(s, t);
                    if ns == s {
                        break;
                    }
                    s = ns;
                }
            }
            let j = s;
            let h = gratio_gam1(a);
            let l = excel_expm1_spilled(z);
            let w = excel_exp(z);
            let exp_g = excel_exp(gammaln_excel(a));
            // Excel 16.0.20625.20108 (dc-ymjf.2.156, 1-ULP bisected at
            // a = 0x0003_ffff_ffff_ffdb -> 0x0003_ffff_ffff_ffda where gammaln_excel(a)
            // crosses 0x4086_2e42_fefa_39ef -> ...39f0): binary64 overflow of
            // excel_exp(gammaln_excel(a)) produces #DIV/0! across GAMMA.DIST, GAMMADIST,
            // BETA.DIST, and BETADIST.
            if !exp_g.is_finite() {
                return Err(WorksheetErrorCode::Div0);
            }
            let denom_g = excel_x87_mul(a, exp_g);
            let qans = excel_x87_sub(
                excel_x87_div(excel_x87_sub(excel_x87_mul(w, j), l), denom_g),
                h,
            );
            if qans < 0.0 {
                return Ok((1.0, 0.0));
            }
            return Ok((excel_x87_add(0.5, excel_x87_sub(0.5, qans)), qans));
        }
        // a < 1, x >= 1.1 (cb8 / dc-j9k.64): unified poisson_mass + Modified-Lentz gratio_cf.
        let pm = poisson_mass(a, x);
        // The fraction multiplies pm by its converged value, which can
        // still be the initial 1e-30 even when pm * a rounds to zero.
        // BETA.DIST exposes this upper tail directly (dc-axeqh).
        if pm == 0.0 {
            return Ok((1.0, 0.0));
        }
        return Ok(gratio_cf(a, x, pm));
    }

    // Unified finite-sum domain for integer and half-integer shapes: 1 < a <= 20, a < x <= 30.0
    // (cb7 / dc-j9k.63). Both integer (GRATIO_RECIP_FACTORIAL) and half-integer (GRATIO_HALF_RECIP)
    // branches use stored x87 Horner and share the exact a < x <= 30.0 boundaries.
    if a <= 20.0 && a < x && x <= 30.0 {
        if a == a.floor() {
            let qans = gratio_integer_sum(a as usize, x);
            return Ok((gratio_complement(qans), qans));
        }
        let twoa = a + a;
        let m = twoa as i64;
        if twoa == m as f64 {
            let qans = gratio_half_integer_sum((m / 2) as usize, x);
            return Ok((gratio_complement(qans), qans));
        }
    }

    // Remaining 1 < a <= 20.0: forward Taylor series for x <= a, continued fraction for x > a
    // (no GRATIO_ALOG10 floor and no x0 = 31.0 switch to asymptotic expansion; cb7 §1.3-1.4).
    if a <= 20.0 {
        let pm = poisson_mass(a, x);
        let r = crate::ported::excel_numeric::excel_x87_mul(pm, a);
        if r == 0.0 {
            return Ok(if x <= a { (0.0, 1.0) } else { (1.0, 0.0) });
        }
        if x <= a {
            return Ok(gratio_series(a, x, pm));
        }
        return Ok(gratio_cf(a, x, pm));
    }

    // a > 20.0 (bisected on live Excel 16.0.20527: Temme runs strictly for 0.7 < l < 1.3;
    // x < 1.1 uses Modified-Lentz gratio_cf_lower, which also produces dc-ymjf.2.154's
    // a >= 0x79b4484bfeebc2a0 #NUM! from c = a + a / 1e-30 -> +Inf and 0 * Inf = NaN).
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub};
    if gratio_uses_temme(a, x) {
        return Ok(gratio_temme(a, x));
    }
    let pm = poisson_mass_checked(a, x)?;
    if !pm.is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    if x < 1.1 {
        return Ok(gratio_cf_lower(a, x, pm));
    }
    let r = excel_x87_mul(pm, a);
    if r == 0.0 {
        return Ok(if x <= a { (0.0, 1.0) } else { (1.0, 0.0) });
    }
    if x <= a {
        return Ok(gratio_series(a, x, pm));
    }
    // l >= 1.3: x87-stored forward asymptotic expansion (cb7 §1.1, dc-j9k.63).
    let mut amn = a;
    let mut t = 1.0_f64;
    let mut s = 1.0_f64;
    loop {
        amn = excel_x87_sub(amn, 1.0);
        let nt = excel_x87_mul(t, excel_x87_div(amn, x));
        if nt.abs() > t.abs() {
            break;
        }
        t = nt;
        s = excel_x87_add(s, t);
        if excel_x87_div(t.abs(), s) <= f64::EPSILON {
            break;
        }
    }
    let qans = excel_x87_mul(pm, excel_x87_mul(excel_x87_div(a, x), s));
    Ok((gratio_complement(qans), qans))
}

/// Excel's incomplete-gamma-ratio kernel. Returns `(P(a,x), Q(a,x))`.
/// `(2.0, 2.0)` is the NSWC error sentinel for invalid arguments.
pub fn gratio(a: f64, x: f64) -> (f64, f64) {
    if a < 0.0 || x < 0.0 || (a == 0.0 && x == 0.0) {
        return (2.0, 2.0);
    }
    match gratio_checked(a, x) {
        Ok(pq) => pq,
        Err(WorksheetErrorCode::Div0) => (f64::INFINITY, f64::INFINITY),
        Err(_) => (f64::NAN, f64::NAN),
    }
}

fn gratio_series(a: f64, x: f64, r_series: f64) -> (f64, f64) {
    // Forward Taylor series (Cephes-igam style): ans accumulates from 1.0, stop at
    // c / ans <= f64::EPSILON (2^-52; bisected on live Excel 16.0 b20625 across
    // 2.220434e-16 -> stop vs 2.220449e-16 -> continue, dc-j9k.570), stored x87
    // product r_series * ans before binary64 publication.
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul};
    let mut rr = a;
    let mut c = 1.0_f64;
    let mut ans = 1.0_f64;
    loop {
        rr += 1.0;
        c = excel_x87_mul(c, excel_x87_div(x, rr));
        ans = excel_x87_add(ans, c);
        if excel_x87_div(c, ans) <= f64::EPSILON {
            break;
        }
    }
    let p = excel_x87_mul(r_series, ans);
    (p, gratio_complement(p))
}

/// Upper incomplete gamma continued fraction for all `a <= 20` upper-tail calls
/// (`1 < a <= 20, x > a` outside the `a < x <= 30.0` finite sums, and `a < 1, x >= 1.1`,
/// cb8 / dc-j9k.64): Thompson-Barnett Modified Lentz from `b_0 = 0` with `TINY = 1e-30`
/// on the uncontracted Legendre CF (`a_0 = a, b_1 = x, a_{2m-1} = m - a, b_{2m} = 1,
/// a_{2m} = m, b_{2m+1} = x`), every arithmetic step stored to binary64 at x87 PC64,
/// stopping at `del == 1.0`, and multiplying `pm * f` directly.
fn gratio_cf(a: f64, x: f64, pm: f64) -> (f64, f64) {
    use crate::ported::excel_numeric::{
        excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub,
    };
    const TINY: f64 = 1.0e-30; // 0x39b4484bfeebc2a0
    let mut f = TINY;
    let mut c = TINY;
    let mut d = 0.0_f64;
    for k in 0..=10_000usize {
        let ak = if k == 0 {
            a
        } else if (k & 1) == 1 {
            excel_x87_sub(((k + 1) / 2) as f64, a)
        } else {
            (k / 2) as f64
        };
        let bk = if (k & 1) == 1 { 1.0 } else { x };
        d = excel_x87_add(bk, excel_x87_mul(ak, d));
        if d.abs() < TINY {
            d = TINY;
        }
        c = excel_x87_add(bk, excel_x87_div(ak, c));
        if c.abs() < TINY {
            c = TINY;
        }
        d = excel_x87_div(1.0, d);
        let del = excel_x87_mul(c, d);
        f = excel_x87_mul(f, del);
        if del == 1.0 {
            break;
        }
    }
    let qans = excel_x87_mul(pm, f);
    (gratio_complement(qans), qans)
}

/// Lower incomplete gamma continued fraction for both `a < 1, x < 1.1, !go200` and
/// `a > 20, x < 1.1` (Carbon cb20 / dc-j9k.5): Thompson-Barnett Modified Lentz
/// (`TINY = 1e-30`, matching `gratio_cf`) on the contracted lower incomplete gamma CF
/// (DLMF 8.9.2) with `ax = excel_x87_add(a, x)` stored once before the loop,
/// `a_0 = b_0 = a`, `a_k = -excel_x87_mul(excel_x87_add(a, (k - 1) as f64), x)`,
/// `b_k = excel_x87_add(ax, k as f64)`, stopping at `k > 0 && del == 1.0`.
fn gratio_cf_lower(a: f64, x: f64, pm: f64) -> (f64, f64) {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_div, excel_x87_mul};
    const TINY: f64 = 1.0e-30;
    let ax = excel_x87_add(a, x);
    let (mut f, mut c, mut d) = (TINY, TINY, 0.0_f64);
    for k in 0..=10_000usize {
        let ak = if k == 0 {
            a
        } else {
            -excel_x87_mul(excel_x87_add(a, (k - 1) as f64), x)
        };
        let bk = if k == 0 {
            a
        } else {
            excel_x87_add(ax, k as f64)
        };
        d = excel_x87_add(bk, excel_x87_mul(ak, d));
        if d.abs() < TINY {
            d = TINY;
        }
        c = excel_x87_add(bk, excel_x87_div(ak, c));
        if c.abs() < TINY {
            c = TINY;
        }
        d = excel_x87_div(1.0, d);
        let del = excel_x87_mul(c, d);
        f = excel_x87_mul(f, del);
        if k > 0 && del == 1.0 {
            break;
        }
    }
    let p = excel_x87_mul(pm, f);
    (p, gratio_complement(p))
}

/// Temme expansion for `a > 20` and `0.7 < x/a < 1.3` (dc-ymjf.2.27).
///
/// Measured on Excel 16.0.20527 across five 256-double windows (1,280/1,280 exact `s = sqrt(y)`)
/// and verified on a 300-point frozen-prediction holdout (291/300 0-ULP, 300/300 <= 1 ULP):
/// - `u = (x - a) / a`, `d2 = u + 2`, `r = u / d2`, `sum = r^2/3 + r^4/5 + ...` (each step stored),
///   `z = r * (u - 2 * sum)`, `y = a * z`, `s = sqrt(y)`, `eta = sgn(x - a) * sqrt(2 * z)`
///   (x87 roots, stored);
/// - `h = 0.5 * ERFC.PRECISE(s)` (0.5 at `x == a`), `c = EXP(-y)`,
/// - `t = S_a(eta)`, Temme's backward recurrence over `f_m` (dc-j9k.743),
/// - `term = ((c * TEMME_RT2PIN) / sqrt(a)) * t`;
/// - `x > a`: `Q = h + term`, `P = 1 - Q`; `x <= a`: `P = h - term`, `Q = 1 - P`.
fn gratio_temme(a: f64, x: f64) -> (f64, f64) {
    use crate::ported::excel_numeric::{
        excel_exp, excel_sqrt_staged, excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub,
    };

    let u = excel_x87_div(excel_x87_sub(x, a), a);
    let d2 = excel_x87_add(u, 2.0);
    let r = excel_x87_div(u, d2);
    let r2 = excel_x87_mul(r, r);
    // Each term is the last one times the stored ratio r²(k-2)/k.
    // Dividing successive powers by k instead changes a tie in u - 2*sum
    // for CHISQ.DIST(202.00000000046566, 255.875, TRUE). Excel 16.0.20625,
    // dc-0dm88: the product in the ratio is stored before the division.
    let mut term = excel_x87_div(r2, 3.0);
    let mut sum = term;
    let mut k = 5.0;
    loop {
        let ratio = excel_x87_div(excel_x87_mul(r2, k - 2.0), k);
        term = excel_x87_mul(term, ratio);
        let next = excel_x87_add(sum, term);
        if next == sum {
            break;
        }
        sum = next;
        k += 2.0;
    }
    let inner = excel_x87_sub(u, excel_x87_mul(2.0, sum));
    let z = excel_x87_mul(r, inner);
    let y = excel_x87_mul(a, z);
    // The roots are x87 roots, rounded to 64 bits and then stored (dc-ql0vy).
    let s = excel_sqrt_staged(y);
    let mut eta = excel_sqrt_staged(z + z);
    if x < a {
        eta = -eta;
    }

    // Temme's S_a(eta): b_25 = f_26, b_24 = f_25, b_{m-1} = f_m + (m + 1) b_{m+1} / a, then
    // (sum b_m eta^m) / (1 + b_1 / a), every operation stored.
    let fm = |m: usize| f64::from_bits(TEMME_FM[m]);
    let mut bm = [0.0_f64; 26];
    bm[25] = fm(26);
    bm[24] = fm(25);
    for m in (1..=24).rev() {
        let carried = excel_x87_div(excel_x87_mul((m + 1) as f64, bm[m + 1]), a);
        bm[m - 1] = excel_x87_add(fm(m), carried);
    }
    let mut sum = bm[24];
    for &b in bm[..24].iter().rev() {
        sum = excel_x87_add(excel_x87_mul(sum, eta), b);
    }
    let t = excel_x87_div(sum, excel_x87_add(1.0, excel_x87_div(bm[1], a)));

    let flush = |v: f64| if v.is_subnormal() { 0.0 } else { v };
    let rta = excel_sqrt_staged(a);
    let c = excel_exp(-y);
    let h = if x == a {
        0.5
    } else {
        flush(0.5 * crate::ported::special_dist_family::erfc_precise_kernel(s).unwrap_or(0.0))
    };
    let term = flush(excel_x87_mul(
        excel_x87_div(excel_x87_mul(c, TEMME_RT2PIN), rta),
        t,
    ));
    if x > a {
        let q = excel_x87_add(h, term);
        let p = excel_x87_add(0.5, excel_x87_sub(0.5, q));
        (p, q)
    } else {
        let p = excel_x87_sub(h, term);
        let q = excel_x87_add(0.5, excel_x87_sub(0.5, p));
        (p, q)
    }
}

pub fn regularized_gamma_p(a: f64, x: f64) -> f64 {
    if !(a > 0.0) || !(x >= 0.0) || !a.is_finite() || !x.is_finite() {
        return f64::NAN;
    }
    if x == 0.0 {
        return 0.0;
    }
    gratio(a, x).0
}

pub fn regularized_gamma_q(a: f64, x: f64) -> f64 {
    if !(a > 0.0) || !(x >= 0.0) || !a.is_finite() || !x.is_finite() {
        return f64::NAN;
    }
    if x == 0.0 {
        return 1.0;
    }
    gratio(a, x).1
}

// ---------------------------------------------------------------------------
// SOURCE: A. R. DiDonato and A. H. Morris Jr., "Algorithm 708: Significant digit computation of
// the incomplete beta function ratios", ACM Transactions on Mathematical Software 18(3), 1992
// (bratio, NSWC library), as distributed in scipy's cdflib (scipy v0.14, DCDFLIB by Brown,
// Lovato and Russell). Translated from that Fortran into Rust; kept (owner, 2026-10-30).
//
// BRATIO: faithful port of the DCDFLIB / NSWC incomplete-beta-ratio kernel
// (TOMS 708, DiDonato & Morris), transcribed op-for-op from the validated
// Python reference at smart-fuzzer/work/w109/G3-01-dist/agentA_bratio.py, which
// mirrors the scipy v0.14 cdflib Fortran sources. Identification (W109) proved
// this is Excel's incomplete-beta substrate (BETA.DIST / BETADIST / the beta-
// tail bodies behind the T/F/binomial families).
//
// The Python's injectable LOG/EXP/POW are correctly-rounded stand-ins for the
// plain C-runtime log/exp/pow; here they map directly to f64::ln / f64::exp /
// f64::powf. Every arithmetic op, Fortran GOTO branch, DATA constant and the
// `0.5 + (0.5 - x)` idioms are preserved verbatim. Do not reorder or simplify.
//
// All routines are prefixed `bratio_` to avoid any collision with the gratio_*
// / ln_gamma code above; nothing here is shared with that kernel.
// ---------------------------------------------------------------------------

/// Fortran INTEGER assignment from REAL: truncate toward zero.
fn bratio_ftoi(x: f64) -> i32 {
    x as i32
}

/// spmpar(1) = 2**(1-53) = 2^-52.
fn bratio_spmpar1() -> f64 {
    2.0f64.powi(1 - 53)
}

/// exparg(l) (specialized to this x86_64 host's double range).
fn bratio_exparg(l: i32) -> f64 {
    let lnb = 0.69314718055995;
    if l != 0 {
        let m = -1021 - 1;
        0.99999 * (m as f64 * lnb)
    } else {
        let m = 1024;
        0.99999 * (m as f64 * lnb)
    }
}

/// esum: evaluation of exp(mu + x).
fn bratio_esum(mu: i32, x: f64) -> f64 {
    if x > 0.0 {
        if mu > 0 {
            return bratio_esum20(mu, x);
        }
        let w = mu as f64 + x;
        if w < 0.0 {
            return bratio_esum20(mu, x);
        }
        return crate::ported::excel_numeric::excel_exp(w);
    }
    if mu < 0 {
        return bratio_esum20(mu, x);
    }
    let w = mu as f64 + x;
    if w > 0.0 {
        return bratio_esum20(mu, x);
    }
    crate::ported::excel_numeric::excel_exp(w)
}

fn bratio_esum20(mu: i32, x: f64) -> f64 {
    let w = mu as f64;
    crate::ported::excel_numeric::excel_exp(w) * crate::ported::excel_numeric::excel_exp(x)
}

/// alnrel: evaluation of the function ln(1 + a).
fn bratio_alnrel(a: f64) -> f64 {
    const P1: f64 = -0.129418923021993e+01;
    const P2: f64 = 0.405303492862024e+00;
    const P3: f64 = -0.178874546012214e-01;
    const Q1: f64 = -0.162752256355323e+01;
    const Q2: f64 = 0.747811014037616e+00;
    const Q3: f64 = -0.845104217945565e-01;
    // Recorded beta probability 0.375 selects the logarithm at equality.
    if a.abs() >= 0.375 {
        let x = 1.0 + a;
        return crt_log(x);
    }
    let t = a / (a + 2.0);
    let t2 = t * t;
    // Recorded beta tails distinguish the denominator's final PC64 store.
    let denominator =
        crate::ported::excel_numeric::excel_x87_add(((Q3 * t2 + Q2) * t2 + Q1) * t2, 1.0);
    let w = (((P3 * t2 + P2) * t2 + P1) * t2 + 1.0) / denominator;
    2.0 * t * w
}

/// rlog1: evaluation of the function x - ln(1 + x).
fn bratio_rlog1(x: f64) -> f64 {
    const A: f64 = 0.566749439387324e-01;
    const B: f64 = 0.456512608815524e-01;
    const P0: f64 = 0.333333333333333e+00;
    const P1: f64 = -0.224696413112536e+00;
    const P2: f64 = 0.620886815375787e-02;
    const Q1: f64 = -0.127408923933623e+01;
    const Q2: f64 = 0.354508718369557e+00;
    if x < -0.39 || x > 0.57 {
        let w = (x + 0.5) + 0.5;
        return x - crt_log(w);
    }
    let h;
    let w1;
    if x < -0.18 {
        let mut hh = x + 0.3;
        hh /= 0.7;
        h = hh;
        w1 = A - hh * 0.3;
    } else if x > 0.18 {
        h = 0.75 * x - 0.25;
        w1 = B + h / 3.0;
    } else {
        h = x;
        w1 = 0.0;
    }
    let r = h / (h + 2.0);
    let t = r * r;
    let w = ((P2 * t + P1) * t + P0) / ((Q2 * t + Q1) * t + 1.0);
    2.0 * t * (1.0 / (1.0 - r) - r * w) + w1
}

/// gam1: computation of 1/gamma(a+1) - 1 for -0.5 <= a <= 1.5.
fn bratio_gam1(a: f64) -> f64 {
    const P: [f64; 7] = [
        0.577215664901533e+00,
        -0.409078193005776e+00,
        -0.230975380857675e+00,
        0.597275330452234e-01,
        0.766968181649490e-02,
        -0.514889771323592e-02,
        0.589597428611429e-03,
    ];
    const Q: [f64; 5] = [
        0.100000000000000e+01,
        0.427569613095214e+00,
        0.158451672430138e+00,
        0.261132021441447e-01,
        0.423244297896961e-02,
    ];
    const R: [f64; 9] = [
        -0.422784335098468e+00,
        -0.771330383816272e+00,
        -0.244757765222226e+00,
        0.118378989872749e+00,
        0.930357293360349e-03,
        -0.118290993445146e-01,
        0.223047661158249e-02,
        0.266505979058923e-03,
        -0.132674909766242e-03,
    ];
    const S1: f64 = 0.273076135303957e+00;
    const S2: f64 = 0.559398236957378e-01;
    let mut t = a;
    let d = a - 0.5;
    if d > 0.0 {
        t = d - 0.5;
    }
    if t == 0.0 {
        return 0.0;
    }
    if t > 0.0 {
        let top = (((((P[6] * t + P[5]) * t + P[4]) * t + P[3]) * t + P[2]) * t + P[1]) * t + P[0];
        let bot = (((Q[4] * t + Q[3]) * t + Q[2]) * t + Q[1]) * t + 1.0;
        let w = top / bot;
        if d > 0.0 {
            (t / a) * ((w - 0.5) - 0.5)
        } else {
            a * w
        }
    } else {
        let top = (((((((R[8] * t + R[7]) * t + R[6]) * t + R[5]) * t + R[4]) * t + R[3]) * t
            + R[2])
            * t
            + R[1])
            * t
            + R[0];
        let bot = (S2 * t + S1) * t + 1.0;
        let w = top / bot;
        if d > 0.0 {
            t * w / a
        } else {
            a * ((w + 0.5) + 0.5)
        }
    }
}

/// gamln1: evaluation of ln(gamma(1 + a)) for -0.2 <= a <= 1.25.
fn bratio_gamln1(a: f64) -> f64 {
    const P0: f64 = 0.577215664901533e+00;
    const P1: f64 = 0.844203922187225e+00;
    const P2: f64 = -0.168860593646662e+00;
    const P3: f64 = -0.780427615533591e+00;
    const P4: f64 = -0.402055799310489e+00;
    const P5: f64 = -0.673562214325671e-01;
    const P6: f64 = -0.271935708322958e-02;
    const Q1: f64 = 0.288743195473681e+01;
    const Q2: f64 = 0.312755088914843e+01;
    const Q3: f64 = 0.156875193295039e+01;
    const Q4: f64 = 0.361951990101499e+00;
    const Q5: f64 = 0.325038868253937e-01;
    const Q6: f64 = 0.667465618796164e-03;
    const R0: f64 = 0.422784335098467e+00;
    const R1: f64 = 0.848044614534529e+00;
    const R2: f64 = 0.565221050691933e+00;
    const R3: f64 = 0.156513060486551e+00;
    const R4: f64 = 0.170502484022650e-01;
    const R5: f64 = 0.497958207639485e-03;
    const S1: f64 = 0.124313399877507e+01;
    const S2: f64 = 0.548042109832463e+00;
    const S3: f64 = 0.101552187439830e+00;
    const S4: f64 = 0.713309612391000e-02;
    const S5: f64 = 0.116165475989616e-03;
    if a >= 0.6 {
        let x = (a - 0.5) - 0.5;
        let denominator = crate::ported::excel_numeric::excel_x87_mul_add(
            (((S5 * x + S4) * x + S3) * x + S2) * x + S1,
            x,
            1.0,
        );
        let w = (((((R5 * x + R4) * x + R3) * x + R2) * x + R1) * x + R0) / denominator;
        return x * w;
    }
    let numerator_mid =
        crate::ported::excel_numeric::excel_x87_mul_add(((P6 * a + P5) * a + P4) * a + P3, a, P2);
    let w = ((numerator_mid * a + P1) * a + P0)
        / ((((((Q6 * a + Q5) * a + Q4) * a + Q3) * a + Q2) * a + Q1) * a + 1.0);
    -a * w
}

/// gamln: evaluation of ln(gamma(a)) for positive a.
fn bratio_gamln(a: f64) -> f64 {
    const D: f64 = 0.418938533204673e0;
    const C0: f64 = 0.833333333333333e-01;
    const C1: f64 = -0.277777777760991e-02;
    const C2: f64 = 0.793650666825390e-03;
    const C3: f64 = -0.595202931351870e-03;
    const C4: f64 = 0.837308034031215e-03;
    const C5: f64 = -0.165322962780713e-02;
    if a <= 0.8 {
        return bratio_gamln1(a) - crt_log(a);
    }
    if a <= 2.25 {
        let t = (a - 0.5) - 0.5;
        return bratio_gamln1(t);
    }
    if a < 10.0 {
        let n = bratio_ftoi(a - 1.25);
        let mut t = a;
        let mut w = 1.0;
        for _ in 0..n {
            t -= 1.0;
            w = t * w;
        }
        return bratio_gamln1(t - 1.0) + crt_log(w);
    }
    let t = crt_pow(1.0 / a, 2.0);
    let w = (((((C5 * t + C4) * t + C3) * t + C2) * t + C1) * t + C0) / a;
    (D + w) + (a - 0.5) * (crt_log(a) - 1.0)
}

/// algdiv: computation of ln(gamma(b)/gamma(a+b)) when b >= 8.
fn bratio_algdiv(a: f64, b: f64) -> f64 {
    const C0: f64 = 0.833333333333333e-01;
    const C1: f64 = -0.277777777760991e-02;
    const C2: f64 = 0.793650666825390e-03;
    const C3: f64 = -0.595202931351870e-03;
    const C4: f64 = 0.837308034031215e-03;
    const C5: f64 = -0.165322962780713e-02;
    let (h, c, x, d);
    if a > b {
        h = b / a;
        c = 1.0 / (1.0 + h);
        x = h / (1.0 + h);
        d = a + (b - 0.5);
    } else {
        h = a / b;
        c = h / (1.0 + h);
        x = 1.0 / (1.0 + h);
        d = b + (a - 0.5);
    }
    let x2 = x * x;
    let s3 = 1.0 + (x + x2);
    let s5 = 1.0 + (x + x2 * s3);
    let s7 = 1.0 + (x + x2 * s5);
    let s9 = 1.0 + (x + x2 * s7);
    let s11 = 1.0 + (x + x2 * s9);
    let t = crt_pow(1.0 / b, 2.0);
    let mut w = ((((C5 * s11 * t + C4 * s9) * t + C3 * s7) * t + C2 * s5) * t + C1 * s3) * t + C0;
    w *= c / b;
    let u = d * bratio_alnrel(a / b);
    let v = a * (crt_log(b) - 1.0);
    if u > v { (w - v) - u } else { (w - u) - v }
}

/// bcorr: evaluation of del(a0) + del(b0) - del(a0 + b0) where a0, b0 >= 8.
fn bratio_bcorr(a0: f64, b0: f64) -> f64 {
    const C0: f64 = 0.833333333333333e-01;
    const C1: f64 = -0.277777777760991e-02;
    const C2: f64 = 0.793650666825390e-03;
    const C3: f64 = -0.595202931351870e-03;
    const C4: f64 = 0.837308034031215e-03;
    const C5: f64 = -0.165322962780713e-02;
    let a = a0.min(b0);
    let b = a0.max(b0);
    let h = a / b;
    let c = h / (1.0 + h);
    let x = 1.0 / (1.0 + h);
    let x2 = x * x;
    let s3 = 1.0 + (x + x2);
    let s5 = 1.0 + (x + x2 * s3);
    let s7 = 1.0 + (x + x2 * s5);
    let s9 = 1.0 + (x + x2 * s7);
    let s11 = 1.0 + (x + x2 * s9);
    let mut t = crt_pow(1.0 / b, 2.0);
    let mut w = ((((C5 * s11 * t + C4 * s9) * t + C3 * s7) * t + C2 * s5) * t + C1 * s3) * t + C0;
    w *= c / b;
    t = crt_pow(1.0 / a, 2.0);
    (((((C5 * t + C4) * t + C3) * t + C2) * t + C1) * t + C0) / a + w
}

/// gsumln: evaluation of ln(gamma(a + b)) for 1 <= a <= 2 and 1 <= b <= 2.
fn bratio_gsumln(a: f64, b: f64) -> f64 {
    let x = a + b - 2.0;
    if x <= 0.25 {
        return bratio_gamln1(1.0 + x);
    }
    if x <= 1.25 {
        return bratio_gamln1(x) + bratio_alnrel(x);
    }
    bratio_gamln1(x - 1.0) + crt_log(x * (1.0 + x))
}

/// betaln: evaluation of the logarithm of the beta function.
pub(super) fn bratio_betaln(a0: f64, b0: f64) -> f64 {
    const E: f64 = 0.918938533204673e0;
    let mut a = a0.min(b0);
    let b = a0.max(b0);
    if a >= 8.0 {
        let w = bratio_bcorr(a, b);
        let h = a / b;
        let c = h / (1.0 + h);
        let u = -(a - 0.5) * crt_log(c);
        let v = b * bratio_alnrel(h);
        if u > v {
            return (((-0.5 * crt_log(b) + E) + w) - v) - u;
        }
        return (((-0.5 * crt_log(b) + E) + w) - u) - v;
    }
    if a >= 1.0 {
        // At a = 2, the recorded beta and F tails use the reduction arm.
        if a < 2.0 {
            if b <= 2.0 {
                return bratio_gamln(a) + bratio_gamln(b) - bratio_gsumln(a, b);
            }
            let w = 0.0;
            if b < 8.0 {
                return bratio_betaln_60(a, b, w);
            }
            return bratio_gamln(a) + bratio_algdiv(a, b);
        }
        // a >= 2
        if b > 1000.0 {
            let n = bratio_ftoi(a - 1.0);
            let mut w = 1.0;
            for _ in 0..n {
                a -= 1.0;
                w *= a / (1.0 + a / b);
            }
            return (crt_log(w) - n as f64 * crt_log(b)) + (bratio_gamln(a) + bratio_algdiv(a, b));
        }
        let n = bratio_ftoi(a - 1.0);
        let mut w = 1.0;
        for _ in 0..n {
            a -= 1.0;
            let h = a / b;
            w *= h / (1.0 + h);
        }
        let w = crt_log(w);
        if b >= 8.0 {
            return w + bratio_gamln(a) + bratio_algdiv(a, b);
        }
        return bratio_betaln_60(a, b, w);
    }
    // a < 1
    if b >= 8.0 {
        return bratio_gamln(a) + bratio_algdiv(a, b);
    }
    bratio_gamln(a) + (bratio_gamln(b) - bratio_gamln(a + b))
}

fn bratio_betaln_60(a: f64, b0: f64, w: f64) -> f64 {
    let n = bratio_ftoi(b0 - 1.0);
    let mut z = 1.0;
    let mut b = b0;
    for _ in 0..n {
        b -= 1.0;
        z *= b / (a + b);
    }
    w + crt_log(z) + (bratio_gamln(a) + (bratio_gamln(b) - bratio_gsumln(a, b)))
}

/// `ln B(a, b)` as Excel 16.0.20527 forms it across all shape pairs (dc-6332.8, dc-j9k.54):
///
/// - `small == 1`: `-LN(large)`.
/// - `large <= 8`: `(GAMMALN(large) - GAMMALN(a + b)) + GAMMALN(small)`, each step stored.
/// - `small < 8, large > 8`: `(a + b)`-factored six-term stored PC64 form:
///   `(((GAMMALN(a) + (s(b) - s(a + b))) + 0.5 ln(1 + a/b)) + a) - a LN(a + b) - b ln(1 + a/b)`
///   (30/30 fresh Touchstone PDFs, 1,033/1,033 half-shape series rows, 23/30 integer 2..7 CDFs vs
///   16/30 Pochhammer).
/// - `small > 8, large > 8`: `((((-a ln(1 + b/a) - b ln(1 + a/b)) + ln sqrt(2 pi))
///   + 0.5 LN((a + b)/(a * b))) + s(small)) + (s(large) - s(a + b))` (200/200 frozen Touchstone
///   `ge8_bpser`, 288/288 full-bank `BETA.DIST` `bpser`, 675/675 inferred `ln B` targets; `cx5`, `dc-7me49`).
///
/// Falls back to [`bratio_betaln`] only if the direct form overflows to non-finite.
pub(crate) fn excel_ln_beta(a: f64, b: f64) -> f64 {
    use crate::ported::discrete_dist::stirling_error;
    use crate::ported::excel_numeric::{
        excel_log, excel_log1p_times, excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_sub,
        gammaln_excel,
    };
    const LN_SQRT_2PI: f64 = 0.918_938_533_204_672_8;
    let (small, large) = if a <= b { (a, b) } else { (b, a) };
    if small == 1.0 {
        return -excel_log(large);
    }
    if large <= 8.0 {
        return excel_x87_add(
            excel_x87_sub(gammaln_excel(large), gammaln_excel(excel_x87_add(a, b))),
            gammaln_excel(small),
        );
    }
    let ab = excel_x87_add(small, large);
    let ds = excel_x87_sub(stirling_error(large), stirling_error(ab));
    // Excel 16.0.20625 (fc8, dc-7me49): a smaller shape of exactly 8 still takes this form (BINOM.DIST(7 and 12,
    // 20, 0.95, TRUE) differed by 12 ULP with the Stirling-pair form below).
    if small <= 8.0 {
        let h = excel_x87_div(small, large);
        let s = excel_x87_add(gammaln_excel(small), ds);
        let s = excel_x87_add(s, excel_log1p_times(0.5, h));
        let s = excel_x87_add(s, small);
        let s = excel_x87_sub(s, excel_x87_mul(small, excel_log(ab)));
        let s = excel_x87_sub(s, excel_log1p_times(large, h));
        return if s.is_finite() {
            s
        } else {
            bratio_betaln(a, b)
        };
    }
    let alp = excel_log1p_times(small, excel_x87_div(large, small));
    let blp = excel_log1p_times(large, excel_x87_div(small, large));
    let norm = excel_x87_mul(
        0.5,
        excel_log(excel_x87_div(ab, excel_x87_mul(small, large))),
    );
    let s = excel_x87_add(
        excel_x87_add(
            excel_x87_add(
                excel_x87_add(excel_x87_sub(-alp, blp), LN_SQRT_2PI),
                norm,
            ),
            stirling_error(small),
        ),
        ds,
    );
    if s.is_finite() {
        s
    } else {
        bratio_betaln(a, b)
    }
}

/// bpser: power series expansion for Ix(a, b) when b <= 1 or b*x <= 0.7.
fn bratio_bpser(a: f64, b: f64, x: f64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    crate::ported::excel_numeric::excel_beta_power_series(a, b, x, excel_ln_beta(a, b))
}

/// The recurrence and continued fraction select the density on the same
/// side (dc-v6m2c, dc-m0wqw). Near one, subtracting x from one can lose
/// bits of the caller's y. Exchange the shapes as well as the coordinates
/// so the small argument enters LN in the fractional-shape recurrence.
fn bratio_density(x: f64, y: f64, a: f64, b: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::discrete_dist::beta_density_checked;
    if x > 0.99 {
        beta_density_checked(y, b, a)
    } else {
        beta_density_checked(x, a, b)
    }
}

/// bup: Ix(a, b) - Ix(a+n, b) evaluated for n a positive integer.
fn bratio_bup(a: f64, b: f64, x: f64, y: f64, n: i32, eps: f64) -> f64 {
    use crate::ported::excel_numeric::excel_x87_mul;
    let apb = a + b;
    let ap1 = a + 1.0;
    let mut mu: i32 = 0;
    let mut d = 1.0;
    if !(n == 1 || a < 1.0) {
        if apb >= 1.1 * ap1 {
            mu = bratio_ftoi(bratio_exparg(1).abs());
            let k = bratio_ftoi(bratio_exparg(0));
            if k < mu {
                mu = k;
            }
            let t = mu as f64;
            d = crate::ported::excel_numeric::excel_exp(-t);
        }
    }
    let bp = match bratio_density(x, y, a, b)
        .ok()
        .filter(|density| density.is_finite())
    {
        // Excel's own form has no scaling by exp(mu).
        Some(density) => {
            use crate::ported::excel_numeric::{excel_beta_up_sum, excel_x87_div};
            // Excel flushes a subnormal beta density before multiplying by `scale = x * y / a`
            // (dc-j9k.45.1: verified to 1 ULP across 9 independent `b0 < 0.25` transitions where
            // `scale > 1` would otherwise magnify a subnormal density into a normal first term,
            // including `a = 1015, b = 2.001` where `exp(stored)` is normal and `density` is subnormal).
            // Each flush below leaves a zero that still multiplies the shift sum: a sum whose
            // coefficients overflowed then makes the zero NaN, #NUM! (dc-j9k.821: NEGBINOM.DIST(34,
            // 2^52, p, TRUE) for p from 0.02 to the swap at lambda = 0, density normal, subnormal or 0).
            let density = crate::ported::beta_gamma_stats_family::flush_subnormal(density);
            let xy = excel_x87_mul(x, y);
            d = 1.0;
            // The division store flushes before the density multiplier.
            // At the minimum normal coordinate it leaves the bgrat seed zero.
            let scale = crate::ported::beta_gamma_stats_family::flush_subnormal(excel_x87_div(xy, a));
            // Excel flushes the stored first term `(x * y / a) * density` before
            // the recurrence (dc-iuwct.63: measured at b0 = 0.5, 0.1, 0.01 where
            // `x * y * density` is already subnormal while `first` is normal).
            let first = crate::ported::beta_gamma_stats_family::flush_subnormal(excel_x87_mul(scale, density));
            // One finite-recurrence sum for every `n >= 2` (dc-j9k.55, dc-j9k.45; lane lb1): the
            // twenty-step shift before bgrat (b <= 1) and the b-reduction loop (b > 1) share it.
            // Coefficients are stored binary64; the terms up to TOMS 708's largest term are a
            // binary64 Horner evaluation and the later ones are stored products
            // c_i * exp(i ln x) added forward.
            if n >= 2 {
                let sum = excel_beta_up_sum(a, b, x, y, n);
                // A zero first term times a sum whose coefficients overflowed is 0 * Inf = NaN, which
                // the callers answer #NUM! (BETA.DIST(x, 4.5e15, 38, TRUE) for any x, Excel 16.0.20625).
                return excel_x87_mul(first, sum);
            }
            first
        }
        None => bratio_brcmp1(mu, a, b, x, y) / a,
    };
    if n == 1 || bp == 0.0 {
        return bp;
    }
    let nm1 = n - 1;
    let mut w = d;
    let mut k: i32 = 0;
    if b > 1.0 {
        if y > 1.0e-4 {
            let r = (b - 1.0) * x / y - a;
            if r >= 1.0 {
                k = nm1;
                let t = nm1 as f64;
                if r < t {
                    k = bratio_ftoi(r);
                }
            }
        } else {
            k = nm1;
        }
    }
    for i in 1..=k {
        let l = (i - 1) as f64;
        d = excel_x87_mul(((apb + l) / (ap1 + l)) * x, d);
        w += d;
    }
    if k != nm1 {
        for i in (k + 1)..=nm1 {
            let l = (i - 1) as f64;
            d = excel_x87_mul(((apb + l) / (ap1 + l)) * x, d);
            w += d;
            if d <= eps * w {
                break;
            }
        }
    }
    // The recurrence and its final product have measured binary64 stores from PC64.
    excel_x87_mul(bp, w)
}

/// brcomp: evaluation of x^a * y^b / beta(a, b).
fn bratio_brcomp(a: f64, b: f64, x: f64, y: f64) -> f64 {
    const CONST: f64 = 0.398942280401433e0;
    if x == 0.0 || y == 0.0 {
        return 0.0;
    }
    let a0 = a.min(b);
    if a0 >= 8.0 {
        let (h, x0, y0, lambda_);
        if a > b {
            h = b / a;
            x0 = 1.0 / (1.0 + h);
            y0 = h / (1.0 + h);
            lambda_ = (a + b) * y - b;
        } else {
            h = a / b;
            x0 = h / (1.0 + h);
            y0 = 1.0 / (1.0 + h);
            lambda_ = a - (a + b) * x;
        }
        let mut e = -lambda_ / a;
        let u = if e.abs() > 0.6 {
            e - crt_log(x / x0)
        } else {
            bratio_rlog1(e)
        };
        e = lambda_ / b;
        let v = if e.abs() > 0.6 {
            e - crt_log(y / y0)
        } else {
            bratio_rlog1(e)
        };
        let z = crate::ported::excel_numeric::excel_exp(-(a * u + b * v));
        return CONST
            * (b * x0).sqrt()
            * z
            * crate::ported::excel_numeric::excel_exp(-bratio_bcorr(a, b));
    }

    let lnx;
    let lny;
    if x > 0.375 {
        if y > 0.375 {
            lnx = crt_log(x);
            lny = crt_log(y);
        } else {
            lnx = bratio_alnrel(-y);
            lny = crt_log(y);
        }
    } else {
        lnx = crt_log(x);
        lny = bratio_alnrel(-x);
    }
    let mut z = a * lnx + b * lny;
    if a0 >= 1.0 {
        z -= bratio_betaln(a, b);
        return crate::ported::excel_numeric::excel_exp(z);
    }
    let mut b0 = a.max(b);
    if b0 >= 8.0 {
        let u = bratio_gamln1(a0) + bratio_algdiv(a0, b0);
        return a0 * crate::ported::excel_numeric::excel_exp(z - u);
    }
    if b0 > 1.0 {
        let mut u = bratio_gamln1(a0);
        let n = bratio_ftoi(b0 - 1.0);
        if n >= 1 {
            let mut c = 1.0;
            for _ in 0..n {
                b0 -= 1.0;
                c *= b0 / (a0 + b0);
            }
            u = crt_log(c) + u;
        }
        z -= u;
        b0 -= 1.0;
        let apb = a0 + b0;
        let t;
        if apb > 1.0 {
            let uu = a0 + b0 - 1.0;
            t = (1.0 + bratio_gam1(uu)) / apb;
        } else {
            t = 1.0 + bratio_gam1(apb);
        }
        return a0 * crate::ported::excel_numeric::excel_exp(z) * (1.0 + bratio_gam1(b0)) / t;
    }
    let br = crate::ported::excel_numeric::excel_exp(z);
    if br == 0.0 {
        return br;
    }
    let apb = a + b;
    let zz;
    if apb > 1.0 {
        let u = a + b - 1.0;
        zz = (1.0 + bratio_gam1(u)) / apb;
    } else {
        zz = 1.0 + bratio_gam1(apb);
    }
    let c = (1.0 + bratio_gam1(a)) * (1.0 + bratio_gam1(b)) / zz;
    br * (a0 * c) / (1.0 + a0 / b0)
}

/// brcmp1: evaluation of exp(mu) * x^a * y^b / beta(a, b).
fn bratio_brcmp1(mu: i32, a: f64, b: f64, x: f64, y: f64) -> f64 {
    const CONST: f64 = 0.398942280401433e0;
    let a0 = a.min(b);
    if a0 >= 8.0 {
        let (h, x0, y0, lambda_);
        if a > b {
            h = b / a;
            x0 = 1.0 / (1.0 + h);
            y0 = h / (1.0 + h);
            lambda_ = (a + b) * y - b;
        } else {
            h = a / b;
            x0 = h / (1.0 + h);
            y0 = 1.0 / (1.0 + h);
            lambda_ = a - (a + b) * x;
        }
        let mut e = -lambda_ / a;
        let u = if e.abs() > 0.6 {
            e - crt_log(x / x0)
        } else {
            bratio_rlog1(e)
        };
        e = lambda_ / b;
        let v = if e.abs() > 0.6 {
            e - crt_log(y / y0)
        } else {
            bratio_rlog1(e)
        };
        let z = bratio_esum(mu, -(a * u + b * v));
        return CONST
            * (b * x0).sqrt()
            * z
            * crate::ported::excel_numeric::excel_exp(-bratio_bcorr(a, b));
    }

    let lnx;
    let lny;
    if x > 0.375 {
        if y > 0.375 {
            lnx = crt_log(x);
            lny = crt_log(y);
        } else {
            lnx = bratio_alnrel(-y);
            lny = crt_log(y);
        }
    } else {
        lnx = crt_log(x);
        lny = bratio_alnrel(-x);
    }
    let mut z = a * lnx + b * lny;
    if a0 >= 1.0 {
        z -= bratio_betaln(a, b);
        return bratio_esum(mu, z);
    }
    let mut b0 = a.max(b);
    if b0 >= 8.0 {
        let u = bratio_gamln1(a0) + bratio_algdiv(a0, b0);
        return a0 * bratio_esum(mu, z - u);
    }
    if b0 > 1.0 {
        let mut u = bratio_gamln1(a0);
        let n = bratio_ftoi(b0 - 1.0);
        if n >= 1 {
            let mut c = 1.0;
            for _ in 0..n {
                b0 -= 1.0;
                c *= b0 / (a0 + b0);
            }
            u = crt_log(c) + u;
        }
        z -= u;
        b0 -= 1.0;
        let apb = a0 + b0;
        let t;
        if apb > 1.0 {
            let uu = a0 + b0 - 1.0;
            t = (1.0 + bratio_gam1(uu)) / apb;
        } else {
            t = 1.0 + bratio_gam1(apb);
        }
        return a0 * bratio_esum(mu, z) * (1.0 + bratio_gam1(b0)) / t;
    }
    let br = bratio_esum(mu, z);
    if br == 0.0 {
        return br;
    }
    let apb = a + b;
    let zz;
    if apb > 1.0 {
        let u = a + b - 1.0;
        zz = (1.0 + bratio_gam1(u)) / apb;
    } else {
        zz = 1.0 + bratio_gam1(apb);
    }
    let c = (1.0 + bratio_gam1(a)) * (1.0 + bratio_gam1(b)) / zz;
    br * (a0 * c) / (1.0 + a0 / b0)
}

/// bfrac: continued fraction expansion for Ix(a, b) when a, b > 1.
fn bratio_bfrac_checked(a: f64, b: f64, x: f64, y: f64) -> Result<f64, WorksheetErrorCode> {
    // The continued fraction evaluates the single-coordinate beta density while scaling by the
    // caller's stored `x * y` (dc-7me49: frozen Touchstone verification 0/60 -> 60/60 across
    // BINOM.DIST, NEGBINOM.DIST, BETA.DIST, F.DIST and F.DIST.RT).
    // Above 0.99, 1 - x cancels up to 53 bits for F/T callers, so
    // Excel reflects the density to `(y, 1 - y)` (dc-j9k.58, dc-m0wqw). A caller's stored
    // `x` can differ from `1 - y` and move the density's deviance at large shapes.
    // Intermediate #DIV/0! (series sum overflow) and #NUM! (deviance/shape overflow) propagate
    // directly (dc-j9k.571, dc-j9k.572); when the density itself overflows to +Inf or is NaN for
    // absorbed shapes above 0.99, retain the scaled beta prefactor.
    use crate::ported::excel_numeric::excel_x87_mul;
    let density = bratio_density(x, y, a, b)?;
    let raw_bf = excel_x87_mul(excel_x87_mul(x, y), density);
    let bf = if raw_bf.is_finite() {
        raw_bf
    } else {
        bratio_brcomp(a, b, x, y)
    };
    // Excel 16.0.20625 (Touchstone, dc-j9k.821): `bfrac` does not skip `excel_beta_fraction`
    // when `bf == 0`: Modified Lentz checks `|del - 1| <= 10 * EPS` on `iter = 0`, so huge `|b0|`
    // (including dc-j9k.662 near 2^1022 and the period-3 sawtooth at ~4.385e44) exits before
    // `iter = 1` with `0 * f = 0`, whereas smaller `|b0|` enters `iter = 1` and an overflowing
    // `nox` turns `0 * NaN` into `#NUM!`.
    Ok(crate::ported::excel_numeric::excel_beta_fraction(a, b, x, y, bf))
}

/// bgrat: asymptotic expansion for Ix(a, b) when a is larger than b. Adds the
/// expansion to `w`; returns `Ok((w_new, ierr))` or `Err(WorksheetErrorCode::Div0)` when
/// `gratio_checked(b, z)` overflows `excel_exp(gammaln_excel(b))` in `go200` (dc-ymjf.2.156).
fn bratio_bgrat_checked(
    a: f64,
    b: f64,
    x: f64,
    y: f64,
    w: f64,
) -> Result<(f64, i32), WorksheetErrorCode> {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul};

    // `DBL_MIN / f64::EPSILON = 2^-970`: below this, `eps * total` flushes to zero.
    const TWO_TO_MINUS_970: f64 = f64::from_bits(0x0350_0000_0000_0000);
    // One statement on the x87: both differences in the register, one store. Rounding the first
    // difference to binary64 on its own moves `bm1` by an ulp for some `b < 1/4`, and `nu` with it
    // when `a + bm1 / 2` is a tie (Excel 16.0.20625.20142, 80 of 80 frozen separators, dc-7me49).
    let bm1 = crate::ported::excel_numeric::excel_x87_sub_sub(b, 0.5, 0.5);
    // At large a the extended addition can round to a binary64 midpoint
    // before the store (Touchstone 16.0.20625.20142, dc-7me49).
    let nu = excel_x87_add(a, 0.5 * bm1);
    // Excel switches the logarithm at the stored 0.99 threshold for all b <= 1
    // (dc-j9k.58), consuming the companion coordinate above 0.99.
    let lnx = if x < 0.99 {
        crate::ported::excel_numeric::excel_log(x)
    } else {
        crate::ported::excel_numeric::excel_log1p_times(1.0, -y)
    };
    // Store the extended product before the gamma tail and correction use z
    // (Touchstone 16.0.20625.20142, dc-7me49).
    let z = excel_x87_mul(-nu, lnx);
    // Q(b, z): half-shape uses Excel's erf/erfc both directly and when seeded
    // by a finite recurrence (w > 0); unit shape uses exp(-z); all other
    // fractional shapes `b < 1` share Excel's unified `gratio_checked`
    // across both `z >= 1.1` (CF) and `z < 1.1` (cb11/cb23 `gratio` go200,
    // dc-i2wk3 / dc-ymjf.2.156). Evaluate Q(b, z) before the `r == 0` check so
    // `go200` `#DIV/0!` propagates and `r == 0` retains `exp(g) * q`.
    let q = if b == 0.5 {
        let root = crate::ported::excel_numeric::excel_sqrt_staged(z);
        if root <= 0.5 {
            0.5 + (0.5 - crate::ported::normal_dist_common::erf_approx(root))
        } else {
            crate::ported::normal_dist_common::erfc_upper(root)
        }
    } else if b == 1.0 {
        crate::ported::excel_numeric::excel_exp(-z)
    } else if z == 0.0 {
        1.0
    } else {
        gratio_checked(b, z)?.1
    };
    let r = if b * z == 0.0 {
        0.0
    } else {
        let mut r0 =
            b * (1.0 + bratio_gam1(b)) * crate::ported::excel_numeric::excel_exp(b * crt_log(z));
        r0 = r0
            * crate::ported::excel_numeric::excel_exp(a * lnx)
            * crate::ported::excel_numeric::excel_exp(0.5 * bm1 * lnx);
        if b < 1.0 {
            // Excel 16.0.20625.20142 (dc-zcdae, lane fbl4): `exp(b ln z - z - GAMMALN(b))` with the
            // log-gamma stored; the flush edge in `b` sits on the stored logarithm's grid.
            r0 = crate::ported::excel_numeric::excel_beta_bgrat_prefactor(
                b,
                z,
                crate::ported::excel_numeric::gammaln_excel(b),
            );
        } else if let Ok(dens) =
            crate::ported::beta_gamma_stats_family::gamma_dist_kernel(z, b, 1.0, false)
        {
            // The unit shape: `z` times the gamma density at `b`.
            r0 = z * dens;
        }
        // Excel stores a subnormal prefactor as zero (BETA.DIST at b = DBL_MIN, x > 0.95, 20625:
        // dc-j9k.782); with a subnormal shape `b` itself the unflushed prefactor decides instead
        // (dc-ymjf.2.156).
        if b >= f64::MIN_POSITIVE {
            crate::ported::beta_gamma_stats_family::flush_subnormal(r0)
        } else {
            r0
        }
    };
    if r == 0.0 && (q == 0.0 || !q.is_finite()) {
        // Excel 16.0.20625 (fc8, dc-j9k.676): only a unit shape flushes a normal seed below 2^-970.
        return Ok((if w < TWO_TO_MINUS_970 && (b == 1.0 || w.is_subnormal()) { 0.0 } else { w }, 1));
    }
    Ok(crate::ported::excel_numeric::excel_beta_bgrat(
        a, b, nu, lnx, z, r, q, w,
    ))
}

/// bratio_checked: evaluation of the incomplete beta function Ix(a, b), returning
/// `Ok((Ix(a, b), 1 - Ix(a, b)))` or the worksheet error code (`#DIV/0!` on subnormal
/// `a + b` division or `gratio go200` overflow, `#NUM!` on domain errors; dc-ymjf.2.156).
pub(crate) fn bratio_checked(a: f64, b: f64, x: f64, y: f64) -> Result<(f64, f64), WorksheetErrorCode> {
    let eps0 = bratio_spmpar1();
    let mut w;
    let mut w1 = 0.0; // read as the seed of the bgrat_150 branch
    if a < 0.0 || b < 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    if a == 0.0 && b == 0.0 {
        return Err(WorksheetErrorCode::Num);
    }
    if x < 0.0 || x > 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    if y < 0.0 || y > 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    let z = ((x + y) - 0.5) - 0.5;
    if z.abs() > 3.0 * eps0 {
        return Err(WorksheetErrorCode::Num);
    }
    if x == 0.0 {
        if a == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        return Ok((0.0, 1.0));
    }
    if y == 0.0 {
        if b == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        return Ok((1.0, 0.0));
    }
    if a == 0.0 {
        return Ok((1.0, 0.0));
    }
    if b == 0.0 {
        return Ok((0.0, 1.0));
    }
    let eps = eps0.max(1.0e-15);
    use crate::ported::excel_numeric::{
        excel_exp, excel_expm1_spilled, excel_log, excel_log1p_times, excel_x87_add as add,
        excel_x87_div as div, excel_x87_mul as mul, excel_x87_sub as sub,
    };
    // Excel 20527's half/half integral is the arcsine graph, with the
    // complementary coordinate at and above 0.9. Public controls also show that
    // this arm forms its own 1-x rather than retaining a wrapper's y.
    if a == 0.5 && b == 0.5 {
        use crate::ported::excel_numeric::excel_sqrt_staged;
        let coordinate = if x < 0.9 { x } else { sub(1.0, x) };
        let angle = crate::ported::asin::asin_kernel(excel_sqrt_staged(coordinate)).unwrap_or(f64::NAN);
        let small = div(mul(2.0, angle), std::f64::consts::PI);
        // dc-cme2k: subtracting a small arcsine tail from 0.5 can hit a
        // binary64 midpoint in PC64. Store that difference before adding
        // the other half, as in the unit-shape arms below.
        let complement = add(0.5, sub(0.5, small));
        return Ok(if x < 0.9 {
            (small, complement)
        } else {
            (complement, small)
        });
    }
    // At the remote end of each unit-shape arm Excel forms the small tail
    // with the corrected exponential, then reflects around the stored half.
    if b == 1.0 {
        // Both sides consume the same stored a * LN(x). At x > 0.9 the
        // corrected exponential is published through the opposite tail.
        let exponent = mul(a, excel_log(x));
        // Excel 16.0.20625.20174 (pt9a, dc-hq2ec): a stored product that overflows is #NUM!
        // (BETA.DIST(0.1, 8e307, 1, TRUE)), where its exponential would give 0.
        if !exponent.is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        if x <= 0.9 {
            let w = excel_exp(exponent);
            return Ok((w, add(0.5, sub(0.5, w))));
        }
        let w1 = -excel_expm1_spilled(exponent);
        return Ok((add(0.5, sub(0.5, w1)), w1));
    }
    if a == 1.0 {
        if x >= 0.1 {
            // Like the half/half arcsine arm above, Excel's unit first-shape arm forms
            // its own stored `1 - x` rather than retaining a caller's second argument
            // (`F.TEST` / `FTEST` at `df2 = 2` and `FDIST` at `d2 = 2`; dc-j9k.641).
            let exponent = mul(b, excel_log(sub(1.0, x)));
            // The mirror of the overflow above: BETA.DIST(0.9, 1, 8e307, TRUE) is #NUM!.
            if !exponent.is_finite() {
                return Err(WorksheetErrorCode::Num);
            }
            let w1 = excel_exp(exponent);
            return Ok((add(0.5, sub(0.5, w1)), w1));
        }
        let w = -excel_expm1_spilled(excel_log1p_times(b, -x));
        return Ok((w, add(0.5, sub(0.5, w))));
    }
    // Excel 16.0.20527 (dc-ymjf.2.47, Touchstone): the tiny-shape quotient b / (a + b) is taken below
    // DBL_EPSILON^2 = 2^-104, not TOMS 708's 1e-3 * max(eps, 1e-15). BETA.DIST(0.5, a, a, TRUE) is
    // exactly 0.5 for a = next_down(2^-104) and the series' 0.5 + 14 ULP at 2^-104; from 2^-60 to 2^-104
    // the series' result, 0.5 - 37 ULP at a = 0x3b0b9f379eb88bd6. The larger shape decides:
    // (a, b) = (2^-104, 2^-110) is the series.
    if a.max(b) < eps0 * eps0 {
        // dc-1r22l: the shape sum and each quotient round through PC64
        // before the binary64 store. Even an exact sum can expose the
        // second rounding, e.g. b / (a + b) = 1 / 2731.
        let sum = add(a, b);
        // Excel 16.0.20625.20108 (dc-ymjf.2.156, 1-ULP bisected at
        // a = b = 0x0008_0000_0000_0000 -> 0.5 vs 0x0007_ffff_ffff_ffff -> #DIV/0!):
        // dividing by a subnormal `a + b` flushes the divisor to 0.0 -> #DIV/0!.
        if sum == 0.0 || sum.is_subnormal() {
            return Err(WorksheetErrorCode::Div0);
        }
        return Ok((div(b, sum), div(a, sum)));
    }

    let mut ind = 0;
    let mut a0 = a;
    let mut b0 = b;
    let mut x0 = x;
    let mut y0 = y;
    if a0.min(b0) <= 1.0 {
        // procedure for a0 <= 1 or b0 <= 1
        if x > 0.5 {
            ind = 1;
            a0 = b;
            b0 = a;
            x0 = y;
            y0 = x;
        }
        let branch: &str;
        if a0.max(b0) > 1.0 {
            if b0 <= 1.0 {
                branch = "bpser";
            } else if x0 >= 0.3 {
                branch = "bpser_sym";
            } else if x0 < 0.1 {
                let raw_xb = mul(x0, b0);
                let xb = if raw_xb.is_subnormal() { 0.0 } else { raw_xb };
                if xb == 0.0 {
                    return Err(WorksheetErrorCode::Num);
                }
                if excel_exp(mul(a0, excel_log(xb))) <= 0.7 {
                    branch = "bpser";
                } else if b0 > 15.0 {
                    branch = "bgrat_150";
                } else {
                    branch = "bup_140";
                }
            } else if b0 > 15.0 {
                branch = "bgrat_150";
            } else {
                branch = "bup_140";
            }
        } else if a0 >= 0.2_f64.min(b0) {
            branch = "bpser";
        } else if mul(a0, excel_log(x0)) < excel_log(0.9) {
            branch = "bpser";
        } else if x0 >= 0.3 {
            branch = "bpser_sym";
        } else {
            branch = "bup_140";
        }

        // Each complement is the x87 `0.5 + (0.5 - w)`, every step rounded to 64 bits and then stored,
        // as in the arms for both shapes above 1 (Excel 16.0.20625: T.DIST.RT(-2.97e-5, 2216397), whose
        // `0.5 - w1` lies 2^-67 below a binary64 midpoint, dc-rb5rt; full beta banks unchanged).
        match branch {
            "bpser" => {
                w = bratio_bpser(a0, b0, x0);
                w1 = add(0.5, sub(0.5, w));
            }
            "bpser_sym" => {
                w1 = bratio_bpser(b0, a0, y0);
                w = add(0.5, sub(0.5, w1));
            }
            "bup_140" => {
                let n = 20;
                w1 = bratio_bup(b0, a0, y0, x0, n, eps);
                // dc-zhkj7: adding 20 to a small shape can land on a
                // binary64 midpoint in PC64 before the store for bgrat.
                b0 = add(b0, n as f64);
                let (nw1, _ie) = bratio_bgrat_checked(b0, a0, y0, x0, w1)?;
                w1 = nw1;
                w = add(0.5, sub(0.5, w1));
            }
            "bgrat_150" => {
                let (nw1, _ie) = bratio_bgrat_checked(b0, a0, y0, x0, w1)?;
                w1 = nw1;
                w = add(0.5, sub(0.5, w1));
            }
            _ => unreachable!(),
        }
        if ind != 0 {
            std::mem::swap(&mut w, &mut w1);
        }
        return Ok((w, w1));
    }

    // Both shapes exceed one. The stored PC64 products decide the side at
    // the mean and the power-series boundary at b*x = 0.7. Excel routes
    // min(a0, b0) > 10_000 and lambda <= 0.03 * min(a0, b0) to basym
    // (dc-iuwct.52); smaller shapes and farther tails use bfrac.
    let mut lambda_ = if a >= b {
        sub(mul(add(a, b), y), b)
    } else {
        sub(a, mul(add(a, b), x))
    };
    if lambda_ < 0.0 {
        ind = 1;
        a0 = b;
        b0 = a;
        x0 = y;
        y0 = x;
        lambda_ = lambda_.abs();
    }
    let min_ab = a0.min(b0);
    let branch: &str;
    if b0 < 40.0 && mul(b0, x0) <= 0.7 {
        branch = "bpser";
    } else if b0 < 40.0 {
        branch = "bup_160";
    } else if min_ab > 10_000.0 && lambda_ <= mul(0.03, min_ab) {
        branch = "basym";
    } else {
        branch = "bfrac";
    }

    match branch {
        "bpser" => {
            w = bratio_bpser(a0, b0, x0);
        }
        "basym" => {
            w = crate::ported::excel_numeric::excel_beta_basym(a0, b0, lambda_, eps)
                .ok_or(WorksheetErrorCode::Num)?;
        }
        "bfrac" => {
            w = bratio_bfrac_checked(a0, b0, x0, y0)?;
        }
        "bup_160" => {
            // dc-r5av2: at DBL_MIN / EPSILON the gap to the previous
            // binary64 is still subnormal. Both arms include equality.
            const TWO_TO_MINUS_970: f64 = f64::from_bits(0x0350_0000_0000_0000);
            let mut n = bratio_ftoi(b0);
            b0 -= n as f64;
            if b0 == 0.0 {
                n -= 1;
                b0 = 1.0;
            }
            w = bratio_bup(b0, a0, y0, x0, n, eps);
            if x0 <= 0.7 {
                // The exponent correction can turn a normal product into a subnormal
                // series term. Flush it before adding to w or deciding to recover it
                // in the log domain (dc-0mkzl, dc-a5vur).
                let series = crate::ported::beta_gamma_stats_family::flush_subnormal(bratio_bpser(a0, b0, x0));
                if w > 0.0 && w <= TWO_TO_MINUS_970 && series == 0.0 {
                    w = crate::ported::excel_numeric::excel_beta_bup160_rescaled(
                        a0,
                        b0,
                        x0,
                        w,
                        excel_ln_beta(a0, b0),
                    );
                } else {
                    w = add(w, series);
                }
                if w.is_subnormal() {
                    w = 0.0;
                }
            } else {
                if a0 <= 15.0 {
                    let nn = 20;
                    w = add(w, bratio_bup(a0, b0, x0, y0, nn, eps));
                    a0 += nn as f64;
                }
                let (nw, ie) = bratio_bgrat_checked(a0, b0, x0, y0, w)?;
                // If bgrat discarded the tail, test the remaining seed
                // against the same boundary (dc-iuwct.63, dc-r5av2).
                // The bup_140 arm keeps the seed.
                w = if ie == 1 && nw <= TWO_TO_MINUS_970 { 0.0 } else { nw };
            }
        }
        _ => unreachable!(),
    }
    // These arms store the x87 subtraction before adding the other half.
    // The extended result can land on a binary64 midpoint (dc-7me49).
    w1 = add(0.5, sub(0.5, w));
    if ind != 0 {
        std::mem::swap(&mut w, &mut w1);
    }
    Ok((w, w1))
}

/// bratio: evaluation of the incomplete beta function Ix(a, b). Returns
/// (w, w1) = (Ix(a, b), 1 - Ix(a, b)). Domain errors (the Fortran ierr != 0
/// cases) return (NaN, NaN).
pub fn bratio(a: f64, b: f64, x: f64, y: f64) -> (f64, f64) {
    bratio_checked(a, b, x, y).unwrap_or((f64::NAN, f64::NAN))
}

/// [`bratio`] entry point retained for the F and t tail wrappers; `bratio_checked` itself
/// forms `1 - x` in the `a == 1` unit-shape arm across all callers (`dc-6332.8`, `dc-j9k.641`).
pub fn bratio_from_wrapper(a: f64, b: f64, x: f64, y: f64) -> (f64, f64) {
    bratio(a, b, x, y)
}

pub(crate) fn regularized_beta_checked(
    x: f64,
    a: f64,
    b: f64,
) -> Result<f64, WorksheetErrorCode> {
    if !(0.0..=1.0).contains(&x) || !(a > 0.0) || !(b > 0.0) {
        return Err(WorksheetErrorCode::Num);
    }
    if x == 0.0 {
        return Ok(0.0);
    }
    if x == 1.0 {
        return Ok(1.0);
    }
    // The extended subtraction can land on a binary64 midpoint before it stores
    // the companion coordinate (Touchstone Excel 16.0.20625.20142, dc-7me49).
    let y = crate::ported::excel_numeric::excel_x87_sub(1.0, x);
    let cdf = bratio_checked(a, b, x, y)?.0;
    if cdf.is_finite() {
        Ok(cdf)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

pub fn regularized_beta(x: f64, a: f64, b: f64) -> f64 {
    regularized_beta_checked(x, a, b).unwrap_or(f64::NAN)
}

pub fn bisect_inverse<F>(target: f64, lo: f64, hi: f64, f: F) -> f64
where
    F: Fn(f64) -> f64,
{
    // Excel publishes fully-converged roots of its own forward (W109 agent-C
    // verdict; the early-stop 4*EPS relative cutoff produced up to +1.9M-ULP
    // errors at small roots on the b14 corpora). Bisect on the float lattice
    // until lo and hi are adjacent doubles, maintaining f(lo) < target <= f(hi),
    // and publish hi.
    let key = |x: f64| -> i64 {
        let i = x.to_bits() as i64;
        if i < 0 { i64::MIN.wrapping_sub(i) } else { i }
    };
    let unkey = |k: i64| -> f64 {
        if k < 0 {
            f64::from_bits(i64::MIN.wrapping_sub(k) as u64)
        } else {
            f64::from_bits(k as u64)
        }
    };
    let mut lok = key(lo) as i128;
    let mut hik = key(hi) as i128;
    while hik - lok > 1 {
        let midk = lok + (hik - lok) / 2;
        if f(unkey(midk as i64)) >= target {
            hik = midk;
        } else {
            lok = midk;
        }
    }
    unkey(hik as i64)
}

/// Invert a forward surface on the float lattice, publishing the adjacent
/// point with the smaller residual and keeping the upper point on a tie.
/// The bracketing and calculation remain the existing inverse route.
pub fn bisect_inverse_closest<F>(target: f64, lo: f64, hi: f64, f: F) -> f64
where
    F: Fn(f64) -> f64,
{
    let upper = bisect_inverse(target, lo, hi, &f);
    let lower = upper.next_down();
    if lower >= lo && (target - f(lower)).abs() < (f(upper) - target).abs() {
        lower
    } else {
        upper
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Excel 20625 BETA.DIST(x, a, DBL_MIN, TRUE) at x = 0.976 and 0.9845 (dc-j9k.782, fzd4 probes bd2):
    /// the series arm `bgrat` sees `b z` below DBL_MIN, which Excel flushes to zero, so it keeps `r = 0`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_cdf_near_one_at_dbl_min_second_shape_flushes_subnormal_b_z() {
        let rows: &[(u64, u64, u64)] = &[
            (0x3fef3b645a1cac08, 0x3d719799812dea11, 0x028d1a94a200647c),
            (0x3fef810624dd2f1b, 0x3d719799812dea11, 0x028d1a94a2006917),
            (0x3fef3b645a1cac08, 0x3eb0c6f7a0b5ed8d, 0x014e8486399dcd42),
            (0x3fef810624dd2f1b, 0x3eb0c6f7a0b5ed8d, 0x014e84868396b547),
            (0x3fef3b645a1cac08, 0x3f847ae147ae147b, 0x0079c6316dca3726),
            (0x3fef810624dd2f1b, 0x3f847ae147ae147b, 0x0079cf7012381b92),
        ];
        let mut bad = Vec::new();
        for &(x, a, expected) in rows {
            let ours = regularized_beta(f64::from_bits(x), f64::from_bits(a), f64::MIN_POSITIVE).to_bits();
            if ours != expected {
                bad.push(format!("x={x:#x} a={a:#x} ours={ours:#x} excel={expected:#x}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Excel 16.0.20625.20142 through Touchstone (dc-65vvn, lane fbl2, 2026-12-05). BETA.DIST(x, a, b,
    /// TRUE) with b from DBL_MIN to about 1e4 DBL_MIN and x above 0.9465: when the asymptotic arm's
    /// own corrections, scaled by the prefactor, store below DBL_MIN and the total is below 2^-970,
    /// the answer is the seed (the 20-term recurrence sum; its limit at x -> 1 is the sum of
    /// 1/(a + i), 4.95935 b at a = 1/2). We answered 0, or the seed plus `q exp(g)`. The edge in b,
    /// bisected at five (x, a), sits where `u * sum(d_k j_k)` equals DBL_MIN to 1e-13. 925 of 928
    /// fresh rows (387 before; the other three are 1 ulp in the ordinary regime) and the 48 rows at
    /// b = DBL_MIN, x >= 0.99. The last four rows are controls at b = 1e6 and 1e12 DBL_MIN.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_65vvn_flushed_asymptotic_corrections_answer_the_seed() {
        let rows: &[(u64, u64, u64, u64)] = &[
            (0x3fefae7cfd2b9cfe, 0x3fe0000000000000, 0x0010000000000000, 0x0033135f572172de),
            (0x3fefdb380491c59f, 0x3fe0000000000000, 0x0010000000000000, 0x00337c3e5b1d0493),
            (0x3fefae7cfd2b9cfe, 0x3fb999999999999a, 0x0010000000000000, 0x004a6acc47430a66),
            (0x3fefdb380491c59f, 0x3fb999999999999a, 0x0010000000000000, 0x004a9f62a41c80a0),
            (0x3fefae7cfd2b9cfe, 0x3eb0c6f7a0b5ed8d, 0x0010000000000000, 0x014e8486b6b3dd6a),
            (0x3fefdb380491c59f, 0x3eb0c6f7a0b5ed8d, 0x0010000000000000, 0x014e8486eb53f5af),
            (0x3fefae7cfd2b9cfe, 0x3feccccccccccccd, 0x0010000000000000, 0x002ca4e1625b68ca),
            (0x3fefdb380491c59f, 0x3feccccccccccccd, 0x0010000000000000, 0x002d76047740620f),
            (0x3fef2dc0c826dfb5, 0x3fe0000000000000, 0x0020000000000000, 0x0041ffd671876a71),
            (0x3fef9e48919b07bc, 0x3fe0000000000000, 0x0020000000000000, 0x0042ee9abbbf3617),
            (0x3feee63d547555ba, 0x3fb999999999999a, 0x0020000000000000, 0x00599a2f6eddef3c),
            (0x3fef9aa4512cb1d6, 0x3fb999999999999a, 0x0020000000000000, 0x005a543999309e51),
            (0x3feee63d547555ba, 0x3eb0c6f7a0b5ed8d, 0x0020000000000000, 0x015e8485e5a12bf3),
            (0x3fef9aa4512cb1d6, 0x3eb0c6f7a0b5ed8d, 0x0020000000000000, 0x015e8486a01ab0b6),
            (0x3fef2dc0c826dfb5, 0x3feccccccccccccd, 0x0020000000000000, 0x003a81b83283f768),
            (0x3fef9e48919b07bc, 0x3feccccccccccccd, 0x0020000000000000, 0x003c5baacb6fda70),
            (0x3fee4d7bee46d33a, 0x3fe0000000000000, 0x0028000000000000, 0x0048a441ac85d2d6),
            (0x3fef963177ca00af, 0x3fe0000000000000, 0x0028000000000000, 0x004c4ab9c88f0ed3),
            (0x3fee45bb01e93185, 0x3fb999999999999a, 0x0028000000000000, 0x0062c9fc316e3949),
            (0x3fef8609796fd127, 0x3fb999999999999a, 0x0028000000000000, 0x0063adf2b0a7e8d3),
            (0x3fee45bb01e93185, 0x3eb0c6f7a0b5ed8d, 0x0028000000000000, 0x0166e3640217993c),
            (0x3fef8609796fd127, 0x3eb0c6f7a0b5ed8d, 0x0028000000000000, 0x0166e364e6d574b9),
            (0x3fee5d03bcb34b5f, 0x3feccccccccccccd, 0x0028000000000000, 0x0041b435351229b4),
            (0x3fef963177ca00af, 0x3feccccccccccccd, 0x0028000000000000, 0x004529b47b5a9255),
            (0x3fee4d7bee46d33a, 0x3fe0000000000000, 0x0030000000000000, 0x00506d811dae8db1),
            (0x3fef963177ca00af, 0x3fe0000000000000, 0x0030000000000000, 0x0052dc7bdb0a0b30),
            (0x3fee45bb01e93185, 0x3fb999999999999a, 0x0030000000000000, 0x00690d5041e84e1e),
            (0x3fef8609796fd127, 0x3fb999999999999a, 0x0030000000000000, 0x006a3d439635383f),
            (0x3fee45bb01e93185, 0x3eb0c6f7a0b5ed8d, 0x0030000000000000, 0x016e8485581f7916),
            (0x3fef8609796fd127, 0x3eb0c6f7a0b5ed8d, 0x0030000000000000, 0x016e8486891c9dbd),
            (0x3fee5d03bcb34b5f, 0x3feccccccccccccd, 0x0030000000000000, 0x00479af19c18393d),
            (0x3fef963177ca00af, 0x3feccccccccccccd, 0x0030000000000000, 0x004c379b4f236fb9),
            (0x3fee4d7bee46d33a, 0x3fe0000000000000, 0x0044000000000000, 0x006488e1651a30d1),
            (0x3fef963177ca00af, 0x3fe0000000000000, 0x0044000000000000, 0x0067939ad1cc8da4),
            (0x3fee45bb01e93185, 0x3fb999999999999a, 0x0044000000000000, 0x007f50a452626131),
            (0x3fef8609796fd127, 0x3fb999999999999a, 0x0044000000000000, 0x0080664a3de142eb),
            (0x3fefae147ae147ae, 0x3fe0000000000000, 0x0010000000000000, 0x0033127035db6150),
            (0x3feffffffff24190, 0x3fe0000000000000, 0x0010000000000000, 0x0033d65ee857e81b),
            (0x3fefffeb074a771d, 0x3fb999999999999a, 0x0010000000000000, 0x004acc6303f22d48),
            (0x3feffbe76c8b4396, 0x3fe8000000000000, 0x0010000000000000, 0x00305628e14a542d),
            (0x3fefae147ae147ae, 0x3e7ad7f29abcaf48, 0x0010000000000000, 0x018312d06b63beba),
            (0x3feffffffff24190, 0x3e7ad7f29abcaf48, 0x0010000000000000, 0x018312d071871591),
            (0x3fefffeb074a771d, 0x3feccccccccccccd, 0x0010000000000000, 0x002e29b3854f7cac),
            (0x3feffbe76c8b4396, 0x3fd0000000000000, 0x0010000000000000, 0x003ccd8da41d3b6c),
            (0x3fedfc74e7ab4084, 0x3fe0000000000000, 0x014e848000000000, 0x39961c438e6118cb),
            (0x3fef5dc99badec5b, 0x3fb999999999999a, 0x014e848000000000, 0x018a3a236dcf6d2b),
            (0x3fefd7246927d28b, 0x3eb0c6f7a0b5ed8d, 0x014e848000000000, 0x028d1a9ebbd8f2a2),
            (0x3fee978807f10233, 0x3fe0000000000000, 0x028d1a94a2000000, 0x02b0533e86b828db),
        ];
        let mut bad = Vec::new();
        for &(x, a, b, expected) in rows {
            let ours = regularized_beta(f64::from_bits(x), f64::from_bits(a), f64::from_bits(b)).to_bits();
            if ours != expected {
                bad.push(format!("x={x:#x} a={a:#x} b={b:#x} ours={ours:#x} excel={expected:#x}"));
            }
        }
        assert!(bad.is_empty(), "{} of {} rows differ\n{}", bad.len(), rows.len(), bad.join("\n"));
    }


    /// Excel 16.0.20625.20142 through Touchstone (dc-zcdae, lane fbl4, 2026-12-05). The edge in `b`
    /// where BETA.DIST(x, a, b, TRUE) stops answering the 20-term seed, bisected to adjacent doubles
    /// at 455 (x, a): 56 pairs here (the seed at the lower `b`, the seed plus the arm at the upper).
    /// The edge does not move over 24 adjacent `x` and then steps by 512 units of 2^-1074: a grid of
    /// 2^-43, the spacing of doubles near ln(DBL_MIN). All 455 edges sit on a rounding boundary of
    /// the stored `LN(b)` (GAMMALN(b) for tiny `b`): the prefactor is `exp(b ln z - z - GAMMALN(b))`.
    /// At x >= 0.999 the edge also needs the sixth correction, 5e-14 of the corrections' own sum and
    /// 1.5e-18 of the whole sum: the series stops on its own sum. 910 of 910 edge rows (455 before).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zcdae_flush_edge_sits_on_the_stored_log_gamma_grid() {
        let rows: &[(u64, u64, u64, u64)] = &[
            (0x3fef5c28f5c28f5c, 0x3fe0000000000000, 0x00e40329c3e12de2, 0x0106fa4b5a6e8e72),
            (0x3fef5c28f5c28f5c, 0x3fe0000000000000, 0x00e40329c3e12de3, 0x010a751bf8431eec),
            (0x3fee6a7ef9db22d1, 0x3fe0000000000000, 0x00e9b22a3fed664a, 0x010aadf3edda5916),
            (0x3fee6a7ef9db22d1, 0x3fe0000000000000, 0x00e9b22a3fed664b, 0x010c0d6cfe422ffa),
            (0x3feff7ced916872b, 0x3fe0000000000000, 0x00e2c30c23162f68, 0x01072b161ecaf8fc),
            (0x3feff7ced916872b, 0x3fe0000000000000, 0x00e2c30c23162f69, 0x0113735946aa98a2),
            (0x3fef5c28f5c28f5c, 0x3fb999999999999a, 0x00e32d06fb50380a, 0x011f3c6282dffbb6),
            (0x3fef5c28f5c28f5c, 0x3fb999999999999a, 0x00e32d06fb50380b, 0x012077bde7beab68),
            (0x3fef5c28f5c28f5c, 0x3feccccccccccccd, 0x00e4de8bc1ac7bcb, 0x0101c44f4a676f6b),
            (0x3fef5c28f5c28f5c, 0x3feccccccccccccd, 0x00e4de8bc1ac7bcc, 0x010553afeb60197a),
            (0x3feff80000000000, 0x3fe0000000000000, 0x00e2c300f1bfed6b, 0x01072b971d5e82b9),
            (0x3feff80000000000, 0x3fe0000000000000, 0x00e2c300f1bfed6c, 0x0113818be795988f),
            (0x3fefe80000000000, 0x3fe0000000000000, 0x00e2ca10e3abde83, 0x0107062781790df2),
            (0x3fefe80000000000, 0x3fe0000000000000, 0x00e2ca10e3abde84, 0x0110f3affa119126),
            (0x3fefd80000000000, 0x3fe0000000000000, 0x00e2d7c4736bae28, 0x0106e9746c0b0cc3),
            (0x3fefd80000000000, 0x3fe0000000000000, 0x00e2d7c4736bae29, 0x010f96d7aa5cc41b),
            (0x3fefc80000000000, 0x3fe0000000000000, 0x00e2ebbc41bde1cd, 0x0106d4d7cf2d4f7c),
            (0x3fefc80000000000, 0x3fe0000000000000, 0x00e2ebbc41bde1ce, 0x010e1fc03a6d1476),
            (0x3fefb80000000000, 0x3fe0000000000000, 0x00e305a8ab11bdc6, 0x0106c7c3a12f996d),
            (0x3fefb80000000000, 0x3fe0000000000000, 0x00e305a8ab11bdc7, 0x010d15e1b69000c5),
            (0x3fefa80000000000, 0x3fe0000000000000, 0x00e325477434f82b, 0x0106c1be2edd1a5d),
            (0x3fefa80000000000, 0x3fe0000000000000, 0x00e325477434f82c, 0x010c4f275dadd2e6),
            (0x3fef980000000000, 0x3fe0000000000000, 0x00e34a61e5f43059, 0x0106c25f1b822db0),
            (0x3fef980000000000, 0x3fe0000000000000, 0x00e34a61e5f4305a, 0x010bb694a53dd586),
            (0x3fef880000000000, 0x3fe0000000000000, 0x00e374cb40c240f4, 0x0106c94ceab70714),
            (0x3fef880000000000, 0x3fe0000000000000, 0x00e374cb40c240f5, 0x010b4022180a8520),
            (0x3fef780000000000, 0x3fe0000000000000, 0x00e3a45f76c38884, 0x0106d63af83da0b9),
            (0x3fef780000000000, 0x3fe0000000000000, 0x00e3a45f76c38885, 0x010ae415d9f2a89e),
            (0x3fef680000000000, 0x3fe0000000000000, 0x00e3d9021e8d51a1, 0x0106e8e7c873dd4b),
            (0x3fef680000000000, 0x3fe0000000000000, 0x00e3d9021e8d51a2, 0x010a9d9904abef2a),
            (0x3fef580000000000, 0x3fe0000000000000, 0x00e4129d93e6068b, 0x0107011ba08a178d),
            (0x3fef580000000000, 0x3fe0000000000000, 0x00e4129d93e6068c, 0x010a68fe3c45694d),
            (0x3fef480000000000, 0x3fe0000000000000, 0x00e451223e18a9d9, 0x01071ea7593f224f),
            (0x3fef480000000000, 0x3fe0000000000000, 0x00e451223e18a9da, 0x010a43a7d598aeba),
            (0x3fef380000000000, 0x3fe0000000000000, 0x00e49485f52cdc8f, 0x01074163619f9eb5),
            (0x3fef380000000000, 0x3fe0000000000000, 0x00e49485f52cdc90, 0x010a2b9e15152e8c),
            (0x3fef280000000000, 0x3fe0000000000000, 0x00e4dcc380ae9582, 0x0107692ee964f51e),
            (0x3fef280000000000, 0x3fe0000000000000, 0x00e4dcc380ae9583, 0x010a1f5d69be433c),
            (0x3fef180000000000, 0x3fe0000000000000, 0x00e529da2bbe0d85, 0x010795ef2c36ad89),
            (0x3fef180000000000, 0x3fe0000000000000, 0x00e529da2bbe0d86, 0x010a1dda75f31de6),
            (0x3fef080000000000, 0x3fe0000000000000, 0x00e57bcd6af3d3aa, 0x0107c78ed85c5ed1),
            (0x3fef080000000000, 0x3fe0000000000000, 0x00e57bcd6af3d3ab, 0x010a25eb11f2719b),
            (0x3feef80000000000, 0x3fe0000000000000, 0x00e5d2a4914c2f86, 0x0107fdfd8c745f79),
            (0x3feef80000000000, 0x3fe0000000000000, 0x00e5d2a4914c2f87, 0x010a36e78614807a),
            (0x3feee80000000000, 0x3fe0000000000000, 0x00e62e6a91d1608d, 0x0108392f6892f632),
            (0x3feee80000000000, 0x3fe0000000000000, 0x00e62e6a91d1608e, 0x010a50345fd857af),
            (0x3feed80000000000, 0x3fe0000000000000, 0x00e68f2dcc26c4fd, 0x0108791cafd4572e),
            (0x3feed80000000000, 0x3fe0000000000000, 0x00e68f2dcc26c4fe, 0x010a715395854e33),
            (0x3feec80000000000, 0x3fe0000000000000, 0x00e6f4ffe26c0e83, 0x0108bdc177f0ffa8),
            (0x3feec80000000000, 0x3fe0000000000000, 0x00e6f4ffe26c0e84, 0x010a99ded1e1e3b1),
            (0x3feeb80000000000, 0x3fe0000000000000, 0x00e75ff59734cb1f, 0x0109071d64d00154),
            (0x3feeb80000000000, 0x3fe0000000000000, 0x00e75ff59734cb20, 0x010ac98327041f36),
            (0x3feea80000000000, 0x3fe0000000000000, 0x00e7d026b288a626, 0x010955336e6a6b66),
            (0x3feea80000000000, 0x3fe0000000000000, 0x00e7d026b288a627, 0x010affd9bc73bb2c),
            (0x3fee980000000000, 0x3fe0000000000000, 0x00e845aded0e6e6f, 0x0109a809af9a45d7),
            (0x3fee980000000000, 0x3fe0000000000000, 0x00e845aded0e6e70, 0x010b3ce8dce97fbf),
            (0x3fee880000000000, 0x3fe0000000000000, 0x00e8c0a8e0aa0908, 0x0109ffa93caaa860),
            (0x3fee880000000000, 0x3fe0000000000000, 0x00e8c0a8e0aa0909, 0x010b806bb5580e0e),
            (0x3fee780000000000, 0x3fe0000000000000, 0x00e94137fdf3e6b2, 0x010a5c1e00ae07b5),
            (0x3fee780000000000, 0x3fe0000000000000, 0x00e94137fdf3e6b3, 0x010bca41b23fc5a0),
            (0x3fee680000000000, 0x3fe0000000000000, 0x00e9c77e860b23b6, 0x010abd76a0c8955a),
            (0x3fee680000000000, 0x3fe0000000000000, 0x00e9c77e860b23b7, 0x010c1a52cd25f768),
            (0x3fee580000000000, 0x3fe0000000000000, 0x00ea53a28858599e, 0x010b23c464bd0fa9),
            (0x3fee580000000000, 0x3fe0000000000000, 0x00ea53a28858599f, 0x010c708e832f7782),
            (0x3fef5c28f5c28f5c, 0x3fe0000000000000, 0x00e40329c3e12de2, 0x0106fa4b5a6e8e72),
            (0x3fef5c28f5c28f5c, 0x3fe0000000000000, 0x00e40329c3e12de3, 0x010a751bf8431eec),
            (0x3fef580000000000, 0x3fc0000000000000, 0x00e348a17813fec0, 0x011a7cfbb8375c12),
            (0x3fef580000000000, 0x3fc0000000000000, 0x00e348a17813fec1, 0x011c278946614a88),
            (0x3fef580000000000, 0x3fd0000000000000, 0x00e38b715ce1465a, 0x0110b294e929d652),
            (0x3fef580000000000, 0x3fd0000000000000, 0x00e38b715ce1465b, 0x011260446d4b210e),
            (0x3fef580000000000, 0x3fd8000000000000, 0x00e3cec5426c2b92, 0x010a94e8bef028ab),
            (0x3fef580000000000, 0x3fd8000000000000, 0x00e3cec5426c2b93, 0x010df68a48efc690),
            (0x3fef580000000000, 0x3fe0000000000000, 0x00e4129d93e6068b, 0x0107011ba08a178d),
            (0x3fef580000000000, 0x3fe0000000000000, 0x00e4129d93e6068c, 0x010a68fe3c45694d),
            (0x3fef580000000000, 0x3fe4000000000000, 0x00e456fabd13424e, 0x0104bf3e4086c564),
            (0x3fef580000000000, 0x3fe4000000000000, 0x00e456fabd13424f, 0x01082d60784c7515),
            (0x3fef580000000000, 0x3fe8000000000000, 0x00e49bdd2a4b6360, 0x01032a6e28201b8f),
            (0x3fef580000000000, 0x3fe8000000000000, 0x00e49bdd2a4b6361, 0x01069ece80adcd4a),
            (0x3fef580000000000, 0x3fec000000000000, 0x00e4e14548791fec, 0x0101fb30dbfc087c),
            (0x3fef580000000000, 0x3fec000000000000, 0x00e4e14548791fed, 0x010575cdd49cb515),
            (0x3fef580000000000, 0x3fe4000000000000, 0x00e456fabd13424e, 0x0104bf3e4086c564),
            (0x3fef580000000000, 0x3fe4000000000000, 0x00e456fabd13424f, 0x01082d60784c7515),
            (0x3fef580000000000, 0x3fe4000000000001, 0x00e456fabd13424e, 0x0104bf3e4086c564),
            (0x3fef580000000000, 0x3fe4000000000001, 0x00e456fabd13424f, 0x01082d60784c7515),
            (0x3fef580000000000, 0x3fe4000000000002, 0x00e456fabd13424e, 0x0104bf3e4086c563),
            (0x3fef580000000000, 0x3fe4000000000002, 0x00e456fabd13424f, 0x01082d60784c7514),
            (0x3fee6a7ef9db22d1, 0x3fe0000000000000, 0x00e9b22a3fed664a, 0x010aadf3edda5916),
            (0x3fee6a7ef9db22d1, 0x3fe0000000000000, 0x00e9b22a3fed664b, 0x010c0d6cfe422ffa),
            (0x3feff7ced916872b, 0x3fe0000000000000, 0x00e2c30c23162f68, 0x01072b161ecaf8fc),
            (0x3feff7ced916872b, 0x3fe0000000000000, 0x00e2c30c23162f69, 0x0113735946aa98a2),
            (0x3feff7ced9168871, 0x3fe0000000000000, 0x00e2c30c23162f68, 0x01072b161ecafcae),
            (0x3feff7ced9168871, 0x3fe0000000000000, 0x00e2c30c23162f69, 0x0113735946aaf5fd),
            (0x3fef5c28f5c28f5c, 0x3fb999999999999a, 0x00e32d06fb50380a, 0x011f3c6282dffbb6),
            (0x3fef5c28f5c28f5c, 0x3fb999999999999a, 0x00e32d06fb50380b, 0x012077bde7beab68),
            (0x3fef5c28f5c28f5c, 0x3feccccccccccccd, 0x00e4de8bc1ac7bcb, 0x0101c44f4a676f6b),
            (0x3fef5c28f5c28f5c, 0x3feccccccccccccd, 0x00e4de8bc1ac7bcc, 0x010553afeb60197a),
            (0x3feeb851eb851eb8, 0x3fd3333333333333, 0x00e6d15e950d6d3d, 0x011092244bcc0d7e),
            (0x3feeb851eb851eb8, 0x3fd3333333333333, 0x00e6d15e950d6d3e, 0x0111718c5cb59058),
            (0x3feeb851eb851ec6, 0x3fd3333333333333, 0x00e6d15e950d6d3d, 0x011092244bcc0d91),
            (0x3feeb851eb851ec6, 0x3fd3333333333333, 0x00e6d15e950d6d3e, 0x0111718c5cb5907a),
            (0x3fefff2e48e8a71e, 0x3fe0000000000000, 0x00e2c21b95b0fa37, 0x01073f6dd2f50373),
            (0x3fefff2e48e8a71e, 0x3fe0000000000000, 0x00e2c21b95b0fa38, 0x0118d8be49a9be9f),
            (0x3fefff2e48e8b3a4, 0x3fe0000000000000, 0x00e2c21b95b0fa37, 0x01073f6dd2f5281d),
            (0x3fefff2e48e8b3a4, 0x3fe0000000000000, 0x00e2c21b95b0fa38, 0x0118d8be49cd9786),
            (0x3fefff2e48e8c02a, 0x3fe0000000000000, 0x00e2c21b95b0fa37, 0x01073f6dd2f54cc8),
            (0x3fefff2e48e8c02a, 0x3fe0000000000000, 0x00e2c21b95b0fa38, 0x0118d8be49f1706e),
            (0x3fefff2e48e8ccb0, 0x3fe0000000000000, 0x00e2c21b95b0fa37, 0x01073f6dd2f57176),
            (0x3fefff2e48e8ccb0, 0x3fe0000000000000, 0x00e2c21b95b0fa38, 0x0118d8be4a154958),
            (0x3fefae147ae147ae, 0x3fe6666666666666, 0x00e37c828332ffc1, 0x0103a7bb439f649d),
            (0x3fefae147ae147ae, 0x3fe6666666666666, 0x00e37c828332ffc2, 0x01098d2a51154463),
            (0x3fefae147ae147d3, 0x3fe6666666666666, 0x00e37c828332ffc1, 0x0103a7bb439f6502),
            (0x3fefae147ae147d3, 0x3fe6666666666666, 0x00e37c828332ffc2, 0x01098d2a51154697),
        ];
        let mut bad = Vec::new();
        for &(x, a, b, expected) in rows {
            let ours = regularized_beta(f64::from_bits(x), f64::from_bits(a), f64::from_bits(b)).to_bits();
            if ours != expected {
                bad.push(format!("x={x:#x} a={a:#x} b={b:#x} ours={ours:#x} excel={expected:#x}"));
            }
        }
        assert!(bad.is_empty(), "{} of {} rows differ\n{}", bad.len(), rows.len(), bad.join("\n"));
    }

    /// Excel 16.0.20625.20142 through Touchstone (dc-71ndz, lane fbl2, 2026-12-05). BETA.DIST(x, a,
    /// DBL_MIN, TRUE) at x = 1/2 and 1/4 with a from 3e-16 to 1e-9, where the series sum is `1/a` plus
    /// a few terms and Excel's stored sum reads back uniquely from each answer (900 of 900 rows). The
    /// power threshold here was indistinguishable from `10 * 2^-52 / a`. Closer probes
    /// identify a strict comparison against the updated sum times `10 * 2^-52` (dc-skt2p).
    /// The last twelve rows sit on the tolerance: 152 of 152 rows at `c_n a` = 9.99 to 10.01 times
    /// 2^-52 fit `<= 10 * 2^-52` (2.22e-15 fits 96).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_71ndz_series_stops_on_the_power_term_tolerance() {
        let rows: &[(u64, u64, u64)] = &[
            (0x3fe0000000000000, 0x3d26a3b542fd6bc2, 0x02d69d87f5ec12d0),
            (0x3fe0000000000000, 0x3d0c88b22796f084, 0x02f1f18ae8f952e8),
            (0x3fe0000000000000, 0x3d0b5c72e02c025d, 0x02f2b6721fcf8d6d),
            (0x3fe0000000000000, 0x3d0d34659db91b3e, 0x02f1880c69f27d70),
            (0x3fe0000000000000, 0x3cf02744e6c4b47f, 0x030fb2351ff8e227),
            (0x3fe0000000000000, 0x3d10c551b089a285, 0x02ee877fcbb3d75a),
            (0x3fe0000000000000, 0x3d615f5be7da5686, 0x029d78ccabe6a370),
            (0x3fe0000000000000, 0x3d30cdbd649b6ba2, 0x02ce783343b796fd),
            (0x3fe0000000000000, 0x3da003340ad0ac59, 0x025ff9993277a18f),
            (0x3fe0000000000000, 0x3cfda88f9a737abe, 0x03014361f4326223),
            (0x3fe0000000000000, 0x3da2cf5af53c3732, 0x025b383716fdb99a),
            (0x3fe0000000000000, 0x3cf59dcb9b5ba236, 0x0307af8c360b0db1),
            (0x3fe0000000000000, 0x3db3dfba3f053f75, 0x0249c32bb97aa855),
            (0x3fe0000000000000, 0x3d70bff7ea98989f, 0x028e91406c6f31f4),
            (0x3fe0000000000000, 0x3d4e6d9bdf9e0ecf, 0x02b0d396bbd5d072),
            (0x3fe0000000000000, 0x3d3d9cd0dfad6029, 0x02c14a3ac8e95ed9),
            (0x3fe0000000000000, 0x3d622241ccd1629b, 0x029c3c0aedb4d689),
            (0x3fe0000000000000, 0x3d46415824e3062d, 0x02b7017c86797b67),
            (0x3fe0000000000000, 0x3d493cfa6a414b8f, 0x02b44965ebaaaefa),
            (0x3fd0000000000000, 0x3d22a0a582dd8b3f, 0x02db7c77fc3958c0),
            (0x3fe0000000000000, 0x3d8dd175c0e9c408, 0x02712bb445d51ac9),
            (0x3fe0000000000000, 0x3cdb7b7a48ec263e, 0x0322a1517824e9c8),
            (0x3fe0000000000000, 0x3df2415a7a1d9a8e, 0x020c0bf28be7670f),
            (0x3fe0000000000000, 0x3d964cf221853339, 0x0266f5849d77ca73),
            (0x3fe0000000000000, 0x3d7bcd452ad05dd9, 0x02826a823845ef48),
            (0x3fe0000000000000, 0x3e0c550f814aa648, 0x01f2123e9b94386a),
            (0x3fe0000000000000, 0x3d03fae147ae147b, 0x02f9a02900419ac5),
            (0x3fe0000000000000, 0x3d93fae147ae147b, 0x0269a02900419ac7),
            (0x3fd0000000000000, 0x3dc3fae147ae147b, 0x0239a029003d35cd),
            (0x3fe0000000000000, 0x3d83fe76c8b43958, 0x02799b91114902b1),
            (0x3fd0000000000000, 0x3da3fe76c8b43958, 0x02599b911147e973),
            (0x3fe0000000000000, 0x3d73ff3b645a1cac, 0x02899a954bc64abd),
            (0x3fd0000000000000, 0x3d83ff3b645a1cac, 0x02799a954bc6046c),
            (0x3fe0000000000000, 0x3d63ffbe76c8b439, 0x029999ed7d82a231),
            (0x3fd0000000000000, 0x3d63ffbe76c8b439, 0x029999ed7d82909c),
            (0x3fe0000000000000, 0x3d64000000000000, 0x0299999999999a60),
            (0x3fd0000000000000, 0x3d64000000000000, 0x02999999999988cb),
            (0x3fe0000000000000, 0x3d140189374bc6a8, 0x02e997a26f396815),
        ];
        let mut bad = Vec::new();
        for &(x, a, expected) in rows {
            let ours = regularized_beta(f64::from_bits(x), f64::from_bits(a), f64::MIN_POSITIVE).to_bits();
            if ours != expected {
                bad.push(format!("x={x:#x} a={a:#x} ours={ours:#x} excel={expected:#x}"));
            }
        }
        assert!(bad.is_empty(), "{} of {} rows differ\n{}", bad.len(), rows.len(), bad.join("\n"));
    }


    /// Excel 20625 (Touchstone, fzd3, dc-gqlnv): BETA.DIST(x, a, DBL_MIN, TRUE) at the iterates of the
    /// BETA.INV(DBL_MIN, a, DBL_MIN) loop for a = 1e-2..1e-15 (iterates 0..4: 70 readings; 16 were 1-2 ulp off).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn beta_cdf_at_dbl_min_second_shape_matches_excel() {
        let rows: &[(u64, u64, u64)] = &[
            (0x3fe0000000000000, 0x3f847ae147ae147b, 0x0078ff7af3fdfab2),
            (0x3fc89ebd9088b304, 0x3f847ae147ae147b, 0x0078a4af4c9f5575),
            (0x3f6135499ef9ddc0, 0x3f847ae147ae147b, 0x00778173172eed67),
            (0x3f546ed8ead38332, 0x3f847ae147ae147b, 0x0077621b57912dbb),
            (0x3f483fc23af64677, 0x3f847ae147ae147b, 0x007742ea61208db1),
            (0x3fe0000000000000, 0x3f50624dd2f1a9fc, 0x00af3ffe51576015),
            (0x3fc41e26b15c8394, 0x3f50624dd2f1a9fc, 0x00af3293096c24d6),
            (0x3fb8be0d7d246340, 0x3f50624dd2f1a9fc, 0x00af2e2396eb5b7f),
            (0x3fad1033b07492ce, 0x3f50624dd2f1a9fc, 0x00af298c3d7b535b),
            (0x3fa08a55241cdf24, 0x3f50624dd2f1a9fc, 0x00af24d9347376d8),
            (0x3fe0000000000000, 0x3f1a36e2eb1c432d, 0x00e387fffd4e27b8),
            (0x3fbe74f6a85ca6f0, 0x3f1a36e2eb1c432d, 0x00e386ffbe141623),
            (0x3fb0d34807832f70, 0x3f1a36e2eb1c432d, 0x00e386ac4ae7ab3a),
            (0x3fa1adf17821b54d, 0x3f1a36e2eb1c432d, 0x00e38655bb0c8442),
            (0x3f9204476ae9097d, 0x3f1a36e2eb1c432d, 0x00e385fd3bc312f0),
            (0x3fe0000000000000, 0x3ee4f8b588e368f1, 0x011869fffff760f6),
            (0x3fb39da324b6d560, 0x3ee4f8b588e368f1, 0x011869d82cab34cb),
            (0x3fa2c84830060f3f, 0x3ee4f8b588e368f1, 0x011869cbb65ac2a2),
            (0x3f91232de66550cb, 0x3ee4f8b588e368f1, 0x011869bed3faa33f),
            (0x3f7e804cdc987ff8, 0x3ee4f8b588e368f1, 0x011869b1b8b37509),
            (0x3fe0000000000000, 0x3eb0c6f7a0b5ed8d, 0x014e847fffffe552),
            (0x3f9e4a7de4caf460, 0x3eb0c6f7a0b5ed8d, 0x014e847904d19e39),
            (0x3f87b51dd498ec4e, 0x3eb0c6f7a0b5ed8d, 0x014e84771b0be90a),
            (0x3f7204f6b6c97215, 0x3eb0c6f7a0b5ed8d, 0x014e847527fd7f25),
            (0x3f5b114ec5f7c29a, 0x3eb0c6f7a0b5ed8d, 0x014e8473312083b4),
            (0x3fe0000000000000, 0x3e7ad7f29abcaf48, 0x018312d000000069),
            (0x3fd4d96d6109e37e, 0x3e7ad7f29abcaf48, 0x018312cfe8b95584),
            (0x3fc61aeed7668139, 0x3e7ad7f29abcaf48, 0x018312cfcdde257b),
            (0x3fb2b86b05a4fa13, 0x3e7ad7f29abcaf48, 0x018312cfaebb62cc),
            (0x3f9a82f202f2ba1c, 0x3e7ad7f29abcaf48, 0x018312cf8bea33b8),
            (0x3fe0000000000000, 0x3e45798ee2308c3a, 0x01b7d784000000b9),
            (0x3fd39c409ef81498, 0x3e45798ee2308c3a, 0x01b7d783fcbb72b2),
            (0x3fc227ef1db05ef5, 0x3e45798ee2308c3a, 0x01b7d783f8ccbda4),
            (0x3fa85d3da002c036, 0x3e45798ee2308c3a, 0x01b7d783f403a28b),
            (0x3f899501fafc36a0, 0x3e45798ee2308c3a, 0x01b7d783ee84f621),
            (0x3fe0000000000000, 0x3e112e0be826d695, 0x01edcd65000000e6),
            (0x3fd23bd60553ea26, 0x3e112e0be826d695, 0x01edcd64ff8a355f),
            (0x3fbc0f88b877b5a2, 0x3e112e0be826d695, 0x01edcd64fef3e170),
            (0x3f9a416c1cd1a3bc, 0x3e112e0be826d695, 0x01edcd64fe2e6361),
            (0x3f70fa952dec0bf8, 0x3e112e0be826d695, 0x01edcd64fd425a5e),
            (0x3fe0000000000000, 0x3ddb7cdfd9d7bdbb, 0x0222a05f2000008f),
            (0x3fd0b443224b187a, 0x3ddb7cdfd9d7bdbb, 0x0222a05f1ff7ad12),
            (0x3fb39cc301602d48, 0x3ddb7cdfd9d7bdbb, 0x0222a05f1fec1673),
            (0x3f826569fa213798, 0x3ddb7cdfd9d7bdbb, 0x0222a05f1fda5fe3),
            (0x3f3ef65c591cbc80, 0x3ddb7cdfd9d7bdbb, 0x0222a05f1fc2becd),
            (0x3fe0000000000000, 0x3da5fd7fe1796495, 0x02574876e80000b4),
            (0x3fce025c4c3111d0, 0x3da5fd7fe1796495, 0x02574876e7fed1c3),
            (0x3fa66ce45993c8d4, 0x3da5fd7fe1796495, 0x02574876e7fceb5e),
            (0x3f9daa7b8c8c0e2e, 0x3da5fd7fe1796495, 0x02574876e7fc7d9e),
            (0x3f937766ac8667bb, 0x3da5fd7fe1796495, 0x02574876e7fc0f25),
            (0x3fe0000000000000, 0x3d719799812dea11, 0x028d1a94a20000e0),
            (0x3fca3b82ff5284ae, 0x3d719799812dea11, 0x028d1a94a1ffd581),
            (0x3f89df791dd1d7d0, 0x3d719799812dea11, 0x028d1a94a1ff7567),
            (0x3f7fa5479941f151, 0x3d719799812dea11, 0x028d1a94a1ff6581),
            (0x3f734ac3b49916fe, 0x3d719799812dea11, 0x028d1a94a1ff5593),
            (0x3fe0000000000000, 0x3d3c25c268497682, 0x02c2309ce540008b),
            (0x3fc6093c3822bf8c, 0x3d3c25c268497682, 0x02c2309ce53ffd6a),
            (0x3fbc1fadf6fc571e, 0x3d3c25c268497682, 0x02c2309ce53ffc5d),
            (0x3fb12e443ddc585e, 0x3d3c25c268497682, 0x02c2309ce53ffb49),
            (0x3fa45969f4afe033, 0x3d3c25c268497682, 0x02c2309ce53ffa2d),
            (0x3fe0000000000000, 0x3d06849b86a12b9b, 0x02f6bcc41e9000af),
            (0x3fc15f983e5f7e1a, 0x3d06849b86a12b9b, 0x02f6bcc41e90003a),
            (0x3fb429406452b894, 0x3d06849b86a12b9b, 0x02f6bcc41e900012),
            (0x3fa647c556cf91e6, 0x3d06849b86a12b9b, 0x02f6bcc41e8fffeb),
            (0x3f97dc13c2c7b7ca, 0x3d06849b86a12b9b, 0x02f6bcc41e8fffc0),
            (0x3fe0000000000000, 0x3cd203af9ee75616, 0x032c6bf5263400db),
            (0x3fb862a7a70d17e8, 0x3cd203af9ee75616, 0x032c6bf5263400c9),
            (0x3fa8f54e76112e60, 0x3cd203af9ee75616, 0x032c6bf5263400c3),
            (0x3f984aac7b81d9bd, 0x3cd203af9ee75616, 0x032c6bf5263400bd),
            (0x3f86fca326ac1fc1, 0x3cd203af9ee75616, 0x032c6bf5263400b7),
        ];
        // All 70 match since the series stops on the power-term tolerance (dc-71ndz); four of them
        // were one ulp high while the sum ran on until it stopped changing.
        let mut bad = Vec::new();
        for &(x, a, expected) in rows {
            let ours = regularized_beta(f64::from_bits(x), f64::from_bits(a), f64::MIN_POSITIVE).to_bits();
            if ours != expected {
                bad.push(format!("x={x:#x} a={a:#x} ours={ours:#x} excel={expected:#x}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Excel 20527, ax3/evidence/dispatch-stores-answers.jsonl, row 512.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn pro10_bgrat_gamma_tail_matches_excel() {
        let value = crate::ported::beta_gamma_stats_family::beta_dist_kernel(
            f64::from_bits(0x3fa6fa5cf5fcc070),
            f64::from_bits(0x3ff8ff2b2536d599),
            f64::from_bits(0x40409fe32635df40),
            true,
            0.0,
            1.0,
        )
        .unwrap();
        assert_eq!(value.to_bits(), 0x3fe32d285762b933);
    }

    /// bgrat at `eps`: Excel build 20131 BETA.DIST rows (`cache/oracle/build-20131/
    /// BETA.DIST.jsonl` oc315, oc248, oc1424: a > 15, b <= 1, x > 0.5, the swapped bgrat arm),
    /// 31, 33 and 13 units low at TOMS 708's 15 * eps.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn bgrat_runs_at_eps_on_the_large_a_small_b_arm() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;
        let rows = [
            (0.9375, 20.45, 0.75, 0x3fc753be39b00d25_u64),
            (0.96875, 61.0, 0.2, 0x3f8d6072e16929ad),
            (0.984375, 320.0, 0.05, 0x3f1043f27e8b35ad),
        ];
        for (x, a, b, excel) in rows {
            let v = beta_dist_kernel(x, a, b, true, 0.0, 1.0).unwrap();
            assert_eq!(v.to_bits(), excel, "BETA.DIST({x}, {a}, {b}, TRUE)");
        }
    }

    /// The power-series arm and the recurrence arm as read from Excel 16.0.20527 (dc-6332.8,
    /// `docs/research/beta-family-2026-11-12.md`): BETA.DIST(x, a, b, TRUE) answers of the Excel
    /// answer service on 2026-11-12. The first three rows run the series alone; the others add
    /// one or two recurrence terms built on the beta density.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn series_and_recurrence_arms_match_excel() {
        let rows = [
            (0.125, 3.0, 2.0, 0x3f7d000000000008_u64),
            (0.0625, 2.5, 3.5, 0x3f83647429738e30),
            (0.03125, 5.5, 2.5, 0x3e71e41a7f4fbc68),
            (0.5, 6.0, 2.0, 0x3fb0000000000000),
            (0.4375, 4.5, 3.0, 0x3fc71928b890bf88),
            (0.5, 4.0, 1.5, 0x3fbe6ed4f23ba3e3),
            (0.375, 5.5, 2.5, 0x3fa14e512187e2c5),
            (0.5, 4.0, 4.0, 0x3fe0000000000001),
            (0.625, 6.0, 3.0, 0x3fd7a9bd3fffffff),
        ];
        for (x, a, b, excel) in rows {
            let v = regularized_beta(x, a, b);
            assert_eq!(v.to_bits(), excel, "BETA.DIST({x}, {a}, {b}, TRUE)");
        }
    }

    /// Frozen live-Excel 16.0.20527.20196 exact-bit witnesses for the dc-j9k.58
    /// (Carbon cb5 + nx4) beta-family arms:
    /// - `bfrac` above `0.99` reflecting to `excel_brcomp(b, a, y, x)` with caller `y`
    /// - `basym` removed (large shapes near the mean routed through `bfrac`)
    /// - universal `bup` with `((x * y) / a) * density`, stored `exp(m * ln x)` for `b > 1`,
    ///   and extended-precision `x^m` / sum for `b <= 1`
    /// - `bgrat` unified `0.99` `lnx` switch, seeded `b == 0.5` `erfc`, `b == 1` `exp(-z)`,
    ///   and `z >= 1.1` `excel_gamma_fraction`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb5_beta_arms_match_frozen_excel_bits() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;
        use crate::ported::chi_f_t_family::f_dist_rt_kernel;

        // BETA.DIST(x, a, b, TRUE) witnesses from frozen_nx4_predictions.jsonl
        // (SHA-256 57699658f78d61b7358ae434b78b2aa4e2c791a02659f4dc6acdcc565abafb98).
        let beta_cases: &[(&str, u64, u64, u64, u64)] = &[
            // bup b > 1 with ((x * y) / a) * density and universal stored powers (n >= 4)
            ("bup_gt1_fm1_1", 0x3fc94caa5b6132fc, 0x4031841205bc01a3, 0x403194538ef34d6a, 0x3f03cb415e5af338),
            ("bup_gt1_fm1_2", 0x3fe2e1fc694b97a3, 0x40396d8adab9f55a, 0x4029b844d013a92a, 0x3fc525a2730504eb),
            // bup b <= 1 twenty-step shift (Ext80 x^m and sum)
            ("bup_le1_tw_1", 0x3fe864b8183aadef, 0x402781d69a0ebe02, 0x3fd6666666666666, 0x3f7d868cc72f9a4d),
            ("bup_le1_tw_2", 0x3fe7e45940e913f1, 0x4021d3e8264db606, 0x3fe0000000000000, 0x3f98f2457fd8decd),
            ("bup_le1_tw_3", 0x3febc19db22115a5, 0x401af3e750349b38, 0x3fe4cccccccccccd, 0x3fce36c253e3a859),
            // bgrat non-half: 0.99 lnx switch and shared gratio gamma tail
            ("bgrat_nonhalf_lt099", 0x3fef923d77e76095, 0x404b1ccadfc42d47, 0x3fea3d70a3d70a3d, 0x3fd9205960ff4c65),
            // bgrat b == 1.0 (via bup_160 integer reduction)
            ("bgrat_b1_1", 0x3fed3c81e194f9c8, 0x40510da80d0bfa8f, 0x4014000000000000, 0x3fcf00b7a8d17d09),
            ("bgrat_b1_2", 0x3fe9e364aa6c8848, 0x40579c5d96765bae, 0x4014000000000000, 0x3ee907eeb3e59914),
            // bgrat seeded b == 0.5 (w > 0 via bup_160 half-integer reduction)
            ("bgrat_half_seed_1", 0x3feb445227042fb4, 0x404eddd651bd2ee5, 0x401a000000000000, 0x3fb4ab5520d1e0c4),
            ("bgrat_half_seed_2", 0x3fe7c5b31fd87d38, 0x40406ac8529ebcb2, 0x4012000000000000, 0x3f8ea80116cb69fc),
        ];
        for &(label, xb, ab, bb, expected) in beta_cases {
            let actual = beta_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                actual, expected,
                "{label}: got {actual:#018x}, expected {expected:#018x}"
            );
        }
        // The smaller shape is below 10,000. The continued fraction gives the
        // exact word on both Excel 16.0.20527 and 16.0.20625.20206.
        let nobasym_actual = beta_dist_kernel(
            f64::from_bits(0x3fe8b39c264e61b9),
            f64::from_bits(0x408c13d0cc36028e),
            f64::from_bits(0x407045afcd4cd9f0),
            true,
            0.0,
            1.0,
        )
        .unwrap()
        .to_bits();
        assert_eq!(nobasym_actual, 0x3fd8_b592_26ee_e2a7);
        // bgrat_nonhalf_gt099 (z = 0.7569 < 1.1): Excel 16.0.20527 returns 0x3fd860408858b4c4;
        // exact gratio go200 arithmetic (Carbon cb23 / dc-j9k.5) resolves the prior +1 ULP
        // residual in gratio(0.82, 0.7569) to bit-exact 0 ULP.
        let gt099_actual = beta_dist_kernel(
            f64::from_bits(0x3fefd1fa4d71df13),
            f64::from_bits(0x4060ce516890686c),
            f64::from_bits(0x3fea3d70a3d70a3d),
            true,
            0.0,
            1.0,
        )
        .unwrap()
        .to_bits();
        assert_eq!(
            gt099_actual, 0x3fd860408858b4c4,
            "bgrat_nonhalf_gt099: got {gt099_actual:#018x}, expected 0x3fd860408858b4c4"
        );

        // F.DIST.RT(f, d1, d2) hitting bfrac above 0.99 with caller complement y.
        let f_rt_cases: &[(&str, u64, u64, u64, u64)] = &[
            ("bfrac_gt099_f1", 0x3ffd36e5b980f016, 0x4060600000000000, 0x40e6c52000000000, 0x3e5c45ced9a87bfa),
            ("bfrac_gt099_f2", 0x400d5beee90bd5df, 0x4055c00000000000, 0x40e7b20000000000, 0x3a3f326b823acea1),
            ("bfrac_gt099_f3", 0x40001098953505b6, 0x405d000000000000, 0x40e70f8000000000, 0x3e0b7251aceef1b0),
        ];
        for &(label, fb, d1b, d2b, expected) in f_rt_cases {
            let actual = f_dist_rt_kernel(
                f64::from_bits(fb),
                f64::from_bits(d1b),
                f64::from_bits(d2b),
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                actual, expected,
                "{label}: got {actual:#018x}, expected {expected:#018x}"
            );
        }
    }

    /// The half-integer finite sum with sqrt(pi) to binary64, against Excel build 20131's
    /// answers (`cache/oracle/build-20131/CHIDIST.jsonl` oc65, `GAMMA.DIST.jsonl` oc73 and oc75).
    /// With the 15-digit 1.77245385090552 they were 12, 6 and 4 units low.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn half_integer_finite_sum_uses_binary64_sqrt_pi() {
        use crate::ported::beta_gamma_stats_family::gamma_dist_kernel;
        use crate::ported::chi_f_t_family::chisq_dist_rt_kernel;
        assert_eq!(chisq_dist_rt_kernel(8.0, 5.0).unwrap().to_bits(), 0x3fc3ff876f754b0e);
        let p3 = gamma_dist_kernel(3.0, 2.5, 1.0, true).unwrap();
        assert_eq!(p3.to_bits(), 0x3fe6337461fff386);
        let p4 = gamma_dist_kernel(4.0, 2.5, 1.0, true).unwrap();
        assert_eq!(p4.to_bits(), 0x3feb001e2422ad3c);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_and_ln_gamma_match_known_values() {
        assert!((gamma(5.0) - 24.0).abs() < 1e-10);
        assert!((gamma(0.5) - std::f64::consts::PI.sqrt()).abs() < 1e-10);
        assert!((ln_gamma(5.0) - crt_log(24.0_f64)).abs() < 1e-10);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn regularized_gamma_matches_known_values() {
        assert!(regularized_gamma_p(0.5, 0.5).is_finite());
        assert!((regularized_gamma_p(2.0, 2.0) - 0.593_994_150_290_161_9).abs() < 1e-10);
        assert!((regularized_gamma_q(2.0, 2.0) - 0.406_005_849_709_838_1).abs() < 1e-10);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn regularized_beta_matches_known_values() {
        assert!((regularized_beta(0.5, 2.0, 2.0) - 0.5).abs() < 1e-12);
        assert!((regularized_beta(0.25, 2.0, 3.0) - 0.261_718_75).abs() < 1e-12);
    }

    fn ulp_gap(a: f64, x: f64) -> u64 {
        let (ab, bb) = (a.to_bits(), x.to_bits());
        if ab >= bb { ab - bb } else { bb - ab }
    }

    // Pinned live-Excel (16.0) witnesses proving the GRATIO port reproduces
    // Excel's incomplete-gamma-ratio kernel bit-for-bit. Both cases have a > x
    // (statement 20 -> gamma_nswc normalizer -> statement 50 Taylor tail), the
    // Q side being returned as 0.5 + (0.5 - P). Q(5, 0.5) and Q(1, 0.5) are the
    // internal arguments behind CHIDIST(1,10) and CHIDIST(1,2) respectively.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gratio_pinned_live_excel_witnesses() {
        // CHIDIST(1,10) => Q(df/2=5, x/2=0.5).
        let (p5, q5) = gratio(5.0, 0.5);
        assert_eq!(
            q5.to_bits(),
            0x3fef_fe97_0c1f_f154,
            "Q(5,0.5) bits {:#018x} (gap {} ULP vs live Excel)",
            q5.to_bits(),
            ulp_gap(q5, f64::from_bits(0x3fef_fe97_0c1f_f154))
        );
        // CHIDIST(1,2) => Q(df/2=1, x/2=0.5).
        let (p1, q1) = gratio(1.0, 0.5);
        assert_eq!(
            q1.to_bits(),
            0x3fe3_68b2_fc6f_960a,
            "Q(1,0.5) bits {:#018x} (gap {} ULP vs live Excel)",
            q1.to_bits(),
            ulp_gap(q1, f64::from_bits(0x3fe3_68b2_fc6f_960a))
        );
        // The returned (P, Q) pair is complementary to within rounding.
        assert!((p5 + q5 - 1.0).abs() < 1e-15);
        assert!((p1 + q1 - 1.0).abs() < 1e-15);
    }

    // The public wrappers must preserve the previous kernel's invalid-input and
    // boundary contract (NAN for out-of-domain, 0/1 at x == 0).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn regularized_gamma_domain_contract_preserved() {
        assert!(regularized_gamma_p(-1.0, 1.0).is_nan());
        assert!(regularized_gamma_q(-1.0, 1.0).is_nan());
        assert!(regularized_gamma_p(1.0, -1.0).is_nan());
        assert!(regularized_gamma_q(1.0, -1.0).is_nan());
        assert!(regularized_gamma_p(f64::NAN, 1.0).is_nan());
        assert!(regularized_gamma_q(1.0, f64::INFINITY).is_nan());
        assert_eq!(regularized_gamma_p(2.5, 0.0), 0.0);
        assert_eq!(regularized_gamma_q(2.5, 0.0), 1.0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_t2t9m_complements_are_x87_stored() {
        // Excel 16.0.20625.20142 (Touchstone, 2026-12-05). Rows chosen where the binary64
        // `0.5 + (0.5 - v)` and the x87 one (each step rounded to 64 bits, then stored) differ.
        // GAMMA.DIST(x, a, 1, TRUE) = P: (x, a, Excel).
        let p_rows: [(u64, u64, u64); 20] = [
            // dc-t2t9m's two rows (continued fraction).
            (0x403408560a0f1a3b, 0x4003490b17bc262a, 0x3fefffffc10a77ad),
            (0x4035fc3408b459f3, 0x4016851e2231df66, 0x3fefffed35521ec7),
            // Whole shape, finite sum.
            (0x4036b05078ecff9b, 0x401c000000000000, 0x3fefffb5b7dda1ef),
            (0x403b3bf4e5905452, 0x401c000000000000, 0x3feffffdc2939e5b),
            (0x403966dba684cfe1, 0x4018000000000000, 0x3feffffde262813f),
            (0x403d72fa98f6fc2f, 0x4000000000000000, 0x3fefffffffff5217),
            // Half-integer shape, finite sum.
            (0x40297f47b7bf5377, 0x4004000000000000, 0x3fefff15cddd6a27),
            (0x403de409b8d0252c, 0x401e000000000000, 0x3fefffff6c5f4cd7),
            (0x403cea82765e6d08, 0x4025000000000000, 0x3fefffc74f5c334d),
            (0x4038646bae95684e, 0x4012000000000000, 0x3fefffff9e34f945),
            // a > 20, x >= 1.3 a: the forward asymptotic sum.
            (0x407c5c33e39ff96c, 0x4072eba2c33f2268, 0x3fefffffffffff57),
            (0x406b41d2512da7a5, 0x4061b36b0cd378f5, 0x3feffffff8d6a1bb),
            (0x406584a21e0b4c3f, 0x405a9f1ff561f168, 0x3fefffffefd4efe7),
            (0x4069632b4f093686, 0x4062ae5bc61a3e46, 0x3fefffb73aa945d7),
            // a <= 20, x > a: the continued fraction.
            (0x403abf448b7bf2f9, 0x4023e658d680e04e, 0x3fefff778633f009),
            (0x404c129fd1af993f, 0x4031dfe8d362c464, 0x3fefffffff951f6f),
            (0x403acd319a06ea30, 0x400223585447f83e, 0x3fefffffffed623b),
            (0x4044076541f4e9ed, 0x4032b19b6114b3ac, 0x3fefff8147a23783),
            (0x4040fb055ddcb1fc, 0x40071d78bb1a7d94, 0x3fefffffffffe369),
            (0x403e6b48a331362a, 0x3ff9849d5eeca7e2, 0x3fefffffffffed27),
        ];
        for (x, a, expected) in p_rows {
            let (x, a) = (f64::from_bits(x), f64::from_bits(a));
            assert_eq!(gratio(a, x).0.to_bits(), expected, "P({a}, {x})");
        }
        // CHIDIST(x, df) = Q(df / 2, x / 2) from the series for P: (x, df, Excel).
        let q_rows: [(u64, u64, u64); 3] = [
            (0x3ff8a84e0dab0b41, 0x403a000000000000, 0x3fefffffffffa29d),
            (0x4015c74e837e2d47, 0x403d000000000000, 0x3feffffefdb628c7),
            (0x40108d9dff9dfeab, 0x4044000000000000, 0x3feffffffffffbcf),
        ];
        for (x, df, expected) in q_rows {
            let (x, df) = (f64::from_bits(x), f64::from_bits(df));
            assert_eq!(gratio(df / 2.0, x / 2.0).1.to_bits(), expected, "CHIDIST({x}, {df})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ql0vy_temme_square_roots_are_x87_stored() {
        // Excel 16.0.20625.20142 (Touchstone, 2026-12-05). `sqrt(y)` and `sqrt(a)` in the Temme
        // arm are x87 roots, rounded to 64 bits and then stored. Where the exact root is within
        // 2^-12 ulp of a binary64 tie they are one ulp from the correctly rounded root, and the
        // answer moves by 1 to 89 ulps. GAMMADIST(x, a, 1, TRUE): (x, a, Excel).
        let rows: [(u64, u64, u64); 19] = [
            // Six of the seven differing rows of 30,000 random ones (the seventh is an
            // ERFC.PRECISE difference at 0.4529, dc-j9k.6).
            (0x40502f9d75c2baea, 0x4053ad7507d23640, 0x3fa9d927d1a55c0b),
            (0x40864dce54bb42a3, 0x408dfc06231b96c1, 0x3c38a1e7a0a02193),
            (0x403e4fef40d67f59, 0x403904992b26ab3e, 0x3feb5aeed54de292),
            (0x408ae5f7fb181d5b, 0x4090011ab4b0fb05, 0x3e61eff6b16a536a),
            (0x4059ba6ff2a219b6, 0x405af8c63cf6ef7b, 0x3fd4ca20ddb5450e),
            (0x4031d839d756598b, 0x40363a767e522d2d, 0x3fc6a603df8185c6),
            // Chosen where the two roots of y differ.
            (0x4063dbe92cb8665d, 0x4067b96fadcbc394, 0x3f82f75f80e07a45),
            (0x4095693f76a201c3, 0x409594d61908c979, 0x3fd8d201943f6bce),
            (0x4038f53a3bbf49a1, 0x4040ffd78a9db4da, 0x3fa90907af17d891),
            (0x408c66c9c57d8c35, 0x4092517626db6bcc, 0x3c8336dadb8a7b94),
            (0x40a2d03632e2bfea, 0x40a5ddd9fe31a976, 0x3cf3c7bfc499f9f1),
            (0x4086c9bc27a7c809, 0x408c3fae272ec5bc, 0x3df0a3b157bf5f17),
            (0x409b7a7511cfae50, 0x409f20abc66bdcbd, 0x3e5bd635810d84e8),
            (0x4049524af0151012, 0x4050436818aab9e5, 0x3f9da2368c0b029b),
            (0x4044bf8654762c21, 0x40406a598fdd8859, 0x3feda9d35d1fa044),
            (0x405be9ed6bfa9ac3, 0x40621c76156e2e5f, 0x3f57cd4ba4d5a9fe),
            // Chosen where the two roots of a differ.
            (0x407d4fd0b3f55c82, 0x4082d2d04f3829d1, 0x3e215c17668ca737),
            (0x4071780783cc7235, 0x40767c9b5de3a583, 0x3ec3aa3b4220933d),
            (0x405b1254d0280226, 0x4063312a1e2835a7, 0x3ef99e53600bd1a4),
        ];
        for (x, a, expected) in rows {
            let (x, a) = (f64::from_bits(x), f64::from_bits(a));
            assert_eq!(gratio(a, x).0.to_bits(), expected, "P({a}, {x})");
        }
        // CHIDIST(x, df), the four rows dc-j9k.743 left: (x, df, Excel).
        let chidist: [(f64, f64, u64); 4] = [
            (346.0, 291.0, 0x3f8e27aca157aa2c),
            (164.0, 141.0, 0x3fb70a8530bc7ed7),
            (285.0, 256.0, 0x3fba5545dc94327a),
            (507.0, 397.0, 0x3f23a837ed351aaa),
        ];
        for (x, df, expected) in chidist {
            assert_eq!(gratio(df / 2.0, x / 2.0).1.to_bits(), expected, "CHIDIST({x}, {df})");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_743_temme_sum_is_the_backward_recurrence_over_f_m() {
        // Excel 16.0.20625.20142 (Touchstone, 2026-12-05). The uniform expansion's sum is Temme's
        // 1994 form: b_25 = f_26, b_24 = f_25, b_{m-1} = f_m + (m + 1) b_{m+1} / a, then
        // S = (sum b_m eta^m) / (1 + b_1 / a). At x = a the eta sum is b_0 alone.
        // GAMMADIST(a, a, 1, TRUE): (a, Excel P).
        let at_x_equal_a: [(u64, u64); 8] = [
            (0x40b1df3c5226f634, 0x3fe0101afe018ef3),
            (0x4081b848aaf141e1, 0x3fe02dbfa4b5ed18),
            (0x40a609a79836d113, 0x3fe01482dee56019),
            (0x40762a3af24a945f, 0x3fe039d936a7ac60),
            (0x40888b207c2b02e6, 0x3fe026df472ec0f0),
            (0x4067b5c23273f6e9, 0x3fe04f19cacbf971),
            (0x403b204dd3e935bc, 0x3fe0d133ba158b1c),
            (0x40634c18a24e34c9, 0x3fe057ae20663ab1),
        ];
        for (a, p) in at_x_equal_a {
            let a = f64::from_bits(a);
            assert_eq!(gratio(a, a).0.to_bits(), p, "P({a}, {a})");
        }
        // CHIDIST(x, df) = Q(df / 2, x / 2): (x, df, Excel Q).
        let chidist: [(u64, u64, u64); 9] = [
            (0x4073400000000000, 0x4073200000000000, 0x3fdd420075e7aa02),
            (0x407a000000000000, 0x4077400000000000, 0x3fad575f0d8bf83e),
            (0x4060000000000000, 0x405f800000000000, 0x3fdbbfa97522ce3e),
            (0x4061600000000000, 0x405ac00000000000, 0x3f94e3e1e1d941c6),
            (0x4077e00000000000, 0x4073300000000000, 0x3f62aac2a1cd936f),
            (0x4077d00000000000, 0x4076900000000000, 0x3fccc9ef28284f61),
            (0x4069800000000000, 0x4067200000000000, 0x3fc49cbe78a5c28d),
            (0x4078300000000000, 0x4073400000000000, 0x3f58404f6f142ce1),
            (0x4075a00000000000, 0x4073500000000000, 0x3fb27df77c4a0a13),
        ];
        for (x, df, q) in chidist {
            let (x, df) = (f64::from_bits(x), f64::from_bits(df));
            assert_eq!(gratio(df / 2.0, x / 2.0).1.to_bits(), q, "CHIDIST({x}, {df})");
        }
        // dc-j9k.743's representative row.
        assert_eq!(gratio(155.0 / 2.0, 196.0 / 2.0).1.to_bits(), 0x3f8d69ef5e9efeed);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gratio_temme_corpus_and_boundary_excel_bits() {
        // Corpus cumulative POISSON.DIST(k, x, TRUE) = Q(k+1, x) cases (dc96l3_discrete!D186
        // and dcj9k_r25_discrete!D147..D198), exact Excel 16.0.20527 bit patterns.
        let q_cases: &[(f64, u64, u64)] = &[
            // dc96l3_discrete!D186: POISSON.DIST(1000, 1000, TRUE)
            (1001.0, 1000.0_f64.to_bits(), 0x3fe0_44e3_b89f_0052),
            // dcj9k_r25_discrete!D147, D150, D153: k=33, x around 27
            (34.0, 0x403a_ffff_ffff_ffff, 0x3fec_89b0_efdf_3c2d),
            (34.0, 0x403b_0000_0000_0000, 0x3fec_89b0_efdf_3c2c),
            (34.0, 0x403b_0000_0000_0001, 0x3fec_89b0_efdf_3c2b),
            // dcj9k_r25_discrete!D156, D159, D162: k=33, x around 121/3
            (34.0, 0x4044_2aaa_aaaa_aaaa, 0x3fc1_e252_7475_4da2),
            (34.0, 0x4044_2aaa_aaaa_aaab, 0x3fc1_e252_7475_4d9a),
            (34.0, 0x4044_2aaa_aaaa_aaac, 0x3fc1_e252_7475_4d90),
            // dcj9k_r25_discrete!D168: k=100, x = 900/11
            (101.0, 0x4054_745d_1745_d174, 0x3fef_4a89_0c3f_40ee),
            // dcj9k_r25_discrete!D174, D177: k=100, x around 1100/9
            (101.0, 0x405e_8e38_e38e_38e3, 0x3f96_a06a_3c48_31bc),
            (101.0, 0x405e_8e38_e38e_38e4, 0x3f96_a06a_3c48_31ad),
            // dcj9k_r25_discrete!D183, D186, D189: k=1000, x around 9000/11
            (1001.0, 0x4089_9174_5d17_45d0, 0x3fef_ffff_ffce_c3ec),
            (1001.0, 0x4089_9174_5d17_45d1, 0x3fef_ffff_ffce_c3ec),
            (1001.0, 0x4089_9174_5d17_45d2, 0x3fef_ffff_ffce_c3ec),
            // dcj9k_r25_discrete!D192, D195, D198: k=1000, x around 11000/9
            (1001.0, 0x4093_18e3_8e38_e38d, 0x3dc0_583a_7310_66a0),
            (1001.0, 0x4093_18e3_8e38_e38e, 0x3dc0_583a_7310_65e7),
            (1001.0, 0x4093_18e3_8e38_e38f, 0x3dc0_583a_7310_651f),
            // x == a complement direction (Q = 1 - P, even LSB)
            (21.0, 21.0_f64.to_bits(), 0x3fde_2471_a884_3ce8),
            (101.0, 101.0_f64.to_bits(), 0x3fdf_2731_a5de_67a4),
            (1001.0, 1001.0_f64.to_bits(), 0x3fdf_bb22_bd73_2f30),
        ];
        for &(a, x_bits, expected) in q_cases {
            let x = f64::from_bits(x_bits);
            let actual = gratio(a, x).1.to_bits();
            assert_eq!(
                actual,
                expected,
                "Q({a}, {x_bits:#018x}): got {actual:#018x}, expected {expected:#018x} ({} ULP)",
                ulp_gap(f64::from_bits(actual), f64::from_bits(expected))
            );
        }

        // Exact a > 20.0 boundary at x == a (P side, GAMMA.DIST(a, a, 1, TRUE)):
        // a = 20.0 uses after40, next_up(20.0) enters Temme.
        assert_eq!(gratio(20.0, 20.0).0.to_bits(), 0x3fe0_f3a7_0847_030b);
        let a_next = f64::from_bits(0x4034_0000_0000_0001);
        assert_eq!(gratio(a_next, a_next).0.to_bits(), 0x3fe0_f3a7_0847_0306);

        // Large y > 709 inside Temme must stay finite and monotone (no exp(y)*0 NaN).
        let (p_hi, q_hi) = gratio(100_000.0, 113_000.0);
        assert_eq!(q_hi, 0.0);
        assert_eq!(p_hi, 1.0);
        let (p_lo, q_lo) = gratio(100_000.0, 88_000.0);
        assert_eq!(p_lo, 0.0);
        assert_eq!(q_lo, 1.0);
    }

    /// Excel 16.0.20527 (cb7 / dc-j9k.63): half-integer stored Horner (`GRATIO_HALF_RECIP`,
    /// `1 < a <= 20, a < x <= 30.0`) including pinned `CHIDIST(8, 5)` (`oc65`), x87-stored
    /// forward asymptotic expansion (`a > 20, x/a >= 1.3`), and frozen unseen holdouts.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb7_gratio_half_integer_horner_and_forward_asymptotic_match_excel_bits() {
        let q_cases: &[(u64, u64, u64)] = &[
            // CHIDIST(8, 5) (oc65): Q(2.5, 4.0)
            (0x4004_0000_0000_0000, 0x4010_0000_0000_0000, 0x3fc3_ff87_6f75_4b0e),
            // nx6 unseen frozen half-integer CHIDIST holdouts (df = 25, 5, 19 -> a = 12.5, 2.5, 9.5; x = arg0 / 2)
            (0x4029_0000_0000_0000, 0x403d_90d4_8d5d_5ed6, 0x3f22_0869_b3ad_909a),
            (0x4004_0000_0000_0000, 0x4030_945a_95e9_7e53, 0x3ecd_5b10_a9b1_9b14),
            (0x4023_0000_0000_0000, 0x4037_eedb_7978_efd0, 0x3f31_93ad_bba5_c2d5),
            // nx6 unseen frozen forward asymptotic POISSON.DIST holdouts (a = k + 1 > 20, x/a >= 1.3)
            (0x405e_c000_0000_0000, 0x4066_598f_6245_c872, 0x3ed1_b9f2_916b_7c02),
            (0x4054_8000_0000_0000, 0x4064_0339_820c_e1f0, 0x3d90_10ff_3428_3db1),
            (0x4057_c000_0000_0000, 0x4060_ce4c_7038_ffd4, 0x3f22_de20_5e50_6850),
        ];
        for &(a_bits, x_bits, expected) in q_cases {
            let actual = gratio(f64::from_bits(a_bits), f64::from_bits(x_bits))
                .1
                .to_bits();
            assert_eq!(
                actual,
                expected,
                "Q({a_bits:#018x}, {x_bits:#018x}): got {actual:#018x}, expected {expected:#018x}"
            );
        }
    }

    /// Excel 16.0.20527 (cb8 / dc-j9k.64): unified Thompson-Barnett Modified-Lentz `gratio_cf`
    /// across all `a <= 20` upper-tail calls (`1 < a <= 20, x > a` outside the `a < x <= 30.0`
    /// finite sums, and `a < 1, x >= 1.1`), verified on Carbon's frozen cb8 holdouts.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb8_gratio_cf_unified_matches_excel_bits() {
        // Upper tail Q(a, x): POISSON.DIST(k, x, TRUE) = Q(k + 1, x) and CHIDIST(x, df) = Q(df/2, x/2).
        let q_cases: &[(u64, u64, u64)] = &[
            // dyadic_pois_k5_9: POISSON.DIST(1, 32 + 1u/3u, TRUE) -> Q(2, x)
            (0x4000_0000_0000_0000, 0x4040_0000_0000_0001, 0x3d5d_6888_1f1c_6f57),
            (0x4000_0000_0000_0000, 0x4040_0000_0000_0003, 0x3d5d_6888_1f1c_6ede),
            // pois_cf_general_a_le_20: k = 18 (a = 19) and k = 2 (a = 3) with x > 30
            (0x4033_0000_0000_0000, 0x403e_e4fc_21b0_8a53, 0x3f81_c96f_3e33_ccff),
            (0x4008_0000_0000_0000, 0x403e_c677_29b8_7d8e, 0x3db7_f279_6108_d23e),
            // chi_and_gamma_cf_1_to_20: CHIDIST(x, 24) -> Q(12, x/2) and CHIDIST(x, 4) -> Q(2, x/2)
            (0x4028_0000_0000_0000, 0x403e_22f4_2b5c_e4b9, 0x3f0e_a464_814b_b970),
            (0x4000_0000_0000_0000, 0x403e_96c4_9fac_7117, 0x3d7c_db56_58e4_5eb9),
        ];
        for &(a_bits, x_bits, expected) in q_cases {
            let actual = gratio(f64::from_bits(a_bits), f64::from_bits(x_bits))
                .1
                .to_bits();
            assert_eq!(
                actual,
                expected,
                "cb8 Q({a_bits:#018x}, {x_bits:#018x}): got {actual:#018x}, expected {expected:#018x}"
            );
        }
        // alt1_cf_x_ge_1p1: GAMMA.DIST(x, a, beta, TRUE) with a < 1 and x/beta >= 1.1.
        let p_cases: &[(u64, u64, u64, u64)] = &[
            (0x400f_15f1_f172_f422, 0x3fd7_3c49_dd27_9384, 0x400b_3a5d_dccf_779a, 0x3fed_3632_e959_7e9a),
            (0x3f9a_d9cf_49f0_a809, 0x3fc1_daff_f1d5_ace0, 0x3f97_7f3d_3dc6_7f5f, 0x3fef_1b32_d9da_beb6),
        ];
        for &(x_bits, a_bits, b_bits, expected) in p_cases {
            let got = crate::ported::beta_gamma_stats_family::gamma_dist_kernel(
                f64::from_bits(x_bits),
                f64::from_bits(a_bits),
                f64::from_bits(b_bits),
                true,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                got, expected,
                "cb8 GAMMA.DIST({x_bits:#018x}, {a_bits:#018x}, {b_bits:#018x}, TRUE)"
            );
        }
    }

    /// Excel 16.0.20527 (cb11 / dc-j9k.67): TOMS 654 `iop = 1` double-precision `st200` branch
    /// (`if x <= 0.5 { z >= -LN2 } else { a - x < 0.25 }`), PC64 `excel_x87_*` + `excel_log(x)`
    /// staging, and `excel_expm1_internal(z)` in `st200` (replacing NSWC `gratio_rexp`).
    /// Verified against Carbon cb11 probe3 straddles and nx9 frozen probe1
    /// (`SHA-256 016793aefa18576c87dd5ac5807d36aebfec845bd138a977b0b51a64aab940ea`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb11_gratio_alt1_iop1_st200_and_expm1_match_excel_bits() {
        let p_cases: &[(&str, u64, u64, u64)] = &[
            // cb11 P3_go200_x05_seam (a = 0.8125): x <= 0.5 stays in st200 with excel_expm1_internal
            ("x05_seam_m5", 0x3fea_0000_0000_0000, 0x3fdf_ffff_ffff_fffb, 0x3fdf_7f43_b8ba_f0bc),
            ("x05_seam_0", 0x3fea_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fdf_7f43_b8ba_f0bc),
            // cb11 P3_go200_a075_zln2_bit (a = 0.75): exact -2u Kahan expm1 step at z = -ln(2)+1u
            ("zln2_kahan_step", 0x3fe8_0000_0000_0000, 0x3fd9_65fe_a53d_6e3e, 0x3fdd_93aa_2ee8_b43a),
            ("zln2_next", 0x3fe8_0000_0000_0000, 0x3fd9_65fe_a53d_6e3f, 0x3fdd_93aa_2ee8_b43e),
            // cb11 P3_go200_a0875_slope (a = 0.875, x = 0.6255 -> a - x < 0.25 -> st200)
            ("a0875_slope", 0x3fec_0000_0000_0000, 0x3fe4_0418_9374_bc6a, 0x3fe0_e820_2515_38fc),
            // nx9 probe1 A_rexp_3way_gt015: excel_expm1_internal vs gratio_rexp and CR expm1
            ("nx9_gt015_a0875", 0x3fec_0000_0000_0000, 0x3fdd_16c9_b22d_9ec9, 0x3fdb_7a43_42d0_744a),
            ("nx9_gt015_a075", 0x3fe8_0000_0000_0000, 0x3fd9_81bf_5eb9_8f50, 0x3fdd_a6d3_6550_5484),
            // nx9 probe1 B_rexp_poly_vs_expm1_le015: |z| <= 0.15 uses excel_expm1_internal
            ("nx9_le015_a0875_1", 0x3fec_0000_0000_0000, 0x3fea_ff59_0668_f14f, 0x3fe4_1c79_1532_cf68),
            ("nx9_le015_a0875_2", 0x3fec_0000_0000_0000, 0x3feb_0af6_6509_62a9, 0x3fe4_2127_0576_1661),
            ("nx9_le015_a075", 0x3fe8_0000_0000_0000, 0x3fea_3c8b_59cd_8561, 0x3fe5_bc5d_d1ae_7f9d),
        ];
        for &(label, a_bits, x_bits, expected) in p_cases {
            let actual = gratio(f64::from_bits(a_bits), f64::from_bits(x_bits))
                .0
                .to_bits();
            assert_eq!(
                actual, expected,
                "cb11 {label} P({a_bits:#018x}, {x_bits:#018x}): got {actual:#018x}, expected {expected:#018x}"
            );
        }
    }

    /// Excel 16.0.20527 (dc-j9k.45.1 / nx13 Touchstone probes `probe_44_45_edge`, `edge2`,
    /// `edge3`, `probe_45_1_dens`, `probe_45_1_wide`):
    /// In `bratio_bup`, when `scale = (x * y) / a >= 1` (`a = b0 < x * y <= 0.25`), `first = scale * density`
    /// can be normal (up to ~250 * DBL_MIN) while `density` is still subnormal. Excel flushes the
    /// subnormal `density` to `0.0` before multiplying by `scale`, verified to 1 ULP across 9
    /// independent `(a, b, x)` transitions spanning `b0 in {0.001, 0.01, 0.2}`, `n in {2, 3, 4}`,
    /// and `x in [0.35, 0.69]`, alongside the `scale < 1` (`b0 = 0.5`) `first.is_subnormal()` rule.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_45_1_bup_flushes_subnormal_density_and_first_term() {
        use crate::ported::beta_gamma_stats_family::{beta_dist_kernel, flush_subnormal};
        use crate::ported::chi_f_t_family::f_dist_rt_kernel;

        // 9 exact 1-ULP adjacent-double transitions (x_zero -> 0, x_nz -> nonzero) on Excel 16.0.20527
        // where scale = x*y/b0 > 1 and density crosses DBL_MIN while first = scale*density is normal.
        // Note a1015_b2.001 specifically separates density.is_subnormal() from exp(stored).is_subnormal():
        // at 0x3fe002acc4bc5036, exp(stored) = 0x001000000000007c (normal) while density = 0x000fffffffffff9e (subnormal).
        let pairs: &[(&str, f64, f64, u64, u64, u64)] = &[
            ("a1020_b2.001", 1020.0, 2.001, 0x3fe0109c9a3853c6, 0x3fe0109c9a3853c7, 0x011f08016e795101),
            ("a1015_b2.001", 1015.0, 2.001, 0x3fe002acc4bc5036, 0x3fe002acc4bc5037, 0x011efc38cea84c8a),
            ("a1005_b2.001", 1005.0, 2.001, 0x3fdfcd0f52de5e59, 0x3fdfcd0f52de5e5a, 0x011ee3d200165e6a),
            ("a1020_b3.01",  1020.0, 3.01,  0x3fe00717925e83af, 0x3fe00717925e83b0, 0x0168792da3db6a99),
            ("a1018_b3.01",  1018.0, 3.01,  0x3fe00185b7079e0d, 0x3fe00185b7079e0e, 0x016871b0ec1215b2),
            ("a1020_b2.2",   1020.0, 2.2,   0x3fdfebfac8772e79, 0x3fdfebfac8772e7a, 0x00a0af334801317c),
            ("a675_b2.01",    675.0, 2.01,  0x3fd6827366ccdcae, 0x3fd6827366ccdcaf, 0x00e356e3a9fc719f),
            ("a1900_b2.01",  1900.0, 2.01,  0x3fe613582f24c1d3, 0x3fe613582f24c1d4, 0x00e86c0a67a73c1d),
            ("a1020_b4.001", 1020.0, 4.001, 0x3fe0109c9a3853c4, 0x3fe0109c9a3853c5, 0x02147bc1ec3bf9bf),
        ];

        for &(label, a, b, x_zr, x_nz, ex_nz) in pairs {
            let got_zr = flush_subnormal(
                beta_dist_kernel(f64::from_bits(x_zr), a, b, true, 0.0, 1.0).unwrap(),
            )
            .to_bits();
            assert_eq!(
                got_zr, 0,
                "{label} zero-side ({x_zr:#018x}): got {got_zr:#018x}, expected 0"
            );
            let got_nz = flush_subnormal(
                beta_dist_kernel(f64::from_bits(x_nz), a, b, true, 0.0, 1.0).unwrap(),
            )
            .to_bits();
            assert_eq!(got_nz, ex_nz, "{label} nonzero-side ({x_nz:#018x})");
        }

        // Deeper subnormal density (0.1 * DBL_MIN) with normal first term (~25 * DBL_MIN) flushes to 0.
        assert_eq!(
            flush_subnormal(
                beta_dist_kernel(f64::from_bits(0x3fe0075699ca4958), 1020.0, 2.001, true, 0.0, 1.0)
                    .unwrap()
            )
            .to_bits(),
            0
        );

        // When scale < 1 (b0 = 0.5), first = scale * density crosses DBL_MIN before density does
        // (probe_44_45_edge3: dens=1.5*DBL_MIN -> first=0.75*DBL_MIN -> 0; dens=2.5*DBL_MIN -> 0x009ac488062b5001).
        assert_eq!(
            flush_subnormal(
                beta_dist_kernel(f64::from_bits(0x3fdfd8a06c843d1f), 1020.0, 2.5, true, 0.0, 1.0)
                    .unwrap()
            )
            .to_bits(),
            0
        );
        let got_b25_nz = flush_subnormal(
            beta_dist_kernel(f64::from_bits(0x3fdfdcb66dc2fb20), 1020.0, 2.5, true, 0.0, 1.0)
                .unwrap(),
        )
        .to_bits();
        assert_eq!(got_b25_nz, 0x009a_c488_062b_5001, "b=2.5 first>DBL_MIN");

        // Original dc-j9k.45.1 F.DIST.RT controls (f-tail-zero-controls[21-23, 69-71]) stay 0.
        for &(x_bits, d1, d2) in &[
            (0x4063d510b1fba2fe_u64, 20.0_f64, 1000.0_f64),
            (0x4063da231f774b78, 20.0, 1000.0),
            (0x406407d4ab62a10e, 20.0, 1000.0),
            (0x408086e33efc5d29, 6.0, 1000.0),
            (0x40808b1d44e3698e, 6.0, 1000.0),
            (0x4080b131397cdb8b, 6.0, 1000.0),
        ] {
            assert_eq!(f_dist_rt_kernel(f64::from_bits(x_bits), d1, d2).unwrap().to_bits(), 0);
        }
    }

    /// Excel 16.0.20527.20196 (Carbon cb18 / dc-j9k.89): Didonato & Morris Eq. (2.8)
    /// Modified-Lentz `excel_beta_fraction` (`TINY = 1e-30`, `b0 = st(st(a/ap1)*c)`,
    /// `|del - 1| <= 10*EPS`, `alpha = st(st(nox*x)*x)`, `w = st((n*(b-n))*x)`,
    /// `e2 = st((a+n)/(s+2))`, `ct = st(c + n*yp1)`, unconditional `lam = st(a - st(ab*x))`)
    /// plus `bgrat` Ext80 unseen holdout witnesses across BETA/BINOM/F/T/INV callers.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb18_bfrac_modified_lentz_and_bgrat_ext80_match_excel() {
        use crate::ported::beta_gamma_stats_family::{beta_dist_kernel, beta_inv_kernel};
        use crate::ported::chi_f_t_family::{f_dist_kernel, f_inv_rt_kernel, t_dist_2t_kernel};
        use crate::ported::discrete_dist::binom_dist_kernel;

        // Frozen probe1 & holdout BETA.DIST(..., TRUE) witnesses isolating each Eq. (2.8) Lentz mechanism.
        let beta_cases: &[(&str, u64, u64, u64, u64)] = &[
            ("P1_clean_bfrac", 0x3f60000000000008, 0x4050000000000000, 0x4064000000000000, 0x27b411b802be8cef),
            ("P2A_tiny_1e30", 0x3fc2c68600f31c42, 0x404b800000000000, 0x4059800000000000, 0x3de34bd0fa7a0417),
            ("P2B_b0_form", 0x3fc43ededbf2e7e7, 0x4060200000000000, 0x4057600000000000, 0x365f4cfb10dc8b69),
            ("P3A_9_to_10_eps", 0x3fce1ccf853a39c5, 0x4060600000000000, 0x4069200000000000, 0x3dd0ebe8cd043129),
            ("P3B_exact_10_eps", 0x3fdb5a1acae6e132, 0x4058c00000000000, 0x4051400000000000, 0x3eea2121d7525c45),
            ("P3C_10_to_11_eps", 0x3fdbd13446e530ee, 0x4071800000000000, 0x4068c00000000000, 0x3db270c7791becc1),
            ("P4A_alpha_lr", 0x3fcc64aa8e4d1131, 0x405cc00000000000, 0x406e600000000000, 0x3ee0ecafff4aa512),
            ("P4B_e2_cterm", 0x3fcc144d55a15184, 0x404b000000000000, 0x4049000000000000, 0x3dad54819370c464),
            ("P4C_w_spill", 0x3fc8000000000000, 0x4052400000000000, 0x406140000002d46a, 0x3e6074ed20c6643a),
            ("P4D_lam_a_gt_b", 0x3fe3f5540a434fe1, 0x4064600000000000, 0x404c800000000000, 0x3f1b7bb082ec5554),
            ("H1_beta_bfrac", 0x3fefb3680c58d3d7, 0x40b6700000000000, 0x4045000000000000, 0x3fa3a657daedbab5),
            ("H5_beta_bgrat", 0x3fea964d7f0ed3d8, 0x4037800000000000, 0x3fe0000000000000, 0x3f6b4177551fdeaf),
            // dc-ua443, Touchstone 16.0.20625.20206. Stored shape polynomial,
            // last inverse-nu term, and a subnormal gamma exponent respectively.
            ("bgrat_shape", 0x3fe692cdc259299f, 0x404b5dd673809d95, 0x3fb1760b5780f1cf, 0x3dbc6f0fdad75249),
            ("bgrat_order", 0x3fe75c25a2499b5c, 0x40306b19b9509b6d, 0x3fa88ffe4c72153a, 0x3f0f6eee583a2b7c),
            ("bgrat_gamma", 0x3fee7078b0a726a6, 0x3fe0000000000000, 0x014e848000000000, 0x0170b75f9bdce82b),
            // H5 seeded bup_160 + bgrat row where stored u*summ before +w matches Excel exactly
            ("H5_bup160_store_prod", 0x3fe953012ed428e2, 0x407e500000000000, 0x3ff8000000000000, 0x35ebd21ec4a15046),
        ];
        for &(label, xb, ab, bb, expected) in beta_cases {
            let got = beta_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                got, expected,
                "cb18 {label} BETA.DIST({xb:#018x}, {ab:#018x}, {bb:#018x}): got {got:#018x}, expected {expected:#018x}"
            );
        }

        // Cross-family unseen holdout witnesses: BINOM.DIST, F.DIST, T.DIST.2T, BETA.INV, F.INV.RT.
        assert_eq!(
            binom_dist_kernel(
                f64::from_bits(0x4057000000000000),
                f64::from_bits(0x4082580000000000),
                f64::from_bits(0x3fd0e111276fb092),
                true,
            )
            .unwrap()
            .to_bits(),
            0x3dfa9bb3a5b23834,
            "cb18 H2 BINOM.DIST"
        );
        assert_eq!(
            f_dist_kernel(
                f64::from_bits(0x3ff0412599ed7c70),
                f64::from_bits(0x4069200000000000),
                f64::from_bits(0x4072c00000000000),
                true,
            )
            .unwrap()
            .to_bits(),
            0x3fe1aa6923994524,
            "cb18 H3 F.DIST"
        );
        assert_eq!(
            t_dist_2t_kernel(
                f64::from_bits(0x3ff78115df6555c5),
                f64::from_bits(0x40e1170000000000),
            )
            .unwrap()
            .to_bits(),
            0x3fc227bcef594bac,
            "cb18 H4 T.DIST.2T"
        );
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3fe33aa1511dffc5),
                f64::from_bits(0x4057800000000000),
                f64::from_bits(0x4065200000000000),
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits(),
            0x3fd75636b6ecd1d8,
            "cb18 H6 BETA.INV"
        );
        assert_eq!(
            f_inv_rt_kernel(
                f64::from_bits(0x3fcca38b8ae31d71),
                f64::from_bits(0x4074000000000000),
                f64::from_bits(0x4060400000000000),
            )
            .unwrap()
            .to_bits(),
            0x3ff1f73d1fb8ec17,
            "cb18 P7 F.INV.RT"
        );
    }

    /// Excel 16.0.20527.20196 (Carbon cb20 / dc-j9k.5):
    /// - Unified Thompson-Barnett Modified-Lentz lower incomplete gamma CF (`gratio_cf_lower`,
    ///   `TINY = 1e-30`, `ax = x87_add(a, x)` stored once, `b_k = ax + k`, `del == 1.0` stop)
    ///   for both `a < 1, x < 1.1, !go200` and `a > 20, x < 1.1` (deriving `dc-ymjf.2.154`'s
    ///   `a >= 0x79b4484bfeebc2a0` `#NUM!` from `c = a + a / 1e-30 -> +Inf` and `0 * Inf = NaN`).
    /// - Inclusive `excel_x87_sub(a, x) <= 0.25` `go200` boundary for `0.5 < x < 1.1`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb20_gratio_cf_lower_and_inclusive_go200_match_excel() {
        use crate::ported::beta_gamma_stats_family::{gamma_dist_kernel, gamma_inv_kernel};
        use crate::ported::chi_f_t_family::{chisq_dist_kernel, chisq_inv_kernel};
        use calc_value::WorksheetErrorCode;

        // Forward GAMMA.DIST(..., TRUE): P1/P2 ((a+x)+k), P3 (del == 1.0), P4 (a > 20, x < 1.1),
        // P6 (exact a - x == 0.25 inclusive go200), H1/H2 unseen holdouts.
        let gamma_fwd: &[(&str, u64, u64, u64, u64)] = &[
            ("P1_001", 0x3fc7_b8d2_03da_737d, 0x3fde_f8fd_9995_df70, 0x4004_8399_cff9_7f2e, 0x3fd3_caf2_8579_d7ef),
            ("P1_002", 0x3fdd_971b_028a_87bf, 0x3fd9_2a4a_a032_34ef, 0x4007_0b14_6350_33f0, 0x3fe0_ccb9_64b7_af24),
            ("P2_025", 0x3fc8_eaa1_df47_8f82, 0x3fec_01ec_0218_ab4e, 0x3ff9_468b_f598_b46a, 0x3fc4_4ad9_a05c_18c3),
            ("P2_026", 0x3fb1_2ce0_7826_68b8, 0x3fdb_c516_3134_f54a, 0x3fe6_d97c_15eb_1f88, 0x3fd9_2c7a_933c_68c6),
            ("P3_049", 0x3ff1_7263_4822_91d9, 0x3fe9_2ce6_55dc_8beb, 0x4000_4e88_9a4b_de4b, 0x3fe0_ddbe_02b2_842f),
            ("P4_069", 0x3fe2_267f_039e_8487, 0x404f_e201_2c9f_677f, 0x3fe0_ca23_9acf_59d0, 0x2de0_8710_c06e_d673),
            ("P6_102", 0x3ff7_1187_0a5c_5f9b, 0x3fef_1187_0a5c_5f9b, 0x4000_0000_0000_0000, 0x3fe0_e373_bb6e_95ab),
            ("P6_107", 0x3fe1_03d2_b350_5b55, 0x3fe9_03d2_b350_5b55, 0x3ff0_0000_0000_0000, 0x3fe0_e5e0_1871_2893),
            ("H1_001", 0x3fd0_6e0e_9a20_3c34, 0x3fe9_832d_dc71_be64, 0x3fff_ed2c_a43d_a16b, 0x3fc9_58d4_e01a_14c4),
            ("H2_031", 0x3fd7_9d70_326c_8c18, 0x4054_7df9_6141_fba8, 0x3fd6_f83d_932c_6e5f, 0x2696_7259_5658_1d97),
        ];
        for &(label, xb, ab, bb, expected) in gamma_fwd {
            let got = gamma_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "cb20 {label}: got {got:#018x}, expected {expected:#018x}");
        }

        // P5: dc-ymjf.2.154 overflow edge arises naturally inside gratio_cf_lower (no ad-hoc guard).
        assert_eq!(
            gamma_dist_kernel(0.5, f64::from_bits(0x79b4_484b_feeb_c29f), 0.5, true),
            Ok(0.0)
        );
        assert_eq!(
            gamma_dist_kernel(0.5, f64::from_bits(0x79b4_484b_feeb_c2a0), 0.5, true),
            Err(WorksheetErrorCode::Num)
        );

        // Forward CHISQ.DIST(..., TRUE): P3 (del == 1.0), P4 & H2 (a > 20, x < 1.1).
        for &(label, xb, dfb, expected) in &[
            ("P3_062", 0x3ffb_b6f9_bb59_d21e_u64, 0x4061_e000_0000_0000_u64, 0x2993_0dae_2ce1_9e4d_u64),
            ("P4_081", 0x3ff0_3d68_039d_d9dd, 0x4068_8000_0000_0000, 0x19ed_989f_9b9b_ad0a),
            ("H2_049", 0x4000_ae85_6083_7f40, 0x4069_a999_9999_999a, 0x1e62_f0e4_23da_c364),
        ] {
            let got = chisq_dist_kernel(f64::from_bits(xb), f64::from_bits(dfb), true)
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "cb20 {label}: got {got:#018x}, expected {expected:#018x}");
        }

        // Inverse propagation through gratio_cf_lower: GAMMA.INV (P7, P8, H4) & CHISQ.INV (P8, H7).
        for &(label, pb, ab, bb, expected) in &[
            ("P7_121", 0x3fba_d20f_7c43_ea49_u64, 0x3fe2_4626_bc7d_7dfa_u64, 0x4003_73f7_5179_3730_u64, 0x3fa3_c1cd_f07c_8a1f_u64),
            ("P8_145", 0x305b_b2f5_9bb3_faa6, 0x4046_39e3_5658_c4ee, 0x3fe2_919b_d0af_9b34, 0x3fca_c744_cf87_e17b),
            ("H4_085", 0x3ecc_a510_fdb3_60a5, 0x3fd9_29ca_9c1c_598d, 0x4009_b143_cd2f_9608, 0x3d20_a989_18df_f075),
        ] {
            let got = gamma_inv_kernel(f64::from_bits(pb), f64::from_bits(ab), f64::from_bits(bb))
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "cb20 {label}: got {got:#018x}, expected {expected:#018x}");
        }
        for &(label, pb, dfb, expected) in &[
            ("P8_153", 0x31c9_634d_f06d_5426_u64, 0x4055_4000_0000_0000_u64, 0x3fea_e8ca_c868_2c17_u64),
            ("H7_175", 0x35f4_d422_dd75_7f06, 0x404f_8000_0000_0000, 0x3fe8_57a0_2eb4_0abf),
        ] {
            let got = chisq_inv_kernel(f64::from_bits(pb), f64::from_bits(dfb))
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "cb20 {label}: got {got:#018x}, expected {expected:#018x}");
        }
    }

    /// Excel 16.0.20625.20108 (Carbon cb23 / dc-j9k.71 + dc-j9k.5 + dc-j9k.95):
    /// Exact `gratio` `go200` (`st200`) PC64 arithmetic with no fitted threshold:
    /// - Rule 1A: direct division by `denom_g = x87_mul(a, excel_exp(gammaln_excel(a)))` for all `a < 1`,
    ///   replacing both `g = 1 + h` and the fitted `5e-15` tiny-`a` switch (`dc-j9k.95`).
    /// - Rule 1B: direct `w = excel_exp(z)` instead of `0.5 + (0.5 + l)`.
    /// - Rule 1C: direct `k = 1..` alternating `j(a, x)` series with `-c * (x / k)` and subnormal term flush.
    /// - Rule 1D: spilled Kahan `l = excel_expm1_spilled(z)`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb23_gratio_go200_exact_arithmetic_and_gamma_inv_plateaus_match_excel() {
        use crate::ported::beta_gamma_stats_family::{
            beta_dist_kernel, beta_inv_kernel, gamma_dist_kernel, gamma_inv_kernel,
        };

        // GAMMA.DIST(..., TRUE) across C2 (a >= 0.7), C3 (w = exp), C4a (k=1..), C4b (-c*(x/k)),
        // C5 (spilled l), C7 (unbiased holdout), and S2 (plateau holdout).
        for &(label, xb, ab, bb, expected) in &[
            ("C2_000", 0x3fea_bf7d_f231_536d_u64, 0x3fea_1b8c_1712_909d_u64, 0x3ff0_0000_0000_0000_u64, 0x3fe4_ea23_fce0_b279_u64),
            ("C2_008", 0x4001_1e3a_418b_ae61, 0x3fe7_43da_2aea_3e9a, 0x4002_b09f_7aed_f248, 0x3fe7_2918_7fcc_5c62),
            ("C3_000", 0x3fec_dd04_84f7_9054, 0x3fe2_c9ce_7fba_08b2, 0x3ff3_b367_249d_f07a, 0x3fe7_5251_250b_f897),
            ("C3_010", 0x3fe1_e4f0_4c26_3de2, 0x3fdd_174d_c80f_e116, 0x3ff4_5ff1_d931_fe28, 0x3fe5_d8cc_81a2_3bd2),
            ("C4a_001", 0x3ff8_798f_52e2_9d37, 0x3fe6_7818_cfda_5e3c, 0x3ffb_2835_ee48_cee2, 0x3fe7_5ec2_755f_ae3a),
            ("C4b_005", 0x3ff2_f687_ca57_8754, 0x3fdb_ee1c_9d39_80cc, 0x3ff5_b246_10a7_9a1f, 0x3fea_efaf_30b5_0fcd),
            ("C5_000", 0x3fe9_f89b_bfa4_f8c8, 0x3fe7_ccb7_8949_ec10, 0x3ff0_0000_0000_0000, 0x3fe5_bba5_a9e8_a7ec),
            ("C7_023", 0x3f46_ea51_e7de_ebe4, 0x3f99_4458_6301_2d8f, 0x3fca_0f43_14a8_8667, 0x3fec_33c7_ba98_4b03),
            ("S2_002", 0x4008_4f0b_b0a6_d1d6, 0x3fe6_424e_477e_d59d, 0x400e_4b8b_1b68_d6e0, 0x3fe6_6124_b639_ba46),
        ] {
            let got = gamma_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "cb23 GAMMA.DIST {label}: got {got:#018x}, expected {expected:#018x}");
        }

        // GAMMA.INV / GAMMAINV: 9,061-ULP gross row $[4740] plus C1..C5/C7/S2 controls.
        for &(label, pb, ab, bb, expected) in &[
            ("gross_4740", 0.9999293760171398_f64.to_bits(), 0.0097_f64.to_bits(), 1.0_f64.to_bits(), 0x4087_1fff_ffd0_aed2_u64),
            ("C1_000", 0x3fef_ff76_beb2_a019, 0x3f84_6a72_bb3e_03a8, 0x3fe0_3ee0_49f7_ee60, 0x3ffc_f4cf_6ac4_16bf),
            ("C1_008", 0x3fef_fc34_8c1d_ee13, 0x3f8e_75a9_2575_9a22, 0x3ffa_f045_e636_34e6, 0x400f_a90b_f7cd_d722),
            ("C2_012", 0x3fe6_55b3_bb68_4db0, 0x3fe7_0e08_d9a6_2a79, 0x4005_394c_db2f_6ff7, 0x4001_a78b_ac5b_0bdb),
            ("C3_019", 0x3fed_18a2_e7f7_3b2c, 0x3fc5_6347_c95f_1a86, 0x4000_c82c_08bc_2200, 0x3ff2_8aa9_ec23_8c85),
            ("C4a_010", 0x3fe9_2a97_8385_5821, 0x3fe3_0d6e_fe97_e0c3, 0x3ffb_2fca_9af1_9d7e, 0x3ff9_4567_a144_c783),
            ("C4b_008", 0x3feb_a508_a95c_abd1, 0x3fda_141d_dbc5_c6a8, 0x3ff9_baa5_da92_a2d8, 0x3ff7_be58_e865_8368),
            ("C5_008", 0x3fe5_069d_5174_c900, 0x3fbf_88ca_2b63_baac, 0x3ff0_0000_0000_0000, 0x3f95_4de5_5238_0728),
            ("C7_031", 0x3fe6_3ad0_4978_8df4, 0x3fb1_ecd8_7e33_8397, 0x3fea_929f_196c_f7a7, 0x3f66_4821_1947_0f70),
            ("S2_006", 0x3fef_95fd_aa33_fb61, 0x3f6d_9204_7fb4_e900, 0x3fd3_c5c5_7a81_9d77, 0x3f73_9b9d_239f_1714),
            ("S2_gammainv_000", 0x3fef_644b_21b5_e039, 0x3f6a_9aba_7628_3340, 0x4002_7b71_9fc2_d074, 0x3f6c_f853_61a1_3a0c),
        ] {
            let got = gamma_inv_kernel(
                f64::from_bits(pb),
                f64::from_bits(ab),
                f64::from_bits(bb),
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "cb23 GAMMA.INV {label}: got {got:#018x}, expected {expected:#018x}");
        }

        // BETA.DIST / BETADIST / BETA.INV through bgrat -> gratio go200, including tiny-shape
        // subnormal term flush (C6a, as1 shape-15/98) and 1 + b == 1 without any 5e-15 threshold (S2_001).
        for &(label, xb, ab, bb, expected) in &[
            ("C1_012", 0x3fef_f957_4ffa_2d06_u64, 0x4033_279e_d681_6612_u64, 0x3f9d_e756_ccd8_c7c0_u64, 0x3fb9_dfdd_6bd8_5495_u64),
            ("C2_020", 0x3fef_346a_28a4_804d, 0x403b_c971_79ae_7e24, 0x3fe9_f17c_aa27_fccd, 0x3fd9_ca52_9a91_b395),
            ("C4a_014", 0x3fef_74b8_6cf5_d4ce, 0x4049_792f_0a18_07a4, 0x3fd3_b276_f0cb_13ed, 0x3fbb_1046_8b82_5807),
            ("C4b_012", 0x3fef_8a10_3d31_e120, 0x404f_7916_807b_74c2, 0x3fed_c3b5_9bcc_c15c, 0x3fd7_ae6f_d354_036e),
            ("C5_012", 0x3fef_d734_063e_269f, 0x4053_605a_6ae7_c124, 0x3fb9_8895_3489_a912, 0x3fb3_22b6_e4d6_dc0f),
            ("C6a_001", 0x3fef_fffe_f87c_238e, 0x405b_c875_fc75_7661, 0x02d7_7b6f_37df_bbe9, 0x030b_220c_5a76_0f96),
            ("C6a_010", 0x3fef_ffc8_520a_c50b, 0x404c_ef0f_b138_b448, 0x0184_31f7_e9fd_10f0, 0x01ad_d847_dd7c_18dc),
            ("as1_shape15", 0x3fef_ff81_c1ea_49d1, 0x4066_fb43_f1d0_f4df, 0x01d5_3aa4_9a7d_c562, 0x01f4_e972_685e_8dbe),
            ("as1_shape98", 0x3fef_fff8_9abb_500f, 0x4030_72fd_ccc0_ebfb, 0x02e7_9b91_9210_983d, 0x031b_2c81_c413_aca9),
            ("S2_tiny_b_001", 0x3fef_fff1_75aa_14ca, 0x4031_6e12_01b8_83c0, 0x25cc_edac_ce90_d709, 0x25fe_a360_baba_4d27),
        ] {
            let got = beta_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "cb23 BETA.DIST {label}: got {got:#018x}, expected {expected:#018x}");
        }
        assert_eq!(
            beta_inv_kernel(
                f64::from_bits(0x3fef_e2af_eb3c_764e),
                f64::from_bits(0x3f84_4189_fc9a_6a33),
                f64::from_bits(0x4040_cc14_85b9_d7cc),
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits(),
            0x3f96_12cb_71e2_2a20,
            "cb23 BETA.INV C1_020"
        );
    }

    /// rw1 / dc-j9k.95: `gratio` `go200` divides by `denom_g = a * excel_exp(gammaln_excel(a))`
    /// uniformly for all `a < 1` with no fitted `5e-15` tiny-`a` switch and no `excel_exp_div`.
    /// Verifies five Excel 16.0.20625.20108 `1 + b == 1` controls where the old fitted switch
    /// missed by 15..64 ULP, plus monotone continuity across adjacent tiny `a` values.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_95_gratio_tiny_shape_normalizer_has_no_fitted_threshold() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;

        for &(label, xb, ab, bb, expected) in &[
            ("S2_tiny_b_001", 0x3fef_fff1_75aa_14ca_u64, 0x4031_6e12_01b8_83c0_u64, 0x25cc_edac_ce90_d709_u64, 0x25fe_a360_baba_4d27_u64),
            ("S2_tiny_b_004", 0x3fef_d4c9_2678_38fb, 0x4060_15b6_da2c_aa3c, 0x0695_673d_5a53_5196, 0x0680_afff_63f3_3541),
            ("S2_tiny_b_007", 0x3fef_ffe9_eee6_bf7b, 0x4071_8543_c15d_ec28, 0x2b41_75d4_60c4_752d, 0x2b66_eea0_d8c4_380b),
            ("S2_tiny_b_012", 0x3fef_fe39_2740_d868, 0x4053_3350_1da3_1d0b, 0x18d2_1a9e_f37a_a878, 0x18f0_0651_6688_02d8),
            ("S2_tiny_b_019", 0x3fef_d14c_fecf_51fe, 0x4053_59b2_abd3_d88c, 0x30d4_bded_573a_97ee, 0x30ca_8f6c_6cb6_87c2),
        ] {
            let b = f64::from_bits(bb);
            assert_eq!(1.0 + b, 1.0, "{label} expects 1 + b == 1");
            let got = beta_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                b,
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(
                got, expected,
                "dc-j9k.95 {label}: got {got:#018x}, expected {expected:#018x}"
            );
        }

        // Continuity across neighbouring tiny `a` around 0x2746_cc43_efa1_3925 (1 + a == 1):
        // bounded solely by Excel's single-ULP `gammaln_excel(a)` step (~5.7e-14 at |ln a| ~ 277),
        // with no fitted `5e-15` normalizer switch.
        let base_bits = 0x2746_cc43_efa1_3925_u64;
        let mut prev_q = gratio(f64::from_bits(base_bits - 8), 0.5).1;
        for delta in -7_i64..=8 {
            let a = f64::from_bits(base_bits.wrapping_add_signed(delta));
            assert_eq!(1.0 + a, 1.0);
            let q = gratio(a, 0.5).1;
            assert!(
                q.is_finite() && (q - prev_q).abs() <= 1e-13 * q,
                "discontinuity at delta={delta}: prev={prev_q:e}, q={q:e}"
            );
            prev_q = q;
        }
    }

    /// Excel 16.0.20625.20108 (Carbon cb27 Suite 3, frozen SHA-256 fccba5bb, dc-j9k.70):
    /// Controls for all three bgrat call sites, originally used to distinguish
    /// stopping tolerances. The fixed-order expansion must also preserve these bits.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cb27_bgrat_eps0_matches_excel_across_beta_f_t_callers() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        let eval = |name: &str, args: &[u64]| -> u64 {
            let target = catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap_or_else(|e| panic!("unknown function {name}: {e:?}"));
            let vals: Vec<CalcValue> = args
                .iter()
                .map(|&bits| CalcValue::number(f64::from_bits(bits)))
                .collect();
            let mut prepared = SliceArgs(&vals);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let value = invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{name}({args:?}) faulted: {fault:?}"));
            value
                .as_number()
                .unwrap_or_else(|| panic!("{name}({args:?}) returned non-number {value:?}"))
                .to_bits()
        };

        // B3c: 10/10 unseen T*INV + CONFIDENCE.T controls (2..22 ULP off at eps = 1e-15).
        let t_cases: &[(&str, &str, &[u64], u64)] = &[
            ("T.INV.2T", "0016", &[0x3fd3_e923_329a_d2bf, 0x4014_0000_0000_0000], 0x3ff2_060f_5af0_837d),
            ("TINV", "0017", &[0x3fd2_3727_7211_f57f, 0x4014_0000_0000_0000], 0x3ff3_2ad9_42d7_6802),
            ("T.INV", "0018", &[0x3fef_b941_c7a6_6ee2, 0x4042_0000_0000_0000], 0x4003_f82b_1cff_1ba8),
            ("CONFIDENCE.T", "0019", &[0x3fd3_5230_e079_dc35, 0x3fec_fd52_cd5f_2cf8, 0x4045_8000_0000_0000], 0x3fc2_7bc1_bc4a_452e),
            ("T.INV.2T", "0020", &[0x3f76_50c4_ff37_7ff2, 0x4043_0000_0000_0000], 0x4007_94d3_4d2f_db60),
            ("TINV", "0021", &[0x3fb4_07ea_f29e_778f, 0x4040_0000_0000_0000], 0x3ffd_1b89_925b_3de4),
            ("T.INV", "0022", &[0x3f7a_1fa1_e72c_3ae1, 0x404b_8000_0000_0000], 0xc004_98df_bf1e_426b),
            ("CONFIDENCE.T", "0023", &[0x3fc5_62bc_14fc_d7a0, 0x4014_ee74_e647_c196, 0x4020_0000_0000_0000], 0x4006_d115_77c1_f26a),
            ("T.INV.2T", "0024", &[0x3fd2_6e86_65d5_bdac, 0x4010_0000_0000_0000], 0x3ff3_96f5_b9b6_d97c),
            ("TINV", "0025", &[0x3fd0_fc1b_8da6_5b9a, 0x4014_0000_0000_0000], 0x3ff4_0f05_3d58_d474),
        ];
        for &(func, id, args, expected) in t_cases {
            let got = eval(func, args);
            assert_eq!(
                got, expected,
                "cb27 B3c {func} {id}: got {got:#018x}, expected {expected:#018x}"
            );
        }

        // B3b: 12 exact unseen F.INV / F.INV.RT / FINV controls (3..6 ULP off at eps = 1e-15).
        let f_cases: &[(&str, &str, &[u64], u64)] = &[
            ("F.INV", "0000", &[0x3fee_bda9_8795_5fb6, 0x4022_0000_0000_0000, 0x405a_c000_0000_0000], 0x4000_7e4e_7f2e_9658),
            ("F.INV.RT", "0001", &[0x3fa4_2567_86aa_04a0, 0x4022_0000_0000_0000, 0x405a_c000_0000_0000], 0x4000_7e4e_7f2e_9658),
            ("F.INV.RT", "0002", &[0x3fd5_2168_f5e3_1e2c, 0x4022_0000_0000_0000, 0x403a_0000_0000_0000], 0x3ff3_6192_644a_1bb8),
            ("FINV", "0003", &[0x3fd5_2168_f5e3_1e2c, 0x4022_0000_0000_0000, 0x403a_0000_0000_0000], 0x3ff3_6192_644a_1bb8),
            ("F.INV", "0006", &[0x3fe6_62dd_fd61_8a06, 0x4014_0000_0000_0000, 0x4045_8000_0000_0000], 0x3ff4_1775_ba95_b7df),
            ("F.INV.RT", "0007", &[0x3fd3_3a44_053c_ebf4, 0x4014_0000_0000_0000, 0x4045_8000_0000_0000], 0x3ff4_1775_ba95_b7df),
            ("F.INV", "0008", &[0x3fef_4582_1d0f_11e4, 0x4014_0000_0000_0000, 0x404a_8000_0000_0000], 0x4006_ff29_227a_b235),
            ("F.INV.RT", "0009", &[0x3f97_4fbc_5e1d_c380, 0x4014_0000_0000_0000, 0x404a_8000_0000_0000], 0x4006_ff29_227a_b235),
            ("F.INV.RT", "0010", &[0x3fd7_c7b6_97d1_56e7, 0x401c_0000_0000_0000, 0x4045_0000_0000_0000], 0x3ff1_d936_5b6f_7399),
            ("FINV", "0011", &[0x3fd7_c7b6_97d1_56e7, 0x401c_0000_0000_0000, 0x4045_0000_0000_0000], 0x3ff1_d936_5b6f_7399),
            ("F.INV.RT", "0014", &[0x3fdb_9cb0_1bf9_1fc6, 0x401c_0000_0000_0000, 0x403e_0000_0000_0000], 0x3ff0_7958_4806_60b8),
            ("FINV", "0015", &[0x3fdb_9cb0_1bf9_1fc6, 0x401c_0000_0000_0000, 0x403e_0000_0000_0000], 0x3ff0_7958_4806_60b8),
        ];
        for &(func, id, args, expected) in f_cases {
            let got = eval(func, args);
            assert_eq!(
                got, expected,
                "cb27 B3b {func} {id}: got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    /// The twenty-term recurrence sum before `bgrat` (dc-j9k.55, lane lb1, Excel 16.0.20625 through
    /// Touchstone): Excel evaluates the first nineteen terms by Horner over the stored coefficients
    /// in binary64 and adds the last term `c_19 * exp(19 ln x)` as one stored product. Rows the
    /// earlier extended-precision forward sum missed by 1 to 10 ULP: `BETA.DIST(z, 12.5, 0.5)` across
    /// the arm, quarter-step shapes at `x = 0.75` and `0.875` (one with every ratio exactly 1), and
    /// `T.DIST.2T` rows of dc-j9k.523 (`~/codex-runs/cl8/bank-rows/dc-j9k523-T.DIST.2T.json`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_55_twenty_term_sum_is_horner_plus_last_term() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        let eval = |name: &str, args: &[CalcValue]| -> u64 {
            let target = catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap_or_else(|e| panic!("unknown function {name}: {e:?}"));
            let mut prepared = SliceArgs(args);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let value = invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{name} faulted: {fault:?}"));
            value
                .as_number()
                .unwrap_or_else(|| panic!("{name} returned non-number {value:?}"))
                .to_bits()
        };
        let num = |bits: u64| CalcValue::number(f64::from_bits(bits));

        // (z, a, b, Excel BETA.DIST(z, a, b, TRUE))
        let beta_cases: &[(u64, u64, u64, u64)] = &[
            (0x3fe6_7448_babf_27da, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3f6a_43a8_fd78_7610),
            (0x3fe7_7937_c9dd_2b84, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3f77_f1c8_dab6_1f2d),
            (0x3fe8_58fd_9ad2_6174, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3f83_bdb2_9dc3_3c9b),
            (0x3fe9_534e_a95c_0c22, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3f91_083f_8d0c_4f94),
            (0x3fea_2f06_b947_ff83, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3f9b_39de_b27d_f28c),
            (0x3feb_12af_f857_6429, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fa5_fa22_7508_b46f),
            (0x3fec_0480_8e44_d158, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fb2_334e_1634_14ae),
            (0x3fec_b458_3c30_33f2, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fba_47b3_8cf0_ee85),
            (0x3fed_7b8e_49d0_e918, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fc4_06f6_6ae6_48ef),
            (0x3fee_124b_910e_8ed9, 0x4029_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fcb_ca3b_48c3_f4d3),
            (0x3fec_0000_0000_0000, 0x4018_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fcb_835a_bf5d_0a63),
            (0x3fec_0000_0000_0000, 0x401c_0000_0000_0000, 0x3fef_ffff_ffff_ffff, 0x3fd9_21ed_ffff_fff7),
            (0x3fe8_0000_0000_0000, 0x4016_0000_0000_0000, 0x3fd0_0000_0000_0000, 0x3fa1_9a30_58f2_3762),
            (0x3fe8_0000_0000_0000, 0x4021_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3f9d_f5d1_9320_59cf),
            (0x3fec_0000_0000_0000, 0x402e_0000_0000_0000, 0x3fe8_0000_0000_0000, 0x3fb6_1832_00e0_71a7),
            (0x3fec_0000_0000_0000, 0x4017_0000_0000_0000, 0x3fd0_0000_0000_0000, 0x3fba_edd3_bd86_4a79),
            (0x3fe8_0000_0000_0000, 0x4025_0000_0000_0000, 0x3fe8_0000_0000_0000, 0x3f9e_17f3_bb99_6491),
        ];
        for &(z, a, b, expected) in beta_cases {
            let got = eval("BETA.DIST", &[num(z), num(a), num(b), CalcValue::logical(true)]);
            assert_eq!(
                got, expected,
                "BETA.DIST({z:#018x}, {a:#018x}, {b:#018x}, TRUE) got {got:#018x}, expected {expected:#018x}"
            );
        }

        // (x, df, Excel T.DIST.2T(x, df))
        let t_cases: &[(u64, u64, u64)] = &[
            (0x4000_0000_0000_0000, 0x4039_0000_0000_0000, 0x3fac_ea6b_71e2_d8bd),
            (0x3fe3_4470_85c2_3d42, 0x4038_0000_0000_0000, 0x3fe1_b023_03b9_1ac8),
            (0x3fe3_d940_c7c9_c8e4, 0x4014_0000_0000_0000, 0x3fe1_fdfb_5255_2096),
            (0x4007_8df9_e429_c798, 0x4038_0000_0000_0000, 0x3f7d_00a4_9705_baf5),
            (0x3ff6_a6db_de8e_0a0d, 0x4038_0000_0000_0000, 0x3fc5_b8b8_4c47_3c90),
            (0x3ff4_f74b_68f6_ee38, 0x4038_0000_0000_0000, 0x3fc9_ea99_9631_302e),
            (0x3ffe_599d_2a8b_1c67, 0x4038_0000_0000_0000, 0x3fb1_e7b6_b7f6_7a96),
            (0x3ffd_9037_e8fe_dd3e, 0x4039_0000_0000_0000, 0x3fb3_9630_5ea6_2c7d),
            (0x3fe0_ebe0_bc03_761e, 0x403a_0000_0000_0000, 0x3fe3_3ef2_c492_d16c),
            (0x3fec_59e7_bcda_53ef, 0x4039_0000_0000_0000, 0x3fd8_94ac_8714_df7e),
        ];
        for &(x, df, expected) in t_cases {
            let got = eval("T.DIST.2T", &[num(x), num(df)]);
            assert_eq!(
                got, expected,
                "T.DIST.2T({x:#018x}, {df:#018x}) got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    /// The recurrence loop for `b > 1` (the `b`-reduction before `bpser` or the twenty-term
    /// shift) is the same routine as the twenty-term sum (dc-j9k.45, lane lb1): Horner over the
    /// stored coefficients in binary64 up to the largest term, then the later terms forward as
    /// stored `c_i * exp(i ln x)`.
    /// Recorded Excel rows the forward sum of `exp(m ln x)` powers missed by 1 to 12 ULP: the
    /// dc-dnbcq ours-wrong rows of BINOM.DIST, BINOMDIST, NEGBINOM.DIST, F.DIST, F.DIST.RT, FDIST,
    /// BETADIST and BETA.DIST (builds 20228 to 20527) and fresh rows on build 20625 (lb1 E16).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_45_recurrence_loop_shares_the_horner_sum() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        #[derive(Clone, Copy)]
        enum Arg {
            N(u64),
            T,
        }
        use Arg::{N, T};

        let eval = |name: &str, args: &[Arg]| -> u64 {
            let target = catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap_or_else(|e| panic!("unknown function {name}: {e:?}"));
            let vals: Vec<CalcValue> = args
                .iter()
                .map(|arg| match *arg {
                    N(bits) => CalcValue::number(f64::from_bits(bits)),
                    T => CalcValue::logical(true),
                })
                .collect();
            let mut prepared = SliceArgs(&vals);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            let value = invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{name} faulted: {fault:?}"));
            value
                .as_number()
                .unwrap_or_else(|| panic!("{name} returned non-number {value:?}"))
                .to_bits()
        };

        let cases: &[(&str, &[Arg], u64)] = &[
            ("BINOM.DIST", &[N(0x3ff0_0000_0000_0000), N(0x403f_0000_0000_0000), N(0x3f9e_1575_29e3_6da4), T], 0x3fe8_9c3a_ebae_dfd8),
            ("BINOM.DIST", &[N(0x4040_8000_0000_0000), N(0x4059_0000_0000_0000), N(0x3fe6_6666_6666_6670), T], 0x3d1d_eff3_d5e5_d802),
            ("BINOMDIST", &[N(0x4038_0000_0000_0000), N(0x4040_8000_0000_0000), N(0x3fe3_843d_5bc6_39b1), T], 0x3fee_33b7_12cf_3029),
            ("BINOMDIST", &[N(0x4052_4000_0000_0000), N(0x405b_8000_0000_0000), N(0x3fe3_043d_12a0_f5fb), T], 0x3fee_3601_6458_fbe1),
            ("NEGBINOM.DIST", &[N(0x4010_0000_0000_0000), N(0x4026_0000_0000_0000), N(0x3fe8_0000_0000_0000), N(0x3ff0_0000_0000_0000)], 0x3fe5_f7b1_5d80_0000),
            ("NEGBINOM.DIST", &[N(0x402a_0000_0000_0000), N(0x401c_0000_0000_0000), N(0x3fd5_74ca_e2c0_416c), T], 0x3fe0_e54b_cf46_48ca),
            ("F.DIST", &[N(0x3ff3_62c6_c6f0_ce4b), N(0x4026_0000_0000_0000), N(0x4022_0000_0000_0000), N(0x3ff0_0000_0000_0000)], 0x3fe3_6dc8_d324_1b19),
            ("F.DIST", &[N(0x3ff1_a033_4479_8ed4), N(0x4026_0000_0000_0000), N(0x4010_0000_0000_0000), N(0x3ff0_0000_0000_0000)], 0x3fdf_8647_b6f2_5b5a),
            ("F.DIST", &[N(0x3ffa_a8e7_aaf0_fce8), N(0x4033_0000_0000_0000), N(0x4014_0000_0000_0000), T], 0x3fe6_69e6_1070_1e62),
            ("F.DIST.RT", &[N(0x3fe8_84c6_1546_ef8d), N(0x4069_2000_0000_0000), N(0x4046_8000_0000_0000)], 0x3fec_70d3_3380_3125),
            ("F.DIST.RT", &[N(0x3feb_401c_593e_2bd2), N(0x4047_0000_0000_0000), N(0x4033_0000_0000_0000)], 0x3fe5_ccdc_8601_621c),
            ("F.DIST.RT", &[N(0x3fe6_aeb4_22fa_dda3), N(0x4059_0000_0000_0000), N(0x4044_ffff_ffff_ffff)], 0x3fed_48b8_242b_6196),
            ("FDIST", &[N(0x4004_554c_6da5_ebfd), N(0x4026_0000_0000_0000), N(0x4014_0000_0000_0000)], 0x3fc4_0d24_6fe1_8c6b),
            ("FDIST", &[N(0x3ff0_27d6_583c_0f7b), N(0x4026_0000_0000_0000), N(0x4010_0000_0000_0000)], 0x3fe1_8575_3722_5df1),
            ("FDIST", &[N(0x4004_554c_6da5_ebf4), N(0x4026_0000_0000_0000), N(0x4014_0000_0000_0000)], 0x3fc4_0d24_6fe1_8c7a),
            ("FDIST", &[N(0x4004_554c_6da5_ebb1), N(0x4026_0000_0000_0000), N(0x4014_0000_0000_0000)], 0x3fc4_0d24_6fe1_8ce8),
            ("BETADIST", &[N(0x3fd4_d371_43b5_ce3c), N(0x4021_216f_0eeb_4070), N(0x403c_152a_7892_9164)], 0x3fec_ca20_b2ff_412b),
            ("BETADIST", &[N(0x3fff_f7ce_d916_872b), N(0x4020_0000_0000_0000), N(0x4026_0000_0000_0000), N(0x3ff0_0000_0000_0000), N(0x4008_0000_0000_0000)], 0x3fe8_392e_33f9_644f),
            ("BETADIST", &[N(0x3fd2_2abc_16f2_f024), N(0x4043_4000_0000_0000), N(0x4061_58fe_3fad_53a2)], 0x3fef_5c4a_d815_0c2d),
            ("BETA.DIST", &[N(0x3fdf_fc00_0000_0000), N(0x4026_0000_0000_0000), N(0x4024_0000_0000_0000), T], 0x3fda_4e80_5e31_564e),
            ("BETA.DIST", &[N(0x3fd0_782f_f5e3_edbd), N(0x4012_0000_0000_0000), N(0x4028_0000_0000_0000), T], 0x3fde_975f_4375_4779),
            ("BETA.DIST", &[N(0x3fcf_9a39_9177_ad9c), N(0x4014_0000_0000_0000), N(0x4024_0000_0000_0000), T], 0x3fcf_ec79_f49b_19a5),
            // Fresh rows, Excel 16.0.20625 (lb1 E16).
            ("BINOM.DIST", &[N(0x403a_0000_0000_0000), N(0x4061_4000_0000_0000), N(0x3fe2_15c7_cdbd_66ce), T], 0x3c01_6bcb_6bea_70e9),
            ("BINOM.DIST", &[N(0x4043_0000_0000_0000), N(0x4066_4000_0000_0000), N(0x3fd6_ed83_92d5_2c2f), T], 0x3ef5_8dd2_d2db_26a2),
            ("NEGBINOM.DIST", &[N(0x4052_8000_0000_0000), N(0x403c_0000_0000_0000), N(0x3fd5_094c_d434_5628), T], 0x3fec_c91d_b9df_611d),
            ("NEGBINOM.DIST", &[N(0x4040_8000_0000_0000), N(0x403e_0000_0000_0000), N(0x3fc6_f296_6fa4_4028), T], 0x3e71_cfa8_c3fb_48f8),
            ("BINOM.DIST.RANGE", &[N(0x4059_8000_0000_0000), N(0x3fce_2781_2455_2698), N(0x4031_0000_0000_0000), N(0x4033_0000_0000_0000)], 0x3fbb_fe6a_83dc_3f29),
            ("BINOM.DIST.RANGE", &[N(0x4042_8000_0000_0000), N(0x3fe3_1f20_fad2_0815), N(0x4014_0000_0000_0000), N(0x401c_0000_0000_0000)], 0x3e9e_7bdb_11c2_b0ea),
        ];
        for (index, &(name, args, expected)) in cases.iter().enumerate() {
            let got = eval(name, args);
            assert_eq!(
                got, expected,
                "{name} row {index}: got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    /// Excel 16.0.20625 (BETA.DIST rows of dc-iuwct.63; lane fxd1, 2026-12-11): after the bup_160
    /// reduction a bgrat whose correction flushes with a total below 2^-970 answers 0, not the seed.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn bup_160_seeded_bgrat_below_two_to_minus_970_is_zero() {
        let b = f64::from_bits;
        for (x, a, shape) in [
            (0x3fe68fb123f860a9_u64, 0x409f400000000000_u64, 0x3ff8000000000000_u64),
            (0x3fe68fb123f860a9, 0x409f400000000000, 0x400c000000000000),
            (0x3fef82cf44902e39, 0x40e5f90000000000, 0x4004000000000000),
            (0x3fef8551d8273774, 0x40e5f90000000000, 0x400000008637bd06),
        ] {
            let (x, a, shape) = (b(x), b(a), b(shape));
            assert_eq!(bratio_checked(a, shape, x, 1.0 - x).map(|r| r.0), Ok(0.0), "x={x} a={a} b={shape}");
        }
    }

    /// The asymptotic arm's shape offset `bm1 = (b - 0.5) - 0.5` (TOMS 708 `bgrat`) is one C
    /// statement on the x87: both differences in the register, one store. For `b < 1/4` the first
    /// difference does not fit binary64, and rounding it there first (as a plain `f64` expression
    /// does) moves `bm1` by one ulp when `b - 1` is just off a midpoint, then `nu = a + bm1 / 2` by
    /// one ulp when that sum is a tie, and the answer by up to 39 ulp.
    ///
    /// Excel 16.0.20625.20142 through Touchstone (dc-7me49, lane fbl5, 2026-12-06): of 200,000
    /// random rows (`b` 1e-5 .. 0.25, `a` 0.6 .. 3000, x 0.55 .. 0.9995) the two forms differ on
    /// 80, frozen before asking (SHA-256 2c08394d472026dd): register form 80 of 80, binary64 form
    /// 0 of 80. The first eight rows are the misses of two random samples that located it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn bgrat_shape_offset_is_stored_once_from_the_register() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;
        let cases: &[(u64, u64, u64, u64)] = &[
            (0x3fe66d1f1e9db937, 0x403106de2ea76366, 0x3fb5dae5df0e1afb, 0x3f06514da3a248be), // before -11 ulp
            (0x3fe66e5dc85bfafd, 0x4033d52d59e7e94e, 0x3fa3e141ae931a09, 0x3ed7c747140c026c), // before +16 ulp
            (0x3fe791dee4cdc130, 0x4035db09388bd841, 0x3fbc681b78208305, 0x3efd7476fa131933), // before +12 ulp
            (0x3fe74280d80fbe42, 0x403236996d668a3e, 0x3fa4e49168ce65f5, 0x3ef916e04d1ccb9f), // before -1 ulp
            (0x3fe75c97459013fc, 0x40328eaf4add8c58, 0x3fbcbca976137105, 0x3f13705b978299dd), // before +8 ulp
            (0x3fe95cb5bd56cc12, 0x402f031bdee90a08, 0x3fbca089f10f497b, 0x3f4f9282e45e595f), // before +2 ulp
            (0x3fe97bcb8136fad4, 0x4035f3e4b31e786a, 0x3fb05be8528c56fb, 0x3f192b41bc1aa230), // before -9 ulp
            (0x3fe7377c9eed0869, 0x40302b27cb7d21fb, 0x3fa98f2da0ac790a, 0x3f101446597fb3e6), // before +3 ulp
            // From the frozen separators: x, a, b as noted; the last two are ordinary small misses.
            (0x3fe70dd63a23dd8a, 0x4060083e3f3a937a, 0x3f914cb6e8652fea, 0x3b7462a4916ba1a5), // a=128.3 b=0.0169, before -39 ulp
            (0x3fe92f822b58ab0c, 0x405fbbedd4af597f, 0x3f163a3417b0128e, 0x3c0c57f4b2184d5e), // a=126.9 b=8e-5, before +27 ulp
            (0x3fe9fff20cebdb16, 0x4035e56c825303db, 0x3f296f527f89f404, 0x3e9cd6f93c9e9172), // a=21.9 b=1.9e-4, before -27 ulp
            (0x3fe89459d14e6598, 0x404eb5a088ebc483, 0x3f1143245087e8b5, 0x3d5c6e00cc5160c8), // a=61.4 b=7e-5, before -25 ulp
            (0x3fe722f053d68728, 0x404badf564fc4ff6, 0x3f7558859fbcdfbe, 0x3d9736c1b6408e43), // a=55.4 b=0.0052, before -24 ulp
            (0x3feba8f363411abc, 0x40438f5b8a1ec4f0, 0x3f74f74be465dfaa, 0x3ec7f70ec101ed56), // a=39.1 b=0.0051, before -23 ulp
            (0x3fed2965c35cf002, 0x40452df6bb10fcc2, 0x3eecf607e840918f, 0x3e700bae66e75a8e), // a=42.4 b=1e-5, before +5 ulp
            (0x3fe96de80d1615e8, 0x403047f3540c39a9, 0x3f2f3392b65d081b, 0x3eb7ba3f4c5082df), // a=16.3 b=2.4e-4, before +5 ulp
        ];
        for &(xb, ab, bb, expected) in cases {
            let got = beta_dist_kernel(f64::from_bits(xb), f64::from_bits(ab), f64::from_bits(bb), true, 0.0, 1.0)
                .unwrap()
                .to_bits();
            assert_eq!(got, expected, "BETA.DIST({xb:#018x}, {ab:#018x}, {bb:#018x}, TRUE): got {got:#018x}");
        }
    }

    /// Excel 16.0.20625 (cx5, dc-7me49):
    /// 1. `excel_ln_beta` for `min(a, b) > 8` sums `((((-alp - blp) + ln sqrt(2 pi)) + norm) + s(small)) + (s(large) - s(a + b))`
    ///    using the shared `ds = s(large) - s(a + b)` difference (200/200 on frozen out-of-sample Touchstone `bpser` probes,
    ///    288/288 on full-bank `BETA.DIST` `bpser` rows, and resolves >16-ULP `NEGBINOM.DIST` prefactor misses).
    /// 2. In `bratio_checked` for `max(a, b) <= 1, a0 < min(0.2, b0)`, Excel tests `a0 * LN(x0) < LN(0.9)`
    ///    (`<= -0.1053605156578263`, `0xbfba_f8e8_210a_415d`) rather than `crt_pow(x0, a0) <= 0.9`
    ///    (1-ULP bisected across `a = 0.0625, 0.1, 0.125, 0.15`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cx5_ln_beta_above_8_and_small_shape_09_boundary_match_excel() {
        use crate::ported::beta_gamma_stats_family::beta_dist_kernel;
        use crate::ported::discrete_dist::negbinom_dist_kernel;

        // Frozen out-of-sample Touchstone BETA.DIST(..., TRUE) witnesses (SHA-256 473b621df6c37b7a).
        let lnb_cases: &[(u64, u64, u64, u64)] = &[
            (0x3c30_0000_0000_0000, 0x402d_0273_4eca_0177, 0x4042_070a_55af_c9ce, 0x0c0e_5002_f04f_ae4a),
            (0x3c30_0000_0000_0000, 0x4025_85b6_5ad5_3cf1, 0x4033_c215_8461_db5f, 0x1927_491e_2fb8_51e3),
            (0x3f83_ef05_33ea_cd83, 0x4038_c987_08e5_2aa8, 0x4038_c987_08e5_2aa8, 0x3865_e8f2_26eb_460e),
            (0x3f79_1d29_ebf9_bbf5, 0x4041_896c_70fa_a8ec, 0x4041_896c_70fa_a8ec, 0x33e9_a132_2913_3dd7),
            (0x3f8c_0773_7c87_aa7e, 0x4053_49b5_0ec1_e1a0, 0x403f_64bb_14c6_204e, 0x2797_cb07_25e9_0f53),
        ];
        for &(xb, ab, bb, expected) in lnb_cases {
            let got = beta_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "ln_beta({ab:#018x}, {bb:#018x}) at x={xb:#018x}");
        }

        // NEGBINOM.DIST(..., TRUE) >16-ULP prefactor rows (81 ULP and 44 ULP on prior master).
        assert_eq!(
            negbinom_dist_kernel(
                f64::from_bits(0x403f_0000_0000_0000),
                f64::from_bits(0x405e_0000_0000_0000),
                f64::from_bits(0x3f87_6981_80c7_a08e),
                true,
            )
            .unwrap()
            .to_bits(),
            0x1634_4c00_8b8e_19a3
        );
        assert_eq!(
            negbinom_dist_kernel(
                f64::from_bits(0x4024_0000_0000_0000),
                f64::from_bits(0x4061_2000_0000_0000),
                f64::from_bits(0x3fa3_8441_1892_1c60),
                true,
            )
            .unwrap()
            .to_bits(),
            0x1aa6_1a2c_bc39_b12d
        );

        // 1-ULP bisected `a0 * LN(x0) < LN(0.9)` transitions across a = 0.1, 0.125, 0.15.
        let small_09_cases: &[(u64, u64, u64, u64)] = &[
            // a = 0.1: fd8 stays bpser; fd9..fdd switch to bpser_sym.
            (0x3fd6_50bf_6043_2fd8, 0x3fb9_9999_9999_999a, 0x3fe0_0000_0000_0000, 0x3fe9_e847_622c_0e9b),
            (0x3fd6_50bf_6043_2fd9, 0x3fb9_9999_9999_999a, 0x3fe0_0000_0000_0000, 0x3fe9_e847_622c_0e9d),
            (0x3fd6_50bf_6043_2fdb, 0x3fb9_9999_9999_999a, 0x3fe0_0000_0000_0000, 0x3fe9_e847_622c_0e9e),
            (0x3fd6_50bf_6043_2fdd, 0x3fb9_9999_9999_999a, 0x3fe0_0000_0000_0000, 0x3fe9_e847_622c_0e9e),
            // a = 0.125 (exact dyadic): c4 stays bpser; c5 (`0.125 * LN(x) == LN(0.9)`) switches to bpser_sym.
            (0x3fdb_8cc6_573c_d2c4, 0x3fc0_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fe9_7aa2_c80e_745b),
            (0x3fdb_8cc6_573c_d2c5, 0x3fc0_0000_0000_0000, 0x3fe0_0000_0000_0000, 0x3fe9_7aa2_c80e_745a),
            // a = 0.15: d0 stays bpser; d1 switches to bpser_sym.
            (0x3fdf_b485_c912_73d0, 0x3fc3_3333_3333_3333, 0x3fe0_0000_0000_0000, 0x3fe9_1dc2_5de2_d2ab),
            (0x3fdf_b485_c912_73d1, 0x3fc3_3333_3333_3333, 0x3fe0_0000_0000_0000, 0x3fe9_1dc2_5de2_d2ae),
        ];
        for &(xb, ab, bb, expected) in small_09_cases {
            let got = beta_dist_kernel(
                f64::from_bits(xb),
                f64::from_bits(ab),
                f64::from_bits(bb),
                true,
                0.0,
                1.0,
            )
            .unwrap()
            .to_bits();
            assert_eq!(got, expected, "small_09({xb:#018x}, {ab:#018x}, {bb:#018x})");
        }
    }

    /// Excel 16.0.20625 (cx6, dc-7me49): in `excel_beta_fraction` (`bfrac`), C left-to-right
    /// multiplication evaluates `nox = (((f1 * f2) * n) * (b - n))` and `w = ((n * x) * (b - n))`
    /// with each product stored to binary64 (32/32 on `d127_65`, 20/20 on frozen `BETA_NOX_ONLY`,
    /// 19/20 on frozen `BETA_W_ONLY`, 40/40 on frozen `NEGBINOM_BFRAC`, 40/40 on frozen `BINOM_BFRAC`;
    /// pre-oracle SHA-256 `3942606acd797e5fc5af8aeb2f4d61387ae58b30847217c86d853952080c07a8`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cx6_bfrac_left_to_right_nox_and_w_match_excel() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        #[derive(Clone, Copy)]
        enum Arg {
            N(u64),
            T,
        }
        use Arg::{N, T};

        let eval = |name: &str, args: &[Arg]| -> u64 {
            let target = catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap_or_else(|e| panic!("unknown function {name}: {e:?}"));
            let vals: Vec<CalcValue> = args
                .iter()
                .map(|arg| match *arg {
                    N(bits) => CalcValue::number(f64::from_bits(bits)),
                    T => CalcValue::logical(true),
                })
                .collect();
            let mut prepared = SliceArgs(&vals);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{name} faulted: {fault:?}"))
                .as_number()
                .expect("expected numeric result")
                .to_bits()
        };

        let cases: &[(&str, &[Arg], u64)] = &[
            // d127_65 consecutive x window at (127, 65): d=0, 4, 10, 13 (d=13 separates w = (n*x)*(b-n)).
            ("BETA.DIST", &[N(0x3fe0_0000_0000_0000), N(0x405f_c000_0000_0000), N(0x4050_4000_0000_0000), T], 0x3ec9_51bb_7124_202e),
            ("BETA.DIST", &[N(0x3fdf_ffff_ffff_fffc), N(0x405f_c000_0000_0000), N(0x4050_4000_0000_0000), T], 0x3ec9_51bb_7124_1f9a),
            ("BETA.DIST", &[N(0x3fdf_ffff_ffff_fff6), N(0x405f_c000_0000_0000), N(0x4050_4000_0000_0000), T], 0x3ec9_51bb_7124_1e29),
            ("BETA.DIST", &[N(0x3fdf_ffff_ffff_fff3), N(0x405f_c000_0000_0000), N(0x4050_4000_0000_0000), T], 0x3ec9_51bb_7124_1d7e),
            // Frozen unseen Touchstone BETA_NOX_ONLY & BETA_W_ONLY discriminators (cx6-bf-001, 004, 021, 022).
            ("BETA.DIST", &[N(0x3fe2_4f8d_a57a_fa18), N(0x409e_d200_0000_0000), N(0x4095_cc00_0000_0000), T], 0x3fac_894c_4cb5_134a),
            ("BETA.DIST", &[N(0x3ffb_2cb6_e576_4864), N(0x4078_dc00_0000_0000), N(0x40a2_7000_0000_0000), T, N(0x3ff8_0000_0000_0000), N(0x400c_0000_0000_0000)], 0x3d2a_ec55_39eb_1c27),
            ("BETA.DIST", &[N(0x3fc0_f909_c78c_cfab), N(0x4052_c633_2067_e1c5), N(0x4075_a08e_b4a0_12f8), T], 0x3f72_02ce_875a_5c36),
            ("BETA.DIST", &[N(0x3fd6_2414_6922_5c04), N(0x4072_edc8_a3b7_210f), N(0x407d_658d_19cb_eda4), T], 0x3f70_d8e3_616d_d82d),
            // Frozen unseen Touchstone NEGBINOM_BFRAC & BINOM_BFRAC discriminators (cx6-bf-041, 081).
            ("NEGBINOM.DIST", &[N(0x4079_3000_0000_0000), N(0x406d_a000_0000_0000), N(0x3fd5_3fad_1482_ec9b), T], 0x3f97_2b82_9414_b88e),
            ("BINOM.DIST", &[N(0x4098_a400_0000_0000), N(0x40a0_ca00_0000_0000), N(0x3fe8_b8cf_2f08_9ce0), T], 0x3eee_10b2_668b_19b8),
        ];
        for (idx, &(name, args, expected)) in cases.iter().enumerate() {
            let got = eval(name, args);
            assert_eq!(
                got, expected,
                "cx6 bfrac case {idx} ({name}): got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cx6_bfrac_prefactor_xy_preserves_caller_complement_coordinate() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        #[derive(Clone, Copy)]
        enum Arg {
            N(u64),
            T,
        }
        use Arg::{N, T};

        let eval = |name: &str, args: &[Arg]| -> u64 {
            let target = catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap_or_else(|e| panic!("unknown function {name}: {e:?}"));
            let vals: Vec<CalcValue> = args
                .iter()
                .map(|arg| match *arg {
                    N(bits) => CalcValue::number(f64::from_bits(bits)),
                    T => CalcValue::logical(true),
                })
                .collect();
            let mut prepared = SliceArgs(&vals);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{name} faulted: {fault:?}"))
                .as_number()
                .expect("expected numeric result")
                .to_bits()
        };

        // Frozen out-of-sample Touchstone verification (SHA-256 4536dd5f76da..., 0/60 -> 60/60)
        // plus the final remaining NEGBINOM.DIST witness-bank row (ax2 $[428]):
        // below x <= 0.99, bratio_bfrac evaluates beta_density at (x, 1 - x) while scaling by
        // the caller's exact stored `x * y` rather than `x * (1 - x)`.
        let cases: &[(&str, &[Arg], u64)] = &[
            ("BINOM.DIST", &[N(0x407e_0000_0000_0000), N(0x40a2_de00_0000_0000), N(0x3fcc_0ff3_e654_7b66), T], 0x3f7e_d358_6cdd_ba2d),
            ("BINOM.DIST", &[N(0x4074_a000_0000_0000), N(0x4091_3400_0000_0000), N(0x3fd9_0613_ce7c_27dd), T], 0x3de7_231b_87a8_ac48),
            ("NEGBINOM.DIST", &[N(0x4097_bc00_0000_0000), N(0x4071_6000_0000_0000), N(0x3fc5_7628_ab00_8bff), T], 0x3fed_e97f_ad67_5e69),
            ("NEGBINOM.DIST", &[N(0x4098_c000_0000_0000), N(0x4080_b000_0000_0000), N(0x3fd0_943a_a372_7a4b), T], 0x3fe8_c010_5040_6835),
            ("BETA.DIST", &[N(0x3fad_b953_dd8f_4ef9), N(0x4051_5d04_9daf_e5ad), N(0x4094_3717_e544_1a25), T], 0x3fec_32db_b57d_820a),
            ("BETA.DIST", &[N(0x3fba_c4fe_0237_550c), N(0x4050_72d1_b8d8_d4d7), N(0x4082_f5e4_6805_4e71), T], 0x3fe7_5752_dc78_d9ca),
            ("F.DIST.RT", &[N(0x3ff2_5d43_c200_3a82), N(0x405b_4000_0000_0000), N(0x4079_a000_0000_0000)], 0x3fc6_1198_030d_c7af),
            ("F.DIST", &[N(0x3fea_eba7_c41a_ac87), N(0x4075_2000_0000_0000), N(0x4076_4000_0000_0000), T], 0x3fab_c554_47d5_359c),
        ];
        for (idx, &(name, args, expected)) in cases.iter().enumerate() {
            let got = eval(name, args);
            assert_eq!(
                got, expected,
                "cx6 bfrac xy case {idx} ({name}): got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cx7_gratio_gam1_left_to_right_product_order_matches_excel() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        #[derive(Clone, Copy)]
        enum Arg {
            N(u64),
            T,
        }
        use Arg::{N, T};

        let eval = |name: &str, args: &[Arg]| -> u64 {
            let target = catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap_or_else(|e| panic!("unknown function {name}: {e:?}"));
            let vals: Vec<CalcValue> = args
                .iter()
                .map(|arg| match *arg {
                    N(bits) => CalcValue::number(f64::from_bits(bits)),
                    T => CalcValue::logical(true),
                })
                .collect();
            let mut prepared = SliceArgs(&vals);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{name} faulted: {fault:?}"))
                .as_number()
                .expect("expected numeric result")
                .to_bits()
        };

        // Frozen out-of-sample Touchstone verification (SHA-256 b495f27952762da5..., 4/120 -> 120/120):
        // in gratio_gam1 for 0 < a < 1, Excel evaluates the left-to-right C products
        // `(a * top) / bot` (0 < a < 0.5) and `((t / a) * top) / bot` (0.5 < a < 1.0)
        // with binary64 x87 stores rather than forming `w = top / bot` first.
        let cases: &[(&str, &[Arg], u64)] = &[
            ("GAMMA.DIST", &[N(0x3fd7_67d2_012c_cdd5), N(0x3fd0_3a0e_7bba_6138), N(0x3ff4_0000_0000_0000), T], 0x3fe8_7551_2dcc_5e9c),
            ("GAMMA.DIST", &[N(0x3fd5_2d82_daed_0725), N(0x3fda_196e_2a04_03fc), N(0x3ff4_0000_0000_0000), T], 0x3fe3_7e25_25d1_97df),
            ("GAMMADIST", &[N(0x3fe7_47d9_9bf0_5302), N(0x3fca_1ffc_e85b_569f), N(0x4000_0000_0000_0000), T], 0x3fea_cbba_0480_b7f8),
            ("GAMMA.DIST", &[N(0x3fe0_45c0_79ce_a460), N(0x3fe2_cc26_3e22_4480), N(0x3ff0_0000_0000_0000), T], 0x3fe4_339c_3e60_0cb1),
            ("GAMMA.DIST", &[N(0x3fde_7837_5be8_0e4c), N(0x3fea_3c21_e37c_d7ab), N(0x3ff0_0000_0000_0000), T], 0x3fde_4c5b_0db6_f942),
            ("GAMMADIST", &[N(0x3fd9_15cd_c052_43d2), N(0x3fe7_933a_2635_f726), N(0x3fe0_0000_0000_0000), T], 0x3fe5_8097_b016_c699),
            ("BETA.DIST", &[N(0x3fef_4497_18e3_542b), N(0x4036_f7fb_d9c9_99fa), N(0x3fd2_d960_b188_b1da), T], 0x3fc6_6cd5_6aa8_1b0a),
            ("BETADIST", &[N(0x3fef_2f21_001f_5442), N(0x4033_ce3b_2a5c_faf8), N(0x3fb8_bb56_7f9f_2578)], 0x3fac_f2de_0d52_a264),
            ("BETA.DIST", &[N(0x4007_ace3_83b1_d928), N(0x403e_3576_a16f_c146), N(0x3fde_599e_6cba_cc36), T, N(0x3ff0_0000_0000_0000), N(0x4008_0000_0000_0000)], 0x3fd0_2f7f_04aa_7431),
            ("BETA.DIST", &[N(0x3fee_aef3_ed01_cbeb), N(0x4031_bdf8_87fd_a199), N(0x3fe1_301a_09af_019c), T], 0x3fcf_4139_be24_d932),
            ("BETA.DIST", &[N(0x3fee_d261_1d0e_0d4f), N(0x4034_619a_0a44_2b89), N(0x3feb_81e0_1f11_738c), T], 0x3fd9_8016_90c4_2fd7),
            ("BETADIST", &[N(0x3fef_510e_a64d_9b76), N(0x4043_ee09_c07e_3d4c), N(0x3fef_0b77_4fe0_b974)], 0x3fda_32cc_8b18_ba1c),
        ];
        for (idx, &(name, args, expected)) in cases.iter().enumerate() {
            let got = eval(name, args);
            assert_eq!(
                got, expected,
                "cx7 gam1 case {idx} ({name}): got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cx7_bup160_near_dbl_min_uses_two_to_minus_970_rescaled_exponents() {
        use crate::value::{CalcValue, NumericMode};
        use crate::{
            EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke,
        };

        struct SliceArgs<'a>(&'a [CalcValue]);
        impl PreparedArguments for SliceArgs<'_> {
            fn count(&self) -> usize {
                self.0.len()
            }
            fn argument(&mut self, index: usize) -> CalcValue {
                self.0[index].clone()
            }
        }

        #[derive(Clone, Copy)]
        enum Arg {
            N(u64),
            T,
        }
        use Arg::{N, T};

        let eval = |name: &str, args: &[Arg]| -> u64 {
            let target = catalogue()
                .resolve_surface(Notation::Call, name)
                .unwrap_or_else(|e| panic!("unknown function {name}: {e:?}"));
            let vals: Vec<CalcValue> = args
                .iter()
                .map(|arg| match *arg {
                    N(bits) => CalcValue::number(f64::from_bits(bits)),
                    T => CalcValue::logical(true),
                })
                .collect();
            let mut prepared = SliceArgs(&vals);
            let mut services = EvalServices::new(&NumericMode::Fast);
            let mut scratch = FunctionCallScratch::default();
            invoke(target, &mut prepared, &mut services, &mut scratch)
                .unwrap_or_else(|fault| panic!("{name} faulted: {fault:?}"))
                .as_number()
                .expect("expected numeric result")
                .to_bits()
        };

        // dc-j9k.86: all 18 ww2 near-DBL_MIN rows (15 NEGBINOM.DIST + 3 BETA.DIST, 0/18 -> 18/18)
        // plus frozen out-of-sample Touchstone verification (SHA-256 be338f95fea9fc5d..., 15/80 -> 78/80):
        // when x0 <= 0.7 in bup_160, w > 0, w <= 2^-970, and the normal-flushed bpser term is 0,
        // Excel rescales both log-bup and log-bpser by -LN(2^-970) (whose binary64 rounding error
        // produces the uniform -1.0726e-14 offset), sums the normal exponentials, and scales by 2^-970.
        let cases: &[(&str, &[Arg], u64)] = &[
            ("NEGBINOM.DIST", &[N(0x3ff0000000000000), N(0x408d280000000000), N(0x3fddf3d550cdb752), T], 0x009ef922fb924936),
            ("NEGBINOM.DIST", &[N(0x4000000000000000), N(0x408d280000000000), N(0x3fddf3d550cdb752), T], 0x011e1e7f518c03f6),
            ("NEGBINOM.DIST", &[N(0x4008000000000000), N(0x408d280000000000), N(0x3fddf3d550cdb752), T], 0x01938bf115436f90),
            ("NEGBINOM.DIST", &[N(0x4010000000000000), N(0x408d280000000000), N(0x3fddf3d550cdb752), T], 0x02030c611c55af48),
            ("NEGBINOM.DIST", &[N(0x4014000000000000), N(0x408d280000000000), N(0x3fddf3d550cdb752), T], 0x026dbb6e6fcec848),
            ("NEGBINOM.DIST", &[N(0x3ff0000000000000), N(0x408d280000000000), N(0x3fdde6b1ea2e0cb4), T], 0x00790d17d8a2e5b4),
            ("NEGBINOM.DIST", &[N(0x4000000000000000), N(0x408d280000000000), N(0x3fdde6b1ea2e0cb4), T], 0x00f865a384105cee),
            ("NEGBINOM.DIST", &[N(0x4008000000000000), N(0x408d280000000000), N(0x3fdde6b1ea2e0cb4), T], 0x016fb6c1b873a8f7),
            ("NEGBINOM.DIST", &[N(0x4010000000000000), N(0x408d280000000000), N(0x3fdde6b1ea2e0cb4), T], 0x01def3b12523a290),
            ("NEGBINOM.DIST", &[N(0x4014000000000000), N(0x408d280000000000), N(0x3fdde6b1ea2e0cb4), T], 0x024831425cffa0b2),
            ("NEGBINOM.DIST", &[N(0x3ff0000000000000), N(0x408d280000000000), N(0x3fddc2cf0abec727), T], 0x001413c2eb41cb11),
            ("NEGBINOM.DIST", &[N(0x4000000000000000), N(0x408d280000000000), N(0x3fddc2cf0abec727), T], 0x0093a21783b27627),
            ("NEGBINOM.DIST", &[N(0x4008000000000000), N(0x408d280000000000), N(0x3fddc2cf0abec727), T], 0x0109a043431e0343),
            ("NEGBINOM.DIST", &[N(0x4010000000000000), N(0x408d280000000000), N(0x3fddc2cf0abec727), T], 0x01791ce944b6a9af),
            ("NEGBINOM.DIST", &[N(0x4014000000000000), N(0x408d280000000000), N(0x3fddc2cf0abec727), T], 0x01e3b588fcda9704),
            ("BETA.DIST", &[N(0x3fddf3d550cdb752), N(0x408d280000000000), N(0x4010000000000000), T], 0x01938bf115436f90),
            ("BETA.DIST", &[N(0x3fdde6b1ea2e0cb4), N(0x408d280000000000), N(0x4010000000000000), T], 0x016fb6c1b873a8f7),
            ("BETA.DIST", &[N(0x3fddc2cf0abec727), N(0x408d280000000000), N(0x4010000000000000), T], 0x0109a043431e0343),
            ("NEGBINOM.DIST", &[N(0x4010000000000000), N(0x408dd80000000000), N(0x3fde67f14ef8f476), T], 0x01ce30f2c1799919),
            ("NEGBINOM.DIST", &[N(0x4000000000000000), N(0x4082f00000000000), N(0x3fd3d584cbe04d7c), T], 0x00f2c27197422294),
            ("BETA.DIST", &[N(0x3fe4c197e75eb9b8), N(0x4099a22a4912d862), N(0x40157c406dc6b2ee), T], 0x0211821979671635),
            ("BETA.DIST", &[N(0x3fe55213a95909b5), N(0x409b590db62d2cf3), N(0x401bfa9d9b35561e), T], 0x02b3a93740cfa499),
            ("BETADIST", &[N(0x3fd91af28736cb44), N(0x4087acec172bcf01), N(0x401925f6015ea316)], 0x027452777b35857c),
            ("F.DIST.RT", &[N(0x405ffdfa1984ab17), N(0x402c000000000000), N(0x40a8f80000000000)], 0x02a6b3ed63e4a977),
            ("F.DIST.RT", &[N(0x4064de0b3334630b), N(0x402c000000000000), N(0x4097e40000000000)], 0x02b7256c0922f0a0),
            ("BETA.DIST", &[N(0x3fd7488c3d71d478), N(0x4085e00000000000), N(0x4000000000000000), T], 0x00a952fc4c11f35b),
            ("BETA.DIST", &[N(0x3fd8d3d3869e6344), N(0x4087700000000000), N(0x4024000000000000), T], 0x03b865ed96124885),
            ("BETA.DIST", &[N(0x3fda15e9468310c7), N(0x4089000000000000), N(0x4000000000000000), T], 0x0000000000000000),
            // The bpser exponent is two stored additions, `(a LN(x) - ln B) + LN(sum)` (Excel 16.0.20625
            // through Touchstone, fxd1 2026-12-12): the three fnb rows of seed 1212301, then fresh rows
            // of seeds 1212701/02 that the exactly rounded exponent missed.
            ("BETADIST", &[N(0x3fe52071f9531c4e), N(0x409a8d725df118bc), N(0x3ff8000000000000)], 0x009cab51c0cef712),
            ("BETADIST", &[N(0x3fe289cb7ccdb73e), N(0x40944bc62dc21f26), N(0x3ff908a5a6697604)], 0x0053b39c285e2869),
            ("BETADIST", &[N(0x3fe28fd4c646bd6c), N(0x409452c93df28dc7), N(0x3ffc000000000000)], 0x007ecb3bf2c062ad),
            ("BETADIST", &[N(0x3fe1e136483efdec), N(0x4093004d33eda3bc), N(0x3ffa60998128d2de)], 0x007ca2e5455120a8),
            ("BETADIST", &[N(0x3fe30cc14da73840), N(0x409543b421b4f72a), N(0x3ff3767f93da3d05)], 0x006a8026e3b2cb0a),
            ("BETADIST", &[N(0x3fe2ca1fddacb11e), N(0x4094c32e14661e63), N(0x3ff56b02943a5351)], 0x0057533d50aee442),
            ("BETADIST", &[N(0x3fe2a3892b80acd6), N(0x4094a1db10a256ce), N(0x3ffea57e05823df6)], 0x001ab5f4dc4e8ba1),
            ("BETADIST", &[N(0x3fe10fe27e53a7d7), N(0x4091a38b5ea5533b), N(0x3ffd8dcbaa1a65cf)], 0x00670cdf480e655a),
            // Rows next to the bup exponent's rounding midpoint (seed 1212705).
            ("BETADIST", &[N(0x3fe63c2d7a65936b), N(0x409e619e6d4b82fb), N(0x400b88ed40aa0c47)], 0x0168227315f8ab17),
            ("BETADIST", &[N(0x3fde0ff838dd54ae), N(0x408d2f85ccb65d6e), N(0x4001b3d8d4a637a2)], 0x00f86eb3b139f48c),
            // A subnormal bpser would round the recurrence up one bit above 2^-970.
            ("BETA.DIST", &[N(0x3fd9a419bfc733f6), N(0x40880f25453ae077), N(0x401da47759d04199), T], 0x0352664bdd534047),
            ("BETADIST", &[N(0x3fe5732c5425e643), N(0x409b9db27c8a563a), N(0x401edc67626cddc0)], 0x03532b4c4de57e52),
            // Excel 16.0.20625.20206, dc-a5vur. LN of the stored bup differs from a sum of logs
            // for both the single-term recurrence and longer sums.
            ("BETADIST", &[N(0x3fe61190734dcc54), N(0x409d933b64c2d2d3), N(0x3ff4f14d9e5bd30f)], 0x00b3d9e944c66c31),
            ("BETADIST", &[N(0x3fe114db58426e82), N(0x4091b120da0433ff), N(0x4006d6f721659020)], 0x00d71a1616ca695a),
            ("BETADIST", &[N(0x3fc2025320cd64ba), N(0x4076b0191f0c78ce), N(0x401701c5febfc45f)], 0x01d09416102f4bee),
            // dc-g23bu, Touchstone Excel 16.0.20625.20206. At an exact midpoint, subtracting
            // ln B after adding LN(sum) raises the answer by one ulp.
            ("BETADIST", &[N(0x3fe377f43a99de8b), N(0x40961c8bf6c25853), N(0x3ff3b4fef9abac79)], 0x00aa01d6836b1b2d),
            // Exact residuals 2^-44 - 2^-55 and -(2^-44 + 2^-55). Adding them directly
            // in binary64 loses one ulp on each result. PC64 recovers a tie in both cases.
            ("BETA.DIST", &[N(0x3fe57416f4cb9247), N(0x409b8b7c18b7a4b6), N(0x3ff2f48fdffc0364), T], 0x007d7dc6df3622f1),
            ("BETADIST", &[N(0x3fe3f802b8ce84f8), N(0x40976d0492547dd3), N(0x3ff2f73d2c9abf9a)], 0x004c7712ebd9aeac),
            // dc-vginn. Adding the two rescaled exponentials in PC64 lands on a binary64
            // midpoint. Rounding once gives one ulp too high on the first row and one too low on the second.
            ("BETA.DIST", &[N(0x3fe2ca03a7ad875a), N(0x40948a25b95ebdd3), N(0x40180d734cf4243a), T], 0x033c74bfa33d8128),
            ("BETADIST", &[N(0x3fe229694e0df8d4), N(0x409368c3ff6bf04c), N(0x4018289985882da4)], 0x02e911fed2e9d36e),
            // dc-0mkzl, Touchstone Excel 16.0.20625.20206. The exponent correction takes a
            // normal product below DBL_MIN. Rescale below 2^-970 and keep just the seed above it.
            ("BETADIST", &[N(0x3fdcd1ac999ac682), N(0x408bb81130219e7b), N(0x3ffe5e10922b76fd)], 0x00a1005ed3636549),
            ("BETA.DIST", &[N(0x3fe541101bf4ca4c), N(0x409b09795d49e596), N(0x401fcb8a1eb510dd), T], 0x03527b13e96b2965),
            // A product already below DBL_MIN cannot be restored by a positive correction.
            ("BETADIST", &[N(0x3fe322596ee9a9b2), N(0x40957765e79f78f9), N(0x400de4c172342ccb)], 0x01a71d0f6dd6bd54),
            // The corrected product is the largest subnormal, then DBL_MIN itself.
            ("BETA.DIST", &[N(0x3fe3d0e71ac16288), N(0x4096ffee608c0808), N(0x40126306dba5b075), T], 0x0224dce9fbdeb748),
            ("BETADIST", &[N(0x3fde9c33946c7abf), N(0x408df1abded7feeb), N(0x400618f5131c68c4)], 0x0126d12a333fc69d),
        ];
        for (idx, &(name, args, expected)) in cases.iter().enumerate() {
            let got = eval(name, args);
            assert_eq!(
                got, expected,
                "cx7 bup160 case {idx} ({name}): got {got:#018x}, expected {expected:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_7me49_gratio_cf_tiny_shape_stops_at_first_step() {
        // bank2-more-BETADIST-0390: when b = 2.666e-63 < eps * z * TINY in gratio_cf(b, z),
        // Modified Lentz step j = 1 (k = 0: a_1 = b, b_1 = z) already converges with del == 1.0
        // and f == TINY = 1e-30; advancing to k = 1 spuriously multiplied f by 1 - 2^-53.
        let got = crate::ported::beta_gamma_stats_family::beta_dist_kernel(
            f64::from_bits(0x3fed_1f1c_989c_3e23),
            f64::from_bits(0x3fea_7b21_7a4b_4be4),
            f64::from_bits(0x32f1_8c58_756b_7294),
            true,
            0.0,
            1.0,
        )
        .unwrap()
        .to_bits();
        assert_eq!(got, 0x3987_e202_0ff2_1f6d);
    }
}
