use crate::value::WorksheetErrorCode;
pub const SQRT_2PI: f64 = 2.506_628_274_631_000_7;

/// `RN(1/sqrt(2π))` — PHI multiplies by this reciprocal constant (the
/// divide-by-`SQRT_2PI` staging is ruled out; live PHI(0) publishes exactly
/// these bits).
pub(crate) const INV_SQRT_2PI: f64 = f64::from_bits(0x3fd9884533d43651);

/// Worksheet `PHI` numerical graph observed on the reference Excel host.
/// W111 retains a fresh 9,130-row exact numerical replay; surface overflow
/// admission and contextual coercion remain separate obligations.
///
/// ```text
/// sq  = RN53(RN64(x·x))            (x87 double-rounded square)
/// t   = -(sq/2)                    (exact halving + negation)
/// e   = EXP(t)                     (the x87 exponential, `excel_exp`)
/// v   = RN53(RN64(e · RN(1/sqrt(2π))))
/// PHI = +0.0 if |v| < DBL_MIN      (live-pinned publication flush;
///        normal values publish unchanged — boundary probed at bit level)
/// ```
pub fn phi_kernel(x: f64) -> f64 {
    use crate::ported::excel_numeric::{excel_exp, excel_x87_mul};
    let sq = excel_x87_mul(x, x);
    let e = excel_exp(-(sq / 2.0));
    let v = excel_x87_mul(e, INV_SQRT_2PI);
    if v.abs() < f64::MIN_POSITIVE { 0.0 } else { v }
}

/// `N(t)` of Excel's erf rational `x * N(t) / D(t)`, `t = x*x`, lowest power first. Measured from
/// Excel's answers (see [`erf_approx`]); the published table is not identified. Orders 0 and 1 are
/// exact. Orders 2 and above were read from runs of 20,000 consecutive doubles at a dozen sites,
/// then from 109,673 answers at arguments beside a rounding boundary of a Horner stage (dc-j9k.6,
/// lane fbl4, Excel 16.0.20625.20142); with the denominator below no neighbour of them holds.
///
/// Not a published table we can name (sweep280 dist r10, cody_vs_ours.py). Cody's CALERF (netlib specfun
/// `erf`, from W. J. Cody 1969) has other degrees, (4, 4) in `t` here, (8, 8) in `x` on [0.46875, 4] and a
/// rational in `1/x^2` above 4, and its coefficients give Excel's bits for 52,523 of the 409,002 recorded
/// ERF.PRECISE answers below 0.5 (this table in plain binary64: 408,738), 71 of 227 ERFC.PRECISE answers on
/// [0.5, 4] (227) and 23 of 103 above 4 (102); it is up to 5 to 9 ulp from Excel. fdlibm's `s_erf.c` has
/// the same degrees (4, 5) below 0.84375 but `N/D = 1 + P/Q` with `Q1 = 0.398` where this `D1/D0 = 0.459`.
const ERF_N: [u64; 5] = [
    0x3ff1_df5e_70c7_956b,
    0x3fc2_01d8_627a_7d2c,
    0x3fa6_f289_d165_b309,
    0x3f5d_93a5_813e_2e53,
    0x3f29_3276_7df3_2911,
];
/// `D(t)`, lowest power first, measured as [`ERF_N`]. The degrees (4, 5) are measured: a fifth
/// term of `N` and a sixth of `D` fit to zero.
///
/// Every operation of the evaluation is stored and rises or falls with the one before it, so one
/// answer of Excel bounds the stored value of every Horner stage exactly. Worked back through D's
/// stages (dc-51lkt, 2026-12-22, docs/research/erf-low-bits-2026-12-05/README.md), 169,747 recorded
/// answers leave D2 no neighbour, D3 no neighbour, and of all D4 and D5 in the range that is left
/// two pairs, D5 one ulp apart; with either, no other N2, N3 or N4 in a box of 3 by 801 by 18,001 ulp
/// holds them. Three fresh arguments that part the two pairs chose this one. It gave
/// 11,347 of 11,347 fresh answers, 11,332 of them at arguments where one ulp in N2, N3, D2 or D3
/// changes the answer; one ulp in any one of the eleven coefficients loses some of them, N4 up excepted,
/// which the recorded answers exclude. So these are Excel's coefficients, found from its answers; the published
/// table they come from is not identified.
const ERF_D: [u64; 6] = [
    0x3fef_ada1_5778_ece6,
    0x3fdd_191a_ca8d_2499,
    0x3fb7_9f85_ba68_8040,
    0x3f85_6de5_da86_ad9c,
    0x3f46_0975_1b5c_02ac,
    0x3ef4_f20a_4711_9845,
];

/// One Horner evaluation with every product and sum stored to binary64, as `erf_approx` needs.
fn stored_horner(coefficients: &[u64], t: f64) -> f64 {
    use crate::ported::excel_numeric::{excel_x87_add, excel_x87_mul};
    let mut value = 0.0;
    for (i, &bits) in coefficients.iter().enumerate().rev() {
        let c = f64::from_bits(bits);
        value = if i + 1 == coefficients.len() {
            c
        } else {
            excel_x87_add(excel_x87_mul(value, t), c)
        };
    }
    value
}

/// The shared ERF body (ERF, ERF.PRECISE, the below-half ERFC complement and GAUSS's tiny
/// route).
///
/// For `|x| < 0.5` Excel evaluates a (4, 5) rational `x * N(t) / D(t)` as compiled double
/// arithmetic on the x87 at precision 64: every operation is `RN53(RN64(..))`, that is, its
/// result is stored to binary64 before the next one reads it, in the order
///
/// ```text
/// t = x*x;  N = Horner(t);  D = Horner(t);  p = x*N;  y = p/D
/// ```
///
/// Excel shows this directly. Stored `N` and `D` step at edges found by bisection to one input
/// ulp, and the two `D` edges measured agree to 1e-15 only with the 64-bit register's half unit on
/// each. Of the store placements raced on 2,000 consecutive answers at each of about 20 sites up
/// to 0.5, all stores leaves 0.5% of the rows unexplained (the coefficients' last bits) and every
/// other placement more than twice that. The measured coefficients give `N1/N0 - D1/D0 = -1/3`
/// to 2e-16 and reproduce erf to a flat offset of 9e-17 up to 0.5, past which the error climbs at
/// once, which places the approximation's design interval.
///
/// Above 0.5 the magnitude is the stored-PC64 complement of the upper ERFC body. Independent
/// public calls agree on 3,328 adjacent inputs; exponent-edge controls distinguish the final
/// PC64 store from strict binary64 subtraction.
///
/// The stored product `x*N` reads as 0 below the normal range, so ERF is 0, either sign, where
/// `|x|*N0` is subnormal, that is below about `0.89523 * 2^-1022`; a subnormal `x` above that
/// gives a normal answer (Excel 16.0.20625, sweep280 2026-12-17: ERF(2^-1023), ERF(-2^-1023),
/// ERF(2^-1027) and ERF.PRECISE(2^-1023) are 0; ERF(2^-1023,2^-1022) is ERF(2^-1022); dist r13:
/// ERF.PRECISE(0.8952*2^-1022) is 0 and ERF.PRECISE(0.8953*2^-1022) is not).
pub fn erf_approx(x: f64) -> f64 {
    // The rational below holds through |x| = 1/2, as ERFC's own split does ([`erfc_upper`] above
    // it). At exactly 1/2 the rational and 1 - erfc_upper store the same double (0x3fe0a7ef5c18edd2,
    // Excel's CHISQ.DIST(0.5,1,TRUE) and GAMMADIST(0.5,0.5,2,TRUE), sweep280 cfr2 T05), so the side
    // the boundary falls on cannot be seen.
    if x.abs() <= 0.5 {
        use crate::ported::excel_numeric::{excel_x87_div, excel_x87_mul};
        let t = excel_x87_mul(x, x);
        let numerator = stored_horner(&ERF_N, t);
        let denominator = stored_horner(&ERF_D, t);
        let product = crate::ported::real_policy::excel_underflow_to_zero(excel_x87_mul(x, numerator));
        return excel_x87_div(product, denominator);
    }
    use crate::ported::excel_numeric::excel_x87_sub;
    excel_x87_sub(1.0, erfc_upper(x.abs())).copysign(x)
}

/// `N(x)` of Excel's `F = N(x) / D(x)` for `1/2 <= x <= 4`, lowest power first. See [`erfc_upper`].
const ERFC_MID_N: [u64; 10] = [
    0x3fef_ffff_ffff_ff9f,
    0x4000_223d_9f70_ed04,
    0x4000_4481_1191_d2cb,
    0x3ff4_db9f_cfb3_c6e7,
    0x3fe2_7fc8_b2d9_7507,
    0x3fc7_6480_f4d9_7fda,
    0x3fa5_0b66_7465_37ea,
    0x3f7a_0160_6645_9c2d,
    0x3f44_1cfb_b83e_d0e4,
    0x3efd_ecdb_b07d_9e2f,
];
/// `D(x)` of the same rational, lowest power first. The constant term is 1.
const ERFC_MID_D: [u64; 11] = [
    0x3ff0_0000_0000_0000,
    0x4009_2929_4792_38db,
    0x4012_5449_c578_e4bd,
    0x4010_5350_002d_8ffa,
    0x4003_bc73_0d3c_1c66,
    0x3ff0_f7f2_7e5d_ccd7,
    0x3fd5_16f2_9541_7ca8,
    0x3fb2_ca1b_b9df_5335,
    0x3f87_1934_f4e7_b285,
    0x3f51_d32a_e54a_52b7,
    0x3f0a_8542_411a_723b,
];

/// `N(x)` of Excel's `F = N(x) / D(x)` for `x > 4`, lowest power first. See [`erfc_upper`].
const ERFC_TAIL_N: [u64; 9] = [
    0x3ff0_00ae_bf22_de1a,
    0x4003_da26_6cd0_39c2,
    0x4008_0fb2_b571_6d18,
    0x4002_6c40_9d38_4171,
    0x3ff3_96f0_fc8e_5c9c,
    0x3fdd_936f_5138_efd9,
    0x3fc0_191f_8363_4b97,
    0x3f96_ca0f_8ecf_c798,
    0x3f64_dc75_6d76_1350,
];
/// `D(x)`, lowest power first, measured as [`ERFC_TAIL_N`]. Excel's constant term reads as 1.
const ERFC_TAIL_D: [u64; 10] = [
    0x3ff0_0000_0000_0000,
    0x400c_e328_ffeb_7964,
    0x4018_50e3_f0a8_dba3,
    0x4019_3da0_f9da_ba61,
    0x4011_e2d9_55b8_fd9e,
    0x4002_3c05_0f5f_c4a3,
    0x3fea_d794_d2e2_c325,
    0x3fcc_d273_9010_3553,
    0x3fa4_324d_3ef0_f238,
    0x3f72_7cdb_b941_913d,
];

/// The upper branch of Excel's erfc for `x >= 0.5`: `Q = E * F`.
///
/// `E` is measured. `z = RN53(RN64(x*x))` and `E = exp(-z)` are stored to binary64 before use: over
/// 220,000 Excel answers up to `x = 26.5` the residual of `Q` against this `E` times the true
/// `exp(x*x)*erfc(x)` stays within about 10 units of 2^-53, where the exact `exp(-x*x)` spreads by
/// hundreds of units. `z`'s double rounding shows directly: plain binary64 `x*x` leaves outliers of
/// up to 1,024 units.
///
/// `F` has two branches, both relative-error minimax rationals of `exp(x*x)*erfc(x)` in `x`, with
/// `D(0) = 1`, Horner, each product, sum and the final quotient stored to binary64 from precision
/// 64, and `Q` the stored product `E * F`. `x = 4` itself falls below: bisected on consecutive
/// doubles, Excel leaves the table below at the next double up.
///
/// - `1/2 <= x <= 4`: degrees (9, 10), on exactly that interval.
/// - `x > 4`: degrees (8, 9), on `[4, 26.54]`. A fresh solve there reproduces the table read from
///   Excel to 1e-12. 26.54 is Cody's XBIG (26.543) to four digits.
///
/// The degrees and intervals are identified by theory. Of 45 solves of (m, m + 1) on candidate
/// intervals, the binade crossings of the Horner stages of (9, 10) on `[1/2, 4]` alone land on the
/// 30 bias steps of Excel's answers: 27 within 0.002, where the next best has 10. Its predicted stage
/// lines then appear in runs of adjacent doubles at the predicted frequency and amplitude, line by
/// line.
///
/// The solve fixes the leading digits only. The two weakest singular directions of the coefficients
/// differ from it by 4e-8 and 2e-10 relative (the error curve moves by 1e-28), so the printed table
/// came from a less converged solve. Those directions were read from the phases of the stage lines
/// over 140 windows. The low bits were not derived: a search of chained moves over the coefficients,
/// on the squared last-bit error of 1,076,000 Excel answers, fixed them. That the search ended on
/// the table rather than on a fit is shown by answers it did not see, not by its count.
/// Fresh arguments at which one ulp in one coefficient, up or down, changes the answer agree: 6,300 for
/// the 21 coefficients up to 4 and 3,300 above it, 150 for each neighbour that any argument tells
/// apart (Excel 16.0.20625.20232, dc-51lkt).
/// R35's adjacent-load probe leaves original tail literals undetermined: over
/// `4 < x <= 26.5`, both neighboring loads of N0--N2, D1--D2 and D4 are absorbed at
/// their first stored sum. N3 and D3 absorb the upward neighbor only;163 fresh
/// separating questions reject their downward neighbors and the other tested
/// changes. This identifies equivalent loads, not unique historical literals.
pub fn erfc_upper(x: f64) -> f64 {
    use crate::ported::excel_numeric::{excel_exp, excel_x87_mul};
    let z = excel_x87_mul(x, x);
    let e = excel_exp(-z);
    if e == 0.0 {
        // Past about 27 the exponential is gone and the polynomials below can overflow.
        return 0.0;
    }
    excel_x87_mul(e, erfc_scaled(x))
}

/// `exp(x*x)*erfc(x)` for `x >= 1/2`: the stored `F` of [`erfc_upper`] alone, with no exponential.
/// NSWC's erfc1 with `ind = 1`, which Morris's Temme expansion calls.
pub fn erfc_scaled(x: f64) -> f64 {
    use crate::ported::excel_numeric::excel_x87_div;
    let (n, d): (&[u64], &[u64]) = if x > 4.0 {
        (&ERFC_TAIL_N, &ERFC_TAIL_D)
    } else {
        (&ERFC_MID_N, &ERFC_MID_D)
    };
    excel_x87_div(stored_horner(n, x), stored_horner(d, x))
}

/// Binary64 reciprocal-square-root constant used by the normal wrappers.
pub const FRAC_1_SQRT_2_BITS: u64 = 0x3fe6a09e667f3bcd;

/// Inclusive tiny-direct GAUSS predicate: `abs(x) <= 1e-15` is the odd
/// stored-z route; the successor double is the ordinary G-F3 wrapper.
pub const GAUSS_TINY_MAX_BITS: u64 = 0x3cd203af9ee75616;

/// The stored `z = |x| / sqrt(2)` of the tiny GAUSS branch: the x87 product, rounded to 64 bits
/// and then stored, as the normal-CDF wrapper forms its own `z` (dc-j9k.6, lane cbn1:
/// GAUSS(-3.896451098713304e-240) is 0x8e24baf5ad9fc019 that way and one ulp lower with the
/// binary64 product; the 3,158 tiny GAUSS bank rows match either way).
pub fn stored_normal_z(x: f64) -> f64 {
    crate::ported::excel_numeric::excel_x87_mul(x.abs(), f64::from_bits(FRAC_1_SQRT_2_BITS))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// W109 PHI identification pins — live Excel 16.0 build 20131 (unique
    /// surviving staging; 764/764 answered rows replay via
    /// `verify_phi_promotion`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn phi_matches_live_excel_pinned_witnesses() {
        // PHI(0) publishes the reciprocal constant bits exactly.
        assert_eq!(phi_kernel(0.0).to_bits(), 0x3fd9884533d43651);
        // Subnormal-flush boundary (bit-pinned): x=37.6157 still publishes a
        // normal value; the next band flushes to +0.
        let x_norm = 37.6157f64;
        assert!(phi_kernel(x_norm) >= f64::MIN_POSITIVE);
        assert_eq!(phi_kernel(37.8511319f64), 0.0);
        assert_eq!(phi_kernel(39.0), 0.0);
    }

    /// Recorded Excel `ERF.PRECISE` answers below 0.5 (`OxFunc-Evidence`: the build-20131
    /// oracle cache, `readings/excel-20527/ERF.PRECISE.json`, W109 banks b16, b17 and
    /// b26-zcross). Each pair is `(argument bits, Excel result bits)`. The first group is
    /// mismatched by `libm::erf`; the second already matched and must stay matched.
    const ERF_TINY_RECORDED: [(u64, u64); 33] = [
        // libm::erf misses these by one unit in the last place.
        (0x3d70000000000000, 0x3d720dd750429b6e),
        (0x3d7cfde8d4cc4149, 0x3d805b5d30f4cc06),
        (0x3d7ab28000000000, 0x3d7e1fe84c83a3a8),
        (0x3d735c41b35a3054, 0x3d75d88967f7ead4),
        (0xbd768d3d87b932e7, 0xbd79726775b984dd),
        (0x3d966c42d2efd513, 0x3d994d30e2d5cb8e),
        (0xbdb06772d52c3fe8, 0xbdb28291fd7f949a),
        (0x3ddba00000000000, 0x3ddf2be5c093005b),
        (0x3df9e0d03f41c4b8, 0x3dfd334d2f1b80bd),
        (0x3e13bb4000000000, 0x3e1643b9ab266415),
        (0x3e1fee0a3d70a456, 0x3e2203b54e22aea5),
        (0x3e20000000000000, 0x3e220dd750429b6e),
        (0xbe223ab45be40eee, 0xbe2491cfea3435ea),
        (0x3e30000000000001, 0x3e320dd750429b6f),
        (0x3e80000000000000, 0x3e820dd750429b56),
        (0x3f30000000000000, 0x3f320dd74a3dfe55),
        (0x3f90000000000000, 0x3f920d77083f17a1),
        (0x3fb0000000000000, 0x3fb207d480e90659),
        (0x3fd0000000000000, 0x3fd1af54e232d60a),
        (0x3ee0000000000000, 0x3ee20dd750411a47),
        // libm::erf already matches these.
        (0x3d7024d3d9e093a8, 0x3d7237658117c44d),
        (0x3d7d758000000000, 0x3d809ed5f357116e),
        (0xbd7a3e0fafbe3c36, 0xbd7d9c85380b2536),
        (0x3d92ac4fd88c57a8, 0x3d9512011d9a0deb),
        (0x3ddde00000000000, 0x3de0daec03ee2f1b),
        (0xbdf3f40396a8a23e, 0xbdf683c6cf6f7a58),
        (0x3e14a4f4d4a539bc, 0x3e174b6f464f49c3),
        (0x3e1fec1eb851eba4, 0x3e22029ffea81b13),
        (0x3e2c000000000000, 0x3e2f9838cc748fff),
        (0x3e20079999999c92, 0x3e22166ab0225804),
        (0xbe2f490522e27e6c, 0xbe31a69b0ec7c0e8),
        (0x3e30d00000000000, 0x3e32f88b3f55fd52),
        (0x3e70000000000000, 0x3e720dd750429b67),
    ];

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erf_rational_reproduces_recorded_excel_answers() {
        for (x, excel) in ERF_TINY_RECORDED {
            let actual = erf_approx(f64::from_bits(x)).to_bits();
            assert_eq!(
                actual, excel,
                "ERF.PRECISE({x:#018x}): calculated {actual:#018x}, Excel {excel:#018x}"
            );
        }
    }

    /// Excel 16.0.20625.20142 through Touchstone (dc-j9k.6, lane fbl4, 2026-12-05): 32 of the 35
    /// random arguments (of 72,000 in (0.02, 0.5)) that the earlier coefficients missed by 1 or 2
    /// ulp. They are fixed by the low bits read from 109,673 answers at arguments chosen to sit
    /// beside a rounding boundary of a Horner stage. The other three (the last three rows) match since
    /// the denominator's cubic move (lane cbn1, 2026-12-11).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erf_rational_low_bits_match_fresh_excel_answers() {
        let rows: &[(u64, u64)] = &[
            (0x3fdcdf172d369288, 0x3fde7f23aba127b6),
            (0x3fdf375713777c4f, 0x3fe04f3aa857f51d),
            (0x3fdee965d8817add, 0x3fe02c7c1f3b9523),
            (0x3fdad985695c734c, 0x3fdc9bf809228219),
            (0x3fdc7b4bd145c5b5, 0x3fde23042e9ae542),
            (0x3fdcda9b8db6fe5d, 0x3fde7b0308329089),
            (0x3fdd2f79f54d913f, 0x3fdec8fa9660df79),
            (0x3fdf46d7f97fdeb6, 0x3fe0561ef77a6419),
            (0x3fdc741d28cff625, 0x3fde1c5de82ed9e4),
            (0x3fdfd28723f30627, 0x3fe093ed60493cd6),
            (0x3fc804ca615b859c, 0x3fcac9963306f225),
            (0x3fdfbd2c5ce36ab2, 0x3fe08a831a9e1099),
            (0x3fc49e16f34e232c, 0x3fc71093fd3fccac),
            (0x3fdf6f5ee1323810, 0x3fe0681b40c72878),
            (0x3fdd705ce1073d36, 0x3fdf04573d6df022),
            (0x3fdbabfbfbe1cbd6, 0x3fdd620b8598c1fc),
            (0x3fdd4033370b0c5d, 0x3fded84c9b0007a8),
            (0x3fdf0d006018194f, 0x3fe03c6031c0378f),
            (0x3fdebb3ea21c49b6, 0x3fe017d5f034918e),
            (0x3fdb2d842b5a7a96, 0x3fdceb47b7c0986b),
            (0x3fdfc02d1db74304, 0x3fe08bd63b45ce61),
            (0x3fdd9cc5ea8f65dc, 0x3fdf2cd877613536),
            (0x3fddc835eea468f3, 0x3fdf545d710d7248),
            (0x3fdcfd6526706361, 0x3fde9b03bd28f92b),
            (0x3fd8972cbc37cc08, 0x3fda70bd7f51a1ec),
            (0x3fc273f4517a7549, 0x3fc4adb694cc8da0),
            (0x3fdb25814b03fe7c, 0x3fdce3bb003a1365),
            (0x3fdc9ce56ba1feba, 0x3fde4216eebad0b9),
            (0x3fdfdec5e240b728, 0x3fe099520f207fda),
            (0x3fd919ad914f9848, 0x3fdaef6547565851),
            (0x3fdd758962f7b5e2, 0x3fdf09109a331d0b),
            (0x3fde28e31f015075, 0x3fdfabf89b14a23d),
            (0x3fdef950113157ef, 0x3fe033979eba4d08),
            (0x3fdd827d5916697d, 0x3fdf14e2c038705f),
            (0x3fd622650f137277, 0x3fd803cf07daa92a),
        ];
        let mut bad = Vec::new();
        for &(x, excel) in rows {
            let actual = erf_approx(f64::from_bits(x)).to_bits();
            if actual != excel {
                bad.push(format!("x={x:#x} ours={actual:#x} excel={excel:#x}"));
            }
        }
        assert!(bad.is_empty(), "{} of {} rows differ\n{}", bad.len(), rows.len(), bad.join("\n"));
    }

    /// Excel 16.0.20625.20142 (dc-j9k.6; fbl4's recorded differences, 2026-12-10 status): one row per
    /// 0.02 of x from the 3,997 boundary arguments every one of which the previous denominator missed
    /// by an ulp. The denominator's cubic move (lane cbn1) holds 3,973 of the 3,997.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erf_denominator_breaks_late_ties_as_excel_does() {
        let rows: &[(u64, u64)] = &[
            (0x3fa8c488675bb80a, 0x3fabecf2c5fa1d46),
            (0x3faf5256ab35e835, 0x3fb1a639df713111),
            (0x3fb4d8f72aae54a7, 0x3fb778d5aee8e460),
            (0x3fb9a3e30a5ebc69, 0x3fbcd5dc8a456689),
            (0x3fbed483da9ebaf4, 0x3fc14f70d7d91725),
            (0x3fc1ee1dc8ec3bc8, 0x3fc419b690f1622f),
            (0x3fc48180bf67dda6, 0x3fc6f124a4d09620),
            (0x3fc70b7e547ad086, 0x3fc9b9a286bb6a9c),
            (0x3fc9a64c209fb4a7, 0x3fcc8f4875445d41),
            (0x3fcc4f077ab65bee, 0x3fcf6e013fea58fb),
            (0x3fcebe2cee319fb7, 0x3fd104592caaeefc),
            (0x3fd0a478a8e93ed0, 0x3fd25d3b1a4df549),
            (0x3fd1eba102f2a734, 0x3fd3b46bb327ed32),
            (0x3fd33548f5a9516e, 0x3fd50a5ef4c3f95b),
            (0x3fd47bab5602a88a, 0x3fd658e25b9d5782),
            (0x3fd5c2c45382356e, 0x3fd7a3e05d331f47),
            (0x3fd70b37596beab2, 0x3fd8ebbed5324442),
            (0x3fd8545df2499c26, 0x3fda2f99c1bc37ce),
            (0x3fd9a678934227e8, 0x3fdb772706ef3ec6),
            (0x3fdae59cd1979a2a, 0x3fdca7683d84b10a),
            (0x3fdc292e79893358, 0x3fddd6d698e7a068),
            (0x3fdd7132741e7d25, 0x3fdf051a45761b62),
            (0x3fdeb9cd64d7d27a, 0x3fe017308201c413),
        ];
        for &(x, excel) in rows {
            let actual = erf_approx(f64::from_bits(x)).to_bits();
            assert_eq!(actual, excel, "ERF.PRECISE({x:#018x}): ours {actual:#018x}, Excel {excel:#018x}");
        }
    }

    /// The 24 recorded ERF.PRECISE differences (fnb, 2026-12-10) left after the tie reading: fbl4's
    /// sensitivity rows in x = 0.27 .. 0.50, where Excel's answer was 1 or 2 ulp from ours.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erf_upper_band_matches_recorded_sensitivity_rows() {
        let rows: &[(u64, u64)] = &[
            (0x3fd17a251ba0bd32, 0x3fd33dcbc900db3b),
            (0x3fd42211510f9682, 0x3fd5fd76cd256574),
            (0x3fd42cfb7ea7ba00, 0x3fd6089e068cfa37),
            (0x3fd43e674f15eb14, 0x3fd61a68ca857513),
            (0x3fd49685be79f35a, 0x3fd67438686b2385),
            (0x3fd4de97eefb811c, 0x3fd6bd71e5516f67),
            (0x3fd5e5617d3b9ae4, 0x3fd7c6a514fa475d),
            (0x3fd6119dd775f4f2, 0x3fd7f30142d32871),
            (0x3fd659f128e31990, 0x3fd83b5b0d233c45),
            (0x3fd686a2fe016ec9, 0x3fd867f469692005),
            (0x3fd6b8f96e8839c0, 0x3fd89a150e7f1708),
            (0x3fd6bbf7277caaf8, 0x3fd89d0eb4421715),
            (0x3fd6d82e426a0f20, 0x3fd8b91a80fe0fbb),
            (0x3fd71ff2187b03cc, 0x3fd900485e03e00b),
            (0x3fd80bef0b98232a, 0x3fd9e8bf5f9d6b4f),
            (0x3fd8667e84882b00, 0x3fda414b972415be),
            (0x3fd87c1f1d3bff2a, 0x3fda566311bbd344),
            (0x3fd9243a680f0c07, 0x3fdaf999b3003a3a),
            (0x3fd92abdec15349c, 0x3fdaffe5f71aeefc),
            (0x3fd93f92b98f84e2, 0x3fdb1406b0f958df),
            (0x3fd958454cb2483c, 0x3fdb2bdd128407ec),
            (0x3fd994e189c5fda8, 0x3fdb663e087fe7b9),
            (0x3fd9ce00b51c389a, 0x3fdb9d1a6a655d00),
            (0x3fdff219f640dc2c, 0x3fe0a1d3536e39b4),
        ];
        for &(x, excel) in rows {
            let actual = erf_approx(f64::from_bits(x)).to_bits();
            assert_eq!(actual, excel, "ERF.PRECISE({x:#018x}): ours {actual:#018x}, Excel {excel:#018x}");
        }
    }

    /// Excel 16.0.20625.20232 (dc-51lkt, lane dist1). The first 30 rows are ERF's recorded answers that the
    /// earlier denominator missed (sweep280 cfr2 fx-fn-dt3-3); the next 12 are fresh arguments where the two
    /// denominators part, asked after the new one was fixed; the last 3 part D5 from D5 + 1 ulp.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erf_denominator_is_the_one_excel_answers_leave() {
        let rows: &[(u64, u64)] = &[
            (0x3fdcb7169fb2fa6a, 0x3fde5a45ca111ec4),
            (0x3fdcf12ff608fd14, 0x3fde8fca82c6cfc3),
            (0x3fdd06ef4c0e27e1, 0x3fdea3c7a4e3245f),
            (0x3fdd6573ec2715a8, 0x3fdefa5fef8acad0),
            (0x3fdd66a5769dbaee, 0x3fdefb771ddc0942),
            (0x3fddc9bb4061b3d9, 0x3fdf55bf31485f6a),
            (0x3fddd4104cbd5134, 0x3fdf5f21c74c03d7),
            (0x3fdde4584c0aeb9e, 0x3fdf6de8d827e119),
            (0x3fdde73e7c21b671, 0x3fdf708a1ebf9454),
            (0x3fde12355b91fad2, 0x3fdf9776afbb3c35),
            (0x3fde155abf26d687, 0x3fdf9a4f603d19f5),
            (0x3fde1e9b9723ee53, 0x3fdfa2addd88ece6),
            (0x3fde5fccd55b4602, 0x3fdfdd840f29c8a0),
            (0x3fde63af83afbe98, 0x3fdfe103fa40e5bc),
            (0x3fde6c8b23ff78ba, 0x3fdfe8fdb1ee8680),
            (0x3fde90116505bb80, 0x3fe00477b3339f66),
            (0x3fdec9c35ba96a2c, 0x3fe01e565d74c06c),
            (0x3fdecd23e20eb952, 0x3fe01fd9506666dc),
            (0x3fdeddf4ce192412, 0x3fe0275efe0ac4c7),
            (0x3fdef188c10433ab, 0x3fe0301e8983383a),
            (0x3fdef8c1d44e7ee9, 0x3fe03358208b7514),
            (0x3fdf2dcdf6f7aaca, 0x3fe04afcb126d6eb),
            (0x3fdf3ad3bea2ddca, 0x3fe050c79ef6b02a),
            (0x3fdf3f1523d1a7c1, 0x3fe052abf49d9f87),
            (0x3fdf51911daa5518, 0x3fe05ae25205a117),
            (0x3fdf6a19776fc0a1, 0x3fe065c507116aac),
            (0x3fdf7849b85b00a6, 0x3fe06c0edb8735e9),
            (0x3fdfa1cdaf9ca3f2, 0x3fe07e6d571efa84),
            (0x3fdfa94318c3b536, 0x3fe081b8f03ca7a1),
            (0x3fdfb5af44df10b8, 0x3fe0873521161a11),
            (0x3fd47bc2096f87bb, 0x3fd658f97aa97b6c),
            (0x3fd7c7bc23f5d540, 0x3fd9a5d2291e8445),
            (0x3fd7dd82edb24bb0, 0x3fd9bb36bdc5b390),
            (0x3fd87838791ebf16, 0x3fda529590115243),
            (0x3fd990c27783dba3, 0x3fdb624733ed254e),
            (0x3fdabece0ad18e89, 0x3fdc82abacfe9a87),
            (0x3fdcd9427a481e5b, 0x3fde79c54358451f),
            (0x3fdea094e403e5af, 0x3fe00be189f22dbe),
            (0x3fdf2f33fe80b7a6, 0x3fe04b9c01627a1a),
            (0x3fdf41400bb2b40e, 0x3fe053a29d32b543),
            (0x3fdf959ebe063a79, 0x3fe0790a8a7ef087),
            (0x3fdfc345160e6aaf, 0x3fe08d3389569268),
            (0x3fdd835a1e5139ce, 0x3fdf15ac25d73ef3),
            (0x3fdf4a0ad4727f88, 0x3fe0578ac5c5dd60),
            (0x3fdf5b0907bb6a8e, 0x3fe05f165726f61c),
        ];
        let mut bad = Vec::new();
        for &(x, excel) in rows {
            let actual = erf_approx(f64::from_bits(x)).to_bits();
            if actual != excel {
                bad.push(format!("x={x:#x} ours={actual:#x} excel={excel:#x}"));
            }
        }
        assert!(bad.is_empty(), "{} of {} rows differ\n{}", bad.len(), rows.len(), bad.join("\n"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erf_measured_coefficients_reproduce_the_taylor_series() {
        // N(0)/D(0) = 2/sqrt(pi) and N'(0)/N(0) - D'(0)/D(0) = -1/3: erf(x)/x's first two Taylor
        // coefficients, which the measurements did not impose.
        let (n0, n1) = (f64::from_bits(ERF_N[0]), f64::from_bits(ERF_N[1]));
        let (d0, d1) = (f64::from_bits(ERF_D[0]), f64::from_bits(ERF_D[1]));
        assert!((n0 / d0 - f64::from_bits(0x3ff2_0dd7_5042_9b6d)).abs() <= 2.0 * f64::EPSILON);
        assert!((n1 / n0 - d1 / d0 + 1.0 / 3.0).abs() < 1e-15);
    }

    /// Fresh `ERFC.PRECISE` answers above 4 from the question service (Excel 16.0 build 20527),
    /// held out of the coefficient reading: `(x bits, answer bits)`.
    const ERFC_TAIL_RECORDED: [(u64, u64); 26] = [
        (0x40108402930e0cfe, 0x3e36883c63d60e12),
        (0x4010924024151932, 0x3e3405114de80265),
        (0x40109689765f9dbe, 0x3e3351885f627dea),
        (0x40109b5244840768, 0x3e32905d9da06fd3),
        (0x401186561022949a, 0x3e03e87552471f61),
        (0x40130d149d4ecfae, 0x3db1f3dcd6d899b8),
        (0x4013c4151072bbda, 0x3d8878903b4994af),
        (0x401446853c9d0d10, 0x3d6aaf8a69f2ac11),
        (0x4016356dbfcf2913, 0x3cf2721271ba052a),
        (0x40166a9ff4f7543d, 0x3ce47a7e0aedf3ad),
        (0x4018aa82f38f4935, 0x3c497c5e2c05b719),
        (0x40198718c8297c6b, 0x3c0a6b29a16ded6b),
        (0x401da0c7181f6595, 0x3ac165ae716256a6),
        (0x401db87f8a2a5126, 0x3ab89940bd6ce926),
        (0x4020238c4208b7c3, 0x39d27df17f4bab41),
        (0x40231df84d856657, 0x37711cd2af8384c9),
        (0x4025ec25ae3d2b6b, 0x34d4c4fe29eb9037),
        (0x40269e22261ede8d, 0x3421e922c4e8d883),
        (0x4028ca2b00fe21c8, 0x31cdb688819cd6c8),
        (0x402949dc0ee700f7, 0x313cf20e9523ae25),
        (0x40317115db752ada, 0x2431dd29a749111d),
        (0x4032dcb45204c473, 0x1f8928daaf4decc9),
        (0x4035016c45b0d013, 0x17d290d09ece5706),
        (0x403516513fb9a44b, 0x17830f7d38c4726d),
        (0x4035a7d11800dd41, 0x1551f599691079f5),
        (0x403a6cdfea446fae, 0x00a03c758075bc76),
    ];

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erfc_tail_reproduces_recorded_excel_answers() {
        for (x, excel) in ERFC_TAIL_RECORDED {
            let actual = erfc_upper(f64::from_bits(x)).to_bits();
            assert_eq!(
                actual, excel,
                "ERFC.PRECISE({x:#018x}): calculated {actual:#018x}, Excel {excel:#018x}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn erfc_tail_has_no_overflow_past_the_exponential() {
        assert_eq!(erfc_upper(1e300), 0.0);
        assert_eq!(erfc_upper(f64::MAX), 0.0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn phi_matches_excel_probe_lanes() {
        assert!((phi_kernel(0.0) - 0.398942280401433).abs() < 1e-12);
        assert!((phi_kernel(1.0) - 0.241970724519143).abs() < 1e-12);
    }
}

