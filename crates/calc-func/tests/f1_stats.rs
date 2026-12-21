#![allow(clippy::excessive_precision)]

//! F1 (dc-8dq): the descriptive statistics, the distributions, SUBTOTAL and AGGREGATE, called
//! through `calc_func::invoke`. Expected values are Excel's documented examples (the function
//! pages' sample data) and values computed from the definitions.

mod f1_support;

use calc_func::SubtotalExclusions;
use calc_func::value::WorksheetErrorCode::{Div0, NA, Num, Ref, Value};
use f1_support::*;

/// Touchstone Excel 16.0.20625.20206, dc-wt455. The stored deviance
/// argument reaches -0.2 on the middle of three adjacent coordinates.
/// The last density has |v| one ulp above 0.2 even though multiplying
/// the stored sum by 0.2 gives exactly the magnitude of the difference.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_deviance_uses_the_stored_series_argument() {
    let density = |x, alpha, beta| call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(false)]);
    let a = 5.0_f64.next_up();
    let beta = 5.0_f64.next_down();
    let x = 0.75_f64.next_up();
    exact(density(x, a, beta), f64::from_bits(0x3fe8_eac0_0000_0002));
    exact(
        density(x.next_up(), a, beta),
        f64::from_bits(0x3fe8_eabf_ffff_fff9),
    );
    exact(
        density(x.next_up().next_up(), a, beta),
        f64::from_bits(0x3fe8_eabf_ffff_fff2),
    );
    exact(
        density(0.46875_f64.next_down(), 6.0_f64.next_down(), 12.0),
        f64::from_bits(0x3ff9_93a9_9083_bab8),
    );
}

/// dc-wt455. Here twice the count overflows. Only the series needs
/// that product, so two adjacent coordinates expose the branch itself.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_deviance_series_boundary_exposes_the_overflow() {
    let a = f64::from_bits(0x7fe0_0000_0000_0003);
    let beta = f64::from_bits(0x7fa0_0000_0000_0000);
    let x = f64::from_bits(0x3fe4_1414_1414_1414);
    let density = |x| call("BETA.DIST", vec![n(x), n(a), n(beta), b(false)]);
    exact(density(x.next_down()), 0.0);
    error(density(x), Num);
}

/// dc-wt455. At +0.2 the density changes the continued fraction and
/// which of two adjacent coordinates gives the smaller inverse residual.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_deviance_boundary_reaches_both_inverses() {
    let x = f64::from_bits(0x3fce_50d7_8ea0_a0dc);
    let a = f64::from_bits(0x405a_e3b7_be6d_8d12);
    let beta = f64::from_bits(0x4068_4c43_33b3_549c);
    let p = f64::from_bits(0x3ebd_4cee_1ed8_e693);
    exact(
        call("BETA.DIST", vec![n(x), n(a), n(beta), b(false)]),
        f64::from_bits(0x3f37_b4af_f897_f173),
    );
    exact(call("BETA.DIST", vec![n(x), n(a), n(beta), b(true)]), p);
    exact(call("BETADIST", vec![n(x), n(a), n(beta)]), p);
    for name in ["BETAINV", "BETA.INV"] {
        exact(call(name, vec![n(p), n(a), n(beta)]), x);
    }
}

/// dc-wt455. A fractional gamma shape exercises the same series
/// boundary with just one deviance in the Poisson mass.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_density_deviance_uses_the_stored_series_argument() {
    for name in ["GAMMA.DIST", "GAMMADIST"] {
        let x = f64::from_bits(0x402d_d673_c45a_6fe2);
        let a = f64::from_bits(0x4036_60d6_d343_d3ea);
        exact(
            call(name, vec![n(x), n(a), n(1.0), b(false)]),
            f64::from_bits(0x3f99_b043_580e_ea81),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-defbz. A positive correction
/// of 2^-53 + 2^-64 distinguishes EXP from adding one. The next density
/// has a negative correction, with both shapes below one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_exponentiates_the_dropped_terms_below_one() {
    let density = |x, a, beta| call("BETA.DIST", vec![n(x), n(a), n(beta), b(false)]);
    let x = f64::from_bits(0x3fea_dc1b_f2c9_0d3a);
    let a = 1.00048828125;
    let beta = 0.0625;
    exact(
        density(x.next_down(), a, beta),
        f64::from_bits(0x3fd6_3625_c9b3_758c),
    );
    exact(density(x, a, beta), f64::from_bits(0x3fd6_3625_c9b3_7591));
    exact(
        density(x.next_up(), a, beta),
        f64::from_bits(0x3fd6_3625_c9b3_7594),
    );
    exact(
        density(
            f64::from_bits(0x3fee_8681_aea0_df62),
            0.9990234375,
            f64::from_bits(0x3fd2_edb3_2292_d62f),
        ),
        f64::from_bits(0x4004_a85c_682e_bb08),
    );
    // Check the correction with the first coordinate close to one.
    exact(
        density(
            f64::from_bits(0x3fef_fbe1_4013_3af1),
            0.625,
            f64::from_bits(0x3fe0_f660_7878_9aca),
        ),
        f64::from_bits(0x402b_8606_faba_7def),
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-v6m2c. In the first two
/// cases LN(x) moves the density one ulp in opposite directions compared
/// with a polynomial for log1p(x - 1). In the last two cases LN(x)
/// itself differs from the once-rounded real logarithm.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_uses_worksheet_ln_near_one() {
    for (x, expected) in [
        (0x3fef_b802_8791_64c2, 0x402f_8277_af3d_217c),
        (0x3fef_f7df_f827_3a23, 0x4048_c50f_94b7_f6b7),
        (0x3fef_d311_ccee_53e6, 0x4034_6991_2eb6_9b05),
    ] {
        exact(
            call("BETA.DIST", vec![n(f64::from_bits(x)), n(8.0), n(0.5), b(false)]),
            f64::from_bits(expected),
        );
    }
}

/// dc-v6m2c. The finite shift uses the density at the supplied small
/// coordinate. The first row distinguishes the logarithm series from
/// both LN of the rounded complement and the log1p polynomial. The
/// second keeps a bit that subtracting the complement from one loses.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_shift_uses_the_density_at_the_small_coordinate() {
    for (x, a, beta, expected) in [
        (0x3f84_01a2_487f_debd, 0x3fb8_3973_e5a1_890a, 0x4022_3bcb_b10b_9745, 0x3fea_6387_6cd6_4b67),
        (0x3f80_998f_5e99_a5a8, 0x3fb4_12e8_e0bb_d658, 0x4022_33ea_2ddb_caf2, 0x3fea_ec36_0cb5_678f),
        // At the first coordinate the complement rounds to 0.99.
        // At its predecessor the complement is the next double up.
        (0x3f84_7ae1_47ae_1460, 0x3fc3_84bb_c52a_87f0, 0x402d_3c5f_1e43_572c, 0x3fe9_0b72_3613_18f2),
        (0x3f84_7ae1_47ae_145f, 0x3fc3_84bb_c52a_87f0, 0x402d_3c5f_1e43_572c, 0x3fe9_0b72_3613_18ee),
    ] {
        let mut args = vec![n(f64::from_bits(x)), n(f64::from_bits(a)), n(f64::from_bits(beta))];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }

    // In the inverse, one step of the reflected iterate near one
    // spans 64 representable values at the returned coordinate.
    for name in ["BETAINV", "BETA.INV"] {
        let p = f64::from_bits(0x3fe9_d478_8de2_7ac3);
        let a = f64::from_bits(0x3fbb_1c3a_56e9_9890);
        let beta = f64::from_bits(0x4026_f71f_09bb_bfc8);
        exact(call(name, vec![n(p), n(a), n(beta)]), f64::from_bits(0x3f80_1cbd_0dca_4fc0));
    }
}

/// dc-defbz. The density correction reaches the cumulative recurrence
/// and changes which inverse coordinate is returned.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_correction_reaches_cumulative_and_inverse() {
    let x = f64::from_bits(0x3fea_dc1b_f2c9_0d3a);
    let a = 1.00048828125;
    let beta = 0.0625;
    let cumulative = f64::from_bits(0x3fbb_a36d_a1a4_0233);
    exact(
        call("BETA.DIST", vec![n(x), n(a), n(beta), b(true)]),
        cumulative,
    );
    exact(call("BETADIST", vec![n(x), n(a), n(beta)]), cumulative);
    // Reducing a shape above one also reaches the small-shape density.
    let y = f64::from_bits(0x3fc7_4c8c_0c59_0bb8);
    let c = f64::from_bits(0x400b_4bf7_fcd3_737f);
    let d = 3.998046875;
    let reduced = f64::from_bits(0x3fa8_dacc_72fc_6904);
    exact(call("BETA.DIST", vec![n(y), n(c), n(d), b(true)]), reduced);
    exact(call("BETADIST", vec![n(y), n(c), n(d)]), reduced);
    let p = f64::from_bits(0x3fb5_fbf1_0442_418b);
    for name in ["BETAINV", "BETA.INV"] {
        exact(
            call(name, vec![n(p), n(a), n(beta)]),
            f64::from_bits(0x3fe8_65c7_8fc0_11e9),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-e702z. With b = 1/32 the
/// exponential correction returns its argument, exposing the stored
/// logarithm. The last pair distinguishes the ordinary atanh series.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_unit_shape_stores_the_small_logarithm_factor() {
    for (x, expected) in [
        (0x3caf_ffff_ffff_fffe, 0x3c5f_ffff_ffff_fffe),
        (0x3cb8_00ff_ffff_ffff, 0x3c68_0100_0000_0000),
        (0x3cb8_0100_0000_0000, 0x3c68_0100_0000_0002),
        (0x3cc4_0080_0000_0000, 0x3c74_0080_0000_0001),
        (0x3cc4_0080_0000_0001, 0x3c74_0080_0000_0003),
    ] {
        let mut args = vec![n(f64::from_bits(x)), n(1.0), n(1.0 / 32.0)];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
}

/// dc-e702z. The small log changes which inverse iterate has the
/// smallest CDF residual, both below and above a second shape of one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_reads_the_small_logarithm() {
    for (p, beta, expected) in [
        (0x3c9f_ffff_ffff_ffe0, 0.5, 0x3caf_ffff_ffff_ffe0),
        (0x3cb7_ffff_ffff_fff0, 1.5, 0x3caf_ffff_ffff_ffec),
    ] {
        for name in ["BETAINV", "BETA.INV"] {
            let args = vec![n(f64::from_bits(p)), n(1.0), n(beta)];
            exact(call(name, args), f64::from_bits(expected));
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-fwg2f. The two coordinates
/// are normal. Their stored products with 3/8 straddle DBL_MIN.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_reads_the_stored_expected_count() {
    let density = |x| call("BETA.DIST", vec![n(x), n(1.125), n(1.25), b(false)]);
    let first = f64::from_bits(0x0025_5555_5555_5555);
    error(density(first.next_down()), Num);
    exact(density(first), f64::from_bits(0x37fe_cc77_f423_a696));
}

/// dc-fwg2f. At these adjacent probabilities the starting coordinates
/// straddle the density boundary above. Even a tiny Newton correction
/// needs a valid density before the starting coordinate can be returned.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_checks_the_starting_expected_count() {
    let p = f64::from_bits(0x0e10_e338_d2dd_67ed);
    for name in ["BETAINV", "BETA.INV"] {
        let inverse = |p| call(name, vec![n(p), n(1.125), n(1.25)]);
        error(inverse(p.next_down()), Num);
        exact(inverse(p), f64::from_bits(0x0025_5555_5555_5b63));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-cme2k. The first pair checks
/// the small arcsine tail and its complement. The next midpoint rounds
/// the other way. The last case distinguishes a direct 1 - tail.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_arcsine_complement_stores_each_half() {
    for (x, expected) in [
        (0x3e17_ee82_8000_0000, 0x3ef8_ea2d_a71e_5ffe),
        (0x3fef_ffff_ff40_8bec, 0x3fef_ffce_2ba4_b1c3),
        (0x3fef_ffff_ffe9_7b02, 0x3fef_ffee_e909_495f),
        (0x3fef_ffff_fff7_8922, 0x3fef_fff5_85cc_ab20),
    ] {
        let mut args = vec![n(f64::from_bits(x)), n(0.5), n(0.5)];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
}

/// dc-cme2k. Both F tails call the half-shape integral with the smaller
/// coordinate first, so they read its second output on reciprocal inputs.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_arcsine_complement_reaches_both_f_tails() {
    let large = f64::from_bits(0x41c5_64ec_b193_dbee);
    let small = f64::from_bits(0x3e17_ee82_808f_2e6b);
    let expected = f64::from_bits(0x3fef_ffce_2ba4_b1c3);
    exact(call("F.DIST", vec![n(large), n(1.0), n(1.0), b(true)]), expected);
    for name in ["F.DIST.RT", "FDIST"] {
        exact(call(name, vec![n(small), n(1.0), n(1.0)]), expected);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-zhkj7. The first three x values
/// straddle a product tie at the recurrence split. The fourth separates
/// the quotient store. The fifth row puts the shift by 20 on a PC64 tie.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_recurrence_stores_the_split_and_shift() {
    let a = 0x4007_3cff_cc4b_dc38;
    let b_shape = 0x4040_6bf4_c613_d12b;
    for (x, alpha, beta, expected) in [
        (0x3fae_b7e1_163a_f3be, a, b_shape, 0x3fd7_b8f6_93ea_b27d),
        (0x3fae_b7e1_163a_f3bf, a, b_shape, 0x3fd7_b8f6_93ea_b27b),
        (0x3fae_b7e1_163a_f3c0, a, b_shape, 0x3fd7_b8f6_93ea_b27b),
        (0x3fc8_328c_fc92_86b8, 0x4021_b25d_badb_64bd, 0x4042_5581_e44d_8f28, 0x3fdf_9fe6_e3f4_7e7d),
        (0x3fef_ffff_fff8_0000, 0x3f5f_eb7c_4e2f_dffe, 0x3f42_3192_dc2e_9396, 0x3fcd_aedb_ae4d_7156),
        // dc-geao9, Excel 16.0.20625.20206. The last term uses
        // EXP(2 LN(x)). Between these inputs the power goes from subnormal
        // to normal. Its product with the coefficient is normal in both cases.
        (0x1fff_ffff_ffff_ff7b, 0x4010_0000_0000_0000, 0x6001_0000_0000_0000, 0x3fe3_a427_a648_7158),
        (0x1fff_ffff_ffff_ff7c, 0x4010_0000_0000_0000, 0x6001_0000_0000_0000, 0x3fe3_a427_a648_70a0),
    ] {
        let mut args = vec![n(f64::from_bits(x)), n(f64::from_bits(alpha)), n(f64::from_bits(beta))];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
}

/// dc-zhkj7, Excel 16.0.20625.20206. Moving the recurrence split or
/// rounding the shifted shape changes which Newton iterate wins.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_recurrence_stores_reach_both_inverses() {
    for (p, alpha, beta, expected) in [
        (0x3fe0_079f_5431_e6b1, 0x4020_477c_fae2_c987, 0x4033_9597_5021_887c, 0x3fd2_7b43_bc30_7fe4),
        (0x3fd6_2da6_8772_f20e, 0x3f6f_ce2d_c609_2fff, 0x3f60_64ad_0699_f4cd, 0x3fef_c2d8_197f_9fbf),
    ] {
        for name in ["BETAINV", "BETA.INV"] {
            let args = vec![n(f64::from_bits(p)), n(f64::from_bits(alpha)), n(f64::from_bits(beta))];
            exact(call(name, args), f64::from_bits(expected));
        }
    }
}

/// dc-skt2p, Touchstone Excel 16.0.20625.20206. The second power is
/// exactly 1/4. Across these adjacent shapes the updated sum gives a
/// bound one ulp above 1/4, equal to 1/4, then just below it. Only
/// the first case stops at the second term.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_power_series_tests_the_updated_sum_strictly() {
    let beta = f64::from_bits(0x3c70_0000_0000_0000);
    for (alpha, expected) in [
        (0x3d04_0000_0000_001e, 0x3f59_8f60_3fe6_707e),
        (0x3d04_0000_0000_001f, 0x3f59_8f60_3fe6_7080),
        (0x3d04_0000_0000_0020, 0x3f59_8f60_3fe6_707f),
    ] {
        let mut args = vec![n(0.5), n(f64::from_bits(alpha)), n(beta)];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-it1ff. The smaller shape
/// is one word either side of 39 + half an ulp of 2^31. Rounding the
/// sum through x87 selects the even neighbor in both directions.
/// Crossing the mean reflects the inputs and the 38th coefficient
/// in the finite shift overflows. Neither shape is absorbed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_rounds_the_shape_sum_before_selecting_the_side() {
    let large = 2_147_483_648.0_f64;
    let small = f64::from_bits(0x4043_8000_0200_0000);
    for (last, alpha, beta, expected) in [
        (
            0x3e53_7fff_fc0f_0002,
            small.next_up(),
            large,
            0x3fe0_ae76_ac41_5039,
        ),
        (
            0x3e53_7fff_fc0e_fffe,
            small.next_down(),
            large.next_up(),
            0x3fe0_ae76_ac41_503a,
        ),
    ] {
        let last = f64::from_bits(last);
        let expected = f64::from_bits(expected);
        let legacy = |x| call("BETADIST", vec![n(x), n(alpha), n(beta)]);
        let cumulative = |x| call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]);
        exact(legacy(last), expected);
        exact(cumulative(last), expected);
        error(legacy(last.next_up()), Num);
        error(cumulative(last.next_up()), Num);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-it1ff. With the larger
/// shape first, the stored sum puts (a+b)(1-x) one word below b.
/// Single rounding gives equality and moves the root two words up.
/// Translating the interval by -x exposes the difference at zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_uses_the_same_side_of_the_mean_as_the_cdf() {
    let alpha = f64::from_bits(0x4124_9ee9_1bac_831f);
    let beta = f64::from_bits(0x4067_3999_e4e9_3801);
    let x = f64::from_bits(0x3fef_fdbf_7f14_0365);
    let cdf = f64::from_bits(0x3fdf_6038_9517_96ea);
    exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), cdf);
    exact(
        call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]),
        cdf,
    );
    let p = f64::from_bits(0x3fdf_6038_9517_e42b);
    for name in ["BETAINV", "BETA.INV"] {
        let mut args = vec![n(p), n(alpha), n(beta)];
        exact(call(name, args.clone()), x);
        args.extend([n(-x), n(1.0 - x)]);
        exact(call(name, args), 0.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-mgiyp. For lower bound
/// -(2^-53 + 2^-64), the width rounds to a midpoint in x87 and
/// then to one. The coordinate is one word above 0.7 and the gamma
/// tail and shift both drop out. Increasing the width by moving the
/// lower bound one word takes the coordinate to the series at 0.7.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_interval_width_selects_the_rescaled_series() {
    let alpha = f64::from_bits(0x409d_7446_cbea_a078);
    let beta = 1.0 + 2.0 * f64::EPSILON;
    let lower = f64::from_bits(0xbca0_0200_0000_0000);
    let series = f64::from_bits(0x034f_ddf6_39a6_6952);
    for (bound, expected) in [(lower, 0.0), (lower.next_down(), series)] {
        let mut args = vec![n(0.7), n(alpha), n(beta), n(bound), n(1.0)];
        exact(call("BETADIST", args.clone()), expected);
        args.insert(3, b(true));
        exact(call("BETA.DIST", args), expected);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-mgiyp. Translate by the
/// negative of the unit root. The first width stores as one, giving
/// exact cancellation. At the next root it stores as 1 + 2^-52,
/// leaving one unit of the root's last place.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_stores_the_interval_width_before_translation() {
    let p = f64::from_bits(0x3d33_726d_ffff_ff43);
    let x = f64::from_bits(0x3ca0_0200_0000_0000);
    for name in ["BETAINV", "BETA.INV"] {
        for (probability, root, expected) in
            [(p, x, 0.0), (p.next_up(), x.next_up(), 2.0_f64.powi(-105))]
        {
            let mut args = vec![n(probability), n(1.0), n(622.0)];
            exact(call(name, args.clone()), root);
            args.extend([n(-root), n(1.0)]);
            exact(call(name, args), expected);
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-666py. The exact product
/// alpha * LN(x) lies just below a binary64 midpoint. Rounding it
/// through x87 lands on the midpoint, then stores LN(0.9). Equality
/// selects the complementary series above 0.3 and the finite shift below.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_rounds_the_log_product_before_selecting_the_series() {
    for (x, alpha, beta, p) in [
        (
            0x3fd4_c733_870b_b4c9,
            0x3fb7_f9ca_e772_0186,
            0x3fb8_8d19_8074_bdfa,
            0x3fde_6b0f_b16f_6814,
        ),
        (
            0x3fa5_e27b_3d0d_d9e5,
            0x3fa1_1c8a_198c_6beb,
            0x3fa3_c8ff_ad8a_5cc8,
            0x3fde_fdcc_254c_1a6e,
        ),
    ] {
        let [x, alpha, beta, p] = [x, alpha, beta, p].map(f64::from_bits);
        exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), p);
        exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), p);
        for name in ["BETAINV", "BETA.INV"] {
            exact(call(name, vec![n(p), n(alpha), n(beta)]), x);
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-666py. Just above eight,
/// ln B adds the stored difference of the two Stirling corrections
/// last. Applying them separately would give 0x3e98_a28e_d00a_86ad.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_stirling_difference_above_eight() {
    let x = 1.0 / 32.0;
    let beta = f64::from_bits(0x4030_9831_66f5_7560);
    for (alpha, word) in [
        (8.0_f64.next_down(), 0x3e98_a28e_d00a_86d3),
        (8.0, 0x3e98_a28e_d00a_86ec),
        (8.0_f64.next_up(), 0x3e98_a28e_d00a_86ba),
    ] {
        let p = f64::from_bits(word);
        exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), p);
        exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), p);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-ljsto. In each pair EXP of
/// the dropped part of the exponent overflows at the larger shape.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_power_series_overflow_of_the_log_beta_correction() {
    for (x, alpha_bits, beta) in [
        // The store absorbs all of ln B. Cancelling the small shape's
        // two contributions before rounding gives two zeros for 1.6
        // and two #NUM! errors for 1.8.
        (1.0 / 16.0, 0x67ed_d358_7f2d_b115, 1.6),
        (1.0 / 16.0, 0x637c_7b12_98d8_99c0, 1.8),
        // PC64 puts alpha * LN(x) at a midpoint. The store rounds to
        // -2^63 or -2^64, where subtracting ln B still changes the word.
        // Direct binary64 multiplication loses ln B at both shapes.
        (f64::from_bits(0x3f32_dd60_0000_0000), 0x43af_6635_7f32_50b9, 19.0),
        (f64::from_bits(0x3f1d_a200_0000_0000), 0x43bc_2b73_d81b_b02f, 38.0),
    ] {
        for name in ["BETADIST", "BETA.DIST"] {
            let cdf = |bits| {
                let mut args = vec![n(x), n(f64::from_bits(bits)), n(beta)];
                if name == "BETA.DIST" {
                    args.push(b(true));
                }
                call(name, args)
            };
            exact(cdf(alpha_bits), 0.0);
            error(cdf(alpha_bits + 1), Num);
        }
    }
}

/// dc-skt2p. At this initial iterate the extra term moved the CDF by
/// three ulps and sent Newton away from an exact match.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_power_series_at_the_first_inverse_iterate() {
    let alpha = f64::from_bits(0x3d04_0000_0000_0001);
    let beta = f64::from_bits(0x2880_0000_0000_0000);
    let p = f64::from_bits(0x2b69_9999_9999_991a);
    exact(call("BETADIST", vec![n(0.5), n(alpha), n(beta)]), p);
    exact(call("BETA.DIST", vec![n(0.5), n(alpha), n(beta), b(true)]), p);
    for name in ["BETAINV", "BETA.INV"] {
        let inverse = |p| call(name, vec![n(p), n(alpha), n(beta)]);
        exact(inverse(p), 0.5);
        exact(inverse(p.next_down()), f64::from_bits(0x3fdf_bfff_ffff_fffe));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-1r22l. The first pair straddles
/// the PC64 tie at half an ulp of 2^-110. The exact sum in the last row
/// isolates the division, whose mathematical result is 1/2731.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_tiny_shapes_store_the_sum_and_quotient() {
    let scale = f64::from_bits(0x3910_0000_0000_0000);
    for (alpha, beta, expected) in [
        (f64::from_bits(0x35c0_0200_0000_0000), scale, 0x3ff0_0000_0000_0000),
        (f64::from_bits(0x35c0_0300_0000_0000), scale, 0x3fef_ffff_ffff_fffe),
        (2730.0 * f64::MIN_POSITIVE, f64::MIN_POSITIVE, 0x3f37_ff40_05ff_d002),
    ] {
        exact(call("BETADIST", vec![n(0.5), n(alpha), n(beta)]), f64::from_bits(expected));
        exact(call("BETA.DIST", vec![n(0.5), n(alpha), n(beta), b(true)]), f64::from_bits(expected));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-e3wup. The two unit-shape arms
/// subtract one before taking the log product. The last two rows separate
/// the final normalizer's sum and the binomial complement.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_stores_the_shape_arithmetic() {
    let small = f64::from_bits(0x3c90_0100_0000_0000);
    let large = 1_572_864.0_f64.next_up();
    for (x, alpha, beta, expected) in [
        (0.125, small, 1.0, 0x3cc0_0100_0000_0008),
        (0.875, 1.0, small, 0x3cc0_0100_0000_0008),
        (1.0 / 262_144.0, f64::from_bits(0x4010_0000_0001_ffe0), large, 0x4101_2210_dae6_c1b7),
        (1.0 / 262_144.0, f64::from_bits(0x4010_0000_0002_0020), large, 0x4101_2210_dae6_c248),
    ] {
        exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(false)]), f64::from_bits(expected));
    }
}

/// dc-e3wup, Excel 16.0.20625.20206. The density enters both the continued
/// fraction and the Newton steps on this pair of unequal shapes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_stores_reach_the_cdf_and_inverse() {
    let alpha = f64::from_bits(0x4049_016d_a66a_0040);
    let beta = f64::from_bits(0x4161_78a8_339e_dbe3);
    let x = f64::from_bits(0x3ed6_e64f_a7e1_07c2);
    let cdf = f64::from_bits(0x3fe0_9a0f_2c21_93bb);
    exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(false)]), f64::from_bits(0x411f_7cb0_0309_57fb));
    exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), cdf);
    exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), cdf);
    for name in ["BETAINV", "BETA.INV"] {
        exact(call(name, vec![n(0.13), n(alpha), n(beta)]), f64::from_bits(0x3ed3_4e0e_b87e_1d5b));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-vginn. The success count is 5 - 1.
/// Lowering s(4) by one ulp changes all five results in the first row.
/// Raising it by one ulp changes all five in the second.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_stirling_error_at_four_reaches_the_density_cdf_and_inverse() {
    for (x, beta, density, probability) in [
        (1.0 / 128.0, 350.0, 0x404b_276c_d338_d2ed, 0x3fc2_b8d4_77cb_fa97),
        (19.0 / 1024.0, 115.0, 0x4029_9817_5ed3_5053, 0x3fb2_5013_0c8d_283d),
    ] {
        let p = f64::from_bits(probability);
        let dist = |cumulative| call("BETA.DIST", vec![n(x), n(5.0), n(beta), b(cumulative)]);
        exact(dist(false), f64::from_bits(density));
        exact(dist(true), p);
        exact(call("BETADIST", vec![n(x), n(5.0), n(beta)]), p);
        for name in ["BETAINV", "BETA.INV"] {
            exact(call(name, vec![n(p), n(5.0), n(beta)]), x);
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-by5d5. The first shape sum
/// lies 2^-52 above a binary64 midpoint. It rounds to the midpoint
/// on x87, then to 4097 on storage. The density's trial count and
/// success count are both 4095. The CDF still has a finite value.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_and_inverse_use_the_stored_complementary_count() {
    let alpha = 4096.0;
    let beta = f64::from_bits(0x3ff0_0000_0000_0801);
    let x = 1.0 - 0.75 / alpha;
    let dist = |shape, cumulative| call("BETA.DIST", vec![n(x), n(alpha), n(shape), b(cumulative)]);
    let cdf = f64::from_bits(0x3fde_3ab8_de3d_6502);
    exact(dist(beta, true), cdf);
    exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), cdf);
    error(dist(beta, false), Num);
    exact(dist(beta.next_up(), false), f64::from_bits(0x409e_3c23_afe9_9d7d));

    for name in ["BETAINV", "BETA.INV"] {
        let inverse = |p, shape| call(name, vec![n(p), n(alpha), n(shape)]);
        error(inverse(0.5, beta), Num);
        exact(inverse(0.5, beta.next_up()), f64::from_bits(0x3fef_fe9d_237f_e371));
        // Above the median the solver exchanges the shapes before evaluating the density.
        exact(inverse(0.5_f64.next_up(), beta), f64::from_bits(0x3fef_fe9d_237f_e370));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-by5d5. The gamma argument
/// is 9/8. The first continued fraction multipliers exceed one by
/// one and two ulps. Stopping there gives the second CDF one ulp high.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_gamma_fraction_waits_for_a_unit_multiplier() {
    let x = 1.0 - f64::EPSILON;
    let alpha = 1.125 / f64::EPSILON;
    let shape = 1e-30 * f64::EPSILON;
    for (beta, expected) in [(shape, 0x399a_56c4_9813_e35c), (2.0 * shape, 0x399a_56c4_9813_e35d)] {
        let want = f64::from_bits(expected);
        exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), want);
        exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), want);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-bnykr. Two adjacent
/// coordinates straddle p. Each change below would swap which of
/// their CDFs is closer, moving the inverse by one binary64 step.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_tail_rounding_selects_the_nearer_quantile() {
    let f = f64::from_bits;
    for (alpha, shape, lower, p, below, above) in [
        // The first odd gamma fraction denominator adds 2^-53 + 2^-64
        // to one. Rounding directly to binary64 changes the distances
        // from 14 and 17 ulps to 16 and 15.
        (
            f(0x4033_bebb_8a30_9c8f),
            1.0 - 7.0 * (f64::EPSILON / 2.0),
            0.701632_f64.next_down(),
            0x3f4d_fb99_06d3_4510_u64,
            14,
            17,
        ),
        // The leading correction uses the stored difference of two
        // sixths. Factoring it as (shape - 1) / 24 changes the distances
        // from 105 and 104 ulps to 104 and 105.
        (
            f(0x4066_7423_a4f5_1cf0),
            f(0x3fef_ffff_ffff_f25e),
            f(0x3fe7_33c4_9818_c133),
            0x3ab9_beeb_5e5e_1493,
            105,
            104,
        ),
    ] {
        let upper = lower.next_up();
        for (x, cdf) in [(lower, p - below), (upper, p + above)] {
            let mut args = vec![n(x), n(alpha), n(shape)];
            exact(call("BETADIST", args.clone()), f(cdf));
            args.push(b(true));
            exact(call("BETA.DIST", args), f(cdf));
        }
        let root = if below < above { lower } else { upper };
        for name in ["BETAINV", "BETA.INV"] {
            exact(call(name, vec![n(f(p)), n(alpha), n(shape)]), root);
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-r5av2. With x = 1 - 2^-52
/// and alpha = 2^53 the gamma tail has argument 2. In each pair the
/// exact sum 1 + beta is 2^-64 from a binary64 midpoint, then 3 * 2^-65
/// from it. Only the first reaches the midpoint in x87 precision.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_tail_stores_the_gamma_shape_plus_one() {
    let x = 1.0 - f64::EPSILON;
    let alpha = (1_u64 << 53) as f64;
    for (shape, cdf, density) in [
        (0x3ed0_d511_aefa_0040, 0x3e8a_56f1_a8cf_4082, 0x3eb8_c4e2_ea00_1391),
        (0x3ed0_d511_aefa_0060, 0x3e8a_56f1_a8cf_40b4, 0x3eb8_c4e2_ea00_13c1),
        (0x3f12_6485_6086_5ffc, 0x3ecc_c8c7_351b_ef66, 0x3efb_10f3_f032_2f08),
        (0x3f12_6485_6086_5ffa, 0x3ecc_c8c7_351b_ef63, 0x3efb_10f3_f032_2f04),
    ] {
        let beta = f64::from_bits(shape);
        exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), f64::from_bits(cdf));
        exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), f64::from_bits(cdf));
        for name in ["GAMMA.DIST", "GAMMADIST"] {
            exact(call(name, vec![n(1.0), n(beta), n(1.0), b(false)]), f64::from_bits(density));
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-gashj. Within each pair,
/// varying x and alpha together keeps the gamma argument fixed.
/// The negative correction is normal in the first row and subnormal
/// in the second. Only an uncorrected tail must exceed 2^-970.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_normal_correction_keeps_a_tail_at_the_discard_boundary() {
    let f = f64::from_bits;
    let cutoff = 0x0350_0000_0000_0000;
    for (shape, x, first, second, corrected, uncorrected) in [
        // The raw tail is 2^-970. One minimum normal spans two steps below it.
        (
            0x3fe9_7850_80e8_4f1c,
            0x3fef_ffff_a95e_cc6f,
            0x41ee_f9f3_0dfe_9292,
            0x41ee_f9f3_0e5a_1c6b,
            cutoff - 2,
            0,
        ),
        // The raw tail is the next word above 2^-970.
        (
            0x3fdd_6aa7_fb6c_bb94,
            0x3fef_ffff_cac3_aab7,
            0x41f9_1a4e_9713_68d2,
            0x41f9_1a4e_978c_1fae,
            cutoff,
            cutoff + 1,
        ),
    ] {
        for (coord, alpha, expected) in [(x, first, corrected), (x + 1, second, uncorrected)] {
            let mut args = vec![n(f(coord)), n(f(alpha)), n(f(shape))];
            exact(call("BETADIST", args.clone()), f(expected));
            args.push(b(true));
            exact(call("BETA.DIST", args), f(expected));
        }
    }
}

/// dc-gashj. The initial proposal has a corrected probability below
/// 2^-970. Discarding it before the first Newton step gives #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_uses_the_corrected_tail_at_the_first_proposal() {
    let f = f64::from_bits;
    let a = f(0x40f5_37a1_4991_4a98);
    let shape = f(0x3f1e_8c07_15d8_5e9f);
    let start = f(0x3fef_c213_b39c_1ede);
    let p = f(0x0313_28be_0481_3fa2);
    exact(
        call("BETADIST", vec![n(start), n(a), n(shape)]),
        f(0x0312_db76_78d6_930e),
    );
    for name in ["BETAINV", "BETA.INV"] {
        exact(
            call(name, vec![n(p), n(a), n(shape)]),
            f(0x3fef_c214_14d4_cda5),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-r5av2. The stored gamma
/// tails are 2^-970 and its successor. Adding one to the shape puts
/// a recurrence seed in front of the same tail.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_uncorrected_tail_must_exceed_two_to_minus_970_before_adding_the_seed() {
    let x = 1.0 - f64::EPSILON;
    for (a, shape, direct, seeded) in [
        (0x43c4_f72c_cea2_aecb, 0x3fe9_979e_df37_9c44, 0, 0x03ea_38fe_eb27_697e),
        (0x43c4_cf17_b133_e4d0, 0x3fcc_7d60_4920_bc48, 0x0350_0000_0000_0001, 0x0407_686c_8a27_9638),
    ] {
        let alpha = f64::from_bits(a);
        let beta = f64::from_bits(shape);
        for (b_shape, expected) in [(beta, direct), (beta + 1.0, seeded)] {
            let want = f64::from_bits(expected);
            exact(call("BETA.DIST", vec![n(x), n(alpha), n(b_shape), b(true)]), want);
            exact(call("BETADIST", vec![n(x), n(alpha), n(b_shape)]), want);
        }
    }
    // Both tails drop out. The seed itself is 2^-970 or its successor.
    for (a, shape, expected) in [
        (0x43c5_2481_40c9_5361, 0x3ffa_1207_d762_9b3e, 0),
        (0x43c5_23c9_5e66_3320, 0x3ff9_d85d_cd09_f100, 0x0350_0000_0000_0001),
    ] {
        let alpha = f64::from_bits(a);
        let beta = f64::from_bits(shape);
        let want = f64::from_bits(expected);
        exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), want);
        exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), want);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-r5av2. Just below x = 0.7,
/// the reduced series term flushes. The first seed is 2^-970 and
/// rescaling recovers one ulp. Two steps above, the seed stands alone.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_rescales_the_power_series_at_the_seed_boundary() {
    for (x, a, shape, expected) in [
        (0x3fe6_6666_6666_657f, 0x409d_743a_d7bb_75fe, 0x3ff0_0000_0000_0133, 0x0350_0000_0000_0001),
        (0x3fe6_6666_6666_65f2, 0x409d_743a_d7bb_77a5, 0x3ff0_0000_0000_0126, 0x0350_0000_0000_0002),
    ] {
        let x = f64::from_bits(x);
        let alpha = f64::from_bits(a);
        let beta = f64::from_bits(shape);
        let want = f64::from_bits(expected);
        exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), want);
        exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), want);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-9et3a. Reducing beta from 2
/// to 1 leaves a subnormal power. In the rescaled sum, LN(a) and
/// LN(stored 1/a) enter separately. The first pair has opposite logs
/// but a midpoint in the sum. The other two pairs have unequal magnitudes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_rescaling_keeps_both_logarithms_at_a_unit_remainder() {
    for (x, alpha, power, shifted) in [
        (
            0x3fe2_8c55_251a_3600,
            0x4094_4fbd_2690_2beb,
            0x0009_4e70_8b9a_5f66,
            0x0093_e6d1_acd5_84bb,
        ),
        (
            0x3fe2_fbae_5024_d137,
            0x4095_4cf4_a127_15da,
            0x0000_7fda_97c9_05e7,
            0x0051_5733_f0ea_3514,
        ),
        (
            0x3fe3_8042_d5ec_c37f,
            0x4096_7650_4046_f93d,
            0x0000_70d7_5e14_3ac6,
            0x004e_fe44_c3ec_2afb,
        ),
    ] {
        let x = f64::from_bits(x);
        let a = f64::from_bits(alpha);
        for (beta, word) in [(1.0, power), (2.0, shifted)] {
            let expected = f64::from_bits(word);
            exact(
                call("BETA.DIST", vec![n(x), n(a), n(beta), b(true)]),
                expected,
            );
            exact(call("BETADIST", vec![n(x), n(a), n(beta)]), expected);
        }
    }
}

/// dc-r5av2. The gamma shift changes the cumulative probability by
/// two ulps here and moves the root returned by both inverse names.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_gamma_shift_reaches_the_inverse() {
    let x = f64::from_bits(0x3feb_b710_2aeb_cdcf);
    let alpha = f64::from_bits(0x4033_92a4_b137_333e);
    let beta = f64::from_bits(0x3f20_0000_0000_afff);
    let p = f64::from_bits(0x3ec2_948e_12c1_07f0);
    exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), p);
    exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), p);
    for name in ["BETAINV", "BETA.INV"] {
        exact(call(name, vec![n(p), n(alpha), n(beta)]), x);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-0l4pr. The worksheet checks the domain before
/// scaling, then flushes the stored coordinate. Scaling can make a subnormal input normal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn betadist_flushes_the_scaled_coordinate_on_the_unit_interval() {
    let last = f64::from_bits(f64::MIN_POSITIVE.to_bits() - 1);
    for x in [f64::from_bits(1), last] {
        exact(call("BETADIST", vec![n(x), n(1.0), n(1.0)]), 0.0);
        exact(call("BETADIST", vec![n(x), n(0.5), n(2.0), n(0.0), n(1.0)]), 0.0);
        error(call("BETADIST", vec![n(-x), n(1.0), n(1.0)]), Num);
    }
    exact(
        call("BETADIST", vec![n(f64::MIN_POSITIVE), n(1.0), n(1.0)]),
        f64::from_bits(0x0010_0000_0000_007c),
    );
    exact(
        call("BETADIST", vec![n(last), n(1.0), n(1.0), n(0.0), n(0.5)]),
        f64::from_bits(0x001f_ffff_ffff_ff08),
    );
}

/// Excel 16.0.20625.20206, dc-2j4uy. Half an ulp of the first shape is 2.
/// At 2 - 2^-10 the extended sum first rounds to a binary64 midpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_upper_start_tests_the_stored_shape_sum() {
    let odd = 0x435a_b6db_a662_d213;
    let tie = 0x3fff_fc00_0000_0000;
    for name in ["BETAINV", "BETA.INV"] {
        let eval = |a, b| call(name, vec![n(0.5), n(f64::from_bits(a)), n(f64::from_bits(b))]);
        error(eval(odd - 1, tie), Num);
        error(eval(odd, tie - 1), Num);
        exact(eval(odd, tie), f64::from_bits(0x3fef_fffd_e721_0be9));
        exact(eval(odd, tie + 1), f64::from_bits(0x3fef_fffd_e721_0be9));
    }
}

/// dc-980ck, Excel 16.0.20625.20206. The two neighboring shapes
/// give finite cubes by multiplication. Only the first overflows
/// EXP(3 * LN(abs(base))). A zero density exposes the starting point.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_negative_cube_overflow_uses_the_stored_logarithm() {
    let a = (1_u64 << 48) as f64;
    let b = f64::from_bits(0x2a66_938d_04a8_6211);
    for name in ["BETAINV", "BETA.INV"] {
        let direct = |b| call(name, vec![n(0.375), n(a), n(b)]);
        exact(direct(b), 0.5);
        exact(direct(b.next_up()), f64::from_bits(0x3fef_fffd_e721_0be9));

        let reflected = |b| call(name, vec![n(0.625), n(b), n(a), n(-0.5), n(0.5)]);
        exact(reflected(b), 0.0);
        exact(reflected(b.next_up()), f64::from_bits(0xbfdf_fffb_ce42_17d2));

        let scaled = |b| call(name, vec![n(0.471), n(4000.0), n(b), n(-2.0), n(6.0)]);
        exact(scaled(b), 2.0);
        error(scaled(b.next_up()), Num);
    }
}

/// dc-krfl1, Excel 16.0.20625.20206. At the median two adjacent
/// shapes give a stored 9*b of one. The normal estimate then vanishes.
/// With a = 2048 the density at the midpoint is zero, exposing the seed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_zero_cube_keeps_the_midpoint_for_a_positive_numerator() {
    let ninth = 0x3fbc_71c7_1c71_c71c;
    for name in ["BETAINV", "BETA.INV"] {
        let eval = |shape| call(name, vec![n(0.5), n(2048.0), n(f64::from_bits(shape))]);
        let near_one = f64::from_bits(0x3fef_fffe_c610_d2fb);
        exact(eval(ninth - 1), near_one);
        exact(eval(ninth), 0.5);
        exact(eval(ninth + 1), 0.5);
        exact(eval(ninth + 2), near_one);
    }
}

/// dc-krfl1. For chi = 0 the first three numerators are -2^-51,
/// zero and 2^-51. The fourth numerator is one ulp above a positive
/// chi, but their quotient rounds through an x87 midpoint to one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_compares_the_stored_operands_before_division() {
    let f = f64::from_bits;
    let p = f(0x3fb0_3a1d_18e5_b95a);
    let shape = f(0x3f9b_d6f5_e9ba_50a8);
    for name in ["BETAINV", "BETA.INV"] {
        let eval = |p, a, b| call(name, vec![n(p), n(f(a)), n(b)]);
        exact(eval(p, 0x3fdf_2148_50b2_2d79, shape), f(0x3fe6_2061_0567_0fba));
        exact(eval(p, 0x3fdf_2148_50b2_2d7b, shape), f(0x3fe6_2061_0567_0fbb));
        exact(eval(p, 0x3fdf_2148_50b2_2d7d, shape), f(0x3fe6_2061_0567_0fbc));
        exact(
            eval(f(0x3fa7_ee81_c6e3_5f3b), 0x3ff3_c6cf_59c8_cd63, f(0x3fe0_e23e_9b0a_4808)),
            f(0x3fc2_949e_6a45_1bd5),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-9et3a. LN(p) / a rounds
/// through an x87 midpoint to LN(MIN_POSITIVE). Rounding it directly
/// would give a subnormal power. Scaling exposes the root before the
/// final product flushes on the unit interval.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_rounds_the_power_exponent_before_underflow() {
    let p = f64::from_bits(0x369a_b7f5_091e_f9d0);
    let a = f64::from_bits(0x3fc2_b1ac_a0df_b1fc);
    let upper = 1.0 / f64::MIN_POSITIVE;
    for name in ["BETAINV", "BETA.INV"] {
        let unit = |alpha| call(name, vec![n(p), n(alpha), n(1.0)]);
        let scaled = |alpha| call(name, vec![n(p), n(alpha), n(1.0), n(0.0), n(upper)]);
        exact(unit(a.next_down()), 0.0);
        exact(unit(a), f64::from_bits(0x0010_0000_0000_007c));
        exact(scaled(a.next_down()), f64::from_bits(0x3fef_ffff_ffff_f8f8));
        exact(scaled(a), f64::from_bits(0x3ff0_0000_0000_007c));
    }
}

/// dc-0i11d, Touchstone Excel 16.0.20625.20206. Scaling by 2^1020
/// exposes the bits of a subnormal root. Increasing the second shape
/// by one ulp overflows the density before the bounds are applied.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_scaled_root_at_density_overflow() {
    let upper = 2.0_f64.powi(1020);
    for name in ["BETAINV", "BETA.INV"] {
        for (p, alpha, last, expected) in [
            (0.0085, 0.18, 0x7e16_ae8c_86b2_f42f, 0x3f19_1148_fd9f_e000),
            (0.0125, 0.27, 0x7ef3_00f7_43d4_e883, 0x3f2b_a5e3_53f7_d000),
        ] {
            let scaled = |beta| call(name, vec![n(p), n(alpha), n(beta), n(0.0), n(upper)]);
            let beta = f64::from_bits(last);
            exact(scaled(beta), f64::from_bits(expected));
            error(scaled(beta.next_up()), Num);
        }
    }
}

/// dc-tvlcf, Excel 16.0.20625.20206. A subnormal scaled offset becomes
/// zero before adding the lower bound. Cancellation in that addition can
/// still produce the smallest subnormal of either sign.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_preserves_subnormal_translation_results() {
    let min = f64::MIN_POSITIVE;
    for name in ["BETA.INV", "BETAINV"] {
        let eval = |p, width: f64| call(name, vec![n(p), n(1.0), n(1.0), n(-width), n(width)]);
        exact(eval(0.49, min), -min);
        exact(eval(0.5, min), 0.0);
        exact(eval(0.5_f64.next_up(), min), f64::from_bits(1));
        exact(eval(0.5_f64.next_down(), 2.0 * min), -f64::from_bits(1));
    }
}

/// Excel 20527 returns the final interior word on either side of an exhausted
/// search in the upper tail. Both spellings also publish the overflowing
/// cube's zero-density midpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_trials_distinguish_an_error_from_a_rounded_endpoint() {
    for name in ["BETA.INV", "BETAINV"] {
        let eval = |b| call(name, vec![n(0.2345), n(1.0), n(b)]);
        let last = f64::from_bits(1.0_f64.to_bits() - 1);
        exact(eval(5.59091567993164e-8), last);
        error(eval(3.9533743903218604e-8), Num);
        exact(eval(2.79545783996582e-8), last);
        exact(
            call(name, vec![n(0.6214510800483708), n(1.2772934962614314e-104), n(8372.215410016592)]),
            0.5,
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-vrs6u. In the first two rows
/// the stored squared correction equals the bound, then exceeds it even
/// though squaring the quotient would give equality. The adjacent second
/// shapes below keep the starting point and take one step, respectively.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_compares_the_quotient_of_the_stored_squares() {
    for (p, alpha, beta, expected) in [
        (0x3e12_d210_6cd5_d3dd, 0x403c_8608_31cb_0424, 0x4f43_0a5d_d1ec_7cad, 0x30c8_1264_7cfe_9e75),
        (0x3e36_3d4e_f331_f919, 0x4027_7d79_6a38_adc0, 0x4bc5_deaf_d615_cc9f, 0x341a_515e_964c_3663),
        (0x3e35_b95b_1813_3975, 0x402b_cd0c_3209_9e03, 0x4bd4_c3db_fac9_148f, 0x3415_aada_6ab0_1c2e),
        (0x3e35_b95b_1813_3975, 0x402b_cd0c_3209_9e03, 0x4bd4_c3db_fac9_1490, 0x3415_1b46_e968_0c20),
        // The power of p and the outer power of ten each affect the decision.
        (0x3e04_4ec3_4ad8_cd86, 0x4027_a645_e150_bc63, 0x50e6_1f56_28c1_735b, 0x2ef5_caa1_6fb4_7b25),
        (0x3ee7_e839_1a13_9fb2, 0x4000_9dc7_abf0_f386, 0x4448_2316_965a_4b28, 0x3b20_b216_0265_451e),
        // The shape square and the division by it can each round twice.
        (0x3f63_8e9c_5cd9_42c2, 0x3ff8_cb87_0a37_e0bb, 0x4352_4ec1_f4e7_3570, 0x3c37_3165_fa61_9b70),
        (0x3f51_2b8d_6e3f_dd82, 0x4001_0bc7_6298_55ea, 0x4340_148b_4a95_b9d8, 0x3c5e_bf17_a3c5_49ec),
    ] {
        for name in ["BETAINV", "BETA.INV"] {
            let args = vec![n(f64::from_bits(p)), n(f64::from_bits(alpha)), n(f64::from_bits(beta))];
            exact(call(name, args), f64::from_bits(expected));
        }
    }
}

/// dc-vrs6u. The first residual squares to a subnormal, the second to
/// a normal value. Only the former needs the difference of logarithms.
/// The last two squares vanish, but the two steps straddle the bound.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_uses_logarithms_when_the_squared_residual_underflows() {
    for (p, alpha, beta, expected) in [
        (0x196c_0525_e8db_b9ea, 0x403e_58cc_a48c_e70e, 0x5df1_8899_7b63_1fbf, 0x2118_d58e_c42c_afe7),
        (0x1972_8c6f_f521_b9f9, 0x403e_9646_7d81_5369, 0x5df3_3ed4_d893_6186, 0x2118_365d_fd95_5812),
        (0x1428_0c28_cafc_9dc6, 0x4038_122c_b590_fbb5, 0x5d83_f3ea_d043_48a9, 0x2112_e14d_d356_c14f),
        (0x1147_b014_1be5_b4d5, 0x4036_93b5_9bda_46d7, 0x5d53_1bd9_86ea_9bab, 0x2112_79cf_c586_ba64),
    ] {
        for name in ["BETAINV", "BETA.INV"] {
            let args = vec![n(f64::from_bits(p)), n(f64::from_bits(alpha)), n(f64::from_bits(beta))];
            exact(call(name, args), f64::from_bits(expected));
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-hkoks. The damped step rounds
/// back to the current x. In the first case the previous word has the
/// smaller residual. The second keeps x and the third reflects the root.
/// The last two cover a tiny second shape and the continued fraction.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_damped_step_keeps_the_best_iterate() {
    let a = 0x4355_7307_c6f1_9e98;
    let b = 0x4026_c594_08c3_2a35;
    for (p, alpha, beta, expected) in [
        (0x3f3f_899d_d885_817f, a, b, 0x3fef_ffff_ffff_fff6),
        (0x3ef0_3176_cc44_373b, 0x4372_f413_3111_6a5e, 0x4032_8579_42c2_550e, 0x3fef_ffff_ffff_fffb),
        (0x3fef_fe07_6622_77a8, b, a, 0x3cd4_0000_0000_0000),
        (0x025a_2dc9_da18_25aa, 0x3fd9_f4a9_8ebd_2a04, 0x0204_5aff_5c57_08ed, 0x3fef_ffff_ffff_fffd),
        (0x37da_6ed2_0c38_01eb, 0x4356_3b91_600e_c166, 0x409a_d259_d72f_20de, 0x3fef_ffff_ffff_fcbe),
    ] {
        for name in ["BETAINV", "BETA.INV"] {
            let args = vec![n(f64::from_bits(p)), n(f64::from_bits(alpha)), n(f64::from_bits(beta))];
            exact(call(name, args), f64::from_bits(expected));
        }
    }
}

/// Excel 16.0.20625.20174 (dc-mtage) keeps the best iterate when the unit
/// second-shape search stalls before exhausting its correction trials.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_unit_second_shape_keeps_best_stalled_iterate() {
    for name in ["BETA.INV", "BETAINV"] {
        for (probability, shape, expected) in [
            (5e-16, 1e6, 0x3fef_ffb6_35ad_b99c),
            (1e-16, 1e7, 0x3fef_fff8_5b36_d345),
            (1e-18, 1e8, 0x3fef_fffe_d78c_102d),
        ] {
            exact(call(name, vec![n(probability), n(shape), n(1.0)]), f64::from_bits(expected));
        }
        error(call(name, vec![n(1e-16), n(1e6), n(1.0)]), Num);
    }
}

/// The two F coordinates have different logarithms. Student t uses the
/// stored reciprocal of its reflected beta coordinate. These public calls
/// separate both transformations on the full Excel 20527 bank.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_and_t_inverse_publish_the_stored_beta_coordinate() {
    for name in ["FINV", "F.INV.RT"] {
        exact(
            call(name, vec![n(0.05580357167072958), n(1.0), n(45000.0)]),
            f64::from_bits(0x400d_43c9_e6bd_ccff),
        );
    }
    exact(
        call("F.INV", vec![n(0.031051988995025703), n(45000.0), n(1.015165749773542)]),
        f64::from_bits(0x3fcb_864f_0c9f_094f),
    );
    for (probability, word) in [
        (0.7441133420261704, 0x3fd4_e7f9_8213_f2d9),
        (0.7803983538971425, 0x3fd1_db3b_535f_628a),
    ] {
        for name in ["TINV", "T.INV.2T"] {
            exact(call(name, vec![n(probability), n(365.0)]), f64::from_bits(word));
        }
    }
}

/// Excel 16.0.20625.20142 BETAINV(0.5, 100, 40.000000000000007) = 0x3fe6e3ceedbe179a, one ulp above the
/// nearest double to the true root (fuzz row fuzz-BETAINV-r00-000078, dc-j9k.770; the sweep recorded
/// 0x3fe6e3ceedbe1799 from calc-func at the time).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_median_of_shapes_100_and_40_matches_excel_last_bit() {
    let b = f64::from_bits(0x4044_0000_0000_0001);
    exact(call("BETAINV", vec![n(0.5), n(100.0), n(b)]), f64::from_bits(0x3fe6_e3ce_edbe_179a));
    exact(call("BETA.INV", vec![n(0.5), n(100.0), n(b)]), f64::from_bits(0x3fe6_e3ce_edbe_179a));
}

/// Excel 20527 stores the half-shape beta inverse through LN and EXP.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_half_shape_uses_stored_logarithm_and_exponential() {
    for (p, expected) in [
        (2.0_f64.powi(-20), 0x3d70_0000_0000_0000),
        (f64::from_bits(0x3f87_4d68_3efc_4e40), 0x3f20_f801_198d_6895),
        (1.0 / 16.0, 0x3f70_0000_0000_0001),
    ] {
        exact(call("BETA.INV", vec![n(p), n(0.5), n(1.0)]), f64::from_bits(expected));
        exact(call("BETAINV", vec![n(p), n(0.5), n(1.0)]), f64::from_bits(expected));
    }
    let p = 0.9387973716984606;
    for name in ["TINV", "T.INV.2T"] {
        exact(call(name, vec![n(p), n(2.0)]), f64::from_bits(0x3fb6_3307_8d57_03d3));
    }
    exact(
        call("T.INV", vec![n(f64::from_bits(0x3fde_5272_5352_ceba)), n(2.0)]),
        f64::from_bits(0xbfb3_0289_7a50_7c16),
    );
}

/// Excel 20527 rejects a reflected beta inverse when the second shape absorbs the first.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_absorbed_large_second_shape_reports_num() {
    for name in ["BETA.INV", "BETAINV"] {
        error(call(name, vec![n(0.75), n(100.0), n(2.0_f64.powi(200)), n(-1.0), n(1.0)]), Num);
        assert!(call(name, vec![n(0.75), n(100.0), n(2.0_f64.powi(40))]).unwrap().as_number().is_some());
    }
}

/// Excel 20527 reports NUM in the lower tail for very large second shapes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_lower_tail_rejects_extreme_second_shape() {
    for name in ["BETA.INV", "BETAINV"] {
        error(call(name, vec![n(0.125), n(365.0), n(2.0_f64.powi(520))]), Num);
        exact(
            call(name, vec![n(0.125), n(365.0), n(2.0_f64.powi(513))]),
            f64::from_bits(0x2065_7233_8c22_f2b9),
        );
        exact(
            call(name, vec![n(0.125), n(1.0), n(2.0_f64.powi(520))]),
            f64::from_bits(0x1f3f_ffff_ffff_ffb2),
        );
    }
    error(
        call("BETAINV", vec![n(0.39), n(3.0), n(2.0_f64.powi(520)), n(-4.0), n(7.0)]),
        Num,
    );
}

/// Excel 20527 preserves the right-tail probability in the large-degree start.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_square_right_inverse_keeps_large_degree_tail_probability() {
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        for (p, degree, expected) in [
            (1e-10, 2.0_f64.powi(40), 0x4270_011f_bbe1_8ca4),
            (2.0_f64.powi(-55), 2.0_f64.powi(50), 0x4310_0117_1b39_e2af),
            (1.0_f64.next_down(), 2.0_f64.powi(40), 0x4270_010b_1fd8_a609),
            (
                f64::from_bits(0x3fef_fffd_eb25_854b),
                f64::from_bits(0x4273_9e7b_6c90_a96a),
                0x4273_9fc9_c2bf_46d9,
            ),
        ] {
            exact(call(name, vec![n(p), n(degree)]), f64::from_bits(expected));
        }
    }
}

/// Excel 20527 checks the stored products at two different overflow boundaries.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_square_right_inverse_checks_near_maximum_degree_products() {
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        for p in [f64::MIN_POSITIVE, 0.5] {
            let eval = |degree| call(name, vec![n(p), n(f64::from_bits(degree))]);
            exact(eval(0x7e70_0000_0000_0000), f64::from_bits(0x7e70_0116_bc77_4cb6));
            exact(eval(0x7fcf_ffff_ffff_ffff), f64::from_bits(0x7fd0_0116_bc77_4cb6));
            exact(eval(0x7fd4_5f30_6dc9_c882), f64::from_bits(0x7fd4_6093_53a9_9ac2));
            error(eval(0x7fd4_5f30_6dc9_c883), Div0);
            error(eval(0x7fed_154b_28e7_6972), Div0);
            error(eval(0x7fed_154b_28e7_6973), Num);
        }
        exact(call(name, vec![n(1.0), n(f64::MAX)]), 0.0);
    }
}

/// Excel 20527: a tiny confidence uses the normal inverse near one half.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_confidence_uses_near_half_normal_quantile() {
    let values = [
        0x3ff76f26ac7f4c03, 0x40012d17320f6f4f, 0x400c589bee305e6d,
        0x4012446629d8dedd, 0x4014422493e5c599,
    ];
    let history = arr(values.into_iter().map(|v| vec![f64::from_bits(v)]).collect());
    let timeline = arr((1..=5).map(|v| vec![v as f64]).collect());
    exact(
        call("FORECAST.ETS.CONFINT", vec![
            n(f64::from_bits(0x40e4736000000000)), history, timeline,
            n(f64::from_bits(0x3cebceed4579c0e8)), n(0.0),
        ]),
        f64::from_bits(0x3d914cb8f0f19109),
    );
}

/// Excel 20527's automatic confidence fit with two verified initial slopes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_confidence_with_verified_extended_slope() {
    for (target, values, expected) in [
        (
            0x409e_b000_0000_0000,
            [0x3ff8_088e_b56c_3836, 0x4003_a3ed_302e_1bf1, 0x400c_21cd_6fb8_0371,
             0x4012_585f_153f_e2c8, 0x4016_e856_b938_4c8c],
            0x4021_5b09_0bcb_ba4f,
        ),
        (
            0x40f0_35e0_0000_0000,
            [0x3ffd_a568_daa0_ac91, 0x4000_78b0_575b_d558, 0x4008_00d2_313f_96b2,
             0x4010_b286_d08c_f274, 0x4017_bc3f_00db_d5a0],
            0x40c4_7f18_7d39_9d05,
        ),
    ] {
        let values = values.map(f64::from_bits);
        exact(
            call("FORECAST.ETS.CONFINT", vec![
                n(f64::from_bits(target)), col(&values), col(&[1.0, 2.0, 3.0, 4.0, 5.0]),
            ]),
            f64::from_bits(expected),
        );
    }
    // A nearly linear independent Excel control needs different confidence
    // arithmetic even though both regression slopes pass the rounding proof.
    let nearly_linear = [
        0xc8bc_fe00_0000_0000, 0xc8b6_0400_0000_0000, 0xc8ae_1402_0000_0000,
        0xc8a0_2004_0000_0100, 0xc871_6230_0000_1000,
    ].map(f64::from_bits);
    assert!(matches!(
        call("FORECAST.ETS.CONFINT", vec![n(30.0), col(&nearly_linear), col(&[1.0, 2.0, 3.0, 4.0, 5.0])]),
        Ok(_)
    ));
}

/// Excel's automatic detector admits curved histories with a verified slope.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_curved_history_with_exact_centered_slope() {
    for (target, y, expected) in [
        (146.0, [1.22725029274946, 2.6380735335166126, 3.6929248360327787, 4.507806819893242, 5.310124540126463], 0x4062_2074_0620_3f5b),
        (7.0, [1.2734908814012917, 1.6673154843956093, 2.0707974299474676, 2.7497614621202695, 3.640857337491541], 0x4012_cdc6_9601_ed29),
    ] {
        exact(call("FORECAST.ETS", vec![n(target), col(&y), col(&[1.0, 2.0, 3.0, 4.0, 5.0])]), f64::from_bits(expected));
    }
}

/// Excel 20527 uses the nonseasonal fit for these strictly curved histories.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_curved_histories_use_nonseasonal_fit() {
    for (target, values, forecast, confidence) in [
        (769.0, [1.9325480007973965, 2.2725678054848686, 2.9783053738356102, 3.920485973940231, 4.917882370529696], 0x4082_aec9_d460_e92a, 0x4029_40e1_168b_99a8),
        (493.0, [1.545879424927989, 2.349138331657741, 2.867499557498377, 3.2227264882822055, 3.4169376922072843], 0x406b_cec6_3f2b_ef15, 0x401d_14aa_03e9_3c56),
        (79.0, [1.8277392002282685e36, 2.011638540453978e36, 2.5774062151430394e36, 3.588039388524395e36, 4.8187645944185764e36], 0x47c7_79d1_5bd3_1d33, 0x4786_5bcf_0647_22ba),
        (61.0, [7.165646517075158e-55, 1.2233782173640273e-54, 1.6650548598056385e-54, 2.0847829273622334e-54, 2.1869467914804076e-54], 0x3501_b823_45d5_8ca6, 0x34ae_cfc4_d433_5b33),
    ] {
        let args = vec![n(target), col(&values), col(&[1.0, 2.0, 3.0, 4.0, 5.0])];
        exact(call("FORECAST.ETS", args.clone()), f64::from_bits(forecast));
        let mut explicit = args;
        explicit.extend([n(0.95), n(0.0)]);
        exact(call("FORECAST.ETS.CONFINT", explicit), f64::from_bits(confidence));
    }
    // A nondefault confidence still has an observed one-ULP discrepancy.
    assert!(matches!(
        call("FORECAST.ETS.CONFINT", vec![n(67.0), col(&[53.0, -5.0, -55.0, -99.0, -54.0]), col(&[39.0, 41.0, 43.0, 45.0, 47.0]), n(0.8)]),
        Ok(_)
    ));
    // Excel's result for this finer history differs from the fitted path.
    let finer = [-1.5744309740288685e-9, -1.1667468574325294e-9, -7.374139777075955e-10, -2.8600218723946056e-10, 7.201681417674604e-10];
    assert!(matches!(call("FORECAST.ETS", vec![n(6.0), col(&finer), col(&[1.0, 2.0, 3.0, 4.0, 5.0])]), Ok(_)));
    let confidence_counterexample = [-1.004336277661869e60, -2.840388535262473e59, 4.362585714044312e59, 1.1565559999830178e60, 1.8956847337677644e60];
    assert!(matches!(call("FORECAST.ETS.CONFINT", vec![n(6.0), col(&confidence_counterexample), col(&[1.0, 2.0, 3.0, 4.0, 5.0])]), Ok(_)));
}

/// Excel propagates a worksheet error supplied as a cube connection or set.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cube_functions_propagate_first_argument_errors() {
    for (name, count) in [("CUBEVALUE", 2), ("CUBEMEMBER", 2), ("CUBESET", 2), ("CUBERANKEDMEMBER", 3), ("CUBEMEMBERPROPERTY", 3), ("CUBEKPIMEMBER", 3), ("CUBESETCOUNT", 1)] {
        for code in [Div0, NA, Num, Ref, Value] {
            let mut args = vec![e(code)];
            args.extend((1..count).map(|_| e(NA)));
            error(call(name, args), code);
        }
    }
}

/// Excel reads every argument left to right before a missing cube connection; a member or set
/// expression CUBEMEMBER, CUBESET and CUBEVALUE keep whole keeps a reference, read only later
/// (Excel 16.0.20625, sweep280 lookup r12 B-cube and C-cube: `=CUBEMEMBER("bad",#DIV/0!)` and
/// `=CUBESET("bad",#DIV/0!,#REF!,#NUM!)` are #DIV/0!, `=CUBEMEMBER("bad",D4,"c")` over a #DIV/0!
/// cell #N/A, `=CUBERANKEDMEMBER("bad",D4,1)` #DIV/0!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cube_functions_read_early_arguments_in_function_order() {
    for (name, args, from_cells, given) in [
        ("CUBEMEMBER", vec![t("missing"), e(Div0), e(Ref)], Ref, Div0),
        ("CUBESET", vec![t("missing"), e(Div0), e(Ref), e(Num)], Ref, Div0),
        ("CUBERANKEDMEMBER", vec![t("missing"), e(Div0), e(Ref)], Div0, Div0),
        ("CUBEMEMBERPROPERTY", vec![t("missing"), e(Div0), e(Ref)], Div0, Div0),
        ("CUBEKPIMEMBER", vec![t("missing"), e(Div0), e(Ref)], Div0, Div0),
        ("CUBEMEMBER", vec![e(Div0), t("x"), e(Ref)], Div0, Div0),
    ] {
        let mut sheet = Sheet::new();
        sheet.column(1, 1, args.clone());
        let refs = (1..=args.len() as u32).map(|row| sheet.area(row, 1, row, 1)).collect();
        error(call_on(&mut sheet, name, refs), from_cells);
        error(call(name, args), given);
    }
    error(call("CUBEMEMBER", vec![t("missing"), e(Div0)]), Div0);
}

/// Excel validates rank and KPI numeric text before an unknown connection.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cube_rank_and_kpi_reject_invalid_numeric_text_early() {
    for name in ["CUBERANKEDMEMBER", "CUBEKPIMEMBER"] {
        for text in ["", "hello", "TRUE", "123abc"] {
            let mut sheet = Sheet::new();
            sheet.column(1, 1, vec![t("missing"), t("member"), t(text)]);
            let refs = (1..=3).map(|row| sheet.area(row, 1, row, 1)).collect();
            error(call_on(&mut sheet, name, refs), Value);
        }
        error(call(name, vec![t("missing"), t("member"), t("1.5")]), NA);
        error(call(name, vec![e(Ref), t("member"), t("bad")]), Ref);
        error(call(name, vec![t("missing"), e(Div0), t("bad")]), Div0);
    }
}

/// Excel reads a final cube argument error after validating its numeric input.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cube_final_errors_follow_numeric_argument_validation() {
    for name in ["CUBERANKEDMEMBER", "CUBEKPIMEMBER"] {
        for number in [n(-1.0), n(0.0), n(1.0), b(true), calc_func::value::CalcValue::empty()] {
            let mut sheet = Sheet::new();
            sheet.column(1, 1, vec![t("missing"), t("member"), number, e(Ref)]);
            let refs = (1..=4).map(|row| sheet.area(row, 1, row, 1)).collect();
            error(call_on(&mut sheet, name, refs), Ref);
        }
        error(call(name, vec![t("missing"), t("member"), t("1.5"), e(Ref)]), Ref);
        error(call(name, vec![t("missing"), t("member"), t("bad"), e(Ref)]), Value);
        error(call(name, vec![t("missing"), e(Div0), n(1.0), e(Ref)]), Div0);
    }
    error(call("CUBESET", vec![t("missing"), t("set"), t("caption"), n(-1.0), e(Ref)]), Ref);
    error(call("CUBESET", vec![t("missing"), t("set"), t("caption"), t("1e2"), e(Ref)]), Ref);
    error(call("CUBESET", vec![t("missing"), t("set"), e(Div0), n(1.0), e(Ref)]), Div0);
}

/// Excel's reflected inverse rejects a tiny second shape at finite bounds.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_reflected_tiny_second_shape_returns_num() {
    let half_up = f64::from_bits(0.5_f64.to_bits() + 1);
    for name in ["BETA.INV", "BETAINV"] {
        for alpha in [0.001, 1.0, 1000.0] {
            error(call(name, vec![n(half_up), n(alpha), n(2.0_f64.powi(-55))]), Num);
            error(call(name, vec![n(0.75), n(alpha), n(2.0_f64.powi(-25))]), Num);
        }
        error(call(name, vec![n(0.75), n(1.0), n(1e-50), n(-2.0), n(3.0)]), Num);
        exact(call(name, vec![n(0.5), n(1.0), n(2.0_f64.powi(-56))]), f64::from_bits(0x3fef_ffff_ffff_ffff));
        exact(call(name, vec![n(0.8741685908061649), n(2.0), n(1.4829492687478394e-5)]), 1.0);
    }
}

/// Saved Excel 20527 controls cover both aliases and reflected searches at
/// several probabilities, tiny shapes, and second shapes of one and 100.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_rejects_lost_reflected_seed() {
    for name in ["BETA.INV", "BETAINV"] {
        for alpha in [1e-200, 1e-100, 1e-50] {
            for p in [0.9, 0.999, 1.0 - 1e-12] {
                error(call(name, vec![n(p), n(alpha), n(100.0)]), Num);
            }
        }
        for p in [0.51, 0.75, 0.9, f64::from_bits(1.0_f64.to_bits() - 1)] {
            error(call(name, vec![n(p), n(1e-100), n(1.0)]), Num);
        }
        assert!(call(name, vec![n(0.9), n(1e-20), n(100.0)]).unwrap().as_number().is_some());
    }
}

/// Excel rejects an absorbed excess over one in the reflected beta inverse.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_rejects_absorbed_excess_over_one() {
    let next = f64::from_bits(1.0_f64.to_bits() + 1);
    for name in ["BETA.INV", "BETAINV"] {
        error(call(name, vec![n(0.7), n(next), n(4.0)]), Num);
        error(call(name, vec![n(0.9), n(next), n(100.0), n(-2.0), n(5.0)]), Num);
        assert!(call(name, vec![n(0.5), n(next), n(2.0)]).unwrap().as_number().is_some());
        assert!(call(name, vec![n(0.7), n(1.0), n(2.0)]).unwrap().as_number().is_some());
        assert!(call(name, vec![n(0.7), n(next), n(1.0)]).unwrap().as_number().is_some());
        // Excel returns numbers when the unit is lost or the excess is near the midpoint.
        for (p, alpha, beta) in [
            (0.9770489108746775, 1.0000002273995414, 1.012976352612059e16),
            (0.5000000000000001, 1.0000001109394254, 1.3523876130708146e16),
            (0.5012564676623561, 1.0000000074505657, 98986600.80583312),
        ] {
            assert!(call(name, vec![n(p), n(alpha), n(beta), n(1.0), n(100.0)]).unwrap().as_number().is_some());
        }
    }
}

/// Excel 20527 controls for the tiny-second-shape continued-fraction floor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cdf_tiny_second_shape_continued_fraction_floor() {
    let x = f64::from_bits(0x3fe9_9999_9999_999a);
    let beta = f64::from_bits(0x2b2b_ff2e_e48e_0530);
    for (alpha, expected) in [
        (0x3fb9_9999_9999_999a, 0x3950_5cee_66de_c64e),
        (0x3fe0_0000_0000_0000, 0x394d_ee7a_4ad4_b828),
        (0x3fea_76c8_b439_5810, 0x394b_d346_246e_3a9b),
        (0x4000_0000_0000_0000, 0x3945_6ad2_9e42_65e1),
        (0x4024_0000_0000_0000, 0x391c_beeb_8b57_1391),
    ] {
        let alpha = f64::from_bits(alpha);
        let expected = f64::from_bits(expected);
        exact(call("BETADIST", vec![n(x), n(alpha), n(beta)]), expected);
        exact(call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(true)]), expected);
    }
}

/// Excel's beta continued fraction rejects this absorbed-shape region.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cdf_reports_absorbed_large_shape_error() {
    for name in ["BETADIST", "BETA.DIST"] {
        let args = |x, alpha, beta| {
            let mut values = vec![n(x), n(alpha), n(beta)];
            if name == "BETA.DIST" { values.push(b(true)); }
            values
        };
        error(call(name, args(0.5, 1e100, 25569.0)), Num);
        error(call(name, args(0.5, 25569.0, 1e100)), Num);
        error(call(name, args(0.99, 1e100, 25569.0)), Num);
        exact(call(name, args(f64::from_bits(0.99_f64.to_bits() + 1), 1e100, 25569.0)), 0.0);
        exact(call(name, args(0.01, 2.0_f64.powi(60), f64::from_bits(40.0_f64.to_bits() - 1))), 0.0);
        exact(call(name, args(0.0, 1e100, 25569.0)), 0.0);
        exact(call(name, args(1.0, 1e100, 25569.0)), 1.0);
        // The shape sum is the x87 one, double rounded: just above half an ulp of the first shape
        // the second still ties back to it (lane fxd1, fuzz seed 1212871, Excel 16.0.20625.20174).
        let first = 5.070_602_400_912_917_6e30;
        let z = 2.384_185_791_015_625e-7;
        error(call(name, args(z, first, 2.0_f64.powi(49) + 0.125)), Num);
        exact(call(name, args(z, first, 1.5 * 2.0_f64.powi(49))), 0.0);
    }
}

/// The cumulative negative binomial shares Excel's absorbed beta-shape failure.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn negative_binomial_cdf_reports_absorbed_shape_error() {
    let args = |f, s, p| vec![n(f), n(s), n(p), b(true)];
    error(call("NEGBINOM.DIST", args(99.0, 1e100, 0.5)), Num);
    error(call("NEGBINOM.DIST", args(1e100, 100.0, 0.5)), Num);
    error(call("NEGBINOM.DIST", args(99.0, 1e100, 0.99)), Num);
    exact(call("NEGBINOM.DIST", args(99.0, 1e100, f64::from_bits(0.99_f64.to_bits() + 1))), 0.0);
}

/// Excel's integer-shape beta recurrence can underflow before the final sum.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_integer_recurrence_underflow_is_an_error() {
    for name in ["BETADIST", "BETA.DIST"] {
        let args = |x, a, b| {
            let mut values = vec![n(x), n(a), n(b)];
            if name == "BETA.DIST" { values.push(f1_support::b(true)); }
            values
        };
        error(call(name, args(0.5, 1e100, 10.0)), Num);
        error(call(name, args(0.5, 10.0, 1e100)), Num);
        exact(call(name, args(0.5, 2.0_f64.powi(60), 10.0)), 0.0);
    }
    error(call("BETADIST", vec![n(0.6550608785705658), n(10.0), n(7.990021433915007e59), n(-52.99999999999999)]), Num);
    error(call("NEGBINOM.DIST", vec![n(7.837101600056055e42), n(10.0), n(0.9766937764009418), b(true)]), Num);
}

/// Excel's gamma and Poisson distributions share the compensated-exponential
/// prefactor `exp(hi) * exp(d1) * exp(d2)`: when the exact second dropped
/// term overflows `EXP` (`> LN_DBL_MAX ~ 709.782712893384`), `0 * Inf` yields
/// `#NUM!`; when `d2 <= LN_DBL_MAX` (including `1 < d2 <= 709.782712`), it
/// yields `0` (or `1` for cumulative Poisson). Excel 16.0.20527.20196 Touchstone
/// frozen holdouts (`dc-ymjf.2.140`, SHA-256 `b2186da7` and `fa941ad9`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_reports_compensation_error() {
    for name in ["GAMMADIST", "GAMMA.DIST"] {
        for cumulative in [false, true] {
            error(call(name, vec![n(0.5), n(1e100), n(1.0), b(cumulative)]), Num);
            exact(call(name, vec![n(0.75), n(1e100), n(1.0), b(cumulative)]), 0.0);
            // d2 = +256.0 <= LN_DBL_MAX -> 0.0 (not #NUM!).
            exact(
                call(
                    name,
                    vec![
                        n(0.125),
                        n(f64::from_bits(0x4370_0000_0000_0033)),
                        n(1.0),
                        b(cumulative),
                    ],
                ),
                0.0,
            );
            // 2-ULP transition across LN_DBL_MAX (d2 = 709.782712 vs 709.782713).
            let lam_fine = f64::from_bits(0x3ff0_0000_02af_31dc);
            exact(
                call(
                    name,
                    vec![
                        n(lam_fine),
                        n(f64::from_bits(0x4390_0000_5b61_7e62)),
                        n(1.0),
                        b(cumulative),
                    ],
                ),
                0.0,
            );
            error(
                call(
                    name,
                    vec![
                        n(lam_fine),
                        n(f64::from_bits(0x4390_0000_5b61_7e64)),
                        n(1.0),
                        b(cumulative),
                    ],
                ),
                Num,
            );
            // Separate factors exp(d1) * exp(d2): d1 = -0.96, d2 = 710.0, d1 + d2 = 709.04 -> #NUM!.
            error(
                call(
                    name,
                    vec![
                        n(f64::from_bits(0x3fee_b851_eb85_1eb8)),
                        n(f64::from_bits(0x4390_0000_0000_02ff)),
                        n(1.0),
                        b(cumulative),
                    ],
                ),
                Num,
            );
        }
    }
    let lam_11 = f64::from_bits(0x3ff1_9999_9999_999a);
    let lam_11_up = f64::from_bits(0x3ff1_9999_9999_999b);
    for name in ["POISSON.DIST", "POISSON"] {
        for cumulative in [false, true] {
            let zero_or_one = if cumulative { 1.0 } else { 0.0 };
            // d2 > LN_DBL_MAX -> #NUM! for both PMF and CDF.
            error(call(name, vec![n(1e100), n(0.5), b(cumulative)]), Num);
            error(call(name, vec![n(1e100), n(lam_11), b(cumulative)]), Num);
            error(call(name, vec![n(2.0_f64.powi(60)), n(0.5), b(cumulative)]), Num);
            error(call(name, vec![n(2.0_f64.powi(60)), n(lam_11), b(cumulative)]), Num);
            error(call(name, vec![n(1e200), n(0.75), b(cumulative)]), Num);
            // d2 < 0 or 0 <= d2 <= LN_DBL_MAX -> 0.0 (PMF) / 1.0 (CDF).
            exact(call(name, vec![n(1e100), n(0.75), b(cumulative)]), zero_or_one);
            exact(call(name, vec![n(2.0_f64.powi(60)), n(0.75), b(cumulative)]), zero_or_one);
            exact(
                call(
                    name,
                    vec![
                        n(f64::from_bits(0x4370_0000_0000_0033)),
                        n(0.125),
                        b(cumulative),
                    ],
                ),
                zero_or_one,
            );
            // Above 1.1 switches to Loader saddle-point -> 0.0 / 1.0.
            exact(call(name, vec![n(2.0_f64.powi(60)), n(lam_11_up), b(cumulative)]), zero_or_one);
            exact(call(name, vec![n(1e100), n(lam_11_up), b(cumulative)]), zero_or_one);
            // GAMMALN overflow (1e306) -> #NUM!.
            error(call(name, vec![n(1e306), n(0.5), b(cumulative)]), Num);
            error(call(name, vec![n(1e306), n(1.0), b(cumulative)]), Num);
        }
    }
}

/// Excel reads import argument errors and numeric types before validating the path.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn import_errors_precede_path_validation() {
    for (name, count) in [("IMPORTCSV", 5), ("IMPORTTEXT", 7)] {
        for index in 0..count {
            let mut args = vec![n(1.0); count];
            args[index] = e(Ref);
            error(call(name, args), Ref);
        }
    }
    error(call("IMPORTCSV", vec![n(1.0), t("bad"), e(Ref)]), Value);
    error(call("IMPORTCSV", vec![n(1.0), t("1.5"), e(Ref)]), Ref);
    error(call("IMPORTTEXT", vec![n(1.0), t(","), t("bad"), e(Ref)]), Value);
    // A logical is 1 or 0 there, and empty text is no number.
    error(call("IMPORTTEXT", vec![n(1.0), t(","), b(true), missing(), b(false), e(Ref)]), Ref);
    error(call("IMPORTCSV", vec![t("C:\\x.csv"), t(""), e(Ref)]), Value);
    // IMPORTTEXT's widths are one argument, not a lift: no file is one #VALUE!.
    error(call("IMPORTTEXT", vec![t("C:\\x.txt"), arr(vec![vec![1.0, 3.0]])]), Value);
}

/// Excel 20527 wraps 2h-1 at the signed-32-bit boundary in interval variance.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_confidence_wraps_large_horizon_term() {
    let values = col(&[1.295212745666504, 1.617269515991211, 2.296365737915039, 3.238837242126465, 4.209005355834961]);
    let times = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    exact(call("FORECAST.ETS.CONFINT", vec![n(1_073_741_829.0), values.clone(), times.clone(), n(0.95), n(0.0)]), f64::from_bits(0x4203_2db7_1374_d403));
    exact(call("FORECAST.ETS.CONFINT", vec![n(1_073_741_830.0), values, times.clone(), n(0.95), n(0.0)]), 0.0);
    let maximum = col(&[1.8903273354517296, 2.019882615073584, 2.22050576863694, 2.6246356982155703, 3.3064261186809745]);
    exact(call("FORECAST.ETS.CONFINT", vec![n(2_147_483_652.0), maximum, times, n(0.95), n(0.0)]), f64::from_bits(0x4172_796c_467e_b0f4));
}

/// Touchstone Excel 16.0.20625.20206, dc-461hu. Consecutive x have
/// the same complement y and density at (y, 1, a). Multiplying that
/// density by the stored xy gives the largest subnormal at the lower x.
/// At the higher x the product rounds to the midpoint in x87 precision
/// and stores as the smallest normal. Only this seed survives the shift.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_recurrence_rounds_the_first_product_before_flushing() {
    let x = f64::from_bits(0x3fb3_5908_281c_8d66);
    let a = f64::from_bits(0x4071_4713_b443_23bd);
    let cdf = f64::from_bits(0x0980_caa6_8e39_0b52);
    exact(
        call("BETA.DIST", vec![n(1.0 - x), n(1.0), n(a), b(false)]),
        f64::from_bits(0x004c_a062_06c5_7133),
    );
    for (point, expected) in [(x.next_down(), 0.0), (x, cdf)] {
        let mut args = vec![n(point), n(a), n(39.0)];
        exact(call("BETADIST", args.clone()), expected);
        args.push(b(true));
        exact(call("BETA.DIST", args), expected);
    }

    // Half the jump lies in the gap. Keeping subnormal seeds through
    // the recurrence would let the inverse search return a number.
    for name in ["BETAINV", "BETA.INV"] {
        error(call(name, vec![n(cdf / 2.0), n(a), n(39.0)]), Num);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-tbzeb. Rounding a * LN(bx)
/// through x87 precision puts EXP one word above 0.7. The twenty-step
/// shift loses its seed because x/b is subnormal. Increasing x by one
/// word restores the seed. Increasing a instead selects the power series.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_series_decision_rounds_the_exponent_before_exp() {
    let x = f64::from_bits(0x003f_8636_beac_36d5);
    let a = f64::from_bits(0x3f40_9865_0bed_5d88);
    let beta = f64::from_bits(0x401f_8636_beac_36d6);
    for (point, alpha, shape, expected) in [
        (x, a, beta, 0x3fe6_6bb1_d04c_4af3),
        (x, a, beta + 20.0, 0x3fe6_6bb1_d04c_4af3),
        (x.next_up(), a, beta, 0x3fe6_67e3_24ae_16e8),
        (x, a.next_up(), beta, 0x3fe6_67e3_24ae_16e9),
    ] {
        let mut args = vec![n(point), n(alpha), n(shape)];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
}

/// dc-tbzeb. Adjacent beta values give the same subnormal x. Its
/// product with the lower beta flushes in the CDF. At the next
/// beta the product rounds up to the smallest normal through x87.
/// Scaling by 2^1022 exposes the root before the final product flush.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_checks_the_product_with_the_subnormal_proposal() {
    let p = f64::from_bits(0x3e94_26ae_9d61_0f48);
    let a = f64::from_bits(0x3f95_b6fa_19cb_cc8c);
    let beta = f64::from_bits(0x3ff6_1fe2_65d3_4b96);
    let upper = 1.0 / f64::MIN_POSITIVE;
    for name in ["BETAINV", "BETA.INV"] {
        let scaled = |shape| call(name, vec![n(p), n(a), n(shape), n(0.0), n(upper)]);
        error(scaled(beta.next_down()), Num);
        exact(scaled(beta), f64::from_bits(0x3fe7_2447_75b1_70b0));
        exact(call(name, vec![n(p), n(a), n(beta)]), 0.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-3155a. The exact beta * x is
/// just above the midpoint between 0.7 and its successor. At x87 precision
/// it reaches the midpoint and stores as 0.7, selecting the power series.
/// The exponent loses all of ln B. EXP(-ln B) overflows at the higher
/// alpha. Increasing x instead switches to the finite recurrence.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_series_product_at_seven_tenths_exposes_correction_overflow() {
    let x = f64::from_bits(0x3fa4_9623_a331_c605);
    let alpha = f64::from_bits(0x43c5_f1d1_1afb_7dca);
    let beta = f64::from_bits(0x4031_68d3_e408_c817);
    for name in ["BETADIST", "BETA.DIST"] {
        let cdf = |point, shape| {
            let mut args = vec![n(point), n(shape), n(beta)];
            if name == "BETA.DIST" {
                args.push(b(true));
            }
            call(name, args)
        };
        exact(cdf(x, alpha), 0.0);
        error(cdf(x, alpha.next_up()), Num);
        exact(cdf(x.next_up(), alpha.next_up()), 0.0);
    }
}

/// dc-3155a. With the same product at a smaller first shape the series
/// gives an exact inverse round trip. Selecting the recurrence moves the
/// root up eight ulps, visible as 2^-54 on the translated interval.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_uses_the_stored_product_at_seven_tenths() {
    let x = f64::from_bits(0x3fa4_9623_a331_c605);
    let beta = f64::from_bits(0x4031_68d3_e408_c817);
    let p = f64::from_bits(0x3fde_d0d4_94ce_d692);
    // Excel drops three ulps at the first x on the recurrence side.
    let after = f64::from_bits(0x3fde_d0d4_94ce_d68f);
    for (point, expected) in [(x, p), (x.next_up(), after)] {
        let mut args = vec![n(point), n(1.0625), n(beta)];
        exact(call("BETADIST", args.clone()), expected);
        args.push(b(true));
        exact(call("BETA.DIST", args), expected);
    }
    for name in ["BETAINV", "BETA.INV"] {
        let mut args = vec![n(p), n(1.0625), n(beta)];
        exact(call(name, args.clone()), x);
        args.extend([n(-x), n(1.0 - x)]);
        exact(call(name, args), 0.0);
        // The search for the lower probability returns its best iterate
        // four ulps below x, even though x.next_up() gives an exact match.
        exact(
            call(name, vec![n(after), n(1.0625), n(beta)]),
            f64::from_bits(0x3fa4_9623_a331_c601),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-g4ant. Immediately below 40
/// the shift starts with a subnormal product at alpha = 1032. At 40
/// the continued fraction retains the tail. The full densities agree
/// across the switch, including at 1031 where both tails survive.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_shift_loses_a_tail_retained_by_the_fraction_at_forty() {
    for (alpha, density, shifted, fraction) in [
        (
            1031.0,
            0x0c98_d3a3_e686_6431,
            0x0be9_a024_7eb9_c107,
            0x0be9_a024_7eb9_bf9d,
        ),
        (1032.0, 0x0c89_ca38_c8fb_59cd, 0, 0x0bda_97cb_f1c1_94de),
    ] {
        for (beta, tail) in [(40.0_f64.next_down(), shifted), (40.0, fraction)] {
            let dist = |cdf| call("BETA.DIST", vec![n(0.5), n(alpha), n(beta), b(cdf)]);
            exact(dist(false), f64::from_bits(density));
            exact(dist(true), f64::from_bits(tail));
            exact(
                call("BETADIST", vec![n(0.5), n(alpha), n(beta)]),
                f64::from_bits(tail),
            );
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-g4ant. Both searches reach
/// the same x on step 500. The shift gives a relative residual of
/// 4216 * 2^-52, within the solver's 1e-12 limit. The continued
/// fraction gives 4558 * 2^-52, just outside it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_at_the_step_limit_depends_on_the_shift_at_forty() {
    let p = f64::from_bits(0x0eb0_0000_0000_0000); // 2^-788
    let alpha = 1027.1640625;
    let x = f64::from_bits(0x3fe0_76b8_ee7b_869a);
    let below = 40.0_f64.next_down();
    let cdf = |beta| call("BETADIST", vec![n(x), n(alpha), n(beta)]);
    exact(cdf(below), f64::from_bits(0x0eb0_0000_0000_1078));
    exact(cdf(40.0), f64::from_bits(0x0eb0_0000_0000_11ce));
    for name in ["BETAINV", "BETA.INV"] {
        let inverse = |beta| call(name, vec![n(p), n(alpha), n(beta)]);
        exact(inverse(below), x);
        error(inverse(40.0), Num);
    }
}

/// Excel 20527 flushes the beta recurrence's subnormal density product.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_recurrence_flushes_its_subnormal_intermediate() {
    for (bits, a, shape_b) in [
        (0x3fe0_189b_0deb_949c, 1040.0, 13.0),
        (0x3fc3_a3ce_1e64_c95d, 381.0, 19.0),
        (0x3fd9_1699_47a6_4be1, 763.0, 8.0),
        (0x3fcc_5cb1_8794_fbc2, 474.0, 18.0),
    ] {
        let args = |x| vec![n(x), n(a), n(shape_b), b(true)];
        exact(call("BETA.DIST", args(f64::from_bits(bits))), 0.0);
        assert!(number(call("BETA.DIST", args(f64::from_bits(bits + 1)))) > 0.0);
    }
    for (x, d1, d2) in [
        (158.65828799388686, 20.0, 1000.0),
        (528.8609599796229, 6.0, 1000.0),
    ] {
        exact(call("F.DIST.RT", vec![n(x), n(d1), n(d2)]), 0.0);
    }
}

/// Excel 20527 flushes the general F right tail but retains the unit-shape subnormal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_right_tail_publishes_branch_specific_subnormals() {
    for name in ["F.DIST.RT", "FDIST"] {
        for (x, d1, d2) in [
            (15139220103275.635, 10.0, 50.0),
            (5334692.97853431, 100.0, 100.0),
            (68.48512660726075, 25569.0, 436.0),
            (3844.447428079949, 1.0, 803.0),
        ] {
            exact(call(name, vec![n(x), n(d1), n(d2)]), 0.0);
        }
        exact(
            call(name, vec![n(f64::from_bits(0x46dc_48c6_001f_0a92)), n(2.0), n(20.0)]),
            f64::from_bits(1),
        );
    }
}

/// Excel 16.0.20625.20142 publishes the F left tail's unit-shape power at `d2 = 2` when it is
/// subnormal and flushes the other shapes' (dc-7me49, lane fbl5: 1,593 subnormal answers in
/// 3,000 rows; the engine answered 0).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_left_tail_publishes_the_unit_shape_subnormal() {
    for (x, d1, expected) in [
        (0x3f50_4733_a4d1_712a_u64, 2553.0, 0x0000_0000_0000_000a_u64),
        (0x3f4b_7fa7_032a_0b8e, 1570.0, 0x0000_0000_11f3_08b2),
        (0x3f52_3088_a77f_086b, 3066.0, 0x000d_ac7c_f854_1553),
    ] {
        exact(
            call("F.DIST", vec![n(f64::from_bits(x)), n(d1), n(2.0), b(true)]),
            f64::from_bits(expected),
        );
    }
    exact(call("F.DIST", vec![n(1.0e-4), n(1000.0), n(4.0), b(true)]), 0.0);
}

/// A one-tail Student t probability that is subnormal is 0 in Excel 16.0.20625.20142 at every
/// number of degrees of freedom asked (2, 3, 7, 40, 2001, 2002, 2500: 440 rows where half the
/// two-tail value is below DBL_MIN). The engine refused the lower tail of T.DIST (no flush) and
/// T.DIST.RT and TDIST above 2001 degrees (the flush stopped there). dc-7me49, lane fbl5.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_one_tail_subnormal_is_zero() {
    for (t, df) in [
        (0xd540_3127_b21c_25b3_u64, 3.0),
        (0xc921_637a_7749_7186, 7.0),
        (0xc1b1_55b1_e7f0_9dd2, 40.0),
        (0xc046_9dcb_db6d_93c8, 2001.0),
        (0xc046_9aa4_a7c0_53b4, 2002.0),
        (0xc045_beb0_62e1_6742, 2500.0),
    ] {
        exact(call("T.DIST", vec![n(f64::from_bits(t)), n(df), b(true)]), 0.0);
    }
    exact(call("T.DIST", vec![n(-6.0e153), n(2.0), b(true)]), 0.0);
    for (t, df) in [(0x4046_9aa4_a7c0_53b4_u64, 2002.0), (0x4045_beb0_62e1_6742, 2500.0)] {
        exact(call("T.DIST.RT", vec![n(f64::from_bits(t)), n(df)]), 0.0);
        exact(call("TDIST", vec![n(f64::from_bits(t)), n(df), n(1.0)]), 0.0);
    }
    // A normal one-tail value next to the range is kept: T.DIST(-4e153, 2, TRUE).
    exact(call("T.DIST", vec![n(-4.0e153), n(2.0), b(true)]), f64::from_bits(0x0016_789e_3750_f791));
}

/// The upper side of the Student t cumulative is `1 - half` subtracted in the x87 register and
/// stored once: where the 64-bit difference lands on a binary64 midpoint it goes to even, and a
/// plain binary64 subtraction lands on the other neighbour. Excel 16.0.20625.20142 (dc-7me49,
/// lane fbl5): of 150,000 rows the two forms differ on 6; Excel is the x87 form on 6 of 6 for
/// T.DIST(x, df, TRUE) and for T.DIST.RT(-x, df); `0.5 + (0.5 - half)` matches 7 of 12,338 rows
/// on which it differs from either.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_upper_complement_is_the_stored_x87_difference() {
    for (x, df, expected) in [
        (0x401f_d17b_bf40_7dbe_u64, 194.0, 0x3fef_ffff_ffff_fd70_u64),
        (0x4015_a57f_4102_1fb7, 32.0, 0x3fef_fff9_b61e_9cae),
        (0x4019_0270_1127_f562, 90.0, 0x3fef_ffff_fc6f_82d4),
        (0x401d_b418_1889_7aea, 140.0, 0x3fef_ffff_ffff_5062),
        (0x400e_8ccb_3e0a_da6d, 61.0, 0x3fef_feb4_40cd_1422),
        (0x4018_49c4_b68f_2ecc, 199.0, 0x3fef_ffff_fe4f_66fa),
    ] {
        let x = f64::from_bits(x);
        exact(call("T.DIST", vec![n(x), n(df), b(true)]), f64::from_bits(expected));
        exact(call("T.DIST.RT", vec![n(-x), n(df)]), f64::from_bits(expected));
    }
}

/// CONFIDENCE.NORM takes the normal inverse at `1 - alpha / 2` subtracted in the x87 register and
/// stored once. Where the 64-bit difference is a binary64 midpoint a plain binary64 subtraction
/// lands one ulp away, and near 1 the inverse turns that into hundreds of ulp. Excel
/// 16.0.20625.20142 (dc-3o5ce, lane fbl5): at 300 such alpha, CONFIDENCE.NORM(alpha, 1, 1) is
/// Excel's own NORM.S.INV at the x87 complement on 300 and at the binary64 one on 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn confidence_norm_complement_is_the_stored_x87_difference() {
    for (alpha, expected) in [
        (0x3eff_8651_4ec1_7ff0_u64, 0x4010_b121_633d_913e_u64), // before +1893 ulp
        (0x3f2c_9f90_0261_d001, 0x400d_92f0_f1dc_f8d5),         // before -582 ulp
        (0x3f0f_bae3_fc20_bff8, 0x4010_0b08_1a94_5d8d),         // before +976 ulp
        (0x3f04_49f4_5c65_4001, 0x4010_75e1_bf29_428c),         // before -1491 ulp
        (0x3f17_1d80_9d54_5ffc, 0x400f_5e3b_d897_7828),         // before +1365 ulp
        (0x3f23_4081_481b_d001, 0x400e_5eca_6fdf_2e0f),         // before -846 ulp
        (0x3f31_4b61_bb21_97ff, 0x400d_2fe5_38a4_d870),         // before +488 ulp
    ] {
        for name in ["CONFIDENCE.NORM", "CONFIDENCE"] {
            exact(call(name, vec![n(f64::from_bits(alpha)), n(1.0), n(1.0)]), f64::from_bits(expected));
        }
    }
}

/// The Student t density below the normal range: at 2 degrees of freedom it is a stored power
/// and Excel 16.0.20625.20142 publishes it subnormal; from 3 degrees up Excel answers 0 (40 rows
/// at each of 2, 3, 5, 30, 1000 and 100,000 degrees; the engine refused them). dc-7me49, lane
/// fbl5.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_density_below_the_normal_range() {
    for (x, df) in [(2.0e77, 3.0), (5.0e51, 5.0), (5.0e10, 30.0), (60.0, 1000.0)] {
        exact(call("T.DIST", vec![n(x), n(df), b(false)]), 0.0);
    }
    // POWER(2 + x^2, -1.5) at x = 4e102 is 1.5625e-308, published.
    exact(call("T.DIST", vec![n(4.0e102), n(2.0), b(false)]), f64::from_bits(0x000b_3c4f_1ba8_7ca5));
    // One degree of freedom, 1 / (PI() * (1 + x^2)): a subnormal quotient is 0, an overflowing
    // denominator is #DIV/0!, and a normal quotient next to them is kept.
    exact(call("T.DIST", vec![n(3.7e153), n(1.0), b(false)]), f64::from_bits(0x0010_b82e_7d5b_b33b));
    for x in [3.8e153, 5.0e153, 7.56e153] {
        exact(call("T.DIST", vec![n(x), n(1.0), b(false)]), 0.0);
    }
    for x in [7.57e153, 9.9e153, 1.3407e154] {
        error(call("T.DIST", vec![n(x), n(1.0), b(false)]), Div0);
    }
}

/// The Weibull cumulative at tiny x is published when subnormal, sign included (the kernel
/// already forms Excel's values there, negative below 2^-1026; the function call refused them).
/// Excel 16.0.20625.20142, WEIBULL.DIST(x, 3, 1, TRUE): 26 of 26 subnormal answers, 13 of them
/// negative (dc-7me49, lane fbl5).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weibull_cumulative_publishes_subnormal_results() {
    for (x, expected) in [
        (0x2a84_7408_9877_c9a3_u64, 0x8000_42d8_a769_6227_u64),
        (0x2a92_4cf7_a997_5584, 0x0001_7f12_4e43_4467),
        (0x2a43_31d3_c36b_2d8e, 0x8000_0003_73fe_b176),
        (0x2a88_9652_9ff9_4e28, 0x8000_741f_69df_5adb),
        (0x2a98_f434_e625_5a88, 0x0003_cb2c_82a7_ce94),
    ] {
        for name in ["WEIBULL.DIST", "WEIBULL"] {
            exact(call(name, vec![n(f64::from_bits(x)), n(3.0), n(1.0), b(true)]), f64::from_bits(expected));
        }
    }
}

/// The cumulative normal and lognormal standardise as the densities do: `(x - mean) / sd` on the
/// x87 with the difference stored and the quotient stored. A binary64 difference or quotient
/// lands one ulp of `z` away on double-rounding midpoints, hundreds of ulp far in the tail.
/// Excel 16.0.20625.20142 (dc-ifw3z, lane fbl5): on 119 rows where the two give different
/// NORM.S.DIST answers, LOGNORM.DIST, LOGNORMDIST and NORM.DIST equal the x87 one on 119.
/// Columns: x, mean, sd, the cumulative, LN(x).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn normal_and_lognormal_cumulative_standardise_on_the_x87() {
    for (x, mean, sd, expected, ln_x) in [
        (0x3e58_03e5_bd6b_142a_u64, 0x4004_5242_22ac_882c_u64, 0x3ff0_2991_1155_0e8b_u64, 0x2da1_d3c5_d92b_6bf1_u64, 0xc031_9da0_5048_f538_u64),
        (0x3f37_8d7c_d0db_7b72, 0x3fed_1e33_a920_3749, 0x3fd8_0cd4_9309_7c6b, 0x269c_8b1a_700e_09d4, 0xc01f_b976_37d5_84ec),
        (0x3fc3_2f56_c0bc_9ee0, 0x4000_74d3_140a_ce0f, 0x3fd2_8587_aa1c_5d1d, 0x3732_1036_6269_6678, 0xbffe_5dd2_83d0_e260),
        (0x3fb4_c9f1_a8b7_9774, 0x3fed_119a_363f_3e63, 0x3fd8_0514_dd5a_9a71, 0x3be8_43be_5dae_7f71, 0xc004_1609_d811_62c0),
        (0x3f48_735c_6ce8_7dee, 0x4005_ce5f_b779_48ca, 0x3fe0_dc7b_365c_7224, 0x2f95_9ced_139f_83e9, 0xc01c_cd5d_711b_be5e),
    ] {
        let (x, mean, sd, expected, ln_x) =
            (f64::from_bits(x), f64::from_bits(mean), f64::from_bits(sd), f64::from_bits(expected), f64::from_bits(ln_x));
        exact(call("LOGNORM.DIST", vec![n(x), n(mean), n(sd), b(true)]), expected);
        exact(call("LOGNORMDIST", vec![n(x), n(mean), n(sd)]), expected);
        exact(call("NORM.DIST", vec![n(ln_x), n(mean), n(sd), b(true)]), expected);
        exact(call("NORMDIST", vec![n(ln_x), n(mean), n(sd), b(true)]), expected);
    }
}

/// Excel 20527 validates the signed-32-bit limit after truncating count arguments.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hypergeometric_counts_reject_the_signed_sentinel() {
    let limit = i32::MAX as f64;
    for values in [
        [limit, 1.0, 1.0, 10.0],
        [1.0, limit, 0.0, limit - 1.0],
        [1.0, 0.0, limit, limit - 1.0],
        [1.0, 0.0, 0.0, limit],
    ] {
        let args = values.into_iter().map(n).collect::<Vec<_>>();
        error(call("HYPGEOMDIST", args.clone()), Num);
        for cumulative in [false, true] {
            let mut modern = args.clone();
            modern.push(b(cumulative));
            error(call("HYPGEOM.DIST", modern), Num);
        }
    }
    let below = vec![n(limit - 0.5), n(1.0), n(1.0), n(10.0)];
    exact(call("HYPGEOMDIST", below.clone()), 0.0);
    let mut cumulative = below;
    cumulative.push(b(true));
    exact(call("HYPGEOM.DIST", cumulative), 1.0);
}

/// Excel 16.0.20625.20142 computes the upper cumulative tail with the
/// mass of the complementary count of failures.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hypergeometric_upper_tail_uses_the_complementary_mass() {
    for (counts, expected) in [
        ([34.0, 40.0, 1539.0, 1825.0], 0x3fe3_af93_1b4a_3794),
        ([19.0, 22.0, 68.0, 84.0], 0x3feb_78d6_d0e6_f38f),
    ] {
        let mut args = counts.into_iter().map(n).collect::<Vec<_>>();
        args.push(b(true));
        exact(call("HYPGEOM.DIST", args), f64::from_bits(expected));
    }
}

/// Excel 20527 distinguishes density from cumulative F argument overflow.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_distribution_reports_scaled_argument_overflow() {
    for name in ["F.DIST.RT", "FDIST"] {
        error(call(name, vec![n(1e308), n(3.0), n(2.0)]), Div0);
        exact(call(name, vec![n(1.0), n(2.0), n(2.0)]), 0.5);
    }
    error(call("F.DIST", vec![n(1e308), n(3.0), n(2.0), b(true)]), Div0);
    error(call("F.DIST", vec![n(1e308), n(3.0), n(2.0), b(false)]), Num);
}

/// Excel 20527 publishes zero for these deeply underflowed F densities.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_density_returns_zero_after_deep_underflow() {
    for (x, d1, d2) in [(8192.0, 365.0, 4496.0), (1024.0, 500.0, 1000.0), (1e200, 500.0, 900.0)] {
        exact(call("F.DIST", vec![n(x), n(d1), n(d2), b(false)]), 0.0);
    }
}

/// Excel 20527 reports errors at the intermediate power and density denominator.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weibull_reports_intermediate_arithmetic_errors() {
    for name in ["WEIBULL", "WEIBULL.DIST"] {
        error(call(name, vec![n(2.0), n(2048.0), n(1.0), b(true)]), Num);
        error(call(name, vec![n(1e-100), n(10.0), n(1e-100), b(false)]), Div0);
        error(call(name, vec![n(0.0), n(360.0), n(1000.0), b(false)]), Num);
        error(call(name, vec![n(0.0), n(10.0), n(1e-100), b(false)]), Div0);
        error(call(name, vec![n(0.0), n(1023.0), n(0.5), b(false)]), Div0);
        error(call(name, vec![n(0.25), n(1023.0), n(0.5), b(false)]), Div0);
        error(call(name, vec![n(0.0), n(1020.0), n(0.5), b(false)]), Num);
    }
}

/// Touchstone Excel 16.0.20625.20108, dc-j9k.521. A density power can overflow
/// even when the denominator would round to zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weibull_density_distinguishes_power_overflow_from_zero_denominator() {
    let x = f64::from_bits(0x3fb9_5810_624d_d2f2);
    let alpha = f64::from_bits(0x7fdc_c36f_3a33_b680);
    for name in ["WEIBULL", "WEIBULL.DIST"] {
        for (x, alpha, beta, expected) in [
            (x, alpha, 0.1, Num),
            (0.0, alpha, 0.1, Num),
            (0.0, alpha, 0.5, Div0),
            (0.2, 2048.0, 0.1, Num),
            (2.0, 1.79e308, 0.5, Num),
            (4.0, 1.79e308, 0.5, Div0),
        ] {
            error(call(name, vec![n(x), n(alpha), n(beta), b(false)]), expected);
        }
    }
}

/// Excel 20625 rejects the signed 32-bit sentinel before endpoint shortcuts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_range_bounds_the_truncated_trial_count() {
    let sentinel = i32::MAX as f64;
    let previous = f64::from_bits(sentinel.to_bits() - 1);
    let evaluate = |trials, probability, upper| {
        let mut args = vec![n(trials), n(probability), n(0.0)];
        if upper {
            args.push(n(1.0));
        }
        call("BINOM.DIST.RANGE", args)
    };
    for upper in [false, true] {
        exact(evaluate(previous, 0.0, upper), 1.0);
        error(evaluate(sentinel, 0.0, upper), Num);
        error(evaluate(sentinel + 1.0, 0.5, upper), Num);
    }
}

/// Excel 20527 validates the original count sign before truncating positive fractions.
/// Excel 16.0.20625 (Touchstone, fc8, dc-7me49): the logarithm of the beta function takes its small-shape form
/// when the smaller shape is 8 itself (not only below 8). BINOM.DIST(s, 20, 0.95, TRUE) has the shapes
/// (20 - s, s + 1): s = 7 and s = 12 are the two of the 40 probed rows (n = 20, p = 0.95 and 0.05, s = 0..19)
/// that differed, by 12 ULP each.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_cdf_with_a_smaller_shape_of_exactly_eight_dc_7me49() {
    for (s, bits) in [
        (6.0, 0x3d13_ffac_ea86_a634_u64),
        (7.0, 0x3d67_e035_350f_c3ff),
        (8.0, 0x3db7_2df7_8128_74df),
        (11.0, 0x3e8a_90f4_365a_7628),
        (12.0, 0x3ec7_f71d_594c_05d1),
        (13.0, 0x3f01_cc2d_5bbd_1908),
    ] {
        exact(call("BINOM.DIST", vec![n(s), n(20.0), n(0.95), b(true)]), f64::from_bits(bits));
    }
}

/// Excel 16.0.20625 (Touchstone, fc8, dc-j9k.676): BETA.DIST(x, a, DBL_MIN, TRUE) for x from about 0.946 up (a = 0.1,
/// 0.5, 0.9, 1e-7) is the bgrat seed itself, a normal value below 2^-970 (2.8e-307 for a = 0.1), where we flushed it
/// to 0; a subnormal `q * exp(g)` term adds nothing. A unit second shape still flushes (dc-iuwct.63).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cdf_tiny_second_shape_keeps_the_bgrat_seed_dc_j9k_676() {
    for (x, a, bits) in [
        (0x3fee45a1cac08312, 0x3fb999999999999a, 0x00490d3baf6000ac),
        (0x3fee4dd2f1a9fbe7, 0x3fb999999999999a, 0x004913f0c4171788),
        (0x3fee5604189374bc, 0x3fb999999999999a, 0x00491ab243e2541e),
        (0x3fee5e353f7ced91, 0x3fb999999999999a, 0x0049218051f25d65),
        (0x3fee624dd2f1a9fc, 0x3fb999999999999a, 0x004924ec19710423),
        (0x3fee666666666666, 0x3fb999999999999a, 0x0049285b11e45888),
        (0x3fee6e978d4fdf3b, 0x3fb999999999999a, 0x00492f42a7c33f58),
        (0x3fee8f5c28f5c28f, 0x3fb999999999999a, 0x00494b643aabef8e),
        (0x3fee4dd2f1a9fbe7, 0x3fe0000000000000, 0x00306e0d03633501),
        (0x3fee5604189374bc, 0x3fe0000000000000, 0x00307b46323d1501),
        (0x3fee5e353f7ced91, 0x3fe0000000000000, 0x0030889964d4d552),
        (0x3fee624dd2f1a9fc, 0x3fe0000000000000, 0x00308f4cd6e213a1),
        (0x3fee666666666666, 0x3fe0000000000000, 0x00309606e6020d6e),
        (0x3fee6e978d4fdf3b, 0x3fe0000000000000, 0x0030a38f0188f456),
        (0x3fee8f5c28f5c28f, 0x3fe0000000000000, 0x0030dabf837c0c16),
        (0x3fee45a1cac08312, 0x3feccccccccccccd, 0x399a24a8aabe4d71),
        (0x3fee4dd2f1a9fbe7, 0x3feccccccccccccd, 0x399ab678d9709f22),
        (0x3fee5604189374bc, 0x3feccccccccccccd, 0x002784aa6f5d57a4),
        (0x3fee5e353f7ced91, 0x3feccccccccccccd, 0x00279ec20ebd9751),
        (0x3fee624dd2f1a9fc, 0x3feccccccccccccd, 0x0027abe23630923a),
        (0x3fee666666666666, 0x3feccccccccccccd, 0x0027b91007e0eaa6),
        (0x3fee6e978d4fdf3b, 0x3feccccccccccccd, 0x0027d394f9ec12bd),
        (0x3fee8f5c28f5c28f, 0x3feccccccccccccd, 0x00283fdb31055fc5),
        (0x3fee45a1cac08312, 0x3e7ad7f29abcaf48, 0x018312d05580b00f),
        (0x3fee4dd2f1a9fbe7, 0x3e7ad7f29abcaf48, 0x018312d055ec98d2),
        (0x3fee5604189374bc, 0x3e7ad7f29abcaf48, 0x018312d056594673),
        (0x3fee5e353f7ced91, 0x3e7ad7f29abcaf48, 0x018312d056c6bb14),
        (0x3fee624dd2f1a9fc, 0x3e7ad7f29abcaf48, 0x018312d056fdc0b9),
        (0x3fee666666666666, 0x3e7ad7f29abcaf48, 0x018312d05734f8f2),
        (0x3fee6e978d4fdf3b, 0x3e7ad7f29abcaf48, 0x018312d057a40241),
        (0x3fee8f5c28f5c28f, 0x3e7ad7f29abcaf48, 0x018312d05968475c),
        (0x3fef0a3d70a3d70a, 0x3fb999999999999a, 0x0049bcc1c91f0d17),
        (0x3fef0a3d70a3d70a, 0x3fe0000000000000, 0x0031ba0d3e1a6710),
        (0x3fef0a3d70a3d70a, 0x3feccccccccccccd, 0x0029f7b6c5702921),
    ] {
        exact(
            call("BETA.DIST", vec![n(f64::from_bits(x)), n(f64::from_bits(a)), n(f64::MIN_POSITIVE), b(true)]),
            f64::from_bits(bits),
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_counts_validate_sign_before_truncation() {
    for name in ["BINOM.DIST", "BINOMDIST"] {
        error(call(name, vec![n(-0.25), n(5.0), n(0.5), b(false)]), Num);
        error(call(name, vec![n(0.0), n(-0.25), n(0.5), b(false)]), Num);
        exact(call(name, vec![n(0.25), n(5.0), n(0.5), b(false)]), 0.03125);
    }
    for args in [
        vec![n(-0.25), n(0.5), n(0.0)],
        vec![n(5.0), n(0.5), n(-0.25)],
        vec![n(5.0), n(0.5), n(0.0), n(-0.25)],
    ] {
        error(call("BINOM.DIST.RANGE", args), Num);
    }
    for name in ["BINOM.INV", "CRITBINOM"] {
        error(call(name, vec![n(-0.25), n(0.5), n(0.5)]), Num);
        exact(call(name, vec![n(0.25), n(0.5), n(0.5)]), 0.0);
    }
    for name in ["NEGBINOM.DIST", "NEGBINOMDIST"] {
        let mut args = vec![n(-0.25), n(3.0), n(0.5)];
        if name == "NEGBINOM.DIST" { args.push(b(false)); }
        error(call(name, args), Num);
    }
}

/// Touchstone 16.0.20625.20206, dc-j9k.821. With no failures the exponent
/// s * LN(p) can round to a midpoint, including the midpoint above DBL_MAX.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn negbinom_zero_failures_rounds_the_exponent_before_exp() {
    for cumulative in [None, Some(false), Some(true)] {
        let evaluate = |s, p| {
            let mut args = vec![n(0.0), n(s), n(f64::from_bits(p))];
            if let Some(flag) = cumulative {
                args.push(b(flag));
                call("NEGBINOM.DIST", args)
            } else {
                call("NEGBINOMDIST", args)
            }
        };
        exact(evaluate(17235.0, 0x3feff9ff2bf3dfb3), f64::from_bits(0x3ecb522f27e4b824));
        exact(evaluate(89261.0, 0x3fefe42a59a0869e), f64::from_bits(0x248a061d4d5699e2));
        let p = 0x3fd2d5e2fc6814ed;
        exact(evaluate(f64::from_bits(0x7fea29843122bb5a), p), 0.0);
        error(evaluate(f64::from_bits(0x7fea29843122bb5b), p), Num);
    }
}

/// Excel gives range shape priority over held errors; an error held in a flag's cell is #VALUE!,
/// one given directly is itself (Excel 16.0.20625, lane cf-stats: `=LINEST(A1:A4,B1:B4,TRUE,C4)`
/// with #DIV/0! in C4 is #VALUE!, `=LINEST(A1:A4,B1:B4,TRUE,#N/A)` #N/A).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_and_logest_held_errors_follow_shape() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(1.0), n(2.0), n(4.0), n(8.0), n(16.0)]);
    sheet.column(1, 2, vec![n(2.0), n(3.0), n(5.0), n(7.0), n(11.0)]);
    sheet.column(1, 3, vec![e(Div0)]);
    sheet.column(1, 4, vec![n(2.0), e(Div0), n(5.0), n(7.0), n(11.0)]);
    let y = sheet.area(1, 1, 5, 1);
    let x = sheet.area(1, 2, 5, 2);
    let bad_cell = sheet.area(1, 3, 1, 3);
    let bad_range = sheet.area(1, 4, 5, 4);
    for name in ["LINEST", "LOGEST"] {
        error(call_on(&mut sheet, name, vec![y.clone(), x.clone(), b(true), bad_cell.clone()]), Value);
        error(call_on(&mut sheet, name, vec![y.clone(), x.clone(), b(true), e(Div0)]), Div0);
        error(call_on(&mut sheet, name, vec![y.clone(), bad_cell.clone()]), Ref);
        error(call_on(&mut sheet, name, vec![y.clone(), bad_range.clone()]), Value);
        error(call(name, vec![e(Div0), col(&[2.0, 3.0, 5.0, 7.0, 11.0])]), Div0);
    }
}

/// Excel 20625 uses known_y's orientation to find the observations in known_x.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_known_x_follows_known_y_orientation() {
    let y_col = col(&[2.0, 4.0, 6.0]);
    let y_row = arr(vec![vec![2.0, 4.0, 6.0]]);
    let x_row = arr(vec![vec![1.0, 2.0, 3.0]]);
    let x_col = col(&[1.0, 2.0, 3.0]);
    let x_two_cols = arr(vec![vec![1.0, 1.0], vec![2.0, 4.0], vec![3.0, 9.0]]);
    error(call("LINEST", vec![y_col, x_row, b(false), b(true)]), Ref);
    error(call("LINEST", vec![y_row.clone(), x_col]), Ref);
    error(call("LINEST", vec![y_row.clone(), x_two_cols]), Ref);
    let x_square = arr(vec![vec![1.0, 1.0, 6.0], vec![2.0, 4.0, 5.0], vec![3.0, 9.0, 5.0]]);
    for (name, slope) in [
        ("LINEST", 0x3fd5_5555_5555_5555),
        ("LOGEST", 0x3ff1_f59a_c3c7_d6c0),
    ] {
        let (rows, cols, cells) = array(call(name, vec![y_row.clone(), x_square.clone()]));
        assert_eq!((rows, cols), (1, 4));
        assert_eq!(cells[0].to_bits(), slope);
    }
}

/// Excel 20625 substitutes zero for overflowing stages of the regression reflector dot product.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_and_trend_survive_reflector_dot_product_overflow() {
    let original = [
        0xc202_a05f_2000_0000,
        0xbf50_624d_d2f1_a9fc,
        0xbd71_9799_812d_ea11,
        0x2b2b_ff2e_e48e_0530,
        0x7fef_ffff_ffff_ffff,
    ]
    .map(f64::from_bits);
    let cases = [
        (original, [0xffa2_fc6a_c456_f475, 0x7fd3_eb74_d66d_6878]),
        ([0.0, 0.0, 0.0, 0.0, 0.25 * f64::MAX], [0xff86_600e_7291_2f12, 0x7fb5_30d2_37c3_3e74]),
        ([0.0, 0.0, 0.99 * f64::MAX, 0.0, 0.0], [0xffa6_26c6_9f80_5f3f, 0x7fd4_fa92_acf7_0d30]),
    ];
    for (y, expected) in cases {
        let (rows, cols, cells) = array(call("LINEST", vec![col(&y)]));
        assert_eq!((rows, cols), (1, 2));
        assert_eq!(cells.iter().map(|n| n.to_bits()).collect::<Vec<_>>(), expected);
    }
    let (rows, cols, cells) = array(call(
        "LINEST",
        vec![
            col(&[0.0, 0.0, -0.9375 * f64::MAX, 0.0]),
            arr(vec![vec![1.0, 1.0], vec![2.0, 4.0], vec![3.0, 9.0], vec![4.0, 16.0]]),
        ],
    ));
    assert_eq!((rows, cols), (1, 3));
    assert_eq!(
        cells.iter().map(|n| n.to_bits()).collect::<Vec<_>>(),
        [0x7f8c_2ca7_610c_de1c, 0, 0xffd5_9a77_3abf_040e],
    );
    let (rows, cols, cells) = array(call("TREND", vec![col(&[0.0, 0.0, 0.0, 0.0, f64::MAX])]));
    assert_eq!((rows, cols), (5, 1));
    assert_eq!(cells[0].to_bits(), 0x7fd1_8be7_7de2_89e9);
    assert_eq!(cells[4].to_bits(), 0x7fc0_1b64_376e_1f5e);
}

/// Excel 20625 also resets overflow while accumulating regression sums of squares.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_reset_overflowing_squares() {
    let result = call(
        "LINEST",
        vec![col(&[0.625 * f64::MAX, 0.0, 0.0, 0.0]), col(&[1.0, 2.0, 3.0, 4.0]), b(false), b(true)],
    )
    .unwrap();
    let statistics = result.as_array().unwrap();
    for (row, column, expected) in [(2, 0, 1.0), (2, 1, 0.0), (4, 0, 0.0), (4, 1, 0.0)] {
        assert_eq!(statistics.get(row, column).unwrap().as_number(), Some(expected));
    }
}

/// Excel 16.0.20625.20206, dc-q1jw4. The residual square is the least
/// normal number. Dividing 4 by it overflows even though both sums fit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_overflowing_f_is_zero() {
    let s = f64::from_bits(0x2000_0000_0000_0000); // 2^-511
    let result = call(
        "LINEST",
        vec![col(&[2.0, s]), col(&[1.0, 0.0]), b(false), b(true)],
    )
    .unwrap();
    let stats = result.as_array().unwrap();
    exact(Ok(stats.get(3, 0).unwrap().clone()), 0.0);
}

/// The logged responses are 7 and 0. With the second predictor entry
/// 2^-513 the residual square is normal and the F quotient overflows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn logest_statistics_overflowing_f_is_zero() {
    let exp_seven = f64::from_bits(0x4091_2288_5aae_ddaa);
    let s = f64::from_bits(0x1fe0_0000_0000_0000);
    let result = call(
        "LOGEST",
        vec![col(&[exp_seven, 1.0]), col(&[1.0, s]), b(false), b(true)],
    )
    .unwrap();
    let stats = result.as_array().unwrap();
    exact(Ok(stats.get(3, 0).unwrap().clone()), 0.0);
}

/// Both columns have squared norm exactly 2^-41. Excel retains the
/// entire response as residuals in this fit through the origin.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_rank_zero_at_the_initial_norm_bound() {
    let s = 1.0 / (1u32 << 21) as f64;
    let result = call(
        "LINEST",
        vec![col(&[s, s]), col(&[s, s]), b(false), b(true)],
    )
    .unwrap();
    let stats = result.as_array().unwrap();
    for (row, column, expected) in [(0, 0, 0.0), (3, 1, 2.0), (4, 1, 2.0 * s * s)] {
        exact(Ok(stats.get(row, column).unwrap().clone()), expected);
    }
}

/// LOGEST tests the logged response together with the predictor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn logest_statistics_rank_zero_after_taking_logs() {
    let y = [
        f64::from_bits(0x3ff0_0000_0000_0008),
        f64::from_bits(0x3ff0_0000_0000_0004),
        1.0,
        1.0,
    ];
    let x = [1.0 / (1u32 << 22) as f64, 0.0, 0.0, 0.0];
    let result = call("LOGEST", vec![col(&y), col(&x), b(false), b(true)]).unwrap();
    let stats = result.as_array().unwrap();
    exact(Ok(stats.get(0, 0).unwrap().clone()), 1.0);
    exact(Ok(stats.get(3, 1).unwrap().clone()), 4.0);
}

/// Excel 16.0.20625.20206, dc-q1jw4. Projecting the first column onto
/// the small reflector overflows its multiplier. The other columns
/// still contribute to the fit and have finite standard errors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn logest_statistics_overflowing_reflector_multiplier() {
    let h = f64::from_bits(0x7fb0_0000_0000_0000); // 2^1020
    let m = f64::from_bits(0x5fa0_0000_0000_0000); // 2^507
    let s = 1.0 / 8192.0;
    let x = arr(vec![
        vec![h, 3.0 * m, 2.0 * s],
        vec![6.0 * h, -2.0 * m, 0.0],
        vec![-2.0 * h, 2.0 * m, -4.0 * s],
        vec![-4.0 * h, 6.0 * m, 3.0 * s],
        vec![4.0 * h, 0.0, 0.0],
        vec![-8.0 * h, 5.0 * m, 7.0 * s],
    ]);
    let y = col(&[7.0, 10.0, 2.0, 5.0, 1.0, 10.0]);
    let result = call("LOGEST", vec![y, x, b(false), b(true)]).unwrap();
    let stats = result.as_array().unwrap();
    exact(
        Ok(stats.get(1, 0).unwrap().clone()),
        f64::from_bits(0x4091_5466_47f4_4d19),
    );
    exact(
        Ok(stats.get(1, 1).unwrap().clone()),
        f64::from_bits(0x2011_5466_47f4_4d18),
    );
}

/// Excel 16.0.20625.20206, dc-zis2b. A coordinate predictor leaves the
/// response tail unchanged. Its squared entries straddle the normal range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_store_each_square_and_mean_square() {
    let s = f64::from_bits(0x2000_0000_0000_0000); // 2^-511
    let fit = |tail: [f64; 3]| {
        call(
            "LINEST",
            vec![
                col(&[s, tail[0], tail[1], tail[2]]),
                col(&[1.0, 0.0, 0.0, 0.0]),
                b(false),
                b(true),
            ],
        )
        .unwrap()
    };
    let result = fit([s, 0.0, 0.0]);
    let stats = result.as_array().unwrap();
    // SSresid is normal but SSresid / 3 underflows. Both errors and F are zero.
    for (row, column) in [(1, 0), (2, 1), (3, 0)] {
        exact(Ok(stats.get(row, column).unwrap().clone()), 0.0);
    }
    exact(Ok(stats.get(4, 1).unwrap().clone()), f64::MIN_POSITIVE);

    let result = fit([s / 2.0; 3]);
    let stats = result.as_array().unwrap();
    // Here SSresid itself is zero and F is undefined.
    error(Ok(stats.get(3, 0).unwrap().clone()), Num);
    exact(Ok(stats.get(4, 1).unwrap().clone()), 0.0);
}

/// Excel 16.0.20625.20206, dc-zis2b. Unlike a product, the difference
/// SSreg = SStotal - SSresid survives below the normal range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_retain_a_subnormal_regression_sum_of_squares() {
    let s = f64::from_bits(0x2000_0000_0000_0000);
    let result = call(
        "LINEST",
        vec![
            col(&[s, -s, 0.0, 0.0]),
            col(&[1.0, 1.0, 0.0, 0.0]),
            b(false),
            b(true),
        ],
    )
    .unwrap();
    let stats = result.as_array().unwrap();
    exact(Ok(stats.get(4, 0).unwrap().clone()), f64::from_bits(2));
    exact(Ok(stats.get(2, 0).unwrap().clone()), f64::EPSILON);
}

/// Excel 16.0.20625.20206, dc-zis2b. Scaling the predictor downscales
/// its coefficient variance before that variance enters the intercept error.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn logest_statistics_store_covariance_before_weighting() {
    let s = f64::from_bits(0x5fc0_0000_0000_0000); // 2^509
    let result = call(
        "LOGEST",
        vec![
            col(&[1.0, 3.0, 2.0, 4.0, 3.0]),
            col(&[-s, 0.0, s, 2.0 * s, 3.0 * s]),
            b(true),
            b(true),
        ],
    )
    .unwrap();
    let stats = result.as_array().unwrap();
    exact(Ok(stats.get(1, 0).unwrap().clone()), 0.0);
    exact(
        Ok(stats.get(1, 1).unwrap().clone()),
        f64::from_bits(0x3fc8_4d63_cd63_ad2c),
    );
}

/// Excel 16.0.20625.20206, dc-zis2b. The predictor norm fits, but
/// squaring the first Householder entry (2^512) overflows. The fit
/// through the origin has rank zero and retains every observation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_rank_zero_after_reflector_overflow() {
    let s = f64::from_bits(0x5fe0_0000_0000_0000);
    let result = call(
        "LINEST",
        vec![
            col(&[2.0, 1.0, 0.0, 0.0]),
            col(&[s, 0.0, 0.0, 0.0]),
            b(false),
            b(true),
        ],
    )
    .unwrap();
    let stats = result.as_array().unwrap();
    for (row, column, expected) in [(0, 0, 0.0), (3, 1, 4.0), (4, 1, 5.0)] {
        exact(Ok(stats.get(row, column).unwrap().clone()), expected);
    }
    error(Ok(stats.get(1, 1).unwrap().clone()), NA);
}

/// Excel 16.0.20625.20206, dc-zis2b. Squaring the predictor mean
/// overflows while the centred predictor still has a finite norm.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_store_squared_intercept_weights() {
    let s = f64::from_bits(0x5fc0_0000_0000_0000);
    let x = [8.0 * s, 9.0 * s, 10.0 * s, 11.0 * s];
    let result = call(
        "LINEST",
        vec![col(&[1.0, 3.0, 2.0, 4.0]), col(&x), b(true), b(true)],
    )
    .unwrap();
    let stats = result.as_array().unwrap();
    exact(
        Ok(stats.get(1, 1).unwrap().clone()),
        f64::from_bits(0x3fde_5b9d_136c_6d96),
    );
}

/// Excel 16.0.20625.20206, dc-zis2b. An overflowing sum of squares
/// leaves a zero diagonal before an independent predictor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_retain_predictors_after_a_zero_diagonal() {
    let s = f64::from_bits(0x5fd0_0000_0000_0000); // 2^510
    let x = arr((0..7)
        .map(|i| vec![i as f64 * s, f64::from(i == 3)])
        .collect());
    let y = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    let result = call("LINEST", vec![y, x, b(true), b(true)]).unwrap();
    let stats = result.as_array().unwrap();
    exact(
        Ok(stats.get(1, 0).unwrap().clone()),
        f64::from_bits(0x405b_9e57_3298_7f33),
    );
    exact(
        Ok(stats.get(1, 2).unwrap().clone()),
        f64::from_bits(0x4044_c3e0_0f7f_ed42),
    );
}

/// Excel 16.0.20625.20206, dc-zis2b. The second predictor differs from
/// half the first by 2.5 * 2^-18 in one entry. The third is an exact
/// multiple. Both running remainders fall below their respective bounds.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_statistics_rank_stops_when_all_remaining_columns_are_dependent() {
    let y = col(&[7.0, -14.0, 12.0, 11.0, 3.0, 2.0]);
    let x = arr(vec![
        vec![25.0, 12.5, 6.25],
        vec![-11.0, -5.5, -2.75],
        vec![18.0, 9.0, 4.5],
        vec![10.0, 5.0 + 2.5 / 262144.0, 2.5],
        vec![0.0; 3],
        vec![0.0; 3],
    ]);
    let result = call("LINEST", vec![y, x, b(false), b(true)]).unwrap();
    let stats = result.as_array().unwrap();
    exact(Ok(stats.get(0, 1).unwrap().clone()), 0.0);
    exact(
        Ok(stats.get(0, 2).unwrap().clone()),
        f64::from_bits(0x3fe1_ea1e_a1ea_1ea2),
    );
    exact(Ok(stats.get(3, 1).unwrap().clone()), 5.0);
}

/// Excel 20527 treats blank regression flags as false, not omitted defaults.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regression_blank_flags_are_false() {
    let y = arr(vec![vec![2.0], vec![5.0], vec![7.0], vec![10.0], vec![13.0]]);
    let x = arr(vec![vec![1.0], vec![2.0], vec![3.0], vec![4.0], vec![5.0]]);
    for name in ["LINEST", "LOGEST"] {
        let blank = array(call(name, vec![y.clone(), x.clone(), calc_func::value::CalcValue::empty()]));
        let false_flag = array(call(name, vec![y.clone(), x.clone(), b(false)]));
        assert_eq!(blank, false_flag);
    }
    for name in ["TREND", "GROWTH"] {
        let blank = call(name, vec![y.clone(), x.clone(), n(6.0), calc_func::value::CalcValue::empty()]);
        let false_flag = call(name, vec![y.clone(), x.clone(), n(6.0), b(false)]);
        assert_eq!(blank.unwrap().as_number().map(f64::to_bits), false_flag.unwrap().as_number().map(f64::to_bits));
    }
}

/// Excel 20527 validates ETS target coercion before history shape and options.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_target_errors_precede_shape_and_options() {
    let y = arr(vec![vec![2.0], vec![4.0], vec![6.0]]);
    let timeline = arr(vec![vec![1.0], vec![2.0]]);
    for name in ["FORECAST.ETS", "FORECAST.ETS.CONFINT"] {
        error(call(name, vec![t(""), y.clone(), timeline.clone(), e(Ref)]), Value);
        error(call(name, vec![e(NA), y.clone(), timeline.clone(), e(Ref)]), NA);
    }
}

/// Excel 20527 matrix-history and independent scalar-kind controls. An error given directly as
/// const is the result before new_x is read (Excel 16.0.20625, lane cf-stats:
/// `=TREND({1,2;3,5},{1,3;2,4},"2",#REF!)` is #REF!, as with "bad", TRUE or a blank cell for new_x,
/// and `=TREND({1,2;3,5},{1,3;2,4},#N/A,#REF!)` #N/A; `=TREND({1,2;3,5},{1,3;2,4},"2")` is #VALUE!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_matrix_histories_reject_nonnumeric_scalar_new_x() {
    let y = arr(vec![vec![1.0, 2.0], vec![3.0, 5.0]]);
    let x = arr(vec![vec![1.0, 3.0], vec![2.0, 4.0]]);
    for new_x in [t("2"), t("bad"), b(true), calc_func::value::CalcValue::empty()] {
        error(call("TREND", vec![y.clone(), x.clone(), new_x.clone(), e(Ref)]), Ref);
        error(call("TREND", vec![y.clone(), x.clone(), new_x]), Value);
    }
    error(call("TREND", vec![y.clone(), x.clone(), e(NA), e(Ref)]), NA);
}

/// Excel 20527 returns the scalar prediction for numeric 2x2 paired histories.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_matrix_histories_accept_numeric_scalar_new_x() {
    let y = arr(vec![vec![2.0, 4.0], vec![6.0, 8.0]]);
    let x = arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
    close(call("TREND", vec![y, x, n(5.0)]), 10.0, 1e-12);
}

/// A scalar history against 2x2 predictors: an error given directly comes first, in argument
/// order (Excel 16.0.20625, lane cf-stats: `=TREND(1,{1,3;2,4},2,#DIV/0!)` is #DIV/0!, as with
/// "bad", TRUE or a blank cell for known_y, and `=TREND(#N/A,{1,3;2,4},2,#DIV/0!)` #N/A).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_scalar_history_with_matrix_predictors_returns_ref() {
    let x = arr(vec![vec![1.0, 3.0], vec![2.0, 4.0]]);
    for y in [n(1.0), t("bad"), b(true), calc_func::value::CalcValue::empty()] {
        error(call("TREND", vec![y, x.clone(), n(2.0), e(Div0)]), Div0);
    }
    error(call("TREND", vec![e(NA), x.clone(), n(2.0), e(Div0)]), NA);
}

/// Excel 20527 returns the same paired-history results when a scalar argument is a cell.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_matrix_histories_keep_scalar_cell_shape() {
    let y = arr(vec![vec![2.0, 4.0], vec![6.0, 8.0]]);
    let x = arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(5.0), t("bad"), e(NA)]);
    let number = sheet.area(1, 1, 1, 1);
    let text = sheet.area(2, 1, 2, 1);
    let held_error = sheet.area(3, 1, 3, 1);
    close(call_on(&mut sheet, "TREND", vec![y.clone(), x.clone(), number.clone()]), 10.0, 1e-12);
    // Excel 16.0.20625 (lane cf-stats): `=TREND({2,4;6,8},{1,2;3,4},A2,#REF!)` with "bad" in A2
    // is #REF!: the const given directly comes first.
    error(call_on(&mut sheet, "TREND", vec![y, x.clone(), text, e(Ref)]), Ref);
    error(call_on(&mut sheet, "TREND", vec![held_error, x, number]), Ref);
}

/// Excel 20625 pairs rectangular histories in row-major order and preserves the forecast shape.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_and_growth_keep_rectangular_history_shape() {
    let y = arr(vec![vec![2.0, 4.0], vec![6.0, 8.0], vec![10.0, 12.0]]);
    let x = arr(vec![vec![1.0, 2.0], vec![3.0, 4.0], vec![5.0, 6.0]]);
    for (name, first, last) in [
        ("TREND", 0x3fff_ffff_ffff_fffa, 0x4028_0000_0000_0001),
        ("GROWTH", 0x4004_55a2_df3a_c7c7, 0x402c_358c_15e9_ac36),
    ] {
        for args in [vec![y.clone()], vec![y.clone(), x.clone()]] {
            let (rows, cols, cells) = array(call(name, args));
            assert_eq!((rows, cols), (3, 2));
            assert_eq!(cells[0].to_bits(), first);
            assert_eq!(cells[5].to_bits(), last);
        }
        error(call(name, vec![y.clone(), col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0])]), Ref);
        // Excel 16.0.20625 (lane cf-stats): `=TREND({2,4;6,8;10,12},{1,2;3,4;5,6},#N/A)` and GROWTH
        // of the same are #N/A, an error given directly.
        error(call(name, vec![y.clone(), x.clone(), e(NA)]), NA);
    }
}

/// Excel uses columns for observations in a row-oriented multivariable fit and prediction.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_uses_the_row_history_observation_axis() {
    let y = arr(vec![vec![2.0, 4.0, 6.0, 8.0]]);
    let x = arr(vec![vec![1.0, 2.0, 3.0, 4.0], vec![1.0, 4.0, 9.0, 16.0]]);
    let new_x = arr(vec![vec![5.0, 6.0, 7.0], vec![25.0, 36.0, 49.0]]);
    let (rows, cols, cells) = array(call("TREND", vec![y.clone(), x, new_x]));
    assert_eq!((rows, cols, cells), (1, 3, vec![10.0, 12.0, 14.0]));
    error(call("TREND", vec![y, col(&[1.0, 2.0, 3.0, 4.0])]), Ref);
}

/// A single observation derives its predictor axis from known_x.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_and_growth_keep_single_observation_predictor_axis() {
    let x = col(&[1.0, 2.0, 3.0]);
    for name in ["TREND", "GROWTH"] {
        exact(call(name, vec![n(2.0), x.clone(), col(&[4.0, 5.0, 6.0])]), 2.0);
        error(call(name, vec![n(2.0), x.clone(), arr(vec![vec![4.0, 5.0, 6.0]])]), Ref);
        let new_x = arr(vec![vec![4.0, 7.0], vec![5.0, 8.0], vec![6.0, 9.0]]);
        assert_eq!(array(call(name, vec![n(2.0), x.clone(), new_x])), (1, 2, vec![2.0, 2.0]));
    }
}

/// Excel 20527 cell-backed argument and independent error-priority controls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rank_coerces_number_before_validating_order() {
    for name in ["RANK", "RANK.EQ", "RANK.AVG"] {
        let mut sheet = Sheet::new();
        sheet.column(1, 1, vec![n(1.0), e(Div0)]);
        let numeric = sheet.area(1, 1, 1, 1);
        let source_error = sheet.area(2, 1, 2, 1);
        exact(call_on(&mut sheet, name, vec![t("1"), numeric.clone(), n(0.0)]), 1.0);
        error(call_on(&mut sheet, name, vec![t("bad"), numeric.clone(), e(Ref)]), Value);
        error(call_on(&mut sheet, name, vec![n(1.0), numeric, t("1")]), Value);
        error(call_on(&mut sheet, name, vec![n(1.0), source_error, e(Ref)]), Ref);
        sheet.column(1, 2, vec![n(1.0), n(2.0), n(3.0)]);
        let numbers = sheet.area(1, 2, 3, 2);
        exact(call_on(&mut sheet, name, vec![n(1.0), numbers.clone(), t("tRuE")]), 1.0);
        exact(call_on(&mut sheet, name, vec![n(1.0), numbers.clone(), t("FALSE")]), 3.0);
        error(call_on(&mut sheet, name, vec![n(1.0), numbers, t(" TRUE")]), Value);
    }
}

/// Excel 20625 uses ascending order for nonzero numeric selectors, including fractions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rank_fractional_order_is_nonzero() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(-1.0), n(10.0), n(0.5), n(-100.0)]);
    let values = sheet.area(1, 1, 4, 1);
    for name in ["RANK", "RANK.EQ", "RANK.AVG"] {
        for order in [f64::from_bits(0x8010_0000_0000_0003), f64::MIN_POSITIVE, -0.5, 0.5] {
            exact(call_on(&mut sheet, name, vec![n(-1.0), values.clone(), n(order)]), 2.0);
        }
        exact(call_on(&mut sheet, name, vec![n(-1.0), values.clone(), n(0.0)]), 3.0);
    }
}

/// Excel 20625 reports #DIV/0! when the variance overflows or is subnormal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn standardized_moments_require_a_normal_variance() {
    for function in ["SKEW", "SKEW.P", "KURT"] {
        for values in [
            vec![n(1.0), n(2.0), n(3.0), n(1e155)],
            vec![n(1e-161), n(-1e-161), n(0.0), n(0.0)],
            vec![arr(vec![vec![f64::MAX, f64::MAX, 0.0, 0.0]])],
        ] {
            error(call(function, values), Div0);
        }
    }
    let x = f64::MIN_POSITIVE.sqrt() * 1.23;
    let values = vec![n(x), n(-x), n(0.0), n(0.0)];
    exact(call("SKEW", values.clone()), 0.0);
    error(call("SKEW.P", values.clone()), Div0);
    exact(call("KURT", values), f64::from_bits(0x3ff7_ffff_ffff_ffe8));
}

/// Excel 20527 direct and cell-range sample-count and error-precedence controls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn skew_p_requires_three_observations() {
    error(call("SKEW.P", vec![n(1.0), n(2.0)]), Div0);
    error(call("SKEW.P", vec![n(1.0), n(2.0), e(NA)]), NA);
    exact(call("SKEW.P", vec![n(1.0), n(2.0), n(3.0)]), 0.0);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(1.0), n(2.0), t("ignored")]);
    let range = sheet.area(1, 1, 3, 1);
    error(call_on(&mut sheet, "SKEW.P", vec![range]), Div0);
}

/// Excel 20527 ignores nonnumeric scalar pairs and admits the two adjacent values around 1.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn prob_nonnumeric_and_adjacent_singletons() {
    for x in [t("bad"), b(true)] {
        error(call("PROB", vec![x.clone(), n(1.0), n(0.0), n(1.0)]), Div0);
        error(call("PROB", vec![x.clone(), n(1.0), t("bad"), n(1.0)]), Value);
        error(call("PROB", vec![x, n(1.0), n(0.0), e(NA)]), NA);
    }
    error(call("PROB", vec![n(1.0), t("bad"), n(0.0), n(1.0)]), Div0);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("bad"), n(1.0)]);
    let x = sheet.area(1, 1, 1, 1);
    let p = sheet.area(2, 1, 2, 1);
    error(call_on(&mut sheet, "PROB", vec![x, p, n(0.0), n(1.0)]), Div0);
    for bits in [1.0_f64.to_bits() - 1, 1.0_f64.to_bits(), 1.0_f64.to_bits() + 1] {
        let p = f64::from_bits(bits);
        exact(call("PROB", vec![n(0.5), n(p), n(0.0), n(1.0)]), p);
        exact(call("PROB", vec![n(0.5), n(p), n(1.0), n(0.0)]), 0.0);
        exact(call("PROB", vec![arr(vec![vec![0.5]]), arr(vec![vec![p]]), n(0.5)]), p);
    }
    for bits in [1.0_f64.to_bits() - 4, 1.0_f64.to_bits() + 22] {
        let p = f64::from_bits(bits);
        exact(call("PROB", vec![n(0.5), n(p), n(0.0), n(1.0)]), p);
    }
    for bits in [1.0_f64.to_bits() - 5, 1.0_f64.to_bits() + 23] {
        error(call("PROB", vec![n(0.5), n(f64::from_bits(bits)), n(0.0), n(1.0)]), Num);
    }
}

/// Excel 20527 automatic periods (oracle corpus dcj9k_r38_ets rows 2243, 3139, 3363 and
/// dcj9k_r39_seasonal rows 124, 212, 278, 410) that the strongest-DFT-bin detector reproduces;
/// the earlier autocorrelation-peak rule returned 4, 4, 5, 4, 8, 8 and 8.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_follows_the_strongest_frequency() {
    let cases: [(f64, &[f64]); 7] = [
        (2.0, &[2.0, 7.0, -1.0, 4.0, 2.0, 7.0, -1.0, 4.0, 2.0, 7.0, -1.0, 4.0]),
        (2.0, &[2.0, 7.0, -1.0, 4.0, 2.0, 7.0, -1.0, 4.0, 2.0, 7.0, -1.0, 4.0, 2.0, 7.0, -1.0, 4.0, 2.0, 7.0, -1.0, 4.0, 2.0, 7.0, -1.0, 4.0]),
        (0.0, &[2.0, 3.5, 3.75, 5.75, 5.5, 7.0, 8.5, 8.75, 10.75, 10.5, 12.0, 13.5, 13.75, 15.75, 15.5, 17.0, 18.5, 18.75, 20.75, 20.5, 22.0, 23.5, 23.75, 25.75]),
        (2.0, &[33.5, 27.5, 34.75, 33.125, 37.5, 31.5, 38.75, 37.125, 41.5, 35.5, 42.75, 41.125]),
        (4.0, &[33.0, 25.5625, 27.5, 29.1875, 30.75, 29.1875, 24.0, 31.4375, 34.5, 27.0625, 29.0, 30.6875, 32.25, 30.6875, 25.5, 32.9375, 36.0, 28.5625, 30.5, 32.1875, 33.75, 32.1875, 27.0, 34.4375]),
        (0.0, &[6.75, 13.1875, 17.625, 6.6875, 20.875, 14.5625, 21.625, 16.9375, 13.25, 19.6875, 24.125, 13.1875, 27.375, 21.0625, 28.125, 23.4375, 19.75, 26.1875, 30.625, 19.6875, 33.875, 27.5625, 34.625, 29.9375]),
        (3.0, &[-2.375, 2.0, -2.625, 0.75, 2.5, -8.25, 6.75, 4.75, -3.375, 1.0, -3.625, -0.25, 1.5, -9.25, 5.75, 3.75, -4.375, 0.0, -4.625, -1.25, 0.5, -10.25, 4.75, 2.75]),
    ];
    for (expected, history) in cases {
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(history), col(&timeline)]), expected);
    }
}

/// Excel 20527 automatic periods on six to nine points (oracle corpus dcj9k_r38_ets rows 1571
/// and 3699 (its repeated timestamp averaged), dcj9k_r39_ets rows 520 and 795; eng21 probe_minlen): the strongest residual bin is
/// accepted when its power is at least 2 - 3/n times the next bin's, whatever the autocorrelation
/// at the lag (0.11 for the first history), and a bin whose period exceeds floor(n/2.5) gives 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_short_seasonality_is_a_dominant_bin() {
    let cases: [(f64, &[f64]); 5] = [
        (3.0, &[2.0, 3.5, 3.75, 5.75, 5.5, 7.0, 8.5, 8.75]),
        (2.0, &[2.0, 3.0, 6.0, 11.0, 13.0, 17.0, 19.0]),
        (2.0, &[13.75, -0.75, 15.125, -2.25, 0.75, 2.625, 19.0, 15.125]),
        (2.0, &[0.125, 0.8125, 3.1875, 4.1875, 6.375, 8.25]),
        (0.0, &[50.0, 60.0, 50.0, 40.0, 50.0, 60.0, 50.0, 40.0]),
    ];
    for (expected, history) in cases {
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(history), col(&timeline)]), expected);
    }
}

/// Excel 20527 automatic periods on ten to sixteen points (oracle corpus dcj9k_r38_ets row 2467,
/// dcj9k_r39_seasonal rows 377 and 135; eng24 random Touchstone probes): the dominant-bin test
/// of six to nine points, on the periodogram of the residual with its two end points weighted by
/// one half. The first corpus history has autocorrelation 0.18 at lag 2; the next two have no
/// dominant bin and keep period 4 through the autocorrelation fallback.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_from_ten_points_weights_the_ends() {
    let cases: [(f64, &[f64]); 6] = [
        (2.0, &[2.0, 3.5, 3.75, 5.75, 5.5, 7.0, 8.5, 8.75, 10.75, 10.5, 12.0, 13.5]),
        (4.0, &[-22.375, -24.75, -25.5, -30.125, -18.875, -21.25, -22.0, -26.625, -15.375, -17.75, -18.5, -23.125]),
        (4.0, &[-1.875, 7.1875, 4.875, 0.0625, -0.75, 15.5625, 6.25, 5.9375, 4.625, 13.6875, 11.375, 6.5625, 5.75, 22.0625, 12.75, 12.4375]),
        (2.0, &[-0.9537170081, -0.4590941568, -0.5992494722, -0.3201424011, 0.7217183074, -1.7172649178, -0.3368538318, -0.4855748224, -0.8837397625, -0.1154203943]),
        (2.0, &[0.7917381339, -0.3077180444, -1.4251380232, 1.5932351316, -0.496543975, 1.160146954, -0.3373967985, 0.1434170223, -1.6621869784, -0.976628724]),
        (3.0, &[-0.0427037999, -0.967350211, 0.6502948317, 0.0695334642, 2.1551116249, 1.1870054958, -1.4836516615, 0.9267071637, -0.8581093161, -0.571764971, -0.1419870377, -1.2609273204, 3.0833177183, 0.8646780908, -0.8452438925, 1.1811306211]),
    ];
    for (expected, history) in cases {
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(history), col(&timeline)]), expected);
    }
}

/// Excel 20527 automatic periods on seventeen to twenty-three points (oracle corpus dcj9k_r39_ets
/// rows 14, 124, 168 and 476; history B at 20 and 21 points, eng23 probe_B2): the end-weighted
/// dominant-bin test; above a bin period of 5.25 the lag is the unbiased-autocorrelation maximum
/// in the bin's range, kept at 0.45; without a dominant bin a candidate of 4 or more with
/// unbiased autocorrelation 0.45 is kept (the first history, period 8).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_from_seventeen_points_chooses_long_lags_by_autocorrelation() {
    let cases: [(f64, &[f64]); 6] = [
        (8.0, &[-0.875, 0.5, -10.25, -13.125, -4.75, -0.875, 9.5, 7.75, -17.375, -9.875, -1.375, -12.625, -13.75, -7.25, 8.875, 9.125, -15.625, 1.875, -18.625, -14.375]),
        (2.0, &[1.25, 1.0, -0.625, -5.375, -4.625, 19.75, -8.25, 15.0, -8.5, 7.5, -3.5, 3.875, 22.75, -0.125, 12.5, -2.875, -3.0, 4.125]),
        (2.0, &[-2.75, -3.625, 15.5, 0.0, 10.75, 8.75, 13.375, -7.125, -13.625, 14.125, 1.625, 15.375, 12.125, -7.5, 11.625, -9.0, 15.75]),
        (4.0, &[9.375, 7.0, 2.25, -1.0, 6.875, -10.875, 3.875, 4.0, -0.875, -16.0, -24.75, -3.25, -12.125, -27.625, -35.375, -19.625, -40.125]),
        (2.0, &[2.0, 3.5, 3.75, 5.75, 5.5, 7.0, 8.5, 8.75, 10.75, 10.5, 12.0, 13.5, 13.75, 15.75, 15.5, 17.0, 18.5, 18.75, 20.75, 20.5]),
        (0.0, &[2.0, 3.5, 3.75, 5.75, 5.5, 7.0, 8.5, 8.75, 10.75, 10.5, 12.0, 13.5, 13.75, 15.75, 15.5, 17.0, 18.5, 18.75, 20.75, 20.5, 22.0]),
    ];
    for (expected, history) in cases {
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(history), col(&timeline)]), expected);
    }
}

/// Excel 16.0.20625.20142, dc-j9k.68: retain the interior period-five peak
/// from the wider spectral bin when the other validation paths find no period.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_keeps_a_period_five_peak_in_a_longer_bin() {
    let history = [
        0x3fe7_5127_902a_8f54, 0xbff9_8650_ca33_b6f6, 0xbffe_6799_e109_bb20, 0xbfd0_d201_3944_5658,
        0xbfc3_6ee8_b212_da6c, 0x3fbb_9664_3eac_a7d0, 0xbf9f_9af3_b71b_6500, 0x3fe7_68e6_921c_bee8,
        0xbffb_517c_c996_0033, 0xbfe2_1cf4_04d1_d758, 0xbff0_a9ef_c55a_7b96, 0x3fc2_604c_f2f0_0960,
        0x4004_14a2_581c_9860, 0xbfea_95ce_b94c_0b3e, 0x3ff2_34d7_080f_df12, 0xbffc_17a1_f6ca_f828,
        0xbfba_dfde_e774_a14d, 0x3fff_3ed9_c653_e5ee, 0xbffc_a685_97e8_e63b, 0x3ff1_0ffc_6c44_8ac8,
    ].map(f64::from_bits);
    let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 5.0);
}

/// An interior half step rounds down unless the time is the second to last or at least two steps
/// from its anchor (Excel 16.0.20625 through Touchstone, lane cbn1, probes2/halfk.json): MASE and
/// RMSE of [2, 5, 4, 9, 7, 3] where 150 merges into 100's slot, 50 into 0's, and 250 takes three
/// steps. The earlier half-to-even slot missed all three.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_interior_half_steps_round_down_until_the_second_to_last_time() {
    let values = col(&[2.0, 5.0, 4.0, 9.0, 7.0, 3.0]);
    let one = calc_func::value::CalcValue::number(1.0);
    for (timeline, mase, rmse) in [
        ([0.0, 100.0, 150.0, 250.0, 350.0, 450.0], 0x3fe8_0916_6dab_3391_u64, 0x4009_8091_ce83_5b9f_u64),
        ([0.0, 50.0, 150.0, 250.0, 350.0, 450.0], 0x3fe7_4639_7858_0bd5, 0x4006_98af_f903_7cf8),
        ([0.0, 250.0, 350.0, 450.0, 550.0, 650.0], 0x3fe6_7795_3fb5_9cda, 0x4000_85e3_b513_4fde),
    ] {
        for (statistic, bits) in [(4.0, mase), (7.0, rmse)] {
            let args = vec![
                values.clone(), col(&timeline), calc_func::value::CalcValue::number(statistic), one.clone(), one.clone(), one.clone(),
            ];
            exact(call("FORECAST.ETS.STAT", args), f64::from_bits(bits));
        }
    }
}

/// The error statistics use the parameter search's validation window, min(floor(0.4 N), max(10, 2p,
/// ceil(N / 5))): at 28 points of period 10 that is the last 11 errors, not a ten-point tail
/// (Excel 16.0.20625, bank row cb24-s1-092: RMSE 0.8463 where ten errors gave 0.8844).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_statistics_use_the_search_window() {
    let b = f64::from_bits;
    let values = [
        b(0xc005_649b_d1c4_ddbe), b(0xc006_903f_4ac3_9776), b(0xbffd_243f_bbf8_306a), b(0x3fe2_847e_050b_7eb0),
        b(0x3ff1_4e78_4f25_ed69), b(0x3feb_f598_5a4d_866a), b(0x3fd9_d9b9_f6ee_6920), b(0xbfee_c7df_1f5d_465e),
        b(0xc00a_7134_9088_65d6), b(0xc010_e237_19e3_b601), b(0xc015_b139_c78e_6e9d), b(0xc00e_f670_f041_4d39),
        b(0xc00e_0579_1596_9354), b(0xbff9_b578_715e_5b18), b(0xbff7_928b_58e1_1231), b(0xbfe5_4ec3_809d_5865),
        b(0xbfff_0391_e7d2_c29f), b(0xc00c_6440_f559_3160), b(0xc014_045b_4d2d_1321), b(0xc01a_a5c3_bfe0_06ac),
        b(0xc017_72db_1c34_fe85), b(0xc01c_e982_a72b_da9c), b(0xc016_75c9_3817_2a34), b(0xc008_71e7_80d0_48f3),
        b(0xc008_dfac_b218_a67e), b(0xc010_1f9c_ba48_e145), b(0xc013_e495_712c_a018), b(0xc016_cafa_cfbc_0eda),
    ];
    let times: Vec<f64> = (1..=28).map(f64::from).collect();
    let rmse = call(
        "FORECAST.ETS.STAT",
        vec![col(&values), col(&times), calc_func::value::CalcValue::number(7.0), calc_func::value::CalcValue::number(1.0)],
    );
    exact(rmse, b(0x3feb_14f2_5a78_a78e));
}

/// Excel 16.0.20625 (fzx1's second-pass rows, dc-d53zp, lane cbn1): each time is counted in steps
/// from the first time of the slot before it, and times in the first slot move its anchor. At times
/// 0, 100, 149, 253 (step 100) the slots are 0, 1, 1, 3 (253 is 1.53 steps after 100), at 0, 49, 153,
/// 253 they are 0, 0, 1, 2 (153 is 1.04 steps after 49). RMSE (statistic 7) of [1, 10, 100, 1000].
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_counts_steps_from_the_slot_anchor() {
    let values = [1.0, 10.0, 100.0, 1000.0];
    let one = calc_func::value::CalcValue::number(1.0);
    for (timeline, expected) in [([0.0, 100.0, 149.0, 253.0], 0x4063_f594_7a34_bfef_u64), ([0.0, 49.0, 153.0, 253.0], 0x406d_a2cb_0cf1_b5e8)] {
        let args = vec![col(&values), col(&timeline), calc_func::value::CalcValue::number(7.0), one.clone(), one.clone(), one.clone()];
        exact(call("FORECAST.ETS.STAT", args), f64::from_bits(expected));
    }
    // A time half a step from its anchor goes up as the second-to-last time: [2, 5, 4, 9] at
    // 0, 100, 150, 253 and at 0, 103, 153, 253 is the regular series 2.53 steps ahead.
    let values = [2.0, 5.0, 4.0, 9.0];
    for timeline in [[0.0, 100.0, 150.0, 253.0], [0.0, 103.0, 153.0, 253.0]] {
        let args = vec![calc_func::value::CalcValue::number(506.0), col(&values), col(&timeline), calc_func::value::CalcValue::logical(true)];
        exact(call("FORECAST.ETS", args), f64::from_bits(0x402a_e7d1_70fc_8696));
    }
}

/// Excel 16.0.20625 through Touchstone (dc-d53zp, lane cbn1, probes2/fuzzsteps.json): on four or more
/// distinct intervals the step comes from +-10% windows counted over the histogram's bin starts. The
/// intervals 422.98, 445.71, 6.60, 477.92 give the interval 445.71 (its filled bin holds the window's
/// three, though empty bins before it do too); 326.10, 458.47, 436.93, 397.80 give the start of the
/// empty bin 8 of 11 (bin 9, holding 436.93, reaches only two bin starts); five intervals 487.44,
/// 235.49, 167.41, 217.80, 222.50 give 217.80. STAT(8) of each; all three were #NUM! before.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_step_counts_windows_over_bin_starts() {
    let one = calc_func::value::CalcValue::number(1.0);
    let cases: [(&[u64], u64); 3] = [
        (&[0xc07a_c70b_397e_4bd0, 0xc015_dbc9_009b_5b80, 0x407b_83e6_c0d3_e624, 0x407b_ed7b_2438_2004, 0x408c_e617_7a4f_43cc], 0x407b_db55_e4d6_5392),
        (&[0xc085_69d5_1f85_34f4, 0xc076_7215_f36f_5770, 0x4058_d56e_742a_4bb0, 0x4080_c216_c222_7f1a, 0x408d_3083_be4f_91f9], 0x407a_65d8_209a_3b1e),
        (
            &[0xc07a_1466_c3a2_ac1a, 0x4051_8acb_be72_cd00, 0x4073_1a81_4a9e_4f9c, 0x407d_9108_7e1d_6faa, 0x4085_96f1_12a6_3d10, 0x408c_8aeb_e033_b2e8],
            0x406b_39b3_4e5e_14ec,
        ),
    ];
    for (times, expected) in cases {
        let timeline: Vec<f64> = times.iter().map(|&b| f64::from_bits(b)).collect();
        let values: Vec<f64> = (1..=timeline.len()).map(|i| i as f64).collect();
        let args = vec![col(&values), col(&timeline), calc_func::value::CalcValue::number(8.0), one.clone(), one.clone(), one.clone()];
        exact(call("FORECAST.ETS.STAT", args), f64::from_bits(expected));
    }
}

/// Excel 16.0.20625 (fzx1's recorded rows, dc-j9k.838/.839): a timeline gap of more than a million
/// steps (intervals of 8e-7 beside 130,889; 0.013 beside 12,978) leaves most of the grid missing, so
/// the missing-point rule answers #NUM!. We used to refuse these.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_million_slot_gap_is_num() {
    let values = [0xbe63_2e5a_2058_0029_u64, 0x40be_3914_7b23_0fc2, 0x403b_6d8a_73c9_fe30, 0xc083_b1b5_b9b4_b80f, 0x3e3a_1a7f_1cdf_75aa]
        .map(f64::from_bits);
    let timeline = [0x3e9d_ed3a_c183_8870_u64, 0x3eb4_fa65_07e6_8f4a, 0x40ff_f4ee_da7b_547f, 0x4016_dede_86b5_ae10, 0x3f44_03d3_7689_ebf0]
        .map(f64::from_bits);
    error(call("FORECAST.ETS.SEASONALITY", vec![col(&values), col(&timeline)]), Num);
    let grid = |rows: &[&[u64]]| {
        arr_values(rows.iter().map(|r| r.iter().map(|&b| calc_func::value::CalcValue::number(f64::from_bits(b))).collect()).collect())
    };
    let values = grid(&[
        &[0x3fb0_0409_37e8_fd9c, 0x3fa5_c164_17dc_aec5],
        &[0x4020_3f93_6c78_deb1, 0xc003_cdf9_a57f_643d],
        &[0xc0e5_9a0d_e491_9d52, 0xbf89_a97f_4a45_d2cc],
    ]);
    let timeline = grid(&[
        &[0xbff1_75a4_e9a4_86a0, 0xc098_4624_aa2f_763e, 0xbf90_54d1_774a_e09a],
        &[0xbfdf_550e_2683_331a, 0xbf6a_8b78_281b_b7d5, 0x40c9_58e1_7586_c922],
    ]);
    let target = calc_func::value::CalcValue::number(f64::from_bits(0x4059_0080_0000_0000));
    error(call("FORECAST.ETS", vec![target, values, timeline, calc_func::value::CalcValue::number(14.0)]), Num);
}

/// Excel 16.0.20625.20142, dc-j9k.68: the recovered five-lag peak can win
/// over a dominant two-lag spectral bin on whole-cycle harmonic power.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_compares_the_recovered_peak_with_the_dominant_bin() {
    let history = [
        0x3ff5_9c2d_e1bc_317e, 0xc007_30b7_8326_8347, 0x3fe1_f61d_5d36_a224, 0xbfa2_4052_7767_44b8,
        0x3fe0_98e4_d7a2_cdec, 0x4000_bc70_dacb_3f90, 0xbffd_d8d2_a710_20fc, 0x3fc9_6a5a_ef5a_a0c0,
        0xbfda_e8e7_a0ae_4100, 0x3ff0_ef1c_a148_4af2, 0x400c_6e7a_9c52_370e, 0xbff0_cfce_acae_0f3a,
        0x3fea_7295_b524_91fb, 0xbfee_c057_6392_28a4, 0xbfed_981d_b7e7_e738, 0x3f77_e0df_9ef7_9d00,
        0xbff9_2a27_e7cc_dbe9, 0x3ff8_3958_4e63_74c4, 0xbffb_9b11_1b30_2045,
    ].map(f64::from_bits);
    let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 5.0);
}

/// Excel 16.0.20625.20142, dc-j9k.68: the doubled window can confirm the
/// longer period when its strongest spectral competitor is its second harmonic.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_confirms_an_interior_peak_in_the_doubled_window() {
    let mut history = [
        0x4003_bea1_1997_f67c, 0xc001_e920_1ac9_dd73, 0xbff8_eff3_ba00_c83e, 0x4009_c205_089e_f35f,
        0x3ff8_193c_a2de_d907, 0xbff0_e056_e66a_9ab1, 0x3ff8_77a0_1a51_84bb, 0x3fab_8311_e0a7_47c0,
        0xbfe7_732d_76a4_a285, 0x3ff0_af3e_9a50_9ac8, 0x3ff1_6acd_1c37_c41b, 0xbfe9_7d19_db58_1dfe,
        0xbfed_c61d_ba23_3fc8, 0x3ff7_c0d2_4d04_e13a, 0xbffd_a9a0_d388_721e, 0x3fe4_4d8d_9d75_d936,
        0x4005_f756_2d44_901a, 0xbfdb_ed44_3383_973a, 0x3fcb_c2f3_84e2_f0f0, 0x3fe5_4be5_56bc_0b46,
        0xc008_029c_37cf_b0ed, 0xbfbc_2a8d_94be_8538, 0x3ff8_89d2_c15e_3587, 0xbfed_712c_3a2d_4c20,
        0xbff6_86d9_6911_dfa0,
    ].map(f64::from_bits);
    let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 6.0);
    // Lag 18 overtakes lag 13 in the doubled window, so the shorter period wins.
    history[1] = -0.5625;
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 3.0);
}

/// Adjacent Excel 16.0.20625.20142 readbacks distinguish the period-three
/// and period-five harmonic amplitudes on trailing whole cycles.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_keeps_the_sample_index_in_whole_cycle_power() {
    let mut history = [
        0x3fde_1b36_dfce_6238, 0x3ff0_ccca_4d24_0598, 0xbfef_e9b8_d33c_2b5f, 0x3ff8_144a_bc58_fb2e,
        0xbfee_970e_ae02_1ae0, 0xbfe2_5d71_8ac8_4970, 0x3ff7_b388_79fa_540b, 0xbff7_f9e0_9219_d804,
        0x3ff5_9c91_429c_884c, 0x3fdd_295a_5df8_a6f0, 0xbfe1_6080_d084_9d27, 0x3ffe_ce46_02fd_0ae7,
        0xbff2_fef9_1262_551c, 0xbf9a_e3e3_f7cc_6e80, 0xbff5_ddb5_4f4c_4b86, 0x3fe9_3a6b_97bb_5161,
        0x3ff9_ea01_38df_6234, 0xbff9_eaf9_6482_318f, 0xbfb8_c0e3_516e_d3a0, 0xbfe2_fdb6_13ca_c95e,
        0xbfb2_482b_bed0_0328, 0x3ff9_71cd_494a_88b6, 0xbff7_77ca_de57_1321, 0xbfbd_1fd8_88de_1b48,
        0xbfd2_aa8f_f0e1_6267, 0xbffb_25d9_9ce3_bf42, 0x3ff5_f9f1_71c2_d7ef, 0xbfed_3eb0_faa5_c99e,
        0x4003_09a7_cd97_c4ee, 0xbfeb_dbcf_a59a_e932, 0x3fd3_7cbc_de45_89e5,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 3.0);
    history[1] = f64::from_bits(0x3ff0_ccca_4d24_0599);
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 5.0);
}

/// Excel 16.0.20625.20142 chooses period five when the phase products
/// round through extended precision before entering the binary64 sums.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_rounds_each_harmonic_product_before_summing() {
    let history = [
        0x3ff2_1ac9_8de3_6cbc, 0x3fd6_abca_03a1_3e80, 0x3fea_d92a_0da5_8e5c, 0xbfd9_c1ae_2f02_0c57,
        0xbfe4_151d_87cd_cea8, 0x4000_e6c3_4ce3_b5ac, 0xbfba_b709_8492_ef72, 0x3fc0_3029_6f30_a514,
        0x3ff4_5349_d068_42fc, 0xc000_5530_3df5_fec8, 0xbfe2_6ad8_9dbb_0955, 0xbfe9_3c12_c120_db34,
        0xbfeb_fd97_cee5_3282, 0x4006_6cd1_27aa_f6ed, 0xbfeb_a951_2599_ebd9, 0x3fd5_46a9_6257_4a12,
        0xbffc_84f0_44c6_7330, 0xbfc6_e723_5189_c3f6, 0x4001_2da9_68c9_f508, 0xbfd9_3cc7_06fc_3db9,
        0x3ff8_a647_4736_0fb0,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 5.0);
}

/// Excel 16.0.20625.20142 keeps the seven-lag peak when the dominant
/// period-three bin already supplied a candidate and lost on harmonic amplitude.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_keeps_a_long_peak_after_direct_period_three_competition() {
    let history = [
        0xbfdf_bf04_7364_46b2, 0xbfed_ba1e_2c8a_eb54, 0x3feb_9ae2_f004_c42f, 0x3fdb_1626_924b_a307,
        0xbfed_6c18_431a_35ed, 0xbfd3_6d85_b814_c72c, 0x3fee_a951_5c54_f9b0, 0xbfe3_04b5_db13_c64a,
        0xbfe1_225c_966f_753a, 0x3feb_f625_b6a1_5205, 0x3feb_4b03_2fc2_5800, 0xbfe5_f254_2b81_ae2b,
        0x3f9e_ca32_be79_1334, 0x3fee_3683_db5f_b5e4, 0xbfeb_a81e_027d_1804, 0xbff0_6733_7794_077d,
        0x3fef_61cb_ab86_257a, 0x3fda_5787_43a7_76fc, 0xbfe3_53c6_6898_ada0, 0x3fd1_6781_e7b2_173c,
        0x3fd9_b220_fbbf_ad7f, 0xbfe1_d2b3_2f8e_a567, 0xbfe9_96a2_ab03_a598, 0x3ff2_6c23_bbd5_f4a6,
        0x3fdc_683c_25e4_c39e, 0xbfe4_102e_02cf_64f9, 0x3fce_897d_3b75_afe8, 0x3fea_02cc_54d0_a427,
        0xbfe3_825b_23ac_2d60, 0xbff0_3b2a_eac8_abae, 0x3fef_f12c_4a53_7f3e,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 7.0);
}

/// Excel 16.0.20625.20142 answers the six-lag spectral peak while the bin of
/// the eleven-lag cycle holds at most half the power of the bin of its
/// five-lag crest (sweep280 stats r13 f1: the same switch over a sweep of
/// the fundamental's amplitude).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_requires_spectral_support_for_competing_long_cycles() {
    let history = [
        0x3ff4_8b80_3afd_5a96, 0x3fdf_9e33_b5fc_e9a6, 0xbfe6_ae7f_cee3_e363, 0xbfee_f8a2_b5b0_bb10,
        0xbfc5_2957_dc73_6472, 0x3fe3_a57a_9dbd_a7e2, 0x3fdb_6e95_af07_ec16, 0xbfdf_0e3e_437b_c1d0,
        0xbfef_ecca_3d63_134a, 0xbfd6_f3ed_2195_3ad8, 0x3fea_b905_a89f_080c, 0x3ff4_b247_2823_869f,
        0x3fe0_501a_5de0_b0a2, 0xbfe6_6ee2_b750_eed4, 0xbfee_1723_3aff_0044, 0xbfc4_a046_df9e_f81f,
        0x3fe4_7ad3_c5dc_8b5d, 0x3fd9_d330_8a45_a086, 0xbfdf_9f7a_2946_8a62, 0xbfef_db04_fbe2_2ea8,
        0xbfd6_c6c8_5b0a_234a, 0x3fea_9d20_44b1_6698, 0x3ff4_ce31_4e8c_3aa4, 0x3fde_44cd_38d1_28f0,
        0xbfe6_a75f_458e_11a9, 0xbfef_7959_cd59_5c2c, 0xbfc4_b219_2bb1_d9ca, 0x3fe4_9d38_caf9_2cf6,
        0x3fdb_15a7_8d71_7e4e, 0xbfde_debb_0f6a_d798, 0xbfef_71de_5ebe_f93e, 0xbfd6_af76_c7fd_05b0,
        0x3fea_7f4f_78c6_f89a, 0x3ff4_c22e_a297_0064, 0x3fdf_3944_7014_3efe, 0xbfe7_123f_c635_b902,
        0xbfee_6272_28ed_6baf, 0xbfbe_d644_c5da_0c03, 0x3fe4_820d_9249_7e52, 0x3fdc_158a_47ba_9526,
        0xbfdf_1d5c_ec82_46ce, 0xbfef_7125_47a1_38ed, 0xbfd6_d77d_99d4_1e4a, 0x3fea_57a3_544b_c95e,
        0x3ff4_7d07_ece8_951e, 0x3fdf_bb4a_476b_2948, 0xbfe6_1cfb_eedf_2649, 0xbfef_5da4_71ba_37a5,
        0xbfc2_f3e2_d434_b5df, 0x3fe4_9b98_25e5_e254, 0x3fdb_253d_5c2c_ab0f, 0xbfdf_a3a2_ab35_d576,
        0xbff0_4403_888b_af49, 0xbfd7_2352_6320_b71c, 0x3fea_efa5_72c7_c4f6, 0x3ff4_ca4f_e2f9_7915,
        0x3fde_f5c4_b562_a33c,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 6.0);
}

/// Excel 16.0.20625.20142 keeps the long cycle when a separate bin
/// confirms the lower lag and the adjacent crest shifts toward it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_keeps_a_long_cycle_when_the_short_crest_moves() {
    let cases: &[(&[u64], f64)] = &[
        (&[
            0xbfdf_dd8c_9bbb_e1f8, 0x3fe0_3552_e910_6035, 0x3fea_0b8c_c225_33a5, 0xbfd6_57ee_7d7f_c020,
            0xbff5_3fc2_3a7e_5dd6, 0xbfe2_adcc_5034_5180, 0x3fee_7426_22fc_5a2c, 0x3fef_a8c9_1467_5ad6,
            0xbfb6_237a_5037_ee01, 0xbfdd_a588_fd0a_655c, 0x3fdf_f644_e4a8_2a92, 0x3fec_b71d_748e_4633,
            0xbfd2_9d09_6d33_0dcc, 0xbff3_b8fd_b199_652c, 0xbfd7_8642_cac5_11c6, 0x3ff0_7461_3b3b_af27,
            0x3ff1_79ea_91e1_790f, 0xbfa8_2ddd_7260_c070, 0xbfd4_7603_fe0f_bafc, 0x3fe3_3ec2_50cf_2070,
            0x3fef_14ba_34b1_6718, 0xbfcf_5897_c9ea_597f, 0xbff3_4283_fe5c_29e3, 0xbfd1_45c4_8fa7_a562,
            0x3ff2_ecec_7da8_9b59, 0x3ff2_a0f6_799e_d662, 0x3fc2_3fad_5d22_2831, 0xbfcd_fbcb_924e_d1f8,
            0x3fe4_3f86_dffc_cfe0, 0x3ff1_db9c_d3ef_10a1, 0xbfbf_0d9a_1a5d_bbb8, 0xbff1_7c64_2d2f_f19a,
            0xbfc6_de19_434f_a858, 0x3ff3_9114_b85c_c743, 0x3ff5_2eba_fbae_8e10, 0x3fc6_208e_a98e_103f,
            0xbfc2_ceb9_d58c_2d6c, 0x3fea_acde_bb04_a698, 0x3ff3_1d2f_fa57_41c2, 0xbfb3_5d82_1f2c_1c28,
            0xbfef_2ae7_4cb2_9369, 0xbfc5_1ca5_36de_cf74,
        ], 9.0),
        (&[
            0xbff6_e284_a048_4553, 0x3f91_67cb_0ea6_680b, 0x3ff6_f384_cbf6_4a19, 0x3fdd_5789_4521_0520,
            0xbfea_ac09_93dc_121c, 0xbfb3_c424_67a7_2884, 0x3ff0_8bb6_932c_8458, 0x3fe3_f5b6_b46f_3642,
            0xbff1_3a8d_d81c_92cf, 0xbffd_8189_7166_8059, 0xbfcd_d8ed_b5db_1592, 0x3ff5_c95d_2cba_8106,
            0x3fe4_a893_5e2a_1f19, 0xbfe8_3139_44fa_9a0d, 0xbfc3_ae61_a43d_2b8b, 0x3ff0_e961_bc73_0824,
            0x3fed_55c0_f5af_150a, 0xbfed_816d_5fdd_d3bc, 0xbff7_f676_c47d_8e05, 0xbf9b_3fa8_4c0b_2f84,
            0x3ff9_2c23_47bb_a855, 0x3fef_0dfd_3687_e46a, 0xbfe1_a16d_0f4a_26bc, 0xbfc1_7633_61b6_1f9a,
            0x3ff2_59f0_3a7e_a025, 0x3fee_2146_4860_c234, 0xbff1_2237_7dd6_a6e4, 0xbffb_5a3e_95da_32e4,
            0x3fd4_1345_896c_0856, 0x3ff1_9414_254c_1301, 0x3fe9_7639_f5dd_23cc, 0xbfde_f84d_57db_cd49,
            0xbfc0_2906_97a2_1efb, 0x3ff6_2eb2_9392_6c70, 0x3ff2_5b56_f8c2_e080, 0xbfec_8415_afce_6c7c,
            0xbff6_47ff_71e7_40ac, 0xbfb2_35f2_8e02_b468, 0x3ff4_f3bb_0d53_78a6, 0x3fed_26e3_d3e5_f262,
            0xbfe5_b3db_33a3_d72a,
        ], 5.0),
    ];
    for &(words, expected) in cases {
        let history: Vec<_> = words.iter().copied().map(f64::from_bits).collect();
        let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), expected);
    }
}

/// Excel 16.0.20625.20142 selects the independently supported period four
/// when the strongest spectral bin belongs to the second harmonic of period nine.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_keeps_a_separately_supported_lower_lag() {
    let history = [
        0xbfef_4034_99fa_e574, 0xbff1_bc86_4990_e72d, 0x3fab_1b1b_a67a_651a, 0x3ff2_d939_236a_f923,
        0x3fc2_bae4_3a64_b530, 0xbfe0_837e_3846_f092, 0xbfdf_ef64_eb8f_0efd, 0x3fe6_3704_935c_7618,
        0x3fea_4cc3_ce44_ac06, 0xbff2_353f_bebb_371c, 0xbff1_cc59_56fc_22bb, 0x3fb4_4280_a14c_e2d0,
        0x3ff4_6e62_f828_398b, 0x3fc5_8561_d7fc_3c72, 0xbfe4_5372_aec1_ffd3, 0xbfe6_e548_9b15_4f9e,
        0x3fed_6b22_cff3_784b, 0x3fe4_6068_1fc4_b227, 0xbff4_8812_6b93_a093, 0xbfec_1901_201d_067a,
        0x3fdf_7283_edf0_a86e, 0x3ff1_b833_bf2c_7dbb, 0x3fbc_4699_630e_2cb4, 0xbfe5_ba88_799c_5c57,
        0xbfdf_51b8_06b5_a5e6, 0x3fec_abed_c212_97f2, 0x3fd4_240a_acb6_a860, 0xbff2_5a98_96e5_01e0,
        0xbff4_2f70_3f01_63c3, 0x3fb8_e8f9_b421_5417, 0x3ff2_056b_ea8b_0df1, 0x3fc1_8038_b2ae_987e,
        0xbfe0_dafb_ad0e_e365, 0xbfe2_d00e_d19a_06a8, 0x3fea_5e93_2974_09b5, 0x3fc5_1e1a_610f_b502,
        0xbfe1_1bba_2279_d733, 0xbff1_c96e_c26d_abee, 0x3fd7_0a86_ebce_d45e, 0x3ff0_94cc_0f5c_cc7a,
        0x3fe3_1202_38e6_d7a8, 0xbfe8_c768_19c6_00c4, 0xbfd9_066c_c5b2_1b13, 0x3fd5_c5ee_7134_1425,
        0x3fe2_242b_d6a1_58fb, 0xbfe6_53d2_c42e_d1c4, 0xbff5_b379_8a4c_9180, 0x3fca_c512_ebf7_0cf4,
        0x3feb_b4d7_2650_5846, 0x3fe2_3ca9_b84c_977c, 0xbfc5_8638_70ed_07f8, 0xbfd2_da86_7e43_6f0a,
        0x3fd8_46d2_d1bb_246c, 0x3fe1_0d38_153b_e88b, 0xbfec_2c33_bf21_69fb, 0xbff0_eac1_936f_0f77,
        0xbfcf_f226_4486_1b38, 0x3ff3_cb13_afa2_efe3, 0x3fcf_36f6_2bd5_d95f, 0xbfe6_d0cb_70b4_2e6f,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 4.0);
}

/// Excel 16.0.20625.20142 keeps period eleven when its own spectral
/// bin exceeds half the runner-up power and the later crest supports it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_keeps_a_confirmed_eleven_lag_cycle() {
    let history = [
        0x3fee_ba26_cb31_f02e, 0xbfd1_2542_f451_d6fd, 0xbff1_0b22_26fa_a892, 0xbfd1_eef5_3920_052a,
        0x3fc6_d406_a6d2_7c93, 0x3fe3_4d06_8117_5b6e, 0x3fb3_bf4b_0301_4328, 0xbfeb_44d7_6adb_2192,
        0xbfe4_2bf3_49e9_209a, 0x3fce_9dc5_b0b2_8682, 0x3ff7_d55e_3d7d_c56a, 0x3ff4_073a_c22e_7cd8,
        0x3fcc_1209_21b0_63ff, 0xbff1_3667_6a94_4826, 0xbfed_5e33_0e6d_bd1f, 0x3fcb_4150_f0bb_cbba,
        0x3fdb_87dc_b121_e734, 0xbfb9_9662_31ef_8d00, 0xbfe8_a339_3dbd_5cf5, 0xbfe7_16d2_0452_cfc8,
        0x3fc6_61ce_eb6e_e5c4, 0x3ff1_5001_5a6f_c344, 0x3ff4_8e49_4979_e16a, 0xbf9b_07af_3d94_c040,
        0xbfe8_cd29_06fe_d365, 0xbfeb_98e0_3d5c_d8cd, 0x3fa5_f708_5cab_b3f8, 0x3fbd_b149_0a88_b604,
        0x3fd5_2ce1_e203_2ea4, 0xbfe1_7a07_4130_7aa6, 0xbff1_7425_5f55_b55f, 0xbfcf_f212_da05_a7f3,
        0x3ff2_bf70_61a9_dcff, 0x3ff9_b628_c233_d5ec, 0x3fdd_a602_06b0_d4ac, 0xbfe4_4507_7f06_1fd3,
        0xbff0_0a98_c608_55bd, 0xbfd6_eb1e_fedc_9100, 0x3fda_477a_e278_febc, 0x3fc7_c10f_a5e2_4e30,
        0xbfe7_e468_22c6_4334, 0xbfe1_bb5e_1348_8428, 0xbfd2_71c1_614d_c001, 0x3fe7_44e0_53fb_8a15,
        0x3ff3_775e_3135_42cc, 0x3fe9_eaa3_41c3_bc4f, 0xbfe2_d920_37e4_92b5, 0xbfee_f362_cd6e_611a,
        0xbfd8_93af_3949_3c1f, 0x3fc6_685f_3dd5_a2bd, 0x3fd3_f416_44e5_e789, 0xbfca_47e9_2817_3cbe,
        0xbfe4_7fa5_4f5e_f9d0, 0xbfe0_487d_76be_453b,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 11.0);
}

/// Excel 16.0.20625.20142 discards displaced short cycles whose full
/// crest lies outside the permitted lag or whose doubled window fails.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_period_four_requires_confirmation_when_the_crest_is_displaced() {
    let histories: &[&[u64]] = &[
        &[
            0xbfd0_686e_b76c_8278, 0xbfee_1152_417b_198a, 0x3fea_59ca_b213_33eb, 0x4001_4f69_d2ba_f9d0,
            0xc000_a92a_028a_1e9c, 0xbfe7_7584_968c_78e3, 0x3fe1_d9ec_98c1_3bc1, 0x3ff6_63d6_ae48_ad17,
            0xbfec_8d64_e9b8_f2ca, 0x3fa5_442e_4640_32d0, 0x4007_e614_7a42_0779, 0x3fd5_622c_a551_0046,
            0xbffd_7b28_ad65_fac0,
        ],
        &[
            0x3fa5_f566_34e4_7828, 0x3fd8_1466_914e_70ee, 0xbfc4_e1b5_99c5_a091, 0x3fc6_f2c6_3d4a_6a59,
            0xbfe1_8690_f8e4_27de, 0x3fbb_25d2_e677_91c5, 0x3fe4_d722_d440_718c, 0x3fd5_d8ad_51aa_efe7,
            0xbfe8_fbdf_46b1_edb2, 0xbfe1_f9a1_f112_e178, 0x3f9f_3102_4721_ded4, 0x3fef_8fdc_199c_e57c,
            0x3fc4_78b3_67dc_b5d1, 0xbfdd_b767_8d57_276e, 0xbfcf_3786_3695_0600, 0x3fe1_ac72_2ec6_5d7a,
            0x3fc2_c912_bdab_9f89,
        ],
        &[
            0xbf84_61a0_9fc3_5ac0, 0xbfae_4ffd_6fc9_5590, 0xbfb7_0cd0_af68_5604, 0x3fd4_412c_70b0_62c2,
            0xbfc0_d283_1bc6_f52b, 0xbfaa_b466_0b8e_aa46, 0x3fd5_71c0_0492_5d2c, 0x3fc5_7c64_083b_1731,
            0xbfe5_9dfa_78d6_d7b0, 0xbfe4_d290_c54c_c927, 0x3fc4_2af4_9ec7_bfac, 0x3fee_34e1_32ca_b0b2,
            0xbfb0_1925_69e9_acdf, 0xbfe8_ee3c_1b66_f9f7, 0xbfde_8357_0671_22cd, 0x3fe4_5b33_ad2a_7615,
            0x3fde_fc2e_4ee7_7a92,
        ],
    ];
    for &words in histories {
        let history: Vec<_> = words.iter().copied().map(f64::from_bits).collect();
        let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 0.0);
    }
}

/// Excel 16.0.20625.20142 distinguishes a bin at period five from
/// a bin between four and five when the peak is at lag four.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_short_cycle_uses_the_unrounded_bin_period() {
    let cases: &[(&[u64], f64)] = &[
        (&[
            0xbfd1_b182_4f52_e2d4, 0xbff7_40cd_1e31_1f05, 0xbfcd_6195_23b0_87d0, 0xbfcc_a89f_c033_0ca8,
            0x3fe5_44b2_0489_a6b5, 0xbff4_598d_b7ff_a55d, 0x3fa7_88b9_056c_e760, 0x3fdb_136f_768f_50d2,
            0x3ff4_717c_c7e1_902e, 0x3fda_f155_3666_e49a, 0xbff0_c750_7463_af91, 0xbfe0_5da8_e58a_06fe,
            0x3fdb_4c45_9c95_a5ee, 0x3fdb_04ba_e4b3_6c91, 0xc003_78c7_62e9_1c03,
        ], 0.0),
        (&[
            0xbfd2_d47b_d417_7635, 0xbff7_1423_0a70_8e19, 0xbfd0_7d3f_15d4_7609, 0xbfca_d2eb_cd81_7538,
            0x3fe4_e03d_b0b1_5f3b, 0xbff3_ffa0_4532_571d, 0x3fa5_023f_b875_5293, 0x3fdb_abd9_4e89_4ad3,
            0x3ff5_2986_e626_7cd2, 0x3fda_144a_b47f_0959, 0xbff0_d888_f317_a774, 0xbfe0_96c2_5290_bf24,
            0x3fdb_4803_fe84_994d, 0x3fdb_9b8d_907b_99ca, 0xc003_80a5_b7d0_91ac,
        ], 5.0),
        (&[
            0x3ff5_a309_ad8f_e55f, 0xbfe6_e63e_0f59_bb05, 0xbfeb_7adb_5f88_0a7b, 0x3fec_59f5_6664_1017,
            0x3ffc_6422_4cf2_3588, 0x3fee_4ce2_b462_2fa7, 0xbfef_0890_a71b_542c, 0x3ff0_2d5a_37d8_acab,
            0x3ffe_c0db_13ab_1e31, 0x4001_07e6_4a41_bd2e, 0x3fec_06fe_c884_a672, 0x3fd5_2b31_7341_5ce2,
            0x4000_937c_52c3_ba91, 0x3fe1_88d9_4c05_2e7d,
        ], 4.0),
        (&[
            0x3fdd_be78_158b_97ef, 0xbfe1_4556_dc5a_75a2, 0x3fe8_35cb_dc69_820d, 0x3fd7_6757_3c0c_e611,
            0x3ff1_03cb_4bf9_ffb9, 0x3fb3_a269_f0a2_c849, 0xbfe2_0bb6_5653_19a0, 0xbfc1_5ad6_243d_a009,
            0x3fd1_a20c_3fee_6e2e, 0x3fe1_0327_2bc9_c571, 0xc007_5986_7c77_d165, 0xbfd6_74ce_09ca_6024,
            0xbff4_a233_38d5_a33e, 0xbfd4_d947_3fa5_da95, 0xc008_96f8_c1e1_6619,
        ], 4.0),
    ];
    for &(words, expected) in cases {
        let history: Vec<_> = words.iter().copied().map(f64::from_bits).collect();
        let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), expected);
    }
}

/// Excel 16.0.20625.20142 confirms the six-lag cycle at a doubled-window
/// crest where the normalization factors change the last bit of the ranking.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_checks_doubled_peak_with_combined_normalization() {
    let history = [
        0xc01c_6597_197e_0000, 0xc013_17e6_5348_0000, 0x4029_3767_29b2_8000, 0x3fdf_ce0d_0480_0000,
        0xc033_555e_0637_4000, 0x4016_eb58_62fe_0000, 0x4002_fad4_b55c_0000, 0xc002_f60e_f350_0000,
        0x4033_77d6_7010_8000, 0x4012_3ef7_def8_0000, 0xc029_d63d_8354_0000, 0x4024_10d4_1c97_0000,
        0xc01b_ffa1_e7f2_0000, 0xc019_1144_3a7c_0000, 0x401a_59ea_ed42_0000, 0x4018_1b44_2840_0000,
        0xc01a_3e26_8442_0000, 0xbff5_3b6f_49c0_0000, 0x4021_69f1_096c_0000, 0xc022_f358_c50f_0000,
        0x4020_28c6_46f3_0000, 0x4033_bcd2_64ec_8000, 0xc036_75e0_7acb_0001, 0xc032_a088_7de7_8000,
        0x402b_9b31_7424_0000,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 6.0);
}

/// Excel 16.0.20625.20142 rejects this near-cutoff six-lag candidate.
/// The accumulated energy of the standardized values changes the comparison.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_checks_the_standardized_energy_at_the_peak_cutoff() {
    let history = [
        0x4058_028b_c55f_676e, 0xc051_8000_0000_0000, 0xc038_0000_0000_0000, 0x4054_0000_0000_0000,
        0x4042_0000_0000_0000, 0xc03e_0000_0000_0000, 0x4024_0000_0000_0000, 0xc044_0000_0000_0000,
        0xc040_0000_0000_0000, 0x4051_8000_0000_0000, 0xc032_0000_0000_0000, 0xc068_028b_c55f_676e,
        0x4048_0000_0000_0000, 0xc000_0000_0000_0000, 0xc034_0000_0000_0000, 0x4045_0000_0000_0000,
        0x4047_0000_0000_0000, 0xc04e_0000_0000_0000, 0xc018_0000_0000_0000, 0xc02c_0000_0000_0000,
        0xc030_0000_0000_0000, 0xc028_0000_0000_0000, 0x4058_028b_c55f_676e, 0x4048_0000_0000_0000,
        0xc042_0000_0000_0000,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 3.0);
}

/// Excel 16.0.20625.20142 keeps period four at this adjacent-input
/// boundary, where standardizing the deviations changes the crest order.
/// Open since the raw-moment detrending (dc-9ikqp, lane cbn1): u4 = u9 exactly under the centred
/// form, and the raw-moment residuals tip the standardized crest at lag 9 one ulp above lag 4, so
/// we answer 0. That detrending gains 107 and loses 21 SEASONALITY bank rows; this measured row is
/// the one loss outside the bank. Kept as a sentinel with Excel's answer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[ignore = "Excel 4 at an exact crest tie the raw-moment detrending tips; dc-9ikqp owns it"]
fn ets_displaced_period_four_checks_standardized_crests() {
    let history = [
        0x4007_b2a3_def7_0765, 0x3fdf_b011_d6b4_0fd0, 0x3ff9_dd7e_a5a9_628a, 0x3fd2_4d25_aeff_0956,
        0x4004_e5cf_c31a_1462, 0xbfd0_0e91_c051_be1e, 0x3f90_1f4e_18a8_5590, 0x3fd6_efc4_89e0_d862,
        0x3ff0_aee2_c656_c3b6, 0xbfd0_91ba_2f4b_bf26, 0xbff5_1dd8_5d44_8067, 0xbfea_fa43_2c6a_8ada,
        0xbfda_9ab1_a8f8_0116, 0x3fe4_1b5f_eeb2_8abc, 0xbfeb_5e80_298d_0cb7,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 4.0);
}

/// The detrending behind the automatic period uses raw moment sums (dc-9ikqp, lane cbn1): two
/// recorded 24-point histories that differ only in the last bits of their second value sit on
/// either side of an exact tie in the autocorrelation's tail slope; Excel 16.0.20625 answers 5 and
/// 0, and the centred detrending gave 0 and 5.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_detrends_with_raw_moment_sums() {
    let rest = [
        0x4017_0000_0000_0000_u64, 0x4016_0000_0000_0000, 0x401c_0000_431b_de83, 0x4021_0000_0000_0000,
        0x4021_8000_0000_0000, 0x4025_8000_0000_0000, 0x4025_0000_0000_0000, 0x4028_0000_0000_0000,
        0x402b_0000_0000_0000, 0x402b_8000_0000_0000, 0x402f_8000_0000_0000, 0x402f_0000_0000_0000,
        0x4031_0000_0000_0000, 0x4032_8000_0000_0000, 0x4032_c000_0000_0000, 0x4034_c000_0000_0000,
        0x4034_8000_0000_0000, 0x4036_0000_0000_0000, 0x4037_8000_0000_0000, 0x4037_c000_0000_0000,
        0x4039_c000_0000_0000, 0x4039_8000_0000_0000,
    ];
    let timeline: Vec<_> = (1..=24).map(f64::from).collect();
    for (second, period) in [(0x4011_292a_809c_b956_u64, 5.0), (0x4011_292a_809c_b94f, 0.0)] {
        let history: Vec<f64> =
            [0x400c_0000_0000_0000_u64, second].into_iter().chain(rest).map(f64::from_bits).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), period);
    }
}

/// Excel 16.0.20625.20142 includes the wider competing window when
/// checking the second autocorrelation crest of the period-three candidate.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_period_three_checks_the_doubled_competing_window() {
    let history = [
        0xbfd3_54c7_c7e8_1b50, 0xbfdb_1dea_4b83_aa0e, 0x3ff6_3a35_91cb_5382, 0x3ff0_f408_bf52_20f4,
        0xbfec_1dd3_0781_8258, 0x3fb3_9fec_1559_eafc, 0x3fec_c54f_41ec_e4ed, 0xbfe9_14c5_bdaf_b109,
        0xbff7_e5a7_930e_d004, 0x3fe1_aa68_6107_7b3b, 0x3fc5_19c9_12c8_6dc2, 0xbff6_0c74_97a5_beb9,
        0xbfbd_bd5c_e35f_5ac6, 0x3ff9_4b18_27a6_f080, 0x3fc4_77dd_60d4_4613, 0xbfdd_5144_a395_10ea,
        0x3ff8_0305_2b8c_64ac, 0x3fed_98da_8bf8_d33c, 0xbff5_f1f6_02b6_6e3d, 0xbfda_2f4e_dd11_fb38,
        0x3fe8_121c_180b_9e16, 0xbfee_f2ca_5e58_ce12, 0xbff8_4b9b_b05b_21f8,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 0.0);
}

/// Excel 16.0.20625.20142 keeps period three when standardizing the
/// deviations puts the borderline lag-six correlation back at the cutoff.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_period_six_cutoff_accounts_for_standardizing_deviations() {
    let history = [
        0x4020_0000_0000_0000, 0x401c_ec4e_af1d_b0a2, 0x3ff0_0000_0000_0000, 0xc018_0000_0000_0000,
        0xc020_0000_0000_0000, 0xc000_0000_0000_0000, 0xc02c_ec4e_af1d_b0a2, 0xc03e_0000_0000_0000,
        0x4037_0000_0000_0000, 0x4035_0000_0000_0000, 0xc024_0000_0000_0000, 0x401c_ec4e_af1d_b0a2,
        0x4038_0000_0000_0000, 0xc035_0000_0000_0000, 0xc022_0000_0000_0000, 0x4041_8000_0000_0000,
        0xc030_0000_0000_0000, 0xc034_0000_0000_0000, 0x4014_0000_0000_0000, 0xc034_0000_0000_0000,
        0x4032_0000_0000_0000, 0x4044_0000_0000_0000, 0xc028_0000_0000_0000, 0xc041_8000_0000_0000,
        0x402c_0000_0000_0000,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 3.0);
}

/// Excel 16.0.20625.20142 chooses period three at an exact lag-six correlation of 9/20.
/// The zero mean and zero linear trend make the lag product sum and variance exact.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_period_six_requires_correlation_above_the_cutoff() {
    let mut history = [
        -13.0, -45.0, 43.0, 43.0, 17.0, -24.0, 18.0, -86.0, -17.0, 26.0, 14.0, -15.0, 43.0, 22.0,
        -51.0, 21.0, 45.0, -6.0, -13.0, 13.0, -41.0, 2.0, 29.0, -9.0, -16.0,
    ];
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 3.0);
    let above_cutoff = f64::from_bits(43.0_f64.to_bits() - 128);
    history[2] = above_cutoff;
    history[7] = -2.0 * above_cutoff;
    history[12] = above_cutoff;
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 6.0);
    let doubled = [
        10.0, 24.0, 1.0, -6.0, -8.0, -7.0, -20.0, -30.0, 23.0, 21.0, -10.0, -1.0, 10.0, -27.0,
        -8.0, 35.0, -16.0, -20.0, 16.0, -20.0, 18.0, 46.0, -8.0, -35.0, 12.0,
    ];
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&doubled), col(&timeline)]), 3.0);
}

/// Excel 20527 automatic periods from twenty points (eng23 probe_B2: history B at 24 points from
/// its third value, and at 30 points): the dominant-bin test on the periodogram tapered over
/// floor(n/10) points at each end by 0.5 (1 - cos(pi (j + 1/2) / L)); at 24 points from the first
/// value the bin is not dominant and the answer is 0 (ets_seasonality_follows_the_strongest_frequency).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_from_twenty_points_tapers_the_ends() {
    let cases: [(f64, &[f64]); 2] = [
        (2.0, &[3.75, 5.75, 5.5, 7.0, 8.5, 8.75, 10.75, 10.5, 12.0, 13.5, 13.75, 15.75, 15.5, 17.0, 18.5, 18.75, 20.75, 20.5, 22.0, 23.5, 23.75, 25.75, 25.5, 27.0]),
        (2.0, &[2.0, 3.5, 3.75, 5.75, 5.5, 7.0, 8.5, 8.75, 10.75, 10.5, 12.0, 13.5, 13.75, 15.75, 15.5, 17.0, 18.5, 18.75, 20.75, 20.5, 22.0, 23.5, 23.75, 25.75, 25.5, 27.0, 28.5, 28.75, 30.75, 30.5]),
    ];
    for (expected, history) in cases {
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(history), col(&timeline)]), expected);
    }
}

/// Excel 20527 reports period 8 for dcj9k_r39_ets!D564, where the strongest
/// spectral bin stands out from the full spectrum without dominating the second bin.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_accepts_a_spectral_outlier() {
    let mut history = [
        -3.0, 13.375, -12.625, -5.5, -6.375, -12.625, -13.125, -5.625, -12.75, 3.875, 6.625,
        1.125, -17.625, -10.25, -7.75, -5.375, -1.75, -0.625, -10.0, -22.625, -29.25, -31.0,
        -29.0, -22.625,
    ];
    let timeline: Vec<f64> = (1..=history.len()).map(|value| value as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 8.0);
    history[13] += 1.0;
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 0.0);
}

/// Excel 20625 reports period 11 for the sx1 outlier row at batches[15][29].
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_validates_the_longer_period_of_a_spectral_outlier() {
    let history = [
        0x3fe4e697a74d9098, 0x3ff0ec6ac35068de, 0xbff155313cb79346, 0x3fecaf93708a529f,
        0x3ff8c9bcf401a0d8, 0xbfe35ffc226d5b7c, 0xbff3d1eb3e0bb67a, 0xbffc78b7967c3a1c,
        0xbfd3701b13a7f976, 0x3ff550f4f7bcea32, 0x40035035f929cdd2, 0xbfe4e0e3ed62828d,
        0xbf949bfe7f58a2c0, 0xbfe0b091ce12544e, 0x3fffcdc3f00c4d27, 0x3fd216f8b750cb9c,
        0xbff32c08ba4ae7a8, 0xbfe83e60e676b30c, 0xbff78953e3b99fbe, 0xbff952cd9415f8d4,
        0x400768d8afd3f304, 0x40027f36537c24ae, 0xbff68cd1a323bbb4, 0xbfd6296bc2ce2630,
        0xc0001e16a6a2234e, 0x3fe454522b89033c, 0x3ffff299ca8c1c13, 0x3fa50c8778861a10,
    ].map(f64::from_bits);
    let timeline: Vec<f64> = (1..=history.len()).map(|value| value as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 11.0);
}

/// Excel 20527 AUTOPERIOD seasonality detector (dc-iuwct.56): two-segment
/// piecewise-linear ACF hills compared against flanking slope, short-period tail
/// slope checks (p = 3, 4, 5), and raw-series fundamental tie-breaking across
/// sx1 discrepancy cases and oracle corpus dcj9k_r39_ets!D630.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_autoperiod_hills_and_tie_break() {
    let cases: [(f64, &[u64]); 6] = [
        // sx1/run3-ets-acf-raw.jsonl batches[10][116] (n=21, Excel=4)
        (
            4.0,
            &[
                0x3f6bc8a8bf3f7ce0, 0xbfd28f6ed63a07d0, 0xbff4b6c1fd72d04a, 0xbfff3962065d774f,
                0x3fb3321784c8d86a, 0x3ff01592cfd65474, 0xbff715dcb8f52696, 0xc0027f9e7d14289b,
                0x3fcb1c592a68f29f, 0xbfcd5170361491ce, 0x3fe6026f4e35f596, 0xbff2510ad5c2090d,
                0x3fee2ef3eae27a04, 0xbfcac3e1a82c2c44, 0x3fbfed24d32fc918, 0xbfd1b38c60f103e9,
                0x40007330946176d5, 0xbfca310914589c05, 0xbff1b15ded06c3d6, 0x3fe74c4198d6f4ae,
                0x3ff96e5359080fe1,
            ],
        ),
        // sx1/run2-ets-boundary-raw.jsonl batches[5][162] (n=18, Excel=0)
        (
            0.0,
            &[
                0x3fb1f1323bb84580, 0x4014b282c1844fc4, 0xc02ebf148451e2b7, 0x401ec5edd192a688,
                0xc01f000000000003, 0x3fedd091736acbc0, 0xc01d01d6f75c3a8e, 0x3fe26be9f3dd81b8,
                0xc02ea3e26477708a, 0xc0058f8991ddc228, 0x4019cd7d3e7bb037, 0x400bfc5211478ae5,
                0xc034b17b7464a9a2, 0xc020400000000001, 0x4033317b7464a9a2, 0xc0213f148451e2b7,
                0xc032f35f4f9eec0f, 0x4024e3e26477708b,
            ],
        ),
        // sx1/run2-ets-outlier-raw.jsonl batches[12][9] (n=26, Excel=0)
        (
            0.0,
            &[
                0x3f128867effff800, 0xc007eee6d9d92fa9, 0xc0034af4366dfa6c, 0x3fcd48d49a0ba12a,
                0xbffd071d4a3ea545, 0xbfe08567b12fd981, 0x3fec0e1b97fec966, 0x4002b84b1621add7,
                0x3ffc337def16df09, 0x3ff28d852cce0dbc, 0x40009686739a8896, 0xbffb110bd2b13c6b,
                0xc000a2f375f60fd9, 0xbff495e03d1c0418, 0xbffe5443da879c68, 0xbff2780302d93edd,
                0xbfbcb32f5bd74b64, 0xbff06a250a9e7540, 0x4005d0abc53a2d8a, 0x4008ad69a8d7124b,
                0x4002b91c809f4048, 0x3ff405c8a8d4a63e, 0x3fe7d04c36153a9d, 0x3ff5bab70e6884f8,
                0x3fe4565a89751e9b, 0xbfb1f513b296d5d4,
            ],
        ),
        // sx1/run4-ets-phase-replies.jsonl $[1].rows[136] (n=14, Excel=4)
        (
            4.0,
            &[
                0x3f5c79e5d7e23f80, 0xbfe116b105a328a9, 0xbfe66549e5e806ab, 0x3fdb0a1c289cf581,
                0x3ffb25a87cde5cf1, 0x3fd404eb904c2d9f, 0xbff6b3eeab166bf9, 0xbf898f3132fddc8c,
                0x3fea33220e860f51, 0xbfc45d09c941b47a, 0xbfdc221b00580415, 0xbf99ecefd5b5d520,
                0x3f788ef8a1b3aec0, 0x3f9f8f55d8ed295c,
            ],
        ),
        // sx1/run2-ets-outlier-raw.jsonl batches[3][170] (n=21, Excel=4, zero-left-flank + [A..B] peak)
        (
            4.0,
            &[
                0x3fe3f9d30e82a61b, 0xbfc34659335b12f8, 0xbfb80eb112768f98, 0xbfead97616c3b579,
                0x3f8940bf91b28000, 0x400159b234512a30, 0x3ff360731819c264, 0xc000877f160280b0,
                0xc002a9b8533a07b6, 0x3fd0fb71a649f918, 0x400a3ad33ea4fe88, 0xbfeed0dde71332cb,
                0xc00339b7fa3c6524, 0xbfec8d08542251d8, 0x400b1f29d38d2187, 0x3ffb299c65f0bee2,
                0xc00367fd1ee6ecad, 0xc0003655fc479974, 0x3ff19a1af4315d79, 0x4009f41f1ea5368d,
                0x400199b5cf57576a,
            ],
        ),
        // sx1/run3-ets-acf-raw.jsonl batches[6][60] (n=16, Excel=3, short-window p=3)
        (
            3.0,
            &[
                0x3fef66fe15e23878, 0x3ff0c048fe453a7a, 0xc00a2a164e0c9972, 0x3fef5aa81e882ade,
                0x3ffee99756430f53, 0xbfe9efad647a1e28, 0xbfed2e522c10648d, 0x3ff4b400bce1f14f,
                0x3ff10d4e16e4ff18, 0xbffacd0f4aa00cb5, 0x3fb46cc30c2ec43c, 0x3ffa8bb78efe44a1,
                0xbff9c86e7de715a5, 0xbff698c149813666, 0x3ff31d6ec9515500, 0x3fecd17e72bcb1b7,
            ],
        ),
    ];
    for (expected, bits) in cases {
        let history: Vec<f64> = bits.iter().map(|&b| f64::from_bits(b)).collect();
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), expected);
    }
    // Oracle corpus dcj9k_r39_ets!D630 (n=18, Excel=0; u[5] <= u[6] rejects lag 4).
    let d630 = [
        -4.625, 11.5, -12.875, 0.5, -7.75, 8.125, -9.75, -5.75, -10.625, 2.0, 0.125, 1.0, -13.5,
        -8.125, 12.0, -6.125, -12.625, 5.75,
    ];
    let timeline: Vec<f64> = (1..=d630.len()).map(|v| v as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&d630), col(&timeline)]), 0.0);
}

/// Excel 20527 / 20625 AUTOPERIOD two-regime spectral competition, short-window
/// p=3/4/5 validation, R-1 right-padding trim, doubled-cycle tail rescue, and
/// valley subharmonic recovery (Carbon cb24, dc-j9k.68): 12 sx1 bank cases and
/// 2 live Touchstone 16.0.20625.20108 controls that failed before the five rules.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_cb24_five_rules_match_excel() {
    let cases: [(f64, &[u64]); 14] = [
        // sx1/run2-ets-outlier-raw.jsonl batches[17][74] (n=32, Excel=3, before=4)
        (
            3.0,
            &[
                0xbfc79d977aa1d008, 0xbfe56b57c1eaafee, 0x400232bfadb41be0, 0x3ffcf43c25af5940,
                0xbfeea969c08ead00, 0x3fd6d5dec0a48fac, 0x400750e772b9a613, 0x3fd684da07e2307b,
                0xc0081e10759df347, 0xbfeede9ece17fbdc, 0xbfcd321c3ae2a4e6, 0xc001329236024185,
                0xc003c9b2c3dc6f73, 0x3fec03137ba02eca, 0x3fcd3cb16cc1f758, 0xbffe66d14ddb7194,
                0xbff7372c79bee4fc, 0x3fe82a7a17708a8c, 0xc001fb929c59602e, 0xc004bd0db9c70840,
                0xbfe1bd305fe74974, 0xbff3b06e6673509a, 0xc001fdfd2136f8d3, 0x3fa1da58393ba4f4,
                0x4005188993c60629, 0xbf8f15ba63e31be0, 0xbff2c7c06363543d, 0x4004c6ff70566e44,
                0x3fefcf07204248aa, 0xbff554064c993404, 0x3fff747dd12ab100, 0x40000e60f7700664,
            ],
        ),
        // sx1/run2-ets-outlier-raw.jsonl batches[14][109] (n=28, Excel=3, before=0)
        (
            3.0,
            &[
                0x3fe74d56dcaa1561, 0x3fb945380de8fd00, 0xbfe69a7e683532e2, 0xbff7b9bf2efe6be0,
                0x3fce10749e6fe950, 0xbfffbebf6d629106, 0xc00b84b8b0a2d808, 0xbfd0894e4ea07f5a,
                0xbfd9afbd5d39b44c, 0xbfdd56c0a33029aa, 0x3fe4e71dc5ecc3eb, 0x40036a207152036c,
                0x3fee74b6d2cd4d5b, 0x3fbad1ac6b793d80, 0x40019c418b94573c, 0x4009f4dbd6ec2e74,
                0x3fe6d85471656764, 0x3ff3584176950400, 0x400bccb3b58669e0, 0x3fd72ba941a78b08,
                0xbfbfd86ad4b63330, 0x400254044e814fa4, 0x3ffcad2063c1721e, 0xbffad696538204c2,
                0xbff80b5a714d93f2, 0x3fee0c9c0c400bd1, 0xbff2bb90e319859a, 0xc0131f8508318483,
            ],
        ),
        // sx1/run3-ets-acf-raw.jsonl batches[7][48] (n=17, Excel=0, before=5)
        (
            0.0,
            &[
                0xbfc2fb93024e8e0c, 0x3ff00c89c94c11aa, 0x3fe340e716a7373c, 0xc0028efda0a4476f,
                0x3fe4c91ccdd898e1, 0x3fd653d852257610, 0xbfc885620a3091f0, 0x3fc23e97d3fe06ba,
                0xbffea2b648062cea, 0x3fb6b768a5047d54, 0x3fcffe8ce424b992, 0x3fdc37f9abfcb41a,
                0x3fe7e1c00993befe, 0xc0077cab7362ebd4, 0xbfe3b71553db6ad4, 0xbfd817f3ecef8f8a,
                0xbfdf903b2934b12a,
            ],
        ),
        // sx1/run3-ets-acf-raw.jsonl batches[3][126] (n=18, Excel=0, before=4)
        (
            0.0,
            &[
                0xc022688fd64d8e72, 0x4031c2664d14f727, 0xc031e2c3d399a3c5, 0xc0153512b721912a,
                0xc032391ce8ed9480, 0x3ff4d8d72ec06814, 0x3fc01ef098608380, 0xc0122ad30e3b3295,
                0xc0334cd56e0d17ac, 0x402a598afc7582ab, 0x3fe1d7e686b653b9, 0x3fe7f33479f60164,
                0xc024eb67cfa3ee00, 0x40158fd71c512fd4, 0x4026e351c5972f28, 0xc0245a654fb2fc46,
                0xc01e7e0013cfb249, 0x400a37c2dea33d3b,
            ],
        ),
        // sx1/run2-ets-outlier-raw.jsonl batches[17][202] (n=32, Excel=0, before=6)
        (
            0.0,
            &[
                0xbfed40dd65656056, 0xbfe5172eaa05bedd, 0x3fd47f29fd607028, 0xbfd8c9dfe278c809,
                0x3fdca810d2099f2c, 0xbff20b77f63fcdca, 0xbff5ec4c2c7d17ee, 0xbff08e8f9d10cc29,
                0xbf99ad2f1ccd7ee0, 0xbff7884dad9f2b8b, 0x40079fb4b4c000a8, 0xc001eda0b63b4fd1,
                0xbffb779035d4ac25, 0x3fad3b67217def60, 0x3ff22566534a3c82, 0xc007b55abe42f678,
                0x3ff87a4f8df111cc, 0xbff79d6c789c40f5, 0x3fe8597c66e452da, 0xbfc443eed9f96060,
                0xbfe216994888d930, 0xbfeab4c4ee4fd5f7, 0xbfb7b8fd46b6dbee, 0xbfda40bfd052c56c,
                0x3ff54ed65f89e925, 0x3ffd14dfcb35a6b8, 0xc005e21e1b262e44, 0xbfe038544759922f,
                0x3fe08969a89c3ec3, 0x3fc0ba0439ca8df0, 0x3fc5bdd81d732940, 0xbff4202707aa4a80,
            ],
        ),
        // sx1/run3-ets-acf-raw.jsonl batches[6][64] (n=16, Excel=4, before=0, R-1 trim)
        (
            4.0,
            &[
                0x3fe684e1ab5d946e, 0x3fea37e7282a1042, 0xbfe9a57950ae6eb5, 0x3fb11da4276606e8,
                0xbfc46d35d34d3379, 0x4000c4d45cce5aa3, 0x3fd55692396959e5, 0x3ff0a36f9acefb0e,
                0xc003239c3e85f226, 0x3fe7f96ab9f7757e, 0x3ff1d16b6d2ef91e, 0x3fdbcf63d0d501cd,
                0xbff86f50bf1564c4, 0x3fcc9a8dea82dd91, 0x3fed92f0aa35e8e0, 0xbfc74d9d6eb6c266,
            ],
        ),
        // sx1/run4-ets-phase-replies.jsonl $[3].rows[10] (n=14, Excel=5, before=0, R-1 trim)
        (
            5.0,
            &[
                0x3fe6db71488f54a7, 0xbff8ef80c2dc1e53, 0xbfe1be6c16de3d1d, 0x3fdc76617658634a,
                0x3fbf139859f6119b, 0x3ff63c04bdc500cb, 0x3fe5ef04e754e519, 0xbfff395866312e02,
                0x3fd05f05fa3cb752, 0x3ff455085269eb41, 0xbf77c6248ecaff72, 0x3fd4edf363ba1511,
                0xbff3ab32cb519c1c, 0x3fb72afc1889c11d,
            ],
        ),
        // sx1/run3-ets-acf-raw.jsonl batches[6][155] (n=16, Excel=5, before=0, doubled-cycle rescue)
        (
            5.0,
            &[
                0x3ff89677e80e7700, 0x4002c56817e4f77a, 0xbff0fed3a5711f54, 0xc00659472582ca34,
                0x3fe8d368b824069f, 0x3ff072d9be4567c3, 0x3fd51e3b471eacd0, 0x3fdd9839cece4e14,
                0xbff1d07703e06144, 0x3fe2b4c0edb47d53, 0x400295fecb038adc, 0x3fe23d834ed1cbab,
                0xbff0de52c03363ef, 0xbfe424094d9fccb8, 0x3ffb8b8e2e8095aa, 0x3ff26834a3cc0012,
            ],
        ),
        // sx1/run2-ets-outlier-raw.jsonl batches[11][138] (n=26, Excel=5, before=0, doubled-cycle rescue)
        (
            5.0,
            &[
                0xbfffcbc01c499d95, 0xbff0e0ad48472077, 0xbfe77b420b581d8f, 0x4008474f3aca765c,
                0x3ffcfe1aa67243c9, 0xbfd5239d7d488878, 0xbfe1dbca4699dd12, 0xbffd31bd0f162b81,
                0x3ff8dc4544426d3a, 0x4005feb5f1865798, 0xbfe84bdf9133285e, 0xbfe3ae1ce786f031,
                0x3fe888b44f6ab820, 0x3fc4a7df1604e560, 0xc0082ba8cfea7c32, 0xbfd30f6dd274b562,
                0x40024ceead7475b2, 0x401035c4abaa61e6, 0xbfb28b095cfa6adc, 0xc0089a22402be44e,
                0xc003535f88306bcd, 0x3ffdfcfed2331b0d, 0x400255aa26023686, 0x3fe6d3d732fd2828,
                0xbfe9839eafbb03f4, 0xbfd9ee7050d4be32,
            ],
        ),
        // sx1/run2-ets-outlier-raw.jsonl batches[13][202] (n=27, Excel=9, before=4, valley subharmonic)
        (
            9.0,
            &[
                0x3fef3369113393e0, 0xbfd12a52e82cea98, 0xbfd6c1dbd5a6aa40, 0x3ff9bb0de170aa9f,
                0x3ff4713368af7de4, 0xbfe22b9008184b29, 0xbfeeb8b6def6d8df, 0xbff4b63d27d6bac9,
                0x3ff4804712e6d229, 0x3ff073fe5b351a02, 0xbff2cb2624df466f, 0xc0024460bf5b8121,
                0x40008eb931ed256e, 0x3fe2234d5cfbfa05, 0xbfe171fe9af94362, 0x3fdf81f1215ae09c,
                0x3ff584124db54192, 0x3fffaf7fa887197b, 0x3fe4604ea886f56d, 0xc0015237334d47a8,
                0xbff5fa43f6a54aa6, 0x3ffa50d93a555cca, 0x3fe6256f329c53ea, 0xbfde3a421ac3b647,
                0xc00b7b93460974f4, 0xbfef87e7c7f144ea, 0x3ffaee2630928d91,
            ],
        ),
        // sx1/run2-ets-outlier-raw.jsonl batches[3][55] (n=21, Excel=7, before=3, valley subharmonic)
        (
            7.0,
            &[
                0x3ff137c85a97c51f, 0xbfc175b2ae1f97e0, 0xc0097cbc8005bbaa, 0xbfe888160451d175,
                0x3ffdf73c8e95a2e2, 0xbfee0a3a40e37a22, 0xc00802cfaa8b482a, 0x3fecbc2c3dceab36,
                0x3fee03933bb2827b, 0xbffb361beea38cf8, 0x3f8ed1606953bfc8, 0x4000f664ac283f72,
                0xbffb39246f4c28c8, 0xc004117154bbc201, 0x4004c8264a4d00f0, 0x4003d832993af73e,
                0xc003b806e1b960e2, 0xc007cf0e6e25a853, 0x40045dd9d1183eab, 0xbfee1117e15f3006,
                0xbff010d2cc747496,
            ],
        ),
        // sx1/run2-ets-outlier-raw.jsonl batches[2][176] (n=20, Excel=6, before=5, valley subharmonic)
        (
            6.0,
            &[
                0xc00c0e4bc131046c, 0xc000159439b41bbe, 0xbff8a5708bedd11a, 0x3fc47536575b5e38,
                0x3ff365190e264ab4, 0xbff1099c6a7b6dfd, 0xc012666781134e18, 0xbfd7e2d97d32712a,
                0x3ff2565b9347554c, 0x40013acfaea99353, 0x3ff6458ad967f25a, 0xbfeda2d47f6a92de,
                0xc0059fa44be2322a, 0x40038a377ea95360, 0x3ff596f6f482bb06, 0x3fe32bec4de5c2f6,
                0xbfd67f724efbf23c, 0xbff412c5bd31ac20, 0x3fe8a2ff6bf4eab3, 0x4005ded9979926c6,
            ],
        ),
        // Touchstone 16.0.20625.20108 cb24-s1-090 (n=22, Excel=8, before=7, ACF>=6 suppresses outlier)
        (
            8.0,
            &[
                0x3fe5eb47e1f10344, 0x4000e322f20fcdeb, 0x3ff1dab196023fb4, 0x3fb1752e5f23561e,
                0xbff3fbd5c5fd7bba, 0xbfd52312c417a07e, 0xbfda722a4393b90c, 0x3fed5cd43f565320,
                0x4000c60e3a9903d7, 0x3ffecfef95f5558d, 0x3ffed7506f53a8e1, 0x3ffa452bb58ec6d7,
                0xbfd9dbb03fe8da0a, 0x3fe13b2d91246aaf, 0x3fe4d4e661e21978, 0x3ff612d6bf357f07,
                0x40118c768d55d4f8, 0x400591248eecc60f, 0xbfe1d725927aad3e, 0x3fe76f9a32f791f8,
                0xbfc0fa9ee6b74b40, 0x3fdd498691b5a24e,
            ],
        ),
        // Touchstone 16.0.20625.20108 cb24-s1-120 (n=18, Excel=4, before=0, R-1 trim / rescue)
        (
            4.0,
            &[
                0x3fb0fecddbd3f7a0, 0x3fe464eefc8dfe7b, 0xbfe00bcb9eb55138, 0xbff2b627d939b197,
                0xbff81fb9e0c5374a, 0xc0005cc3d778cf6c, 0x3fe9c8a16cb9a0e2, 0x3ff884320cc4a7a0,
                0xc010489a37526b9e, 0x3ff2227b32bab3a0, 0x4006d9dd8dec03a7, 0xbfdf3b861feade8b,
                0xc016cd6432c9281a, 0x3ff0b2ee182ca77a, 0xbfc0d3ff1d70aad0, 0x3fd8cd0e3249fdd7,
                0xbff5bf5d5f8ee552, 0xbffb9380cb438c65,
            ],
        ),
    ];
    for (expected, bits) in cases {
        let history: Vec<f64> = bits.iter().map(|&b| f64::from_bits(b)).collect();
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), expected);
    }
}

/// Excel 16.0.20625.20108 ACF period-3 validation across n=12..28 (dc-j9k.106, rw4 item 6):
/// - n=15 requires 2nd-cycle confirmation just like n>=16 (nl25-s1-031 Excel=0, nl25-s1-023 Excel=3);
/// - p_bin=4 for n=15..27 validates pk=3 via the doubled window [max(5, 2a)..=2R] with 2R < n
///   and a >= 2 (nl25-s1-037 n=18, nl25-s2-003 n=22, nl25-s2-007 n=27 Excel=3; nl25-s2-006 n=24
///   Excel=0 where u[5] > u[7]);
/// - doubled-window argmax must land on lag 7 (pk2 / 2 == 3 && pk2 == 7, not just u[7] > u[6]
///   && u[8] > u[9]; nl25-s1-038 n=16 and nl25-s1-047 n=28 Excel=0);
/// - n=11..14 returns 0 (a = 1 < 2 for p_bin=3, 2R >= n for p_bin=4; nl25-s1-017 Excel=0).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_p3_doubled_window_rules_match_excel() {
    let cases: [(f64, &[u64]); 9] = [
        // Touchstone 16.0.20625.20108 nl25-s1-031 (n=15, p_bin=3, ok2=false -> Excel=0)
        (
            0.0,
            &[
                0x3fff1c0000000000, 0xbff9940000000000, 0xbff4bc0000000000, 0x40004e0000000000,
                0xbfc8a00000000000, 0xbff58c0000000000, 0x3fe6300000000000, 0x3fe1f80000000000,
                0x3f80000000000000, 0xbfb9000000000000, 0xbfedf80000000000, 0x3fee880000000000,
                0x3fd8500000000000, 0xbfebd00000000000, 0x3ff4680000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-023 (n=15, pk=3, pk2=7 -> Excel=3)
        (
            3.0,
            &[
                0xbff1c80000000000, 0xbfe0700000000000, 0x3fed800000000000, 0x3fe6480000000000,
                0xbffe680000000000, 0x3fd4900000000000, 0x3ff1840000000000, 0xbff5e40000000000,
                0xbff3400000000000, 0x3ff52c0000000000, 0xbfd0000000000000, 0xbfd0d00000000000,
                0xbfad000000000000, 0xbf9d000000000000, 0xbfe7e00000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-037 (n=18, p_bin=4 only, pk=3, pk2=7 -> Excel=3)
        (
            3.0,
            &[
                0xbff3a80000000000, 0xbff2a80000000000, 0x3ff08c0000000000, 0xbfd1f00000000000,
                0xbfeef80000000000, 0x3fe9f00000000000, 0x3fe7100000000000, 0xbfe6480000000000,
                0x3fe1280000000000, 0x3ff2d40000000000, 0xbfba800000000000, 0xbfb9800000000000,
                0x3fdea00000000000, 0x3fc3000000000000, 0xbff6100000000000, 0xbffab40000000000,
                0xbfcea00000000000, 0xbff0780000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s2-003 (n=22, p_bin=4 only, pk=3, pk2=7 -> Excel=3)
        (
            3.0,
            &[
                0x3ff3a80000000000, 0x3fc8e00000000000, 0x3ff14c0000000000, 0x3ffe4c0000000000,
                0xbfcee00000000000, 0x3fe4c80000000000, 0x3ff4dc0000000000, 0xbfd8200000000000,
                0xbff2d80000000000, 0xbfe5580000000000, 0xbfc6800000000000, 0xbff7800000000000,
                0xbffb580000000000, 0xbff0600000000000, 0xbfe5780000000000, 0xbff88c0000000000,
                0xbfeb080000000000, 0x3feb600000000000, 0xbfe1b00000000000, 0x3fc2c00000000000,
                0x4000a60000000000, 0x4000900000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s2-007 (n=27, p_bin=4 only, pk=3, pk2=7 -> Excel=3)
        (
            3.0,
            &[
                0xbff5d40000000000, 0xbff8380000000000, 0x3fe2a00000000000, 0x3f8c000000000000,
                0xbff5980000000000, 0x3fd8000000000000, 0x3ff22c0000000000, 0xbfbdc00000000000,
                0x3fc3e00000000000, 0x3ff0f00000000000, 0x3ffde00000000000, 0x3fe8000000000000,
                0x3ff80c0000000000, 0x4001b80000000000, 0x3ff5400000000000, 0x3fd0400000000000,
                0x3ff10c0000000000, 0x3fe8c80000000000, 0xbfdde00000000000, 0xbff3400000000000,
                0x3fb5800000000000, 0xbfd1100000000000, 0xbff58c0000000000, 0xc002820000000000,
                0xbfc3800000000000, 0xbfe7000000000000, 0xc001580000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s2-006 (n=24, p_bin=4 only, pk=3, u[5] > u[7] -> Excel=0)
        (
            0.0,
            &[
                0x3ffeb00000000000, 0x40013e0000000000, 0x3ff0680000000000, 0x3fe2d80000000000,
                0x3fdb800000000000, 0x3ff0680000000000, 0xbfe7900000000000, 0xbff49c0000000000,
                0x3fc6800000000000, 0xbfeb580000000000, 0xbffa940000000000, 0xc002560000000000,
                0xbfd5700000000000, 0xbfe4e00000000000, 0xbffc200000000000, 0xbfe3f80000000000,
                0x3fdf300000000000, 0xbfdac00000000000, 0xbff0580000000000, 0xbf88000000000000,
                0x4001740000000000, 0x3fe7400000000000, 0x3fe3800000000000, 0x4000620000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-038 (n=16, u[7]>u[6] && u[8]>u[9] but pk2!=7 -> Excel=0)
        (
            0.0,
            &[
                0xbff89c0000000000, 0x3ffea00000000000, 0x3fa3800000000000, 0xbff4540000000000,
                0x3fe9800000000000, 0x3ff3d40000000000, 0x3ff0440000000000, 0xbff2800000000000,
                0x3fbc400000000000, 0x3ff2e40000000000, 0xc0024e0000000000, 0xbfecd00000000000,
                0x4001440000000000, 0xbff5f40000000000, 0xbfd4200000000000, 0x3fdb000000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-047 (n=28, u[7]>u[6] && u[8]>u[9] but pk2!=7 -> Excel=0)
        (
            0.0,
            &[
                0x3fdee00000000000, 0xbfeb200000000000, 0x3fd2700000000000, 0x3fddb00000000000,
                0x3fac800000000000, 0x3fd2e00000000000, 0xbfdae00000000000, 0x3fe0980000000000,
                0x3fe9e80000000000, 0xc0000e0000000000, 0x3ff3c00000000000, 0x3ff55c0000000000,
                0xc002ac0000000000, 0xbfe4380000000000, 0x3ff3f00000000000, 0xbfee000000000000,
                0xbfe9e80000000000, 0xbff7fc0000000000, 0x3fd6e00000000000, 0x3fd1100000000000,
                0xbff20c0000000000, 0x4002280000000000, 0x3feff00000000000, 0xc0019a0000000000,
                0x3fee700000000000, 0x3ff9340000000000, 0xbfba000000000000, 0xbf93000000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-017 (n=12, p_bin=3 a=1, pk2=7 -> Excel=0)
        (
            0.0,
            &[
                0xbfdda00000000000, 0x3feb080000000000, 0xbfd0100000000000, 0xbff8640000000000,
                0x3fdae00000000000, 0x3fe0000000000000, 0xbfdb400000000000, 0xbfd8a00000000000,
                0x3feab00000000000, 0xbfa0800000000000, 0xbfeff00000000000, 0x3fe3280000000000,
            ],
        ),
    ];
    for (expected, bits) in cases {
        let history: Vec<f64> = bits.iter().map(|&b| f64::from_bits(b)).collect();
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), expected);
    }
}

/// Excel 16.0.20625.20108 unified doubled-window tail rescue with no fitted length cutoffs
/// (dc-j9k.107, rw4 item 7): doubled-window confirmation applies whenever a >= 2 && 2 * right < n,
/// with no u[pk2] >= 0.45 guard:
/// - pk=4 at n=15 (2 * right = 12 < 15) rescues both u[pk2] >= 0.45 (nl25-s1-062) and < 0.45
///   (nl25-s1-064), while n=12, 14 (2 * right = 14 >= n) return 0 (nl25-s1-052, nl25-s1-060);
/// - pk=5 at n=16, 18, 19 rescues u[pk2] < 0.45 without n >= 4 * pk (nl25-s1-088, 092, 095);
/// - p_bin=5 alone at n=16 (2 * right = 16 >= n) returns 0 (nl25-s2-014, nl25-s2-015), while
///   n=18 (2 * right = 16 < 18) rescues 5 (nl25-s2-017).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_unified_doubled_window_rescue_match_excel() {
    let cases: [(f64, &[u64]); 10] = [
        // Touchstone 16.0.20625.20108 nl25-s1-062 (n=15, pk=4 rescue, u[8]=0.81 -> Excel=4)
        (
            4.0,
            &[
                0x3fed000000000000, 0xbfd3b00000000000, 0xc000c00000000000, 0x3fdcf00000000000,
                0x3fc5400000000000, 0x3fe4400000000000, 0xbfe3800000000000, 0x3ff0740000000000,
                0xbfc8800000000000, 0xbfcf600000000000, 0xbffcfc0000000000, 0x3ff6ec0000000000,
                0x3fe1180000000000, 0x3fe4b80000000000, 0xbfe9080000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-064 (n=15, pk=4 rescue, u[8]=0.27 < 0.45 -> Excel=4)
        (
            4.0,
            &[
                0x3fe0200000000000, 0x3fbd800000000000, 0x3fc0600000000000, 0xbfe3100000000000,
                0x3fcec00000000000, 0x3fe7180000000000, 0xbfe2c00000000000, 0xbfc4800000000000,
                0xbfe7000000000000, 0x3fffd40000000000, 0xbffd100000000000, 0xbfe2380000000000,
                0xbff08c0000000000, 0x3ffca00000000000, 0xc000140000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-088 (n=16, pk=5 rescue, u[10]=0.33 < 0.45 -> Excel=5)
        (
            5.0,
            &[
                0xbfd1400000000000, 0xbfc9200000000000, 0xbfed580000000000, 0x3fd8b00000000000,
                0x3ff5dc0000000000, 0xbfede80000000000, 0x3fc4000000000000, 0xbffa2c0000000000,
                0x3ff41c0000000000, 0x3fd6800000000000, 0xbffd100000000000, 0xbff1500000000000,
                0xbfd6200000000000, 0x3fd9600000000000, 0x3fd3a00000000000, 0xbfd4700000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-092 (n=18, pk=5 rescue, u[10]=0.28 < 0.45 -> Excel=5)
        (
            5.0,
            &[
                0xbfb5400000000000, 0x3fc7e00000000000, 0x3fd2300000000000, 0xbfc2a00000000000,
                0xbff6740000000000, 0x3fe6b00000000000, 0x3ff0580000000000, 0xbfd3d00000000000,
                0x3fd5700000000000, 0xbff8fc0000000000, 0xbf93000000000000, 0x3feb880000000000,
                0xbff1540000000000, 0xbff69c0000000000, 0xbfc9200000000000, 0xbfe0c00000000000,
                0x3ff2dc0000000000, 0xbfe0280000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-095 (n=19, pk=5 rescue, u[10]=0.42 < 0.45 -> Excel=5)
        (
            5.0,
            &[
                0x3fb2c00000000000, 0xbfa6800000000000, 0x3ff5a40000000000, 0xbfe7500000000000,
                0xbfe4900000000000, 0x3ff3d80000000000, 0xbfcfa00000000000, 0x3ff6080000000000,
                0x3fd3900000000000, 0xc002600000000000, 0x3fe7500000000000, 0x3fe7000000000000,
                0x3ff0ec0000000000, 0xbfe9700000000000, 0xbffcec0000000000, 0x3feb500000000000,
                0x3fc8e00000000000, 0x3fb2400000000000, 0xbff79c0000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s2-014 (n=16, p_bin=5 only, 2*right=16 == n -> Excel=0)
        (
            0.0,
            &[
                0xbfd5200000000000, 0xbfee680000000000, 0x3ff4280000000000, 0x3feee00000000000,
                0xbfd2700000000000, 0x3fa4000000000000, 0xc001a40000000000, 0x3fe7200000000000,
                0x3fd2700000000000, 0x3fc0600000000000, 0xbfc0400000000000, 0xbffb140000000000,
                0x3feb000000000000, 0x3fc8400000000000, 0xbf99000000000000, 0xbfe7b00000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s2-015 (n=16, p_bin=5 only, 2*right=16 == n -> Excel=0)
        (
            0.0,
            &[
                0xbfe1a00000000000, 0xbfe4f00000000000, 0x3ff9c80000000000, 0x3fd9200000000000,
                0xbff9b40000000000, 0xbfe4b80000000000, 0xbfe5a00000000000, 0x40002e0000000000,
                0xbfb0400000000000, 0xbfebd00000000000, 0x3fe2e00000000000, 0xbfe2380000000000,
                0x3ff6380000000000, 0x3fd8600000000000, 0xbfe5880000000000, 0xbf94000000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s2-017 (n=18, p_bin=5 only, 2*right=16 < 18 -> Excel=5)
        (
            5.0,
            &[
                0x3ffa380000000000, 0x3fa3000000000000, 0x3fd8e00000000000, 0xbff2880000000000,
                0xbffa980000000000, 0x3ffd180000000000, 0x3fc3600000000000, 0x3fd4b00000000000,
                0xbfc5400000000000, 0xbff3440000000000, 0x4003980000000000, 0x3fc5600000000000,
                0xbfd1200000000000, 0xbff2900000000000, 0xbffb4c0000000000, 0x4002c20000000000,
                0x3fd8300000000000, 0xbfd5600000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-052 (n=12, p_bin=4 2*right=14 >= 12 -> Excel=0)
        (
            0.0,
            &[
                0xbff2c80000000000, 0xbfbc800000000000, 0xbff4380000000000, 0x3fe6500000000000,
                0x3ff0ac0000000000, 0xbfe8200000000000, 0xbff3840000000000, 0x3ff7500000000000,
                0x3fda800000000000, 0xbfe9180000000000, 0x3fcc600000000000, 0x3fe7700000000000,
            ],
        ),
        // Touchstone 16.0.20625.20108 nl25-s1-060 (n=14, p_bin=4 2*right=14 >= 14 -> Excel=0)
        (
            0.0,
            &[
                0xbfb7c00000000000, 0x3fda700000000000, 0xc005520000000000, 0xbfe7600000000000,
                0x4000b60000000000, 0xbfbd800000000000, 0xc000c00000000000, 0x3ff7780000000000,
                0x3fd9a00000000000, 0x3fe1e80000000000, 0xbfeec00000000000, 0xbfe5100000000000,
                0x3fbbc00000000000, 0x3fef380000000000,
            ],
        ),
    ];
    for (expected, bits) in cases {
        let history: Vec<f64> = bits.iter().map(|&b| f64::from_bits(b)).collect();
        let timeline: Vec<f64> = (1..=history.len()).map(|v| v as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), expected);
    }
}

/// Excel 20527 period-two histories of 6 and 7 observations search the full
/// SEASONAL_PARAMETERS grid (dc-iuwct.54; only n=5 is restricted to the five
/// SHORT_TWO_PARAMETERS candidates).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_period_two_six_and_seven_use_full_seasonal_candidates() {
    let p2_n6_2: Vec<f64> = [
        0x3ff95d9edd96359a_u64, 0x400fee611f958cd7, 0x400eae528535b5a2,
        0x4019e7e77fbfc9db, 0x4018bf53e9db2684, 0x402197e3786162ba,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    let t6 = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    exact(
        call("FORECAST.ETS", vec![n(6.0), col(&p2_n6_2), t6.clone(), n(2.0)]),
        f64::from_bits(0x4021990d1025d01e),
    );
    let p2_n7_0: Vec<f64> = [
        0x401939622c37a94d_u64, 0x401ec6e1f0bde90f, 0x4021a4202c02434b, 0x40249cfa7918bdbb,
        0x40268f6822a018ca, 0x402995c215452a1e, 0x402b778fd252fa25,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    let t7 = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    exact(
        call("FORECAST.ETS", vec![n(7.0), col(&p2_n7_0), t7.clone(), n(2.0)]),
        f64::from_bits(0x402b7df303b61f9c),
    );
    // cb4 row 94 (p=2, n=7, target=12).
    let cb4_94: Vec<f64> = [
        0x40177fc3e6df9a51_u64, 0x40150a122a078761, 0x401b688172a79fc4, 0x4017598031da152f,
        0x401f2751d725ce67, 0x401aa16bfc9d7c16, 0x40215c9e4bac6b5c,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    exact(
        call("FORECAST.ETS", vec![n(12.0), col(&cb4_94), t7, n(2.0)]),
        f64::from_bits(0x4022941a3b6d8e55),
    );
}

/// Excel 20527 accepts decimal timelines whose uniform steps differ only by
/// binary64 representation rounding (dc-iuwct.54, fix3f/ets-past-boundary-shape.json):
/// step is the first interval within 3e-7 of the minimum interval.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_decimal_timeline_rounded_steps_match_excel() {
    let y = col(&[
        0.8191354270330827,
        2.144215659272221,
        3.27159573407552,
        3.9506847997283474,
        5.0850123361217205,
    ]);
    let t = col(&[0.1, 0.11, 0.12000000000000001, 0.13, 0.14]);
    for past in [-1.0, 0.0, 1e-5, 0.08, 0.09000000000000001, 0.09001] {
        error(call("FORECAST.ETS", vec![n(past), y.clone(), t.clone()]), Num);
    }
    exact(
        call("FORECAST.ETS", vec![n(0.15), y.clone(), t.clone()]),
        f64::from_bits(0x401857258ef685cb),
    );
    exact(
        call("FORECAST.ETS", vec![n(0.1), y.clone(), t.clone()]),
        f64::from_bits(0x3feeacbc29064f30),
    );
    exact(
        call("FORECAST.ETS", vec![n(0.095), y.clone(), t.clone()]),
        f64::from_bits(0x3fdc8a2ea8b6a4ae),
    );
    // fix3f row 43: (0.09999 - 0.14)/step + 4 = -0.00100000000000189 <= -0.001, so Excel
    // interpolates rather than snapping to first (even though (0.09999 - 0.1)/step > -0.001).
    exact(
        call("FORECAST.ETS", vec![n(0.09999000000000001), y.clone(), t.clone()]),
        f64::from_bits(0x3feea455f14da5a5),
    );
    // Integer timeline exact boundary at along == -0.001 (interpolates) and -0.999 (admitted).
    let tint = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    exact(
        call("FORECAST.ETS", vec![n(0.999), y.clone(), tint.clone()]),
        f64::from_bits(0x3feea455f14da5b6),
    );
    exact(
        call("FORECAST.ETS", vec![n(0.001), y.clone(), tint]),
        f64::from_bits(0xbfb0d13a44b80630),
    );
    // Step selection preserves first interval in the 3e-7 cluster (dec_0.3 and d0_is_big).
    let t03 = col(&[0.1, 0.4, 0.7, 1.0, 1.3]);
    exact(
        call("FORECAST.ETS.STAT", vec![y.clone(), t03, n(8.0)]),
        f64::from_bits(0x3fd3333333333334),
    );
    let t_gap = col(&[0.1, 0.12, 0.13, 0.14, 0.15]);
    exact(
        call("FORECAST.ETS.STAT", vec![y, t_gap, n(8.0)]),
        f64::from_bits(0x3f847ae147ae1480),
    );
}

/// The step of an uneven timeline comes from a histogram of its intervals (dc-d53zp, Excel
/// 16.0.20625 through Touchstone, lane cbn1): intervals (a, b, c) in timeline order. Recorded and
/// fresh rows the earlier rule refused or answered differently.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_uneven_timeline_step_is_read_from_a_histogram_of_intervals() {
    let y = col(&[1.0, 3.0, 2.0, 5.0]);
    let step = |gaps: [f64; 3]| {
        let mut t = vec![0.0];
        for g in gaps {
            t.push(t[t.len() - 1] + g);
        }
        call("FORECAST.ETS.STAT", vec![y.clone(), col(&t), n(8.0)])
    };
    // A bin's start: 73 bins from 26 to 101, the longest interval rounding into the last one.
    exact(step([26.0, 100.0, 101.0]), 7298.0 / 73.0);
    // The same timeline times 2^-40 (a recorded row): the bin's intervals lie within 3e-7 of each
    // other, and the step is the earlier of them.
    let tiny = call(
        "FORECAST.ETS.STAT",
        vec![y.clone(), col(&[0.0, 2.3646862246096134e-11, 1.1459633242338896e-10, 2.064552973024547e-10]), n(8.0)],
    );
    exact(tiny, 100.0 * 2.0_f64.powi(-40));
    // The middle interval, a strict majority within 10% above its bin's start.
    exact(step([15.0, 209.0, 218.0]), 209.0);
    // The longest interval beyond that 10% still counts when its bin index rounds into the
    // histogram and the window's end reaches that bin (recorded rows; (0.5, 100, 110) does not
    // round in and is #NUM!; times -98.63 and -109.62 are two of 79 recorded rows on these edges).
    let stat8 = |t: &[f64]| call("FORECAST.ETS.STAT", vec![y.clone(), col(t), n(8.0)]);
    exact(stat8(&[f64::from_bits(0xc058_a84b_da12_f684), 0.0, 30.0, 120.0]), 90.0);
    exact(stat8(&[f64::from_bits(0xc05b_67c5_010d_b209), 0.0, 20.0, 120.0]), 100.0);
    exact(step([7.0, 100.0, 110.0]), 100.0);
    error(step([0.5, 100.0, 110.0]), Num);
    // Every interval within 10% of the second bin's start: that bin's interval.
    exact(step([100.0, 105.0, 112.0]), 105.0);
    exact(step([0.5, 100.0, 102.5]), 100.0);
    // Bins of width 16/5 from 100: the start of the third, 106.4, holds every interval to 10%.
    exact(step([100.0, 105.0, 116.0]), 106.4);
    // The first interval decides when it is the shortest.
    exact(step([90.0, 100.0, 107.0]), 90.0);
    error(step([100.0, 90.0, 107.0]), Num);
    error(step([90.0, 100.0, 112.0]), Num);
    // ... with no 10% test on the intervals it holds: 89.5 answers beside 100 (Excel 16.0.20625
    // through Touchstone, lane cbn1 run 7: first times 10, -3 and 40,000). Open: from a first time
    // of 0 the same intervals (89.5, 100, 150) and (89.5, 100, 200) are #NUM! in Excel, an absolute
    // effect of times near 0 (dc-d53zp), and (89.5, 100, 125) answers 89.5 there too.
    exact(step([90.0, 100.0, 150.0]), 90.0);
    let shifted = |t0: f64, gaps: [f64; 3]| {
        let mut t = vec![t0];
        for g in gaps {
            t.push(t[t.len() - 1] + g);
        }
        call("FORECAST.ETS.STAT", vec![y.clone(), col(&t), n(8.0)])
    };
    for t0 in [10.0, -3.0, 40000.0] {
        exact(shifted(t0, [89.5, 100.0, 150.0]), 89.5);
        exact(shifted(t0, [89.5, 100.0, 200.0]), 89.5);
    }
    exact(step([89.5, 100.0, 125.0]), 89.5);
    // That step slots every time from one anchor, as a bin start does: the last of 10, 108.78,
    // 218.78, 455.28 lies 4.508 steps after the first (slot 5, two of six missing: #NUM!) though
    // only 2.4 steps after the time before it; at 454.18 (4.497 steps) it takes slot 4.
    exact(stat8(&[10.0, 108.78, 218.78, 454.18]), 98.78);
    error(stat8(&[10.0, 108.78, 218.78, 455.28000000000003]), Num);
    // One repeated interval: no shortest-interval shortcut, and a filled bin answers with its
    // earliest interval (the two 1s of (1.022, 1, 1, 0.978) differ in their last bit).
    let y5 = col(&[1.0, 3.0, 2.0, 5.0, 4.0]);
    let step4 = |gaps: [f64; 4]| {
        let mut t = vec![0.0];
        for g in gaps {
            t.push(t[t.len() - 1] + g);
        }
        call("FORECAST.ETS.STAT", vec![y5.clone(), col(&t), n(8.0)])
    };
    exact(step4([1.0, 1.048, 0.952, 1.0]), 1.0);
    // Filled bins fullest first: two bins of width 0.03 from 0.97, the second holding both 1s.
    exact(step4([1.0, 1.03, 0.97, 1.0]), 1.0);
    exact(step4([1.05, 1.0, 1.0, 0.95]), 0.9999999999999998);
    exact(step4([1.0, 1.005, 0.995, 1.0]), 0.9950000000000001);
    // The forward window ends strictly below 110% of the bin's start: times 1, 2, 3.1, 4, 5 (a
    // recorded row; the interval 1.1000000000000001 equals 1.1 times the bin start 1) are #NUM!.
    let times = col(&[1.0, 2.0, 3.1, 4.0, 5.0]);
    error(call("FORECAST.ETS.STAT", vec![y5.clone(), times.clone(), n(8.0)]), Num);
    error(call("FORECAST.ETS", vec![n(6.0), y5.clone(), times]), Num);
}

/// CONFINT inside the last historical interval is zero on uneven timelines too (lane cbn1, a
/// recorded sweep row: times -371.49, -110.89, 147.49, 229.79, whose last two share a slot).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_confint_inside_the_last_interval_is_zero_on_uneven_timelines() {
    let b = f64::from_bits;
    let values = col(&[
        b(0xc05d51899843f25c), b(0xbffb85b907dba800), b(0xc07ba289983d9eb1), b(0x400df129a1f5be80),
    ]);
    let times = col(&[
        b(0x40626fa2c4437df8), b(0x406cb93742153cc8), b(0xc05bb92b941cdfc0), b(0xc07737d8a02d1c7a),
    ]);
    exact(call("FORECAST.ETS.CONFINT", vec![n(b(0x404e3ac869254efd)), values, times]), 0.0);
}

/// CONFINT's normal quantile is taken at 1 - (1 - c)/2 formed with stored x87 operations, as the
/// zero-interval check measured it, not at (1 + c)/2 (lane cbn1, a recorded sweep row: two points,
/// confidence 0.2248; the binary64 form was 6 ulp off).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_confint_quantile_uses_the_stored_complement() {
    let b = f64::from_bits;
    let values = col(&[b(0x3f4b_a3ab_a15e_7f64), b(0x3f1c_e0bf_2b29_c61f)]);
    let times = arr(vec![vec![b(0xc0bb_49ef_43a6_ce03), b(0xc006_c88a_12b6_455d)]]);
    let args = vec![n(b(0x4050_0197_7b26_9d7a)), values, times, n(b(0x3fcc_c77e_c06f_9395)), n(2.0)];
    exact(call("FORECAST.ETS.CONFINT", args), b(0x3ba4_6581_5045_1c08));
}

/// An unordered timeline forecasts within one step before its first time as a sorted one does
/// (lane cbn1, a recorded sweep row: times -24.39, 402.99, 185.14, 418.33 at target -25.69; 205
/// such rows were refused as unfinished).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_unordered_timeline_forecasts_within_a_step_before_its_first_time() {
    let w = f64::from_bits;
    let values = col(&[
        w(0xc08e773457d8e6c1), w(0x404bb50e1dba0a20), w(0x4082b3831a756cc0), w(0x408905eeb51d9516),
    ]);
    let times = col(&[
        w(0xc03863e6cdf5ba00), w(0x40792fe3512370d8), w(0x4067249b7064a1f4), w(0x407a253d9a236044),
    ]);
    exact(
        call("FORECAST.ETS", vec![n(w(0xc039affbe8000000)), values, times, b(true)]),
        w(0xc08f030409074f68),
    );
}

/// A timeline given out of order is slotted in the order given, each time counted from the nearest
/// time that opened a slot before it (Excel 16.0.20625 through Touchstone, lane cbn1: times given as
/// -392.11, -216.20, 399.48, -20.85 with step 175.91 put 399.48 2e-11 more than 3.5 steps past
/// -216.20, so slot 5 and two of six slots missing: #NUM!; 5e-13 short of 3.5 steps it is slot 4 and
/// SMAPE answers. Sorted, both count 399.48 from -20.85 and answer; 153 re-asked fuzz rows split there).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_unordered_timeline_is_slotted_in_the_order_given() {
    let w = f64::from_bits;
    let smape = |first: u64, second: u64| {
        call("FORECAST.ETS.STAT", vec![
            col(&[10.0, 12.0, 14.0, 16.0]),
            col(&[w(first), w(second), w(0x4078f7b2f241e2a6), w(0xc034d9488246cc60)]),
            n(5.0),
            n(0.0),
            n(1.0),
        ])
    };
    error(smape(0xc07881c660b847b2, 0xc06b0673473aafeb), Num);
    exact(smape(0xc07882c4e8fa6825, 0xc06b07ff37a11e4e), w(0x3fb913b8e4763672));
}

/// A window step's interval must hold the most within 10% of it, an interval counting when it or
/// its bin's start lies there (lane cbn1, run 7, fuzz seed 20261217): intervals 94.91, 342.46,
/// 355.86, 310.35 answer 342.46, counting 310.35 though its bin starts at 306.69.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_window_step_counts_intervals_or_their_bin_starts() {
    let w = f64::from_bits;
    let got = call("FORECAST.ETS.STAT", vec![
        col(&[w(0xc072178114fae4fe), w(0x408b907034d91e52), w(0xc08ca75ce50fa573), w(0x407462288912631c), w(0x407f2ad27d0ddd3b)]),
        col(&[w(0xc07393e2bca25850), w(0x4085bb720778e300), w(0x407811431d95a414), w(0xc07982649705c09c), w(0x403d380ae2017b40)]),
        n(8.0),
    ]);
    exact(got, w(0x407567636ac27004));
}

/// Inside the history the step back from the later timestamp is stored x87 operations (lane cbn1,
/// run 7, fuzz seed 20261219): times -388.75, 430.75, 44.19 at target 66.18 answer Excel's value,
/// which binary64 missed by 8 ulps.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_in_history_step_back_is_stored_x87() {
    let w = f64::from_bits;
    exact(
        call("FORECAST.ETS", vec![
            n(w(0x40508b92ad0d4bfd)),
            col(&[w(0xc06396da03946eb8), w(0x40618398bf963ed8), w(0x406a42989e545968)]),
            col(&[w(0xc076ada9af4b2cd8), w(0x407aec0d7e604a10), w(0x404618e878a98240)]),
            n(8772.0),
            n(0.0),
        ]),
        w(0x4036eb8d0571efa0),
    );
}

/// For these two gaps the spread divided by the stored width is one ULP below three.
/// Multiplying the spread by 25 first gives 3.0 in binary64 and an extra bin.
/// Excel takes the shorter interval (lane cbn1, run 7, fuzz seed 20261219).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_two_gaps_just_below_three_bin_widths_take_the_shorter_gap() {
    let w = f64::from_bits;
    let stat = |statistic: f64| {
        call("FORECAST.ETS.STAT", vec![
            col(&[w(0xc07e52955009b4fc), w(0x404a73a55fb2d0b0), w(0xc046dedfcc450580)]),
            col(&[w(0x407252560fb6ab78), w(0xc0712fe8d3dee45c), w(0xc01c03b247e5b6c0)]),
            n(statistic),
            n(0.0),
            n(1.0),
        ])
    };
    exact(stat(6.0), w(0x4051064acf06494d));
    exact(stat(8.0), w(0xc01c03b247e5b6c0) - w(0xc0712fe8d3dee45c));
}

/// A step past the shortest of up to three bins needs an anchor: two adjacent intervals within a
/// tenth of a step of it, or a first interval there (lane cbn1, run 7, Excel 16.0.20625 on every
/// order of three interval sets, fuzz seed 20261219): intervals 601.71, 190.43, 231.12, 197.96,
/// 71.84 (step 209.32, an empty bin's start) are #NUM! in that order and answer with 197.96 before
/// 231.12; 539.28, 446.22, 6.78, 476.40 likewise.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_step_needs_an_anchoring_run() {
    let w = f64::from_bits;
    let stat = |times: &[u64]| {
        let values: Vec<f64> = (1..=times.len()).map(|v| v as f64).collect();
        call("FORECAST.ETS.STAT", vec![col(&values), col(&times.iter().map(|&t| w(t)).collect::<Vec<_>>()), n(8.0)])
    };
    error(stat(&[0xc081897069a515bd, 0x404443a629cb75a0, 0x406cdea6ae8ca3e8, 0x407ce14709d88dc4, 0x4084a054605c8220, 0x4086df048ff5a390]), Num);
    exact(
        stat(&[0xc081897069a515bd, 0x404443a629cb75a0, 0x406cdea6ae8ca3e8, 0x407aceb50e26c870, 0x4084a054605c8220, 0x4086df048ff5a390]),
        w(0x406a2a202b02f83e),
    );
    error(stat(&[0xc07f400000000000, 0x4043a41558435fa0, 0x407e58014b029271, 0x407ec47a016a6f64, 0x408e456a9d82a2c0]), Num);
    exact(stat(&[0xc07f400000000000, 0x4043a41558435fa0, 0x407e58014b029271, 0x408e0f2e424eb446, 0x408e456a9d82a2c0]), w(0x407ea3503812a6ba));
}

/// Values past the double range in an ETS history (Excel 16.0.20625, sweep280 stats r11 s01 and
/// s01b; A1:A6 = 10, 12, 15, 14, 18, 21 at times 1 to 6 and C7 = ROUND(8E+307*2,-308)). Each sum or
/// difference the fit stores is 0 past the range; the starting level and the starting slope's
/// regression read such a value as 0, the extension and the recurrence as the number past every one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_values_past_the_double_range() {
    use calc_func::value::CalcValue;
    let w = f64::from_bits;
    let a = [10.0, 12.0, 15.0, 14.0, 18.0, 21.0];
    let times = |k: usize| col(&(1..=k).map(|i| i as f64).collect::<Vec<_>>());
    let with_past = |k: usize, at: usize| {
        arr_values(
            (0..k)
                .map(|i| vec![if i == at { CalcValue::excel_overflow_number(w(0x7ff1_ccf3_85eb_c8a0)).unwrap() } else { n(a[i]) }])
                .collect(),
        )
    };
    // =FORECAST.ETS(5,VSTACK(C7,A2:A4),B1:B4), (5,VSTACK(A1:A2,C7,A4),B1:B4), (7,VSTACK(A1:A5,C7),B1:B6)
    // and (7,VSTACK(C7,A2:A6),B1:B6,0).
    exact(call("FORECAST.ETS", vec![n(5.0), with_past(4, 0), times(4)]), w(0x401c71b534c02623));
    exact(call("FORECAST.ETS", vec![n(5.0), with_past(4, 2), times(4)]), w(0x404840ee3b93b00e));
    exact(call("FORECAST.ETS", vec![n(7.0), with_past(6, 5), times(6)]), w(0x404b680de211ecc2));
    exact(call("FORECAST.ETS", vec![n(7.0), with_past(6, 0), times(6), n(0.0)]), w(0x4035051636017011));
    // A gap between -9E+307 and 9E+307 fills -9E+307, their stored change being 0:
    // =FORECAST.ETS(6,P1:P4,Q1:Q4,0,1) over -9E+307, 9E+307, 1, 2 at times 1, 3, 4, 5.
    exact(
        call("FORECAST.ETS", vec![n(6.0), col(&[-9e307, 9e307, 1.0, 2.0]), col(&[1.0, 3.0, 4.0, 5.0]), n(0.0), n(1.0)]),
        w(0xff720c2e0c1db558),
    );
    // Times -DBL_MAX and DBL_MAX have no step: =FORECAST.ETS(5,A1:A2,VSTACK(-C6,C6)), and with ,0.
    for season in [1.0, 0.0] {
        error(call("FORECAST.ETS", vec![n(5.0), col(&[10.0, 12.0]), col(&[-f64::MAX, f64::MAX]), n(season)]), Num);
    }
    // The seasonal starting states store each overflowing sum as 0:
    // =FORECAST.ETS(6.5,{9E+307;-9E+307;9E+307;-9E+307;9E+307;-9E+307},B1:B6,2) and at 7.
    let swing = col(&[9e307, -9e307, 9e307, -9e307, 9e307, -9e307]);
    exact(call("FORECAST.ETS", vec![n(6.5), swing.clone(), times(6), n(2.0)]), w(0xffc33fc9ee97f70a));
    exact(call("FORECAST.ETS", vec![n(7.0), swing, times(6), n(2.0)]), w(0x7fb9c84716a61c96));
}

/// Times past the double range (Excel 16.0.20625, sweep280 fx-fn-pe5-1; A1:A6 = 10, 12, 15, 14, 18,
/// 21, C7 = ROUND(8E+307*2,-308), C8 = -C7): no comparison orders such a time, its reading shares
/// the slot of the reading before it (the next one's when first), the other intervals must anchor
/// the timeline, and a last interval beside it is #DIV/0!. With MAX a time's past-range value is
/// kept, as a lone one is.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_times_past_the_double_range() {
    use calc_func::value::CalcValue;
    let w = f64::from_bits;
    let past = |negative: bool| {
        let bits = 0x7ff1_ccf3_85eb_c8a0 | if negative { 1 << 63 } else { 0 };
        CalcValue::excel_overflow_number(w(bits)).unwrap()
    };
    let a = [10.0, 12.0, 15.0, 14.0, 18.0, 21.0];
    // A timeline with C7 (or C8 when negative) at the positions given, else the times listed.
    let timeline = |times: &[f64], at: &[(usize, bool)]| {
        arr_values(
            times
                .iter()
                .enumerate()
                .map(|(i, &t)| vec![at.iter().find(|p| p.0 == i).map_or_else(|| n(t), |p| past(p.1))])
                .collect(),
        )
    };
    let four = || col(&a[..4]);
    // =FORECAST.ETS(5,A1:A4,VSTACK(C7,2,3,4)): 10 and 12 averaged at time 2.
    for (target, bits) in [(5.0, 0x403025601797cc3a), (4.0, 0x402ce53f7ced9168), (3.0, 0x40297fbecaab8a5c)] {
        exact(call("FORECAST.ETS", vec![n(target), four(), timeline(&[0.0, 2.0, 3.0, 4.0], &[(0, false)])]), w(bits));
    }
    exact(call("FORECAST.ETS", vec![n(5.0), four(), timeline(&[0.0, 2.0, 3.0, 4.0], &[(0, true)])]), w(0x403025601797cc3a));
    exact(call("FORECAST.ETS", vec![n(5.0), four(), timeline(&[0.0, 2.0, 3.0, 4.0], &[(0, false)]), n(0.0)]), w(0x403025601797cc3a));
    let stat = |k: f64| call("FORECAST.ETS.STAT", vec![four(), timeline(&[0.0, 2.0, 3.0, 4.0], &[(0, false)]), n(k)]);
    exact(stat(1.0), 0.1);
    exact(stat(2.0), 0.099);
    exact(stat(6.0), w(0x3feff92c5f92c5fb));
    exact(stat(8.0), 1.0);
    exact(call("FORECAST.ETS.SEASONALITY", vec![four(), timeline(&[0.0, 2.0, 3.0, 4.0], &[(0, false)])]), 0.0);
    // =FORECAST.ETS(7,A1:A6,VSTACK(C7,2,3,4,5,6),0)
    exact(
        call("FORECAST.ETS", vec![n(7.0), col(&a), timeline(&[0.0, 2.0, 3.0, 4.0, 5.0, 6.0], &[(0, false)]), n(0.0)]),
        w(0x4036ee1bdceaa091),
    );
    // No anchor: times 1, C7, 3, 4; C7, 2, C7, 4; C8, 2, 3, C7.
    error(call("FORECAST.ETS", vec![n(5.0), four(), timeline(&[1.0, 0.0, 3.0, 4.0], &[(1, false)])]), Num);
    error(call("FORECAST.ETS", vec![n(5.0), four(), timeline(&[0.0, 2.0, 0.0, 4.0], &[(0, false), (2, false)])]), Num);
    error(call("FORECAST.ETS", vec![n(5.0), four(), timeline(&[0.0, 2.0, 3.0, 0.0], &[(0, true), (3, false)])]), Num);
    // The last interval beside it: 1, 2, 3, C7; 4, 3, 2, C7; C7, 4, 3, 2; and 1..5, C7 over six.
    for times in [[1.0, 2.0, 3.0, 0.0], [4.0, 3.0, 2.0, 0.0]] {
        error(call("FORECAST.ETS", vec![n(5.0), four(), timeline(&times, &[(3, false)])]), Div0);
    }
    error(call("FORECAST.ETS", vec![n(5.0), four(), timeline(&[0.0, 4.0, 3.0, 2.0], &[(0, false)])]), Div0);
    error(call("FORECAST.ETS.STAT", vec![four(), timeline(&[1.0, 2.0, 3.0, 0.0], &[(3, false)]), n(8.0)]), Div0);
    error(call("FORECAST.ETS", vec![n(7.0), col(&a), timeline(&[1.0, 2.0, 3.0, 4.0, 5.0, 0.0], &[(5, false)])]), Div0);
    // =FORECAST.ETS(7,VSTACK(A1:A2,C7,A3,A5:A6),VSTACK(1,2,3,3,5,6),0,1,4): MAX keeps C7.
    let values = arr_values(
        [n(10.0), n(12.0), past(false), n(15.0), n(18.0), n(21.0)].into_iter().map(|v| vec![v]).collect(),
    );
    exact(
        call("FORECAST.ETS", vec![n(7.0), values, col(&[1.0, 2.0, 3.0, 3.0, 5.0, 6.0]), n(0.0), n(1.0), n(4.0)]),
        w(0x403fe8e4400d1cb1),
    );
}

/// Timelines at the ends of the double range (lane cbn1, run 7, re-asked fuzz rows of seeds 20261217
/// and 20261219, Excel 16.0.20625): the largest double as the shortest interval of a timeline given in
/// time order is #DIV/0!; a lone gap of 2^31 or more steps that overflows counts as one step; an
/// overflowing bin count is taken as at most three bins.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_extreme_timelines() {
    let w = f64::from_bits;
    let seasonality = |values: &[f64], times: &[f64]| call("FORECAST.ETS.SEASONALITY", vec![col(values), col(times)]);
    error(seasonality(&[-100.0, 0.0], &[-2.0, f64::MAX]), Div0);
    exact(seasonality(&[-10.0, 0.0], &[-2.0, -f64::MAX]), 0.0);
    exact(seasonality(&[w(0xc2374876e8000000), 1.0, w(0x4340000000000000)], &[-f64::MAX, -0.5, w(0xbddb7cdfd9d7bdbb)]), 0.0);
    // Several gaps of 2^53 steps and more on an anchored timeline are #DIV/0!; with a gap of 10^8 steps
    // beside them it is #NUM!.
    let values = [w(0xfe37e43c8800759c), w(0x54b249ad2594c37d), 2.0, w(0x0031fa182c40c60d), w(0x3d719799812dea11), w(0x2b2bff2ee48e0530)];
    let rest = [w(0x3ddb7cdfd9d7bdbb), w(0x3cd203af9ee75616), 10.0, w(0xab2bff2ee48e0530), w(0x3e7ad7f29abcaf48)];
    let times = |first: f64| [first, rest[0], rest[1], rest[2], rest[3], rest[4]];
    error(seasonality(&values, &times(w(0x2b2bff2ee48e0530))), Div0);
    error(seasonality(&[w(0x7e37e43c8800759c), values[1], values[2], values[3], values[4], values[5]], &times(-1.0)), Num);
    // Anchored at a later time (the run -1e-100, DBL_MIN, 1e-100) each such gap counts as one step.
    exact(
        seasonality(
            &[w(0xbcd203af9ee75616), 10.0, w(0x3e7ad7f29abcaf48), 100.0, w(0xbcd203af9ee75616), f64::MAX],
            &[w(0xbcd203af9ee75616), w(0x3f50624dd2f1a9fc), w(0x3fb999999999999a), f64::MIN_POSITIVE, w(0xab2bff2ee48e0530), w(0x2b2bff2ee48e0530)],
        ),
        0.0,
    );
    exact(
        call("FORECAST.ETS", vec![
            n(10.0),
            col(&[w(0x3e7ad7f29abcaf48), 10.0, w(0x3e7ad7f29abcaf48)]),
            col(&[w(0x8031fa182c40c60d), -f64::MAX, w(0x3f50624dd2f1a9fc)]),
            n(1.0),
        ]),
        w(0xc0ea590e59d3e431),
    );
    // Values near DBL_MAX: the slope's moments are formed on scaled values when they overflow.
    exact(
        call("FORECAST.ETS", vec![
            n(w(0x0031fa182c40c60d)),
            col(&[-0.5, w(0x3f1a36e2eb1c432d), -f64::MAX]),
            col(&[10.0, -10.0, w(0x3ddb7cdfd9d7bdbb)]),
            n(1.0),
        ]),
        w(0xffb70a4e379b77cd),
    );
    // Every target before a last time of DBL_MAX lies an infinity of steps 0.001 away: the forecast
    // is the last slot's fitted value.
    for (target, first) in [(-10.0, w(0x8031fa182c40c60d)), (10.0, -0.1)] {
        exact(
            call("FORECAST.ETS", vec![
                n(target),
                col(&[w(0x3e7ad7f29abcaf48), 10.0, w(0x3e7ad7f29abcaf48)]),
                col(&[first, f64::MAX, w(0x3f50624dd2f1a9fc)]),
                n(1.0),
            ]),
            w(0x402235810671c972),
        );
    }
    exact(
        call("FORECAST.ETS", vec![
            n(w(0x403a9b053e606969)),
            col(&[w(0x407ca0dff9823836), w(0x40567b3b07e04650), w(0xc05f62d93124afa4), w(0x407b879904bb740a)]),
            col(&[w(0xc2701e6995249bbf), w(0x407cbe836415e9c9), w(0x40070ffee8a2b166), w(0xc07ecf4b37f64b4f)]),
        ]),
        w(0x4060b28b71a62d8c),
    );
}

/// A step of 30 to 31 days, 90 to 92, 181.5 to 184.5, 363 to 367 (and two and three years) makes
/// the timeline a calendar one: forecasts count whole months, quarters or years by DATE from the
/// last time, the rest as the fraction of the period the target falls in (lane cbn1, run 7, Excel
/// 16.0.20625 through Touchstone).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_calendar_steps_count_months() {
    let w = f64::from_bits;
    // Month starts, 1 January 2015 to 1 February 2016: 100 and 400 days past the last.
    let values = || col(&[100.0, 105.0, 110.0, 110.0, 115.0, 115.0, 120.0, 125.0, 125.0, 130.0, 130.0, 135.0, 140.0, 140.0]);
    let months = || {
        col(&[42005.0, 42036.0, 42064.0, 42095.0, 42125.0, 42156.0, 42186.0, 42217.0, 42248.0, 42278.0, 42309.0, 42339.0, 42370.0, 42401.0])
    };
    exact(call("FORECAST.ETS", vec![n(w(0x40e4c0a000000000)), values(), months()]), w(0x4062e542d5dfe9e8));
    exact(call("FORECAST.ETS", vec![n(w(0x40e4e62000000000)), values(), months()]), w(0x4066a544dea2a32d));
    exact(call("FORECAST.ETS.CONFINT", vec![n(w(0x40e4c0a000000000)), values(), months(), n(0.9)]), w(0x40088d6cf68fc8a8));
    // Two points a year less 0.25 day apart: the target 0.25 day before the next year's mark.
    exact(call("FORECAST.ETS", vec![n(40729.75), col(&[0.0, 1.0]), col(&[40000.25, 40365.0])]), w(0x3ffffd31cc193fd3));
    // Inside the history in 1900 (29 February 1900 counts), the last time read to the second.
    exact(
        call("FORECAST.ETS", vec![
            n(w(0x404a369e104202e0)),
            col(&[w(0xc07677502937ece4), w(0x4052b29fe9151d28)]),
            col(&[w(0x40607dc8e0978928), w(0x404488d4248722a0)]),
        ]),
        w(0x403825fdd2f1ed90),
    );
    // Times before 1900 keep day steps.
    exact(
        call("FORECAST.ETS", vec![
            n(60.0),
            col(&[-146.48768075967712, -303.21329953483985]),
            col(&[-387.8518790714986, -205.2875673464406]),
        ]),
        w(0xc08097a22c25131c),
    );
}

/// A timeline given out of order is slotted in time order (lane cbn1, run 7, fuzz seed 20261217):
/// given as 1, 11.5, 3, ..., 8 the last time lies three and a half steps after 8 and takes a
/// fourth (four of twelve slots missing: #NUM!), with 8.008 for 8 it takes the third; 6.5, 2, 3, 4
/// put 6.5 two and a half steps after 4 (#NUM!), and 6.5, 2, 3, 4.001 answer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_unordered_timeline_slots_in_time_order() {
    let w = f64::from_bits;
    let values = col(&[10.0, 12.0, 15.0, 13.0, 16.0, 19.0, 17.0, 20.0]);
    let stat = |last: f64, statistic: f64| {
        call("FORECAST.ETS.STAT", vec![
            values.clone(),
            col(&[1.0, 11.5, 3.0, 4.0, 5.0, 6.0, 7.0, last]),
            n(statistic),
            n(10.0),
            n(1.0),
            n(3.0),
        ])
    };
    error(stat(8.0, w(0x4013ff0000000000)), Num);
    exact(stat(w(0x402004189374bc6a), 5.0), 0.0);
    let step = |values: &[f64], last: f64| {
        call("FORECAST.ETS.STAT", vec![col(values), col(&[6.5, 2.0, 3.0, last]), n(8.0), n(0.0), n(0.0)])
    };
    error(step(&[-10.0, 12.0, 14.0, 16.0], 4.0), Num);
    exact(step(&[10.0, 12.0, 14.0, 16.0], w(0x4010010624dd2f1b)), 1.0);
}

/// A missing slot is completed from the grid of a later time that lies within a tenth of a step of
/// a whole number of steps from the time before the gap (lane cbn1): times 1, 2, 4.001, 5, 6 (step
/// 0.999) complete slot 2 at 1002/2001 of the way from 2 to 4.001 (recorded rows, 4.002 and 4.01
/// alike); times -417.27, 70.17, 315.86, 473.06, 690.87, 913.37 (step 225.74, given out of order)
/// complete slot 1 from 473.06's grid, where the plain average answers 4% off; with 326.77 for
/// 315.86 no later time is within a tenth of a step and Excel answers the plain average. The slot
/// before the gap is measured from its first time.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_missing_slot_completes_from_an_anchoring_later_time() {
    let w = f64::from_bits;
    let values = || {
        col(&[w(0x3fea365b7fc34447), w(0x4001275a8a212982), w(0x400a2c3a625cb324), w(0x400f9b00a1dd19ba), w(0x4014570d794d98ef)])
    };
    for (third, expected) in [
        (0x4010010624dd2f1b, 0x40156e3098135c41),
        (0x4010020c49ba5e35, 0x40156f638bc32e54),
        (0x40100a3d70a3d70a, 0x4015a3c29e8b8569),
    ] {
        exact(
            call("FORECAST.ETS", vec![n(7.0), values(), col(&[1.0, 2.0, w(third), 5.0, 6.0])]),
            w(expected),
        );
    }
    let cluster = |target: u64, second: u64| {
        call("FORECAST.ETS", vec![
            n(w(target)),
            col(&[w(0xc08ecd37f5aa75f5), w(0x4080dc2e9e11209e), w(0x408453f8b59d5790), w(0x407ae5f8055ea8c8), w(0x40689e34b6ca6f18), w(0xc083be7ac0ca058e)]),
            col(&[w(0xc07a1466c3a2ac1a), w(second), w(0x407d91087e1d6faa), w(0x408c8aebe033b2e8), w(0x40518acbbe72cd00), w(0x408596f112a63d10)]),
        ])
    };
    exact(cluster(0x40cf15cccccccccd, 0x4073bdd3a31b520a), w(0x40c49b63280bb0a5));
    exact(cluster(0x40d14c8000000000, 0x40746c416bb11594), w(0x40c620dea7c54812));
    // The time beyond the gap anchors when it is the last time (lane cbn1, run 7, fuzz seed
    // 20261217): times -257.90, 459.91, 3.27, -492.96 (step 235.06, given out of order) complete
    // slot 3 at 0.9427/1.9427 of the way from 3.27 to 459.91.
    let last = |target: u64| {
        call("FORECAST.ETS", vec![
            n(w(target)),
            col(&[w(0x407ca0dff9823836), w(0x40567b3b07e04650), w(0xc05f62d93124afa4), w(0x407b879904bb740a)]),
            col(&[w(0xc0701e6995249bbf), w(0x407cbe836415e7f6), w(0x400a2b1e1b13a93f), w(0xc07ecf4b37f64b4f)]),
        ])
    };
    // A time sharing its slot does not anchor (lane cbn1, run 7, fuzz seed 20261219): times
    // -561.18, -1.64, 230.96, 462.08, 660.04, 731.88 average slots 1 and 2 though 731.88 lies 0.088
    // of a step from the grid of -561.18.
    exact(
        call("FORECAST.ETS", vec![
            b(true),
            col(&[w(0xc08f0ed4c39c31c0), w(0xc08035d5f852ae81), w(0x408c05fb597a2f55), w(0xc08e4bcf47f0cab9), w(0x4038499ce0a76103), w(0x407d4029f23d1ef0)]),
            col(&[w(0x4086df048ff5a390), w(0x406cdea6ae8ca3e8), w(0xc0047332b5892cbf), w(0xc081897069a515bd), w(0x4084a054605c8220), w(0x407ce14709d88dc4)]),
        ]),
        w(0xc06d9a3f818d4df8),
    );
    exact(last(0x404c4d829f3034b4), w(0x4069e3c879e56992));
    exact(last(0x407cbe836415e7f6), w(0x403fb744da7e8e2d));
    exact(last(0x406c1b43828870cc), w(0x4060be3e8d8c90c7));
    // The gap then interpolates in time, v0 + ((v1 - v0)(t - t0)) / (t1 - t0), with 3.2721 for 3.27
    // three ulps from the slot-position form.
    exact(
        call("FORECAST.ETS", vec![
            n(w(0x404c4d829f3034b4)),
            col(&[w(0x407ca0dff9823836), w(0x40567b3b07e04650), w(0xc05f62d93124afa4), w(0x407b879904bb740a)]),
            col(&[w(0xc0701e6995249bbf), w(0x407cbe836415e7f6), w(0x400a2d1e1b13a93f), w(0xc07ecf4b37f64b4f)]),
        ]),
        w(0x4069e3c810567f6d),
    );
    // While later times follow, the time beyond the gap does not anchor: times -0.3, 1.6, 3, 4, 5, 6
    // average slot 1 though 1.6 lies a tenth of a step from the grid of -0.3.
    let average = |target: u64| {
        call("FORECAST.ETS", vec![
            n(w(target)),
            col(&[w(0xc08ecd37f5aa2c64), w(0x40689e34b7efe8ee), w(0x4080dc2e9d71cfb2), w(0x408453f8b558836c), w(0xc083be7ac0961c33), w(0x407ae5f80589f9c0)]),
            col(&[-0.3, 1.6, 3.0, 4.0, 5.0, 6.0]),
        ])
    };
    exact(average(0x4053e00000000000), w(0x40c68bf241d6dbfa));
    exact(average(0x403299999999999a), w(0x40a1996145bca75a));
}

/// Three or more distinct intervals within 4% of the shortest give the shortest as the step, even
/// against a strict majority (lane cbn1, re-asked fuzz rows): times 1, 1.99, 3, ..., 12 forecast
/// with step 0.99 and 1, 2, 2.99951171875, 4, ..., 12 with step 0.99951171875 (Excel's values are
/// the period-7 forecasts at horizons 30.68/0.99 and 30.68/0.9995); intervals 1, 1, 1, 0.9999993
/// (two distinct) keep the majority 1.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_jittered_regular_timeline_steps_by_its_shortest_interval() {
    let w = f64::from_bits;
    let values = || col(&[100.0, 120.0, 110.0, 130.0, 105.0, 125.0, 115.0, 135.0, 110.0, 130.0, 120.0, 140.0]);
    let forecast = |second: f64, third: f64| {
        let mut times: Vec<f64> = (1..=12).map(f64::from).collect();
        times[1] = second;
        times[2] = third;
        call("FORECAST.ETS", vec![n(w(0x404556ac43bb407f)), values(), col(&times), n(7.0), n(0.0), n(6.0)])
    };
    exact(forecast(w(0x3fffd70a3d70a3d7), 3.0), w(0x4067da54cc4a3dc0));
    exact(forecast(2.0, w(0x4007ff0000000000)), w(0x40671f82cb505927));
    let step = |times: &[f64]| {
        call("FORECAST.ETS.STAT", vec![col(&[1.0, 2.0, 3.0, 4.0, 5.0]), col(times), n(8.0)])
    };
    exact(step(&[0.0, 1.0, 2.0, 3.0, 3.9999993]), 1.0);
}

/// A timeline whose step is a histogram bin start is slotted from one anchor, the first time of its
/// last run of three or more times about a step apart (lane cbn1): times given as -771.39, 315.86,
/// 473.06, 913.37, 70.17, 690.87 (step 226.26) answer while 473.06 lies under 5.5 steps after the
/// first time (slots 0, 3, 4, 5, 6, 7) and are #NUM! once it lies over (3 of 9 slots missing); the
/// two first times below are adjacent re-asked fuzz rows on either side.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_bin_start_step_slots_from_the_last_run_of_steps() {
    let w = f64::from_bits;
    let forecast = |first: u64| {
        call("FORECAST.ETS", vec![
            n(17684.0),
            col(&[w(0xc08ecd37f5aa75f5), w(0x4080dc2e9e11209e), w(0x408453f8b59d5790), w(0x407ae5f8055ea8c8), w(0x40689e34b6ca6f18), w(0xc083be7ac0ca058e)]),
            col(&[w(first), w(0x4073bdd3a31b520a), w(0x407d91087e1d6faa), w(0x408c8aebe033b2e8), w(0x40518acbbe72cd00), w(0x408596f112a63d10)]),
        ])
    };
    exact(forecast(0xc0881b15001e3a29), w(0x40c69f02b0f16c49));
    error(forecast(0xc0881b15001e3a91), Num);
}

/// An empty histogram bin's start is the step only when its window holds three or more filled bins:
/// times -417.27, 70.17, 316.83, 473.07, 690.87, 913.37 reach the most (three intervals) only in the
/// windows of empty bins 11 to 13, through bin 10 holding two of them and bin 14 one, and Excel's
/// FORECAST.ETS is #NUM! (Touchstone, lane cbn1: 55 re-asked fuzz rows on such timelines).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_empty_bin_start_needs_three_filled_bins() {
    let w = f64::from_bits;
    error(
        call("FORECAST.ETS", vec![
            n(w(0x40d1450000000000)),
            col(&[w(0xc08ecd37f5aa75f5), w(0x4080dc2e9e11209e), w(0x408453f8b59d5790), w(0x407ae5f8055ea8c8), w(0x40689e34b6ca6f18), w(0xc083be7ac0ca058e)]),
            col(&[w(0xc07a1466c3a2ac1a), w(0x4073cd524e828fd4), w(0x407d91087e1d6faa), w(0x408c8aebe033b2e8), w(0x40518acbbe72cd00), w(0x408596f112a63d10)]),
        ]),
        Num,
    );
}

/// The interval a filled histogram bin answers must itself hold the most: the bins whose starts lie
/// within 10% of the interval, not of its bin's start (Gemini 4 Carbon round c-win1; Excel 16.0.20625
/// through Touchstone, lane cbn1). Times -326.93, -226.0094075309499, -81.07, 48.50, 197.44 put the
/// interval 144.94 in bin 10, whose start holds three bins but the interval only two: no step, so
/// #NUM!. 6e-13 later the interval rounds into bin 11 and the empty bin 9's start answers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_filled_bin_interval_must_hold_the_most_itself() {
    let w = f64::from_bits;
    let forecast = |third: u64| {
        call("FORECAST.ETS", vec![
            n(w(0x403364cf4cea3979)),
            col(&[w(0xc079999bea4cecc2), w(0xc03cbfceef250ca0), w(0x40703b8451067dfe), w(0x40636a2bd6d74db8), w(0x407bc99f0061909e)]),
            col(&[w(0xc05444865b28d990), w(0x4068adf2a31a1eb0), w(third), w(0x40483f76ac188d50), w(0xc0746eee88bcbccc)]),
            n(10.0),
            n(0.0),
        ])
    };
    error(forecast(0xc06c404d1105b881), Num);
    exact(forecast(0xc06c404d1105b959), w(0x40514c62f1e98e33));
}

/// A target within a thousandth of a step below a timestamp snaps to it, the distance measured
/// exactly: horizon -0.00099999999999998 is 0.00099999999999998 below the last timestamp, though
/// 1 - (h - floor(h)) rounds to 0.0010000000000000009 (Excel 16.0.20625 through Touchstone, lane
/// cbn1: a re-asked fuzz row whose snapped fitted value is a cancellation residue, so 0).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_snap_distance_is_measured_from_the_next_timestamp() {
    let w = f64::from_bits;
    exact(
        call("FORECAST.ETS", vec![
            n(574.0),
            col(&[w(0xc127c85651e69996), w(0x3e6603489d8502d1)]),
            col(&[w(0xc126dad720eaf19a), w(0x4094b0ed5bf42eaa)]),
        ]),
        0.0,
    );
}

/// An explicit seasonality above half the history is fitted seasonally from 12/7 of a cycle on and
/// nonseasonally up to 5/3 (Excel 16.0.20625 through Touchstone, lane cbn1: seasonality 7 on twelve
/// slots is seasonal, on eleven - times 1.5 and 2 sharing a slot - it is not; a phase with one
/// observation adds slope 0 to the extension's mean slope). Re-asked fuzz rows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_explicit_seasonality_above_half_the_history() {
    let w = f64::from_bits;
    let values = col(&[100.0, 120.0, 110.0, 130.0, 105.0, 125.0, 115.0, 135.0, 110.0, 130.0, 120.0, 140.0]);
    let forecast = |first: f64, second: f64| {
        let mut times = vec![first, second];
        times.extend((3..=12).map(f64::from));
        call("FORECAST.ETS", vec![
            n(w(0x404556ac43bb407f)), values.clone(), col(&times), n(7.0), n(0.0), n(6.0),
        ])
    };
    exact(forecast(1.0, w(0x3ffe666666666666)), w(0x40671604363cd08f));
    exact(forecast(w(0x3ff8000000000094), 2.0), w(0x406984c1c3b287e2));
}

/// Three intervals whose first is the shortest: the first is the step when the last also lies
/// below the fourth histogram bin's start (Excel 16.0.20625 through Touchstone, lane cbn1: times
/// 1, 2, 4, 5.1153833 have step 1, and #NUM! once 5.115384616 puts the last interval in the fourth
/// bin, which starts at 1 + 3/26; 52 re-asked fuzz rows).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_three_intervals_take_the_first_when_the_last_is_short() {
    let w = f64::from_bits;
    let values = col(&[10.0, 12.0, 14.0, 16.0]);
    let step = |third: u64| {
        call("FORECAST.ETS.STAT", vec![values.clone(), col(&[1.0, 2.0, w(third), 4.0]), n(8.0)])
    };
    exact(step(0x401476270b8c66da), 1.0);
    error(step(0x40147627627ae1ba), Num);
}

/// A forecast that rounds to a cancellation residue is returned as 0 (dc-j9k.711), but the fitted
/// values an interpolation starts from are not: before the first time and inside the history Excel
/// interpolates from the unzeroed fitted values (Excel 16.0.20625 through Touchstone, lane cbn1:
/// two re-asked fuzz rows on two-point histories whose first or last value is under a thousandth of
/// the other; 184 such fuzz rows were wrong, by as much as the whole first value).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_interpolation_starts_from_unzeroed_fitted_values() {
    let w = f64::from_bits;
    // Before the first time: the line through -5.75e-9 and 5.75e-6, not through 0.
    exact(
        call("FORECAST.ETS", vec![
            n(w(0xc0a9e40000000000)),
            col(&[w(0xbe38b5a79ba27ffd), w(0x3ed8216cae65afbb)]),
            col(&[w(0xbfd3cc346b2ec6e7), w(0x412456f75d42108d)]),
        ]),
        w(0xbe6275ec1fd3f864),
    );
    // Inside the history: from the last value 4.1e-8 along the trend, not from 0.
    exact(
        call("FORECAST.ETS", vec![
            n(w(0x4081f00000000000)),
            col(&[w(0xc127c85651e6961f), w(0x3e6603489d8502d1)]),
            col(&[w(0xc126dad720eaf409), w(0x415cbc9049d852d2)]),
        ]),
        w(0xc125a15fa273cb05),
    );
}

/// Further than 0.999 step before the first time an unordered timeline's forecast is #NUM!, as a
/// sorted one's is (Excel 16.0.20625 through Touchstone, lane cbn1: a re-asked fuzz row on times
/// -428.44, 924.76, -5.46, 446.84, 440.24; all 46 such fuzz and bank rows, shuffled and reversed,
/// are #NUM!, 34 of them refused as unfinished before).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_unordered_timeline_is_num_beyond_a_step_before_its_first_time() {
    let w = f64::from_bits;
    let values = col(&[
        w(0xc053047a42b2b160), w(0x408a78ebbc8bf629), w(0xc08bccf408155f7a), w(0x408bbbce9d88d4cc),
        w(0x408639d7e3a2b0e8),
    ]);
    let times = col(&[
        w(0xc07ac70b397e4bd0), w(0x408ce6177a4f43c2), w(0xc015dbc9009b5b80), w(0x407bed7b24382004),
        w(0x407b83e6c0d3e624),
    ]);
    error(call("FORECAST.ETS", vec![n(w(0xc08ad419c6108000)), values, times]), Num);
}

/// From period five on, the autocorrelation peak's window stops two lags short of the doubled
/// period (dc-j9k.839, lane cbn1): fourteen-point series whose periodogram peaks at frequency 3
/// are period 4 in Excel, where the window to lag 9 made them 5.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_period_five_window_stops_before_the_doubled_period() {
    let times: Vec<_> = (1..=14).map(f64::from).collect();
    for values in [
        [
            0x3fb291094d342a5c_u64, 0x3fe534c0b8ac899a, 0x3fada449d1325a50, 0x3fb59286f8e93ee0,
            0x3ffa27d47829524b, 0x3ffbf4bb16d38ce4, 0x3fdf3adf27198068, 0x3fc8ae3592f010a8,
            0x4001dd8fd2dcac35, 0x4004027450d5a771, 0x400969e6e15fbc24, 0x3ff261f795dda9d0,
            0x400758475225f7a6, 0x400df8ccc6eed09a,
        ],
        [
            0x3fc05114f2ff846c, 0xbfd0cfe7d7bf799a, 0x3fe158ee96200d8f, 0x3fe6e748ba7c71be,
            0xbfe44fa8f052a496, 0xbfe1830fc740b360, 0x3fed2f5d39400c9a, 0x3ff683d2e73b9785,
            0xbfdbb94b63b22e75, 0xbfe009d143569dc4, 0xbfef41351f188a2a, 0x3ff4046ed088bc98,
            0xbfd45bd42ac956c8, 0xbfee49998221a8ca,
        ],
    ] {
        let values: Vec<f64> = values.iter().map(|&bits| f64::from_bits(bits)).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&values), col(&times)]), 4.0);
    }
}

/// Touchstone Excel 16.0.20625.20174, dc-j9k.838. Measurements within the
/// last fitted period share the earliest timestamp of that period.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_forecasts_anchor_at_the_first_timestamp_of_the_final_slot() {
    let forecast = |target, values: &[f64], times: &[f64]| {
        call("FORECAST.ETS", vec![n(target), col(values), col(times), n(0.0)])
    };
    let values = &[1.0, 5.0, 9.0, 13.0];
    let trailing = &[0.0, 100.0, 200.0, 220.0];
    for (target, expected) in [
        (200.0, 0x4025_a44d_013a_92a3),
        (220.0, 0x4027_9c2e_3aa5_ee3c),
        (320.0, 0x4030_b9ca_2cdf_5c1b),
    ] {
        exact(forecast(target, values, trailing), f64::from_bits(expected));
    }
    exact(
        forecast(
            335.0,
            &[1.0, 5.0, 9.0, 13.0, 17.0, 21.0],
            &[0.0, 100.0, 200.0, 300.0, 320.0, 335.0],
        ),
        f64::from_bits(0x4032_135e_7ddc_a0c6),
    );
    exact(forecast(320.0, values, &[0.0, 100.0, 120.0, 220.0]), 19.0);
    exact(forecast(350.0, values, &[0.0, 100.0, 200.0, 250.0]), 17.0);

    let confidence = |target| {
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(target), col(values), col(trailing), n(0.95), n(0.0)],
        )
    };
    error(confidence(200.0), Num);
    exact(confidence(220.0), f64::from_bits(0x3fe0_82ef_ceed_a436));
}

/// Excel 20527 FORECAST.ETS.CONFINT on period-two histories of 6 and 7 points
/// and decimal timelines with binary64-rounded uniform steps (dc-iuwct.55).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_confint_period_two_and_decimal_timeline() {
    let p2_n6_2: Vec<f64> = [
        0x3ff95d9edd96359a_u64, 0x400fee611f958cd7, 0x400eae528535b5a2,
        0x4019e7e77fbfc9db, 0x4018bf53e9db2684, 0x402197e3786162ba,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    let t6 = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    exact(
        call("FORECAST.ETS.CONFINT", vec![n(7.0), col(&p2_n6_2), t6, n(0.95), n(2.0)]),
        f64::from_bits(0x3fc2e21a8763449e),
    );
    let p2_n7_0: Vec<f64> = [
        0x401939622c37a94d_u64, 0x401ec6e1f0bde90f, 0x4021a4202c02434b, 0x40249cfa7918bdbb,
        0x40268f6822a018ca, 0x402995c215452a1e, 0x402b778fd252fa25,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    let t7 = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    exact(
        call("FORECAST.ETS.CONFINT", vec![n(8.0), col(&p2_n7_0), t7, n(0.95), n(2.0)]),
        f64::from_bits(0x3fb9213121786074),
    );
    let y = col(&[
        0.8191354270330827,
        2.144215659272221,
        3.27159573407552,
        3.9506847997283474,
        5.0850123361217205,
    ]);
    let t = col(&[0.1, 0.11, 0.12000000000000001, 0.13, 0.14]);
    for past in [-1.0, 0.0, 1e-5, 0.08, 0.09000000000000001, 0.09001, 0.095, 0.09999000000000001, 0.1] {
        error(call("FORECAST.ETS.CONFINT", vec![n(past), y.clone(), t.clone()]), Num);
    }
    exact(
        call("FORECAST.ETS.CONFINT", vec![n(0.15), y, t, n(0.95)]),
        f64::from_bits(0x3fd9a1a6270e564d),
    );
}

/// Excel 20527 FORECAST.ETS.STAT on period-two histories of 6 and 7 points
/// selects alpha/gamma from the full SEASONAL_PARAMETERS grid (dc-iuwct.57).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_stat_period_two_six_and_seven() {
    let p2_n6_2: Vec<f64> = [
        0x3ff95d9edd96359a_u64, 0x400fee611f958cd7, 0x400eae528535b5a2,
        0x4019e7e77fbfc9db, 0x4018bf53e9db2684, 0x402197e3786162ba,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    let t6 = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    exact(
        call("FORECAST.ETS.STAT", vec![col(&p2_n6_2), t6.clone(), n(1.0), n(2.0)]),
        f64::from_bits(0x3f60624dd2f1a9fc),
    );
    exact(
        call("FORECAST.ETS.STAT", vec![col(&p2_n6_2), t6, n(3.0), n(2.0)]),
        f64::from_bits(0x3fd0000000000000),
    );
    let p2_n7_0: Vec<f64> = [
        0x401939622c37a94d_u64, 0x401ec6e1f0bde90f, 0x4021a4202c02434b, 0x40249cfa7918bdbb,
        0x40268f6822a018ca, 0x402995c215452a1e, 0x402b778fd252fa25,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    let t7 = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    exact(
        call("FORECAST.ETS.STAT", vec![col(&p2_n7_0), t7, n(3.0), n(2.0)]),
        f64::from_bits(0x3fe8000000000000),
    );
}

/// Excel 20527 seasonal starting states below four cycles (oracle corpus dcj9k_r38_ets rows
/// 1737-1738 and 2633-2634, period 4 on 8 and 12 points): the history is extended to
/// ceil(3.5 p) points before the phase-mean chain, and the parameter search runs on the extension.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_short_seasonal_history_extends_before_the_starting_states() {
    let history = [2.0, 3.5, 3.75, 5.75, 5.5, 7.0, 8.5, 8.75, 10.75, 10.5, 12.0, 13.5];
    for (len, forecast, confidence) in [
        (8, 0x4022_67d9_aaec_4dee_u64, 0x3fea_7dd8_7764_7300_u64),
        (12, 0x402c_5a7e_22cd_f86c, 0x3ff4_23d3_cf16_5a7c),
    ] {
        let y = col(&history[..len]);
        let timeline: Vec<f64> = (1..=len).map(|v| v as f64).collect();
        let target = n(len as f64 + 1.0);
        exact(call("FORECAST.ETS", vec![target.clone(), y.clone(), col(&timeline), n(4.0), n(0.0), n(1.0)]), f64::from_bits(forecast));
        exact(
            call("FORECAST.ETS.CONFINT", vec![target, y, col(&timeline), n(0.95), n(4.0), n(0.0), n(1.0)]),
            f64::from_bits(confidence),
        );
    }
}

/// Excel 20527's seasonal search and trend reset (eng23 probe_long): the search validates on
/// min(floor(0.4 N), max(10, 2p, ceil(N/5))) points, so period 12 on 44 points selects (0.251, 0.001, 0.25);
/// an unstable final trend restarts from the last observation with the starting trend (period 2).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonal_search_window_and_trend_reset() {
    let reset: [f64; 44] = [10.372, 11.762, 10.235, 12.325, 8.256, 8.925, 10.819, 9.045, 18.416, 14.112, 16.82, 8.707, 15.913, 20.456, 12.851, 24.094, 17.563, 18.107, 7.596, 15.05, 2.075, -8.378, 10.762, 2.365, 26.789, 0.201, 13.276, 4.61, 19.964, 17.171, 12.494, 28.971, -11.222, -11.303, 2.716, 4.279, 22.65, 28.144, 44.542, 35.896, -22.565, 39.122, -17.413, 14.485];
    let long: [f64; 44] = [10.106, 9.916, 10.642, 8.857, 7.505, 9.895, 9.41, 8.374, 5.372, 9.798, 5.091, 16.738, 4.571, 0.874, 21.259, -2.631, 24.382, 19.345, 19.872, 15.194, 27.922, 15.677, 11.242, 12.93, 1.527, 4.745, -9.307, 10.736, 6.989, 23.194, -3.645, 3.385, 6.949, 30.599, -15.173, 34.992, -4.434, 34.577, -16.609, 28.029, 40.318, 50.613, 49.53, -19.409];
    let timeline: Vec<f64> = (1..=44).map(|v| v as f64).collect();
    for (history, period, forecast) in [(&reset, 2.0, 0x402b_8ce3_12c6_fcef_u64), (&long, 12.0, 0x4039_6799_c47a_4cba)] {
        exact(call("FORECAST.ETS", vec![n(45.0), col(history), col(&timeline), n(period)]), f64::from_bits(forecast));
    }
    for (statistic, expected) in [(1.0, 0.251), (2.0, 0.001), (3.0, 0.25)] {
        exact(call("FORECAST.ETS.STAT", vec![col(&long), col(&timeline), n(statistic), n(12.0)]), expected);
    }
    // 52 points validate on ceil(52/5) = 11, which selects (0.501, 0.001, 0.001).
    let longer: [f64; 52] = [9.769, 9.928, 10.97, 9.601, 10.942, 9.917, 6.524, 9.292, 5.256, 12.581, 0.159, -0.637, 18.481, -3.438, -2.104, -5.825, 1.0, 21.576, 7.269, 11.816, 17.014, -8.779, 2.71, 29.582, -6.056, -1.32, 27.214, 34.437, 2.495, 22.359, 2.569, 33.835, 39.645, 30.745, -15.475, 39.416, 32.273, 42.691, 19.217, 3.864, -5.933, 3.383, -21.059, 16.046, 25.577, -34.637, -9.662, -21.068, -29.524, -35.949, 40.94, 57.391];
    let timeline: Vec<f64> = (1..=52).map(|v| v as f64).collect();
    exact(call("FORECAST.ETS", vec![n(53.0), col(&longer), col(&timeline), n(4.0)]), f64::from_bits(0x404f_9121_778a_a4d5));
    exact(call("FORECAST.ETS.STAT", vec![col(&longer), col(&timeline), n(1.0), n(4.0)]), 0.501);
}

/// Excel 20527's nonseasonal search uses the same validation window (eng23 probe_nons):
/// 64 points validate on ceil(64/5) = 13 and select (0.666667, 0.166667).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_nonseasonal_search_window_grows_with_the_history() {
    let history: [f64; 64] = [11.327, 10.085, 10.324, 10.613, 11.333, 12.334, 12.074, 12.368, 11.87, 12.671, 12.336, 11.357, 14.9, 12.379, 13.826, 14.992, 15.793, 16.702, 15.926, 16.8, 15.064, 16.281, 14.81, 14.686, 15.299, 13.397, 13.579, 13.647, 12.636, 11.619, 10.541, 10.918, 9.538, 10.308, 7.993, 7.95, 8.062, 7.792, 5.701, 4.655, 2.675, 1.997, 0.853, 0.02, -2.141, -0.991, -5.925, -6.087, -5.298, -6.696, -7.319, -7.416, -9.602, -9.515, -8.59, -12.254, -13.38, -13.238, -13.489, -17.939, -17.274, -18.324, -19.293, -21.15];
    let timeline: Vec<f64> = (1..=64).map(|v| v as f64).collect();
    exact(call("FORECAST.ETS", vec![n(65.0), col(&history), col(&timeline), n(0.0)]), f64::from_bits(0xc036_19f9_dacd_25b2));
    exact(call("FORECAST.ETS.STAT", vec![col(&history), col(&timeline), n(1.0), n(0.0)]), 0.666667);
    exact(call("FORECAST.ETS.STAT", vec![col(&history), col(&timeline), n(2.0), n(0.0)]), 0.166667);
}

/// Excel 20527 checks a scalar history against the longer timeline before reading the history.
/// An error given directly as the history is the answer before the lengths are compared (Excel
/// 16.0.20625, sweep280 stats r11 s01 and s01b: `=FORECAST.ETS(5,#DIV/0!,{1;2;3;4;5})`,
/// `=FORECAST.ETS.SEASONALITY(#DIV/0!,{1;2;3;4;5})` and `=FORECAST.ETS.STAT(#DIV/0!,{1;2;3;4;5},1)`
/// are #DIV/0!, while `=FORECAST.ETS(5,C1,B1:B6)` with #DIV/0! in C1 is #N/A).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_scalar_history_shape_precedes_its_value() {
    let timeline = arr(vec![vec![3.0], vec![1.0], vec![1.0], vec![4.0]]);
    for history in [n(7.0), t("bad"), b(false), calc_func::value::CalcValue::empty()] {
        for name in ["FORECAST.ETS", "FORECAST.ETS.CONFINT"] {
            error(call(name, vec![n(10.0), history.clone(), timeline.clone()]), NA);
        }
        error(call("FORECAST.ETS.SEASONALITY", vec![history.clone(), timeline.clone()]), NA);
        error(call("FORECAST.ETS.STAT", vec![history, timeline.clone(), n(1.0)]), NA);
    }
    for name in ["FORECAST.ETS", "FORECAST.ETS.CONFINT"] {
        error(call(name, vec![n(10.0), e(Div0), timeline.clone()]), Div0);
    }
    error(call("FORECAST.ETS.SEASONALITY", vec![e(Div0), timeline.clone()]), Div0);
    error(call("FORECAST.ETS.STAT", vec![e(Div0), timeline, n(1.0)]), Div0);
}

/// Excel 16.0.20625 (Touchstone, dc-4w7he, 22 of 22 asks): FORECAST.ETS.SEASONALITY answers #N/A
/// wherever the history and timeline lengths differ, longer history included. Fuzz sweep record
/// 00009555 (dc-j9k.752 to .755) recorded #NUM!, which Excel does not reproduce.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_seasonality_history_longer_than_timeline_is_na() {
    let four = col(&[10.0, 12.0, 14.0, 16.0]);
    let eight = col(&[10.0, 12.0, 15.0, 13.0, 16.0, 19.0, 17.0, 20.0]);
    // .752: two arguments, scalar timeline.
    error(call("FORECAST.ETS.SEASONALITY", vec![four.clone(), n(0.75)]), NA);
    // .753: four arguments.
    error(call("FORECAST.ETS.SEASONALITY", vec![eight.clone(), n(0.25), n(1.0), n(1.0)]), NA);
    // .754: three arguments.
    error(call("FORECAST.ETS.SEASONALITY", vec![eight, n(0.75), n(2.0)]), NA);
    // .755: three against two, the completion argument left blank.
    let history = arr(vec![vec![f64::from_bits(0xc011_bfe1_d817_7280)], vec![f64::from_bits(0x4082_26e2_ab88_ba86)], vec![f64::from_bits(0x4072_af37_15e0_c8b4)]]);
    let timeline = arr(vec![vec![f64::from_bits(0xc084_5d5b_c1a8_3094)], vec![f64::from_bits(0x408a_d26d_5d96_ee7e)]]);
    error(call("FORECAST.ETS.SEASONALITY", vec![history, timeline, calc_func::value::CalcValue::empty()]), NA);
    // dc-j9k.758 to .761 and .780 (fuzz sweep records 00010087, 00011683): the same #N/A.
    let ten = col(&[10.0, 12.0, 14.0, 16.0]);
    error(call("FORECAST.ETS.SEASONALITY", vec![ten.clone(), n(0.5), n(0.5)]), NA);
    error(call("FORECAST.ETS.SEASONALITY", vec![ten.clone(), n(f64::from_bits(0x3fef_ffe7_ba37_5f31))]), NA);
    error(call("FORECAST.ETS.SEASONALITY", vec![ten, n(0.0), n(0.0), n(1.0)]), NA);
    let h6 = col(&[f64::from_bits(0xc08a_bc03_a445_3220), f64::from_bits(0x4055_bbe5_4228_c568), f64::from_bits(0xc08e_638f_3f50_d35a),
        f64::from_bits(0x408a_0d7e_1ee0_332c), f64::from_bits(0x4082_5a64_e26b_b16a), f64::from_bits(0xc08f_37e4_9bee_98ce)]);
    let t2 = col(&[f64::from_bits(0xc00a_a217_2fbe_5200), f64::from_bits(0x4088_09d0_e0da_05f3)]);
    error(call("FORECAST.ETS.SEASONALITY", vec![h6, t2, calc_func::value::CalcValue::empty()]), NA);
    let h5 = col(&[f64::from_bits(0xc086_2f49_29ef_b038), f64::from_bits(0xc07a_fddc_79d7_546c), f64::from_bits(0x408e_1dee_98f4_eb1c),
        f64::from_bits(0x406c_1127_75fa_7030), f64::from_bits(0x4082_91c8_124d_b6dc)]);
    let t4 = col(&[f64::from_bits(0xc084_6ab4_eafe_2b19), f64::from_bits(0x4077_29bb_ac97_6ed0), f64::from_bits(0x4087_bf1e_cbfd_50ee), f64::from_bits(0xc089_e1b8_2e62_56da)]);
    error(call("FORECAST.ETS.SEASONALITY", vec![h5, t4, calc_func::value::CalcValue::empty(), n(f64::from_bits(0x3fb9_9999_9999_999a))]), NA);
    // A history shorter than its timeline is #N/A too.
    error(call("FORECAST.ETS.SEASONALITY", vec![col(&[10.0, 12.0]), col(&[1.0, 2.0, 3.0, 4.0])]), NA);
}

/// Excel 16.0.20625, dc-j9k.415 and dc-j9k.416: option coercion precedes unequal numeric vectors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_coerces_scalar_options_before_unequal_vector_lengths() {
    let values = col(&[10.0, 12.0]);
    let timeline = col(&[1.0, 2.0, 3.0, 4.0]);
    error(call("FORECAST.ETS.STAT", vec![values.clone(), timeline.clone(), n(-0.5), n(-4.0), e(Div0)]), Div0);
    error(call("FORECAST.ETS.STAT", vec![timeline.clone(), values.clone(), n(8.0), t("FALSE")]), Value);
    error(call("FORECAST.ETS.STAT", vec![values.clone(), timeline.clone(), n(-0.5), n(-4.0)]), NA);
    error(call("FORECAST.ETS.SEASONALITY", vec![values.clone(), timeline.clone(), e(Div0)]), Div0);
    error(call("FORECAST.ETS", vec![n(9.0), values.clone(), timeline.clone(), n(0.0), e(Div0)]), Div0);
    error(call("FORECAST.ETS.CONFINT", vec![n(9.0), values, timeline, n(0.95), n(0.0), n(1.0), e(Ref)]), Ref);
}

/// Excel 20527 serial controls: numeric options preserve an earlier worksheet error
/// before the unequal history shape, while numeric options alone leave #N/A. An error given
/// directly as the history comes before the options' (Excel 16.0.20625, sweep280 stats r11 s01b:
/// `=FORECAST.ETS(5,#DIV/0!,{1;2},#N/A)` is #DIV/0!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_scalar_history_with_numeric_options_keeps_error_order() {
    use calc_func::value::WorksheetErrorCode::{Name, Null};
    let timeline = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    for code in [Null, Value, Ref, Name, Num, NA] {
        error(call("FORECAST.ETS.STAT", vec![e(Div0), timeline.clone(), n(1.0), e(code), e(Ref)]), Div0);
        error(call("FORECAST.ETS", vec![n(5.0), e(Div0), col(&[1.0, 2.0]), e(code)]), Div0);
    }
    for history in [n(3.0), t("bad"), b(false), calc_func::value::CalcValue::empty()] {
        for code in [Null, Div0, Value, Ref, Name, Num, NA] {
            error(call("FORECAST.ETS.STAT", vec![history.clone(), timeline.clone(), n(1.0), e(code), e(Ref)]), code);
            error(call("FORECAST.ETS.SEASONALITY", vec![history.clone(), timeline.clone(), n(1.0), e(code)]), code);
        }
        error(call("FORECAST.ETS.STAT", vec![history.clone(), timeline.clone(), n(1.0), n(-2.0)]), NA);
        error(call("FORECAST.ETS.SEASONALITY", vec![history, timeline.clone(), n(1.0), n(-2.0)]), NA);
    }
}

/// Excel 20527 reads text options in the recorded locale before the history shape.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_scalar_history_reads_text_options_in_the_calculation_environment() {
    use calc_func::locale::{CalcEnvironment, DateSystem, FormatProfile};
    let mut env = CalcEnvironment {
        compatibility_version: 2,
        date_system: DateSystem::System1900,
        profile: FormatProfile::for_culture("en-ZA").and_then(|p| p.with_separators(".", " ")),
        now: None,
    };
    let timeline = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    for name in ["FORECAST.ETS.STAT", "FORECAST.ETS.SEASONALITY"] {
        for (option, expected) in [("bad", Value), ("1,234", Value), ("1", NA), ("25%", NA)] {
            error(call_in(&env, None, None, name, vec![n(3.0), timeline.clone(), n(1.0), t(option)]), expected);
        }
        assert!(matches!(
            call_in(&env, None, None, name, vec![n(3.0), timeline.clone(), n(1.0), t("1/2")]),
            Err(calc_func::FunctionFault::NotImplemented { .. })
        ));
        env.now = Some(46318.6);
        error(call_in(&env, None, None, name, vec![n(3.0), timeline.clone(), n(1.0), t("1/2")]), NA);
        env.now = None;
    }
}

/// Excel 20527 rejects lost-addend beta shapes for normal probabilities through one half.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_rejects_lost_shape_addend() {
    for name in ["BETA.INV", "BETAINV"] {
        let alpha = 2.0_f64.powi(80);
        let beta = f64::from_bits(1.0_f64.to_bits() + 1);
        for p in [f64::MIN_POSITIVE, 0.25, 0.5] {
            error(call(name, vec![n(p), n(alpha), n(beta)]), Num);
            error(call(name, vec![n(p), n(alpha), n(beta), n(-10.0), n(20.0)]), Num);
        }
        error(call(name, vec![n(0.25), n(alpha), n(beta), t("bad"), n(20.0)]), Value);
        error(call(name, vec![n(0.0), n(alpha), n(beta)]), Num);
        exact(call(name, vec![n(f64::from_bits(0.5_f64.to_bits() + 1)), n(alpha), n(beta)]), 1.0);
    }
}

/// Excel 20527 rejects separated tiny shapes while preserving bound errors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_tiny_shape_checks_starting_density() {
    for name in ["BETA.INV", "BETAINV"] {
        for (alpha, beta) in [
            (2.0_f64.powi(-100), 100.0),
            (2.0_f64.powi(-100), 2.0_f64.powi(-99)),
            (2.0_f64.powi(-53), 2.0_f64.powi(-52)),
        ] {
            for p in [f64::MIN_POSITIVE, 0.25, 0.5] {
                error(call(name, vec![n(p), n(alpha), n(beta)]), Num);
                error(call(name, vec![n(p), n(alpha), n(beta), n(-10.0), n(20.0)]), Num);
            }
        }
        error(call(name, vec![n(0.25), n(2.0_f64.powi(-100)), n(100.0), t("bad")]), Value);
    }
}

/// Excel 20527's large right-tail inverse uses an x87 factor multiplication.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_right_inverse_admits_large_degrees() {
    let cases = [
        (0x0010_0000_0000_0000, 0x4956_c16c_8e75_19d3, 0x4956_c2f8_fb3d_ac40),
        (0x3f50_624d_d2f1_a9fc, 0x6d7b_899e_ef77_4458, 0x6d7b_8b7e_aaff_2423),
        (0x3ddb_7cdf_d9d7_bdbb, 0x62e1_d1ba_3413_9d79, 0x62e1_d2f0_a1fc_0f7a),
        (0x3fe0_0000_0000_0000, 0x4950_0000_0000_0000, 0x4950_0116_bc77_4cb6),
        (0x2b2b_ff2e_e48e_0530, 0x63bd_362c_8e75_19d3, 0x63bd_3829_73d1_9f88),
        (0x3fe0_0000_0000_0000, 0x4720_0000_0000_0000, 0x4720_0116_bc77_4cb6),
        (0x3fb9_9999_9999_999a, 0x4720_fa33_55c9_40b4, 0x4720_fb5b_18ff_a4b0),
        (0x3fe0_0000_0000_0000, 0x472a_56d3_12c0_0480, 0x472a_589d_ed93_fe6f),
        (0x3fe0_0000_0000_0000, 0x4951_cd01_7362_be52, 0x4951_ce37_8f09_7e45),
        (0x3fe6_a9e9_3a60_2ca9, 0x46b7_b533_bae0_0b4a, 0x46b7_b6d0_be84_bf6e),
        (0x3fd3_66d1_dfde_b4e0, 0x46aa_d9d1_9f32_4eca, 0x46aa_dba5_6414_10a6),
    ];
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        for (p, degrees, result) in cases {
            exact(call(name, vec![n(f64::from_bits(p)), n(f64::from_bits(degrees))]), f64::from_bits(result));
        }
        let degrees = 2.0_f64.powi(200);
        error(call(name, vec![n(0.0), n(degrees)]), Num);
        exact(call(name, vec![n(1.0), n(degrees)]), 0.0);
        error(call("CHISQ.INV", vec![n(0.5), n(degrees)]), Num);
    }
}

/// Excel 20527 scales the large-shape unit inverse with a separate x87 store.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_inverse_matches_large_shape_scaling() {
    let cases = [
        (0x3fec_cccc_cccc_cccd, 0x5df6_7e78_87dc_b90c, 0x4cba_fe6a_9e9b_35d4, 0x6ac2_fae3_4dc6_a8fd),
        (0x0010_0000_0000_0000, 0x587c_1092_a7c1_c484, 0x2d59_6052_5a69_d7fc, 0x45e6_42f0_3bae_1492),
        (0x3fb9_9999_9999_999a, 0x4af4_4536_0eb4_9a78, 0x3a75_3052_f0fb_5722, 0x457a_d9e3_4fbd_cb4f),
        (0x3fb9_9999_9999_999a, 0x4fc4_f326_1b3d_8490, 0x2e5e_ef3a_7734_d192, 0x3e34_41f2_d55b_c53f),
        (0x3fb9_9999_9999_999a, 0x61a4_1dde_9fa2_3430, 0x4611_575d_b9da_b301, 0x67c5_cf10_a036_23aa),
        (0x0010_0000_0000_0000, 0x4950_0000_0000_0000, 0x26f0_0000_0000_0000, 0x3050_0116_bc77_4cb6),
        (0x3fef_ffff_ffff_ffff, 0x656f_ffff_ffff_ffff, 0x58ef_ffff_ffff_ffff, 0x7e70_0116_bc77_4cb6),
        (0x0010_0000_0000_0000, 0x4720_0000_0000_0000, 0x26f0_0000_0000_0000, 0x2e20_0116_bc77_4cb6),
        (0x3fb9_9999_9999_999a, 0x472a_56d3_12c0_0480, 0x400a_0000_0000_0000, 0x4745_6800_5108_3eba),
    ];
    for name in ["GAMMA.INV", "GAMMAINV"] {
        for (p, alpha, beta, result) in cases {
            exact(
                call(name, vec![n(f64::from_bits(p)), n(f64::from_bits(alpha)), n(f64::from_bits(beta))]),
                f64::from_bits(result),
            );
        }
        let alpha = 2.0_f64.powi(200);
        exact(call(name, vec![n(0.0), n(alpha), n(1.0)]), 0.0);
        error(call(name, vec![n(1.0), n(alpha), n(1.0)]), Num);
    }
}

/// Excel 20527 stores both stages of scaled normal inverse arithmetic through x87.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn normal_inverse_stores_scaled_midpoints() {
    let p = f64::from_bits(0x3fa4_7739_38ac_f552);
    for name in ["NORM.INV", "NORMINV"] {
        for (mean, sigma, expected) in [
            (0x0000_0000_0000_0000, 0x3ff0_90dc_109a_3d78, 0xbffd_01c9_8292_a390),
            (0xba90_0080_0000_0000, 0x3de0_3ef4_43e0_15ec, 0xbdec_725e_af75_b6d4),
        ] {
            exact(call(name, vec![n(p), n(f64::from_bits(mean)), n(f64::from_bits(sigma))]), f64::from_bits(expected));
        }
    }
    for name in ["LOGNORM.INV", "LOGINV"] {
        for (mean, sigma, expected) in [
            (0x0000_0000_0000_0000, 0x3ff0_90dc_109a_3d78, 0x3fc4_e2e5_4017_cf9d),
            (0xba90_0080_0000_0000, 0x3de0_3ef4_43e0_15ec, 0x3fef_ffff_ffe3_8da1),
        ] {
            exact(call(name, vec![n(p), n(f64::from_bits(mean)), n(f64::from_bits(sigma))]), f64::from_bits(expected));
        }
    }
}

/// Excel 20527 finds no seasonality in directly observed five-point curved histories.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_seasonality_detects_strict_curvature() {
    let times = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    for values in [
        [1.0, 2.0, 4.0, 7.0, 11.0],
        [-1.0, -2.0, -4.0, -7.0, -11.0],
    ] {
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&values), times.clone()]), 0.0);
    }
    // This non-curved history selects period two in Excel and must not use
    // the strict-curvature route.
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&[1.0, 2.0, 3.2, 3.1, 5.0]), times]), 2.0);
}

/// Excel 20527 rejects far future horizons even when subtraction is inexact.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_checks_large_horizon_before_exact_subtraction() {
    let values = arr(vec![vec![1.2, 2.7, 3.1, 4.4, 5.3]]);
    for (target, times) in [
        (2.0_f64.powi(54), vec![1.0, 2.0, 3.0, 4.0, 5.0]),
        (1e6 + (4.0 + 2.0_f64.powi(54)) * 0.125,
         vec![1e6, 1e6 + 0.125, 1e6 + 0.25, 1e6 + 0.375, 1e6 + 0.5]),
    ] {
        for name in ["FORECAST.ETS", "FORECAST.ETS.CONFINT"] {
            error(call(name, vec![n(target), values.clone(), arr(vec![times.clone()])]), Num);
        }
    }
}

/// Excel 20527 forms the tiny-confidence normal probability through an x87 complement.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_confint_zero_probability_precedes_fractional_horizon() {
    let values = arr(vec![vec![1.2, 2.7, 3.1, 4.4, 5.3]]);
    let times = arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]);
    for confidence in [0.0, 1e-100, f64::from_bits(0x3ca7_feff_ffff_ffff)] {
        exact(call("FORECAST.ETS.CONFINT", vec![n(5.25), values.clone(), times.clone(), n(confidence)]), 0.0);
        error(call("FORECAST.ETS.CONFINT", vec![n(5.0), values.clone(), times.clone(), n(confidence)]), Num);
        error(call("FORECAST.ETS.CONFINT", vec![n(2.0_f64.powi(31) + 5.0), values.clone(), times.clone(), n(confidence)]), Num);
    }
    assert!(matches!(
        call("FORECAST.ETS.CONFINT", vec![n(5.25), values.clone(), times.clone(), n(f64::from_bits(0x3ca7_ff00_0000_0000))]),
        Ok(_)
    ));
    // Touchstone (eng21): the default interval grows from zero across the first step
    // as sqrt(fraction) times the one-step interval, matching Excel's exact bits.
    let one_step = f64::from_bits(0x3fd3_65bd_64d3_5b62);
    exact(call("FORECAST.ETS.CONFINT", vec![n(6.0), values.clone(), times.clone()]), one_step);
    // Excel: 5.25 -> 0.1515423528969349, half of its own one-step interval.
    exact(call("FORECAST.ETS.CONFINT", vec![n(5.25), values.clone(), times.clone()]), one_step * 0.5);
    exact(call("FORECAST.ETS.CONFINT", vec![n(5.001), values.clone(), times.clone()]), one_step * (5.001_f64 - 5.0).sqrt());
    error(call("FORECAST.ETS.CONFINT", vec![n(5.0005), values.clone(), times]), Num);
    let incomplete = arr(vec![vec![1.0, 1.0, 2.0, 4.0, 7.0]]);
    error(call("FORECAST.ETS.CONFINT", vec![n(7.25), values, incomplete, n(1e-100)]), Num);
}

/// Excel 20527 snaps close targets and uses stored x87 interpolation elsewhere.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_interpolates_fractional_future_targets() {
    let values = arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]);
    let times = arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]);
    for (target, expected) in [(5.0005, 5.0), (5.001, 5.001), (5.25, 5.25), (5.5, 5.5), (5.999, 5.999), (5.9995, 6.0)] {
        exact(call("FORECAST.ETS", vec![n(target), values.clone(), times.clone(), n(0.0)]), expected);
    }
    let d = 732_757_574_657.0;
    let halfway = arr(vec![vec![-2.0 * d, -d, 0.0, d, 2.0 * d]]);
    exact(
        call("FORECAST.ETS", vec![n(f64::from_bits(0x4017_6381_7c9d_7802)), halfway, times, n(0.0)]),
        f64::from_bits(0x427e_5c07_54c8_7711),
    );
}

/// Excel 20527: range and singleton results precede significance validation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn percentrank_orders_range_singleton_and_argument_errors() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(5.0), CalcValue::empty(), n(2.0), n(4.0), e(Div0)]);
    let one = sheet.area(1, 1, 2, 1);
    let empty = sheet.area(2, 1, 2, 1);
    let pair = sheet.area(3, 1, 4, 1);
    let sample_error = sheet.area(5, 1, 5, 1);
    for name in ["PERCENTRANK", "PERCENTRANK.INC", "PERCENTRANK.EXC"] {
        for sig in [-1.0, 0.0, 0.5, 3.0] {
            exact(call_on(&mut sheet, name, vec![one.clone(), n(5.0), n(sig)]), 1.0);
            error(call_on(&mut sheet, name, vec![one.clone(), n(4.0), n(sig)]), NA);
        }
        error(call_on(&mut sheet, name, vec![empty.clone(), n(5.0), n(0.0)]), NA);
        error(call_on(&mut sheet, name, vec![pair.clone(), n(4.0), n(0.0)]), Num);
        error(call_on(&mut sheet, name, vec![pair.clone(), n(5.0), n(0.0)]), NA);
        error(call_on(&mut sheet, name, vec![sample_error.clone(), e(NA), e(Num)]), NA);
        error(call_on(&mut sheet, name, vec![sample_error.clone(), n(5.0), e(Num)]), Num);
        error(call(name, vec![t("bad"), e(NA), e(Num)]), Value);
    }
}

/// Excel 20527 returns these subnormal inverse-lognormal results as numbers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lognormal_inverse_publishes_subnormal_results() {
    for name in ["LOGINV", "LOGNORM.INV"] {
        for (mean, bits) in [
            (-709.0, 0x0008_bfe5_5de0_2338),
            (-720.0, 0x0000_0009_93b4_dc95),
            (-735.0, 0x0000_0000_0000_3127),
            (-745.0, 0x0000_0000_0000_0001),
            (-746.0, 0),
        ] {
            exact(call(name, vec![n(0.5), n(mean), n(1.0)]), f64::from_bits(bits));
        }
    }
}

/// Excel 16.0.20625, dc-j9k.404: a non-finite normal inverse is a lognormal inverse error.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lognormal_inverse_rejects_overflow_before_exponentiation() {
    for name in ["LOGINV", "LOGNORM.INV"] {
        error(
            call(name, vec![n(f64::from_bits(0x3f56_7dcc_05dd_5000)), n(1.0), n(f64::from_bits(0x7fe0_ba7d_b52e_ed08))]),
            Num,
        );
        error(call(name, vec![n(0.2), n(-f64::MAX), n(1e300)]), Num);
        exact(call(name, vec![n(0.2), n(0.0), n(1e300)]), 0.0);
    }
}

/// Excel 20527: scalar sigma does not bypass the sample-size check.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn z_test_checks_sample_count_after_scalar_argument_errors() {
    let mut sheet = Sheet::new();
    sheet.column(2, 1, vec![n(2.0), n(4.0)]);
    let empty = sheet.area(1, 1, 1, 1);
    let single = sheet.area(2, 1, 2, 1);
    let pair = sheet.area(2, 1, 3, 1);
    for name in ["Z.TEST", "ZTEST"] {
        for sigma in [1.0, 0.0, -1.0] {
            error(call_on(&mut sheet, name, vec![empty.clone(), n(3.0), n(sigma)]), NA);
            error(call_on(&mut sheet, name, vec![single.clone(), n(3.0), n(sigma)]), Div0);
        }
        error(call_on(&mut sheet, name, vec![single.clone(), n(3.0)]), Div0);
        error(call_on(&mut sheet, name, vec![empty.clone(), n(3.0), e(Div0)]), Div0);
        error(call_on(&mut sheet, name, vec![empty.clone(), e(Div0), e(NA)]), Div0);
        error(call(name, vec![t("hello"), e(Num), e(NA)]), Value);
        error(call(name, vec![t("12"), e(Num), e(NA)]), Num);
        error(call_on(&mut sheet, name, vec![pair.clone(), n(3.0), n(-1.0)]), Num);
        exact(call_on(&mut sheet, name, vec![pair.clone(), n(3.0), n(1.0)]), 0.5);
    }
}

/// Excel 16.0.20625, dc-j9k.407 and dc-j9k.408: ZTEST publishes the midpoint on standardization overflow.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn z_test_standardization_overflow_returns_the_midpoint() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(f64::from_bits(0x3f16_c9f8_3b0c_3bab)), n(f64::from_bits(0xbefb_fadd_4679_6187))]);
    sheet.column(1, 2, vec![n(1.0), n(5.0), n(3.0)]);
    sheet.column(1, 3, vec![n(f64::MAX), n(f64::MAX)]);
    let pair = sheet.area(1, 1, 2, 1);
    let triple = sheet.area(1, 2, 3, 2);
    let overflowed_mean = sheet.area(1, 3, 2, 3);
    for name in ["ZTEST", "Z.TEST"] {
        exact(call_on(&mut sheet, name, vec![pair.clone(), n(1e308)]), 0.5);
        exact(
            call_on(&mut sheet, name, vec![triple.clone(), n(-1.0), n(f64::from_bits(0x0010_0000_0000_0003))]),
            0.5,
        );
        exact(call_on(&mut sheet, name, vec![triple.clone(), n(1e150), n(1.0)]), 1.0);
        error(call_on(&mut sheet, name, vec![overflowed_mean.clone(), n(0.0), n(1.0)]), Num);
    }
}

/// Excel 16.0.20625, dc-j9k.409: omitted ZTEST sigma uses centered deviations.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn z_test_omitted_sigma_uses_centered_sample_variance() {
    let cases: &[(&[u64], u64, u64)] = &[
        (&[0x3fab_9ced_ccf2_972e, 0xbf22_64d0_54ae_4d67, 0x3f2d_44e8_7113_5994], 0xbfe0_0000_0000_0000, 0x1a10_07b1_e562_39e0),
        (&[0xc126_f6c6_891d_cd16, 0x401d_6a3a_5281_cb8c, 0x3ef0_63f6_833a_204a], 0x3fd3_ed41_ba91_34af, 0x3fea_ec45_0212_7c4c),
        (&[0x4069_88e1_258d_9e58, 0x4081_c1f5_3031_8f40], 0x4059_5000_0000_0000, 0x3fae_0878_dc8b_2107),
    ];
    for (sample, x, expected) in cases {
        let sample = arr(sample.iter().map(|&bits| vec![f64::from_bits(bits)]).collect());
        for name in ["ZTEST", "Z.TEST"] {
            exact(call(name, vec![sample.clone(), n(f64::from_bits(*x))]), f64::from_bits(*expected));
        }
    }
    for name in ["ZTEST", "Z.TEST"] {
        for sample in [vec![vec![1.0; 3]], vec![vec![0.0, 2e-154]]] {
            error(call(name, vec![arr(sample), n(0.0)]), Div0);
        }
        exact(call(name, vec![arr(vec![vec![0.0, 0.0, 0.0, 2e-154]]), n(0.0)]), 0.5);
    }
}

/// Excel 16.0.20527: a single blank cell differs from an array element or
/// a blank within a multi-cell range, and argument errors keep their order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sumproduct_single_blank_reference_and_error_order() {
    use calc_func::value::{CalcArray, CalcValue};
    let mut sheet = Sheet::new();
    sheet.column(2, 1, vec![n(2.0)]);
    let blank = sheet.area(1, 1, 1, 1);
    let range = sheet.area(1, 1, 2, 1);
    error(call_on(&mut sheet, "SUMPRODUCT", vec![blank.clone()]), Value);
    exact(call_on(&mut sheet, "SUMPRODUCT", vec![range]), 2.0);
    error(call_on(&mut sheet, "SUMPRODUCT", vec![blank.clone(), e(NA)]), Value);
    error(call_on(&mut sheet, "SUMPRODUCT", vec![e(NA), blank.clone()]), NA);
    sheet.column(1, 1, vec![CalcValue::empty()]);
    error(call_on(&mut sheet, "SUMPRODUCT", vec![blank]), Value);
    let array = CalcValue::array(CalcArray::from_rows(vec![vec![CalcValue::empty()]]).unwrap());
    exact(call("SUMPRODUCT", vec![array]), 0.0);
}

/// Excel 16.0.20625 admits every argument before returning errors held inside a factor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sumproduct_admission_precedes_held_errors() {
    use calc_func::value::{CalcArray, CalcValue};
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(1.0), e(NA)]);
    let range = sheet.area(1, 1, 2, 1);
    let blank = sheet.area(1, 2, 1, 2);
    let array = CalcValue::array(CalcArray::from_rows(vec![vec![n(1.0)], vec![e(NA)]]).unwrap());
    for held in [range, array] {
        error(call_on(&mut sheet, "SUMPRODUCT", vec![held.clone(), blank.clone()]), Value);
        error(call_on(&mut sheet, "SUMPRODUCT", vec![held.clone(), e(Div0)]), Div0);
        error(call_on(&mut sheet, "SUMPRODUCT", vec![held, arr(vec![vec![1.0, 2.0]])]), NA);
    }
    let single_error = sheet.area(2, 1, 2, 1);
    error(call_on(&mut sheet, "SUMPRODUCT", vec![single_error, blank]), NA);
}

/// Excel 20527 coerces the selector before sample errors and rejects negative fractions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn quartile_selector_admission_and_error_order() {
    let data = arr(vec![vec![1.0], vec![3.0], vec![5.0], vec![7.0]]);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(1.0), e(NA)]);
    let sample_error = sheet.area(1, 1, 2, 1);
    for name in ["QUARTILE", "QUARTILE.INC", "QUARTILE.EXC"] {
        for q in [-0.5, -f64::MIN_POSITIVE] {
            error(call(name, vec![data.clone(), n(q)]), Num);
        }
        error(call(name, vec![data.clone(), t("-0.5")]), Num);
        error(call_on(&mut sheet, name, vec![sample_error.clone(), n(-0.5)]), NA);
        error(call_on(&mut sheet, name, vec![sample_error.clone(), t("bad")]), Value);
        error(call_on(&mut sheet, name, vec![sample_error.clone(), e(Div0)]), Div0);
    }
    for name in ["QUARTILE", "QUARTILE.INC"] {
        exact(call(name, vec![data.clone(), n(4.5)]), 7.0);
        error(call(name, vec![data.clone(), n(5.0)]), Num);
    }
}

/// Excel 20527: the paired families reject a single blank reference before
/// inspecting multi-cell samples, while preserving singleton error order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn paired_statistics_single_blank_reference_and_error_order() {
    let mut sheet = Sheet::new();
    sheet.column(1, 2, vec![n(2.0), n(4.0), n(8.0)]);
    sheet.column(1, 3, vec![e(NA), n(4.0)]);
    let blank = sheet.area(1, 1, 1, 1);
    let numbers = sheet.area(1, 2, 3, 2);
    let error_range = sheet.area(1, 3, 2, 3);
    for name in ["CORREL", "COVAR", "COVARIANCE.P", "COVARIANCE.S", "F.TEST",
        "FTEST", "INTERCEPT", "PEARSON", "RSQ", "SLOPE", "STEYX", "SUMX2PY2",
        "SUMX2MY2", "SUMXMY2", "FORECAST", "FORECAST.LINEAR"] {
        let make_args = |left, right| {
            if name.starts_with("FORECAST") { vec![n(1.0), left, right] }
            else { vec![left, right] }
        };
        error(call_on(&mut sheet, name, make_args(blank.clone(), n(2.0))), Value);
        error(call_on(&mut sheet, name, make_args(numbers.clone(), blank.clone())), Value);
        error(call_on(&mut sheet, name, make_args(blank.clone(), e(NA))), Value);
        error(call_on(&mut sheet, name, make_args(e(NA), blank.clone())), NA);
        error(call_on(&mut sheet, name, make_args(error_range.clone(), blank.clone())), Value);
    }
    sheet.column(1, 1, vec![n(1.0), calc_func::value::CalcValue::empty(), n(3.0)]);
    let mixed = sheet.area(1, 1, 3, 1);
    exact(call_on(&mut sheet, "CORREL", vec![mixed, numbers]), 1.0);
}

/// Excel 20527 checks blank and error cells before singleton sample shape.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chisq_test_validates_singleton_sample_cells_before_shape() {
    let mut sheet = Sheet::new();
    sheet.column(1, 2, vec![n(3.0), e(NA)]);
    let blank = sheet.area(1, 1, 1, 1);
    let single_error = sheet.area(2, 2, 2, 2);
    let range = sheet.area(1, 2, 2, 2);
    for name in ["CHISQ.TEST", "CHITEST"] {
        error(call_on(&mut sheet, name, vec![blank.clone(), n(3.0)]), Value);
        error(call_on(&mut sheet, name, vec![n(3.0), blank.clone()]), Value);
        error(call_on(&mut sheet, name, vec![single_error.clone(), blank.clone()]), NA);
        error(call_on(&mut sheet, name, vec![blank.clone(), single_error.clone()]), Value);
        error(call_on(&mut sheet, name, vec![range.clone(), blank.clone()]), Value);
        error(call(name, vec![n(2.0), n(3.0)]), NA);
    }
}

/// Excel 20527 validates sample singletons, scalar options, then sample ranges.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn t_test_validates_tails_after_singleton_sample_errors() {
    let mut sheet = Sheet::new();
    sheet.column(1, 2, vec![n(3.0), e(NA)]);
    let blank = sheet.area(1, 1, 1, 1);
    let sample_error = sheet.area(2, 2, 2, 2);
    let range_with_error = sheet.area(1, 2, 2, 2);
    for name in ["T.TEST", "TTEST"] {
        for kind in [1.0, 2.0, 3.0] {
            error(call(name, vec![n(1.0), n(2.0), n(0.0), n(kind)]), Num);
            error(call(name, vec![n(1.0), n(2.0), n(3.0), n(kind)]), Num);
            error(call(name, vec![n(1.0), n(2.0), n(1.0), n(kind)]), Div0);
            error(call_on(&mut sheet, name, vec![blank.clone(), n(2.0), n(0.0), n(kind)]), Value);
            error(call_on(&mut sheet, name, vec![sample_error.clone(), n(2.0), n(0.0), n(kind)]), NA);
            error(call_on(&mut sheet, name, vec![range_with_error.clone(), n(2.0), n(0.0), n(kind)]), Num);
        }
        error(call(name, vec![n(1.0), n(2.0), n(0.0), e(NA)]), NA);
        error(call(name, vec![n(1.0), n(2.0), e(NA), n(0.0)]), NA);
        let tolerance = 2.0_f64.powi(-22) + 2.0_f64.powi(-33);
        for (slot, upper) in [(2, 1.0), (2, 3.0), (3, 1.0), (3, 4.0)] {
            let edge = upper - tolerance;
            for bits in [edge.to_bits() - 1, edge.to_bits()] {
                let mut args = vec![n(1.0), n(2.0), n(1.0), n(1.0)];
                args[slot] = n(f64::from_bits(bits));
                let admitted = if upper == 1.0 { bits == edge.to_bits() } else { bits < edge.to_bits() };
                error(call(name, args), if admitted { Div0 } else { Num });
            }
        }
    }
}

/// Excel20527: density reuses GAMMA.DIST's stored Poisson mass, avoiding overflow.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chisq_density_and_cdf_underflow_use_measured_gamma_route() {
    exact(
        call(
            "CHISQ.DIST",
            vec![n(f64::from_bits(0x4036_ffff_ffff_ffff)), n(303.0), n(0.0)],
        ),
        f64::from_bits(0x2932_bbd6_5525_05e0),
    );
    exact(
        call(
            "CHISQ.DIST",
            vec![n(f64::from_bits(0x333f_0bd0_d7ee_4008)), n(10.0), n(1.0)],
        ),
        0.0,
    );
}

/// Excel20527 fresh controls: stored tail endpoint, signed modern tail,
/// legacy tails conversion, density domains and the signed inverse graph.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_stored_tails_and_admission_match_excel() {
    exact(call("T.DIST", vec![n(-1e-9), n(5.0), b(true)]), 0.5);
    exact(call("T.DIST.2T", vec![n(1e-9), n(5.0)]), 1.0);
    exact(call("T.DIST.RT", vec![n(-1.0), n(1.0)]), 0.75);
    error(call("TDIST", vec![n(-1.0), n(1.0), n(1.0)]), Num);
    error(call("T.DIST", vec![n(1e200), n(5.0), b(true)]), Num);
    error(call("T.DIST", vec![n(0.0), n(0.5), b(false)]), Div0);
    error(call("T.DIST", vec![n(0.0), n(0.5), b(true)]), Num);
    exact(
        call("T.DIST", vec![n(0.0), n(1e100), b(false)]),
        f64::from_bits(0x3fd9_8845_33d4_3651),
    );
    let edge = f64::from_bits(0x3fef_ffff_7ff0_0000);
    error(
        call(
            "TDIST",
            vec![n(0.1), n(5.0), n(f64::from_bits(edge.to_bits() - 1))],
        ),
        Num,
    );
    exact(
        call("TDIST", vec![n(0.1), n(5.0), n(edge)]),
        f64::from_bits(0x3fdd_934b_16c7_934b),
    );
}

/// Excel 20527 publishes these tiny Student-t tails as zero, including text input.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_tail_flushes_measured_subnormal_results() {
    let x = n(f64::from_bits(0x4684_49cc_b7da_4c64));
    exact(call("T.DIST.2T", vec![x.clone(), n(10.0)]), 0.0);
    exact(call("TDIST", vec![x, n(10.0), n(2.0)]), 0.0);
    let degrees = n(f64::from_bits(0x407d_79c3_9f40_2c68));
    exact(call("T.DIST.RT", vec![t("1e2"), degrees.clone()]), 0.0);
    exact(call("TDIST", vec![t("1e2"), degrees, n(1.0)]), 0.0);
    exact(
        call("T.DIST.2T", vec![n(f64::from_bits(0x46fc_f908_8f7b_18b0)), n(9.0)]),
        f64::from_bits(0x0138_52fd_89f2_b1cd),
    );
    error(call("T.DIST.2T", vec![n(1e200), n(2.0)]), Num);
}

/// Excel 16.0.20625 (lx5, dc-j9k.329): the incomplete beta power series for `b = 1/2` multiplies
/// each term by `x * (0.5 + (0.5 - b/n))` (the factor formed first, then the running product),
/// every operation stored. The earlier `((n - b) x) / n` factor missed these rows by 1 or 2 ULP.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_power_series_term_factor_matches_excel_on_half_shape_rows() {
    let beta_rows: [(u64, u64, u64); 9] = [
        (0x3fe5801b710018ab, 0x4000000000000000, 0x3fce0c85e2c4704c),
        (0x3fe5fe29c5c39a53, 0x402a000000000000, 0x3f603243e498326d),
        (0x3fe374da7c4c0843, 0x4034800000000000, 0x3eddd4769d938868),
        (0x3fe382557ca67f4c, 0x4037000000000000, 0x3ec160e8a628936f),
        (0x3fe51a2f402fd0c4, 0x403b800000000000, 0x3ebfc7710f6a60ff),
        (0x3fe3c4a4b4634638, 0x403f000000000000, 0x3e6c0789c345bb4a),
        (0x3fe48b1461ec7028, 0x4041800000000000, 0x3e5e88119c826eb2),
        (0x3fe555c6bc53bb51, 0x4043c00000000000, 0x3e52112b2b506545),
        (0x3fe45c5c384ff621, 0x4046800000000000, 0x3deb613e3905522c),
    ];
    for (x, a, excel) in beta_rows {
        let got = call(
            "BETA.DIST",
            vec![n(f64::from_bits(x)), n(f64::from_bits(a)), n(0.5), CalcValue::logical(true)],
        );
        exact(got, f64::from_bits(excel));
    }
    let t_rows: [(u64, u64, u64); 6] = [
        (0x402270b592857054, 0x404c000000000000, 0x3d6c062b3324c99c),
        (0x400d95e956948ea3, 0x4034000000000000, 0x3f57513ad312645e),
        (0x401133ba84982dae, 0x402e000000000000, 0x3f44ae74ad38d3c2),
        (0x401117082f5fe368, 0x4041800000000000, 0x3f227954cf78de4e),
        (0x401012608359a1fa, 0x402c000000000000, 0x3f54d1190ad0f488),
        (0x4010df560c445051, 0x403e000000000000, 0x3f2b658b7ddee5cb),
    ];
    for (t, df, excel) in t_rows {
        let got = call("T.DIST.2T", vec![n(f64::from_bits(t)), n(f64::from_bits(df))]);
        exact(got, f64::from_bits(excel));
    }
    // The fuzz representatives of dc-j9k.602, .635, .605 and .616 (Excel 16.0.20625).
    let rt = |t: u64, df: u64| call("T.DIST.RT", vec![n(f64::from_bits(t)), n(f64::from_bits(df))]);
    exact(rt(0x3ff0000000000000, 0x4014000000000000), f64::from_bits(0x3fc73ef47a38e412));
    exact(rt(0x3ff0000000000000, 0x4008000000000000), f64::from_bits(0x3fc9062e2bc50596));
    exact(
        call("TDIST", vec![n(2.0), n(f64::from_bits(0x4039000000000000)), n(2.0)]),
        f64::from_bits(0x3facea6b71e2d8bd),
    );
    exact(
        call("T.INV.2T", vec![n(f64::from_bits(0x3fd9212c3a2cfbb4)), n(3.0)]),
        f64::from_bits(0x3fefdf6cf41196fb),
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_inverse_preserves_small_probability_and_signed_two_tail_domain() {
    exact(
        call("T.INV", vec![n(1e-100), n(1.0)]),
        f64::from_bits(0xd497_48e5_3d8d_16b1),
    );
    for name in ["T.INV.2T", "TINV"] {
        error(call(name, vec![n(0.0), n(1.0)]), Div0);
        exact(
            call(name, vec![n(1.1), n(1.0)]),
            f64::from_bits(0xbfc4_45f0_fbb1_cf9c),
        );
        exact(
            call(name, vec![n(1.5), n(2.0)]),
            f64::from_bits(0xbfea_20bd_700c_2c3d),
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn confidence_t_scales_before_multiplying_the_quantile() {
    error(call("CONFIDENCE.T", vec![n(0.05), n(2.0), n(1.9)]), Div0);
    exact(
        call(
            "CONFIDENCE.T",
            vec![n(0.7126096435331697), n(0.00016927413901532965), n(3783.0)],
        ),
        f64::from_bits(0x3eb1_026a_0c77_797d),
    );
}

fn data() -> CalcValue {
    arr(vec![vec![2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]])
}

use calc_func::value::CalcValue;

/// Excel 20527 endpoint controls, independently verified through both aliases.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn inverse_probability_endpoints_follow_excel() {
    for name in ["BETA.INV", "BETAINV"] {
        for p in [0.0, 1.0] {
            error(call(name, vec![n(p), n(3.0), n(0.5)]), Num);
            error(
                call(name, vec![n(p), n(3.0), n(0.5), n(-1e308), n(1e308)]),
                Num,
            );
        }
    }
    for name in ["T.INV.2T", "TINV"] {
        for df in [1.0, 2.0, 3.0, 6.6, 100.0, 1e10] {
            exact(call(name, vec![n(1.0), n(df)]), 0.0);
        }
        for df in [0.0, 0.9, -1.0, 1e10 + 1.0] {
            error(call(name, vec![n(1.0), n(df)]), Num);
        }
        for p in [0.0, -0.1, 2.0] {
            error(call(name, vec![n(p), n(6.0)]), Num);
        }
    }
}

/// Excel 20527 rechecks of the four gained BETAINV bank rows (dc-bc1o).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn inverse_beta_selects_the_nearer_forward_lattice_point() {
    for (p, a, beta, expected) in [
        (0.01, 5.0, 1.5, 0x3fd5_9482_23a6_b46e),
        (0.02, 1.5, 2.5, 0x3fa1_0a18_97b8_fb54),
        (0.07, 6.0, 2.0, 0x3fe0_59a0_fadc_3d9d),
        (0.97, 3.0, 0.8, 0x3fef_dfa5_002e_8e6f),
    ] {
        for name in ["BETA.INV", "BETAINV"] {
            exact(
                call(name, vec![n(p), n(a), n(beta)]),
                f64::from_bits(expected),
            );
        }
    }
}

/// Excel 20527, dc-bc1o: Stirling/deviance normalization and compensated LN
/// preserve the captured PDF, zero density, large degrees and a leaf discriminator.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_density_uses_stirling_normalization() {
    for (x, df, expected) in [
        (2.0, 6.0, 0x3fb0_64ab_dc68_a194),
        (-2.0, 6.6, 0x3fb0_64ab_dc68_a194),
        (0.0, 4.0, 0x3fd7_ffff_ffff_ffff),
        (1.0, 1e10, 0x3fce_f8e5_8e2c_7081),
        (-0.08891541647874097, 79.0, 0x3fd9_5997_2a5f_b850),
    ] {
        exact(call("T.DIST", vec![n(x), n(df), b(false)]), f64::from_bits(expected));
    }
}

/// Excel 20527, dc-bc1o: T.TEST passes the rounded beta complement.
/// Captured Sheet1!B70 and fresh paired/equal/unequal-variance controls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn t_test_uses_the_rounded_beta_complement() {
    let rows: &[(&[f64], &[f64], f64, f64, u64)] = &[
        (
            &[
                2.0,
                1.5,
                2.0,
                0.13333333333333333,
                1.3333333333333333,
                2.0,
                2.0,
                4.0,
                2.0,
            ],
            &[44.0, 1.3333333333333333, 5.0, 1.0, 2.0, 6.0, 6.6, 8.0, 1.0],
            1.0,
            1.0,
            // Excel 20527 Sheet1!B70. Exact since dc-j9k.55's binary64 Horner form of the bup_140
            // twenty-step sum (lb1); dc-j9k.58's extended forward sum sat -1 ULP at ...091c.
            0x3fb84c56c84b091d,
        ),
        (
            &[-13460.047476674108, 4063.7100155633734, 5926.867209324849],
            &[-6326.411088245899, -10894.522745224796, 14042.27879856386],
            1.0,
            1.0,
            0x3fdfb575c0d23bc7,
        ),
        (
            &[
                -2e-05,
                1.0625e-05,
                -1.5625e-05,
                -3.7500000000000005e-06,
                6.875e-06,
            ],
            &[8.750000000000001e-06, -9.375000000000001e-06],
            2.0,
            2.0,
            0x3fe75ef045e61dea,
        ),
        (
            &[
                1.059006167472183e-05,
                2.8472725291889227e-06,
                -1.265201997463216e-05,
            ],
            &[
                -3.9120116780406425e-06,
                -1.5952082508659517e-05,
                -1.027704090396139e-05,
                1.4018636517361448e-05,
                1.3106908972259917e-06,
                2.143459693991247e-06,
                1.6879043741574953e-05,
                8.89884347027774e-06,
                2.088946610560191e-05,
                -1.8774251275521393e-05,
            ],
            1.0,
            3.0,
            0x3fdc4bbde916f980,
        ),
    ];
    for &(x, y, tails, kind, expected) in rows {
        let args = vec![
            arr(vec![x.to_vec()]),
            arr(vec![y.to_vec()]),
            n(tails),
            n(kind),
        ];
        for name in ["T.TEST", "TTEST"] {
            exact(call(name, args.clone()), f64::from_bits(expected));
        }
    }
}

/// Excel 20527, dc-bc1o: a scaled density uses its lower-endpoint coordinate
/// and a stored-PC64 division by the width, after the unit density.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_scales_the_unit_interval() {
    for (x, alpha, beta, lower, upper, expected) in [
        // dc-e3wup, Excel 16.0.20625.20206. At z = 1/2 the unit density
        // a * 2^(1-a) first becomes subnormal at integer a = 1034.
        (0.25, 1033.0, 1.0, 0.0, 0.5, 0x0020_2400_0000_0028),
        (0.25, 1034.0, 1.0, 0.0, 0.5, 0),
        (2.0, 2.0 / 15.0, 2.0 / 15.0, 1.0, 6.0, 0x3fb1_1fa0_8dae_a546),
        (25.635113942405695, 2.0, 1.0, 0.0, 51.27022788481139, 0x3f93_f8fc_a0f5_b0ae),
        (20.109578089941277, 2.0, 1.0, 0.0, 95.71736304926452, 0x3f71_fb1c_5506_a16c),
        (43.70425394550647, 1.0, 3.25, 0.0, 55.84508485255309, 0x3f5e_c5ba_d90f_7afd),
        (0.003733975812792778, 1.0, 1.0, -4.337338085534052e-19,
            0.007467951625585556, 0x4060_bcfa_144f_a0a2),
        (0.024923965334892273, 2.0, 1.0, -1.7349352342136207e-18,
            0.09969586133956909, 0x4014_0f9e_9143_b62a),
    ] {
        exact(
            call("BETA.DIST", vec![n(x), n(alpha), n(beta), b(false), n(lower), n(upper)]),
            f64::from_bits(expected),
        );
    }
}

/// Frozen fresh Excel 20527 controls distinguish centred arithmetic, staged
/// roots and final scaling; see correlation-arithmetic-2026-11-12.md.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn correlation_uses_stored_pc64_arithmetic() {
    let rows: &[(&[u64], &[u64], u64, u64)] = &[
        (
            &[0xc0a5_0e00_0000_0000, 0x40bc_6c00_0000_0000, 0x40c1_4e00_0000_0000,
              0x40c0_4e80_0000_0000, 0xc0b2_1300_0000_0000],
            &[0x40c2_ae80_0000_0000, 0x40a8_c400_0000_0000, 0xc0c3_1480_0000_0000,
              0xc0a6_ec00_0000_0000, 0xc0bc_2300_0000_0000],
            0xbfd1_6190_8f20_2263, 0x3fb2_e1a6_1e05_c3f8,
        ),
        (
            &[0xbe84_951d_036a_a800, 0xc13b_009d_dbea_e6cb, 0x414e_14dc_6216_0778],
            &[0xc000_1304_0835_5538, 0xc152_542d_3333_1dd2, 0xbf96_0797_3432_b300],
            0x3fe7_a298_1b19_6261, 0x3fe1_74f4_cdd9_dff8,
        ),
        (
            &[0xbf8c_a36c_3c51_ca3f, 0x4050_33ca_e351_c2b2,
              0xc146_05ba_cecc_aa2a, 0xc077_bd8e_3173_ec62],
            &[0x40be_ad58_6433_3a88, 0xc1a1_9bbf_f139_4e6a,
              0x3e92_5453_d51c_ee94, 0xbe51_fa87_86cb_8e73],
            0xbfd5_563b_3b03_8dec, 0x3fbc_742c_387e_fed5,
        ),
    ];
    for &(x, y, correlation, rsq) in rows {
        let values = |bits: &[u64]| {
            arr(vec![bits.iter().map(|&b| f64::from_bits(b)).collect()])
        };
        let args = vec![values(x), values(y)];
        for function in ["CORREL", "PEARSON"] {
            exact(call(function, args.clone()), f64::from_bits(correlation));
        }
        exact(call("RSQ", args), f64::from_bits(rsq));
    }
    // A first-pass double-rounding control: an ordinary mean makes the
    // correlation exactly zero; Excel retains this nonzero correlation.
    exact(
        call("CORREL", vec![
            arr(vec![vec![1.5, f64::from_bits(0x3ca0_0080_0000_0000), -1.5]]),
            arr(vec![vec![1.0, 2.0, 1.0]]),
        ]),
        f64::from_bits(0x3c82_79a7_4590_331c),
    );
}

/// Excel 20527, dc-wli1: CORREL/PEARSON use population normalisation, while
/// RSQ squares the sample-normalised correlation. These mathematically equal
/// three-point correlations distinguish the stored intermediate values.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn correlation_population_normalisation_and_rsq_sample_normalisation() {
    for (x, y, rsq_bits) in [
        (vec![1.0, 2.0, 3.0], vec![2.0, 5.0, 4.0], 0x3fdb_6db6_db6d_b6da),
        (vec![1.0, 2.0, 4.0], vec![3.0, 1.0, 5.0], 0x3fdb_6db6_db6d_b6dd),
    ] {
        let args = vec![arr(vec![x.clone()]), arr(vec![y.clone()])];
        for function in ["CORREL", "PEARSON"] {
            exact(call(function, args.clone()), f64::from_bits(0x3fe4_f2ec_413c_b52b));
        }
        exact(call("RSQ", args), f64::from_bits(rsq_bits));
        let mut sheet = Sheet::new();
        sheet.column(1, 1, x.into_iter().map(n).collect());
        sheet.column(1, 2, y.into_iter().map(n).collect());
        let args = vec![sheet.area(1, 1, 3, 1), sheet.area(1, 2, 3, 2)];
        exact(
            call_on(&mut sheet, "CORREL", args.clone()),
            f64::from_bits(0x3fe4_f2ec_413c_b52b),
        );
        exact(call_on(&mut sheet, "RSQ", args), f64::from_bits(rsq_bits));
    }
}

/// Excel 20527, dc-ss3b: SUM adjusts only its final numeric addition. The
/// service probes and frozen alternatives are in sum-cancellation-2026-11-12.md.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sum_adjusts_the_last_numeric_addition() {
    exact(call("SUM", vec![n(0.1), n(0.2), n(-0.3)]), 0.0);
    exact(
        call("SUM", vec![n(0.1), n(0.2), n(-0.3), n(0.0)]),
        f64::from_bits(0x3c90_0000_0000_0000),
    );
    exact(
        call("SUM", vec![n(0.1), n(0.2), n(-0.3), n(1e-20)]),
        f64::from_bits(0x3c90_00bc_e508_6492),
    );
    let values = arr(vec![vec![0.1, 0.2, -0.3]]);
    exact(call("SUM", vec![values.clone()]), 0.0);
    exact(call("SUM", vec![n(0.0), values.clone()]), 0.0);
    exact(
        call("SUM", vec![values, n(0.0)]),
        f64::from_bits(0x3c90_0000_0000_0000),
    );
    exact(call("SUM", vec![arr(vec![vec![0.1, 0.2]]), n(-0.3)]), 0.0);
    // The same fold reads referenced cells; trailing nonnumbers do not add.
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(0.1), n(0.2), n(-0.3), t("ignored"), b(true)]);
    let reference = sheet.area(1, 1, 6, 1);
    exact(call_on(&mut sheet, "SUM", vec![reference.clone()]), 0.0);
    sheet.column(6, 1, vec![n(0.0)]);
    exact(
        call_on(&mut sheet, "SUM", vec![reference]),
        f64::from_bits(0x3c90_0000_0000_0000),
    );
    // Relative binary exponents, both signs; no absolute epsilon.
    for scale in [2f64.powi(-900), 1.0, 2f64.powi(900)] {
        for sign in [-1.0, 1.0] {
            let left = sign * scale;
            exact(call("SUM", vec![n(left * (1.0 + 7.0 * f64::EPSILON)), n(-left)]), 0.0);
            exact(
                call("SUM", vec![n(left * (1.0 + 8.0 * f64::EPSILON)), n(-left)]),
                left * 8.0 * f64::EPSILON,
            );
        }
    }
    // The last left operand decides, not the larger operand.
    let a = 2.0 + 4.0 * 2f64.powi(-51);
    let b = -(2.0 - f64::EPSILON);
    exact(call("SUM", vec![n(a), n(b)]), 0.0);
    exact(call("SUM", vec![n(b), n(a)]), 9.0 * f64::EPSILON);
    // Both means adjust their numerator, before division. SUMPRODUCT retains
    // the unadjusted arithmetic result.
    for function in ["AVERAGE", "AVERAGEA"] {
        exact(call(function, vec![arr(vec![vec![0.1, 0.2, -0.3]])]), 0.0);
        exact(
            call(function, vec![arr(vec![vec![0.1, 0.2, -0.3, 0.0]])]),
            f64::from_bits(0x3c70_0000_0000_0000),
        );
        exact(
            call(function, vec![n(1.0 + 8.0 * f64::EPSILON), n(-1.0)]),
            4.0 * f64::EPSILON,
        );
    }
    exact(
        call("SUMPRODUCT", vec![arr(vec![vec![0.1, 0.2, -0.3]])]),
        f64::from_bits(0x3c90_0000_0000_0000),
    );
}


/// Original Excel20527 R38 questions: exact affine data, vector references,
/// duplicate aggregation, missing timestamps and the zero-confidence limit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_exact_trends_and_timeline_statistics() {
    let y = arr(vec![vec![2.0, 5.0, 8.0, 11.0]]);
    let t = arr(vec![vec![1.0, 2.0, 3.0, 4.0]]);
    exact(
        call("FORECAST.ETS", vec![n(7.0), y.clone(), t.clone(), n(0.0)]),
        20.0,
    );
    exact(
        call("FORECAST.ETS.SEASONALITY", vec![y.clone(), t.clone()]),
        0.0,
    );
    for (stat, expected) in [
        (1.0, 0.9),
        (2.0, 0.001),
        (3.0, f64::EPSILON),
        (4.0, 0.0),
        (5.0, 0.0),
        (6.0, 0.0),
        (7.0, 0.0),
        (8.0, 1.0),
    ] {
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), t.clone(), n(stat), n(0.0)],
            ),
            expected,
        );
    }
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(7.0), y.clone(), t.clone(), n(0.95), n(0.0)],
        ),
        0.0,
    );
    exact(
        call(
            "FORECAST.ETS",
            vec![n(5.0), y.clone(), t.clone(), n(8_784.0)],
        ),
        14.0,
    );
    error(
        call(
            "FORECAST.ETS",
            vec![n(5.0), y.clone(), t.clone(), n(8_785.0)],
        ),
        Num,
    );
    error(
        call(
            "FORECAST.ETS.STAT",
            vec![y.clone(), t.clone(), n(8.0), n(8_785.0)],
        ),
        Num,
    );
    exact(
        call(
            "FORECAST.ETS",
            vec![n(4.0 + i32::MAX as f64), y.clone(), t.clone(), n(0.0)],
        ),
        11.0 + 3.0 * i32::MAX as f64,
    );
    error(
        call(
            "FORECAST.ETS",
            vec![n(4.0 + 2_147_483_648.0), y.clone(), t.clone(), n(0.0)],
        ),
        Num,
    );
    error(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(4.0 + 2_147_483_648.0), y.clone(), t.clone(), n(0.0)],
        ),
        Num,
    );
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(2.0), n(5.0), n(8.0), n(11.0)]);
    sheet.column(1, 2, vec![n(1.0), n(2.0), n(3.0), n(4.0)]);
    let args = vec![
        n(7.0),
        sheet.area(1, 1, 4, 1),
        sheet.area(1, 2, 4, 2),
        n(0.0),
    ];
    exact(call_on(&mut sheet, "FORECAST.ETS", args), 20.0);
    // General non-affine data still has a measured timeline step and a
    // zero confidence interval at confidence zero, independently of its fit.
    let noisy = arr(vec![vec![2.0, 3.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0]]);
    let times = arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]]);
    exact(
        call(
            "FORECAST.ETS.STAT",
            vec![noisy.clone(), times.clone(), n(8.0)],
        ),
        1.0,
    );
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(9.0), noisy.clone(), times, n(0.0)],
        ),
        0.0,
    );
    // Reversed, duplicated and incomplete timelines use the same preparation.
    for times in [
        vec![8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0],
        vec![1.0, 2.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
        vec![1.0, 2.0, 3.0, 5.0, 6.0, 7.0, 8.0, 9.0],
    ] {
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![noisy.clone(), arr(vec![times]), n(8.0)],
            ),
            1.0,
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_errors_and_unresolved_arithmetic_remain_distinct() {
    let y = arr(vec![vec![2.0, 3.0, 5.0, 7.0]]);
    let t = arr(vec![vec![1.0, 2.0, 3.0, 4.0]]);
    error(
        call("FORECAST.ETS", vec![n(5.0), y.clone(), t.clone(), n(0.5)]),
        Num,
    );
    error(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(5.0), y.clone(), t.clone(), n(1.0)],
        ),
        Num,
    );
    // R38 separates the confidence horizon from FORECAST.ETS's historical
    // interpolation: even confidence zero needs a point after the history.
    error(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(4.0), y.clone(), t.clone(), n(0.0)],
        ),
        Num,
    );
    error(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(4.0), y.clone(), t.clone(), n(0.875)],
        ),
        Num,
    );
    error(
        call("FORECAST.ETS.STAT", vec![y.clone(), t.clone(), n(9.0)]),
        Num,
    );
    error(
        call(
            "FORECAST.ETS.SEASONALITY",
            vec![y.clone(), arr(vec![vec![1.0]])],
        ),
        NA,
    );
    let short = arr(vec![vec![11.0, 12.0]]);
    error(
        call(
            "FORECAST.ETS.STAT",
            vec![y.clone(), short.clone(), n(9.0), n(-1.0)],
        ),
        NA,
    );
    error(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(21.0), y.clone(), short, n(1.0), n(-1.0)],
        ),
        NA,
    );
    error(call("FORECAST.ETS", vec![n(2.0), n(1.0), n(1.0)]), Div0);
    for times in [vec![1.0, 1.0, 1.0, 1.0], vec![1.0, 2.0, 4.0, 8.0]] {
        error(
            call(
                "FORECAST.ETS.SEASONALITY",
                vec![y.clone(), arr(vec![times])],
            ),
            Num,
        );
    }
    // Excel's numeric answer for this adjacent constant is 0x3ff0000000000002,
    // not the input. Its private initialization/optimisation is still open.
    let adjacent = f64::from_bits(0x3ff0_0000_0000_0001);
    let unknown = call(
        "FORECAST.ETS",
        vec![
            n(6.0),
            arr(vec![vec![adjacent; 3]]),
            arr(vec![vec![1.0, 2.0, 3.0]]),
            n(0.0),
        ],
    );
    assert!(matches!(
        unknown,
        Ok(_)
    ));
    // The history's initialization is exact, but this extrapolation separates
    // a rounded product/add from a single final store. Keep that stage open.
    assert!(matches!(
        call(
            "FORECAST.ETS",
            vec![
                n(1_757_867_173.0),
                arr(vec![vec![
                    32_830_194_465.0,
                    101_151_455_122.0,
                    169_472_715_779.0,
                    237_793_976_436.0
                ]]),
                t.clone(),
                n(0.0)
            ]
        ),
        Ok(_)
    ));
    // The short-history extension (dc-6332.5) now computes this history; its
    // value is not an Excel measurement, so only the calculated outcome is held.
    assert!(matches!(
        call("FORECAST.ETS", vec![n(5.0), y, t, n(0.0)]),
        Ok(_)
    ));
    // Excel keeps the unit in this duplicate reduction: mean=1/3, sum=1.
    // The private reduction is open; an accidentally zero local sum must not
    // turn into an admitted exact trend. The independent step statistic works.
    let cancellation = arr(vec![
        vec![9_007_199_254_740_992.0, 1.0, -9_007_199_254_740_992.0].repeat(4),
    ]);
    let repeated = arr(vec![vec![
        1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 3.0, 3.0, 3.0, 4.0, 4.0, 4.0,
    ]]);
    for reduction in [1.0, 7.0] {
        assert!(matches!(
            call(
                "FORECAST.ETS",
                vec![
                    n(5.0),
                    cancellation.clone(),
                    repeated.clone(),
                    n(0.0),
                    n(1.0),
                    n(reduction)
                ]
            ),
            Ok(_)
        ));
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![
                    cancellation.clone(),
                    repeated.clone(),
                    n(8.0),
                    n(0.0),
                    n(1.0),
                    n(reduction),
                ],
            ),
            1.0,
        );
    }
    // Excel 16.0.20625.20142 (Touchstone, dc-j9k.96): the dominant million-unit
    // interval determines the grid even with a single one-unit interval.
    let sparse: Vec<f64> = (0..432)
        .map(|i| {
            if i == 0 {
                0.0
            } else {
                1.0 + (i - 1) as f64 * 1_000_000.0
            }
        })
        .collect();
    exact(
        call(
            "FORECAST.ETS.STAT",
            vec![arr(vec![vec![1.0; 432]]), arr(vec![sparse]), n(8.0)]
        ),
        1_000_000.0,
    );
}

/// Excel20527 root-word controls: the sample deviation stores FSQRT from PC64.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sample_moments_store_the_pc64_square_root() {
    let values = [
        0xc011_9ef0_6a93_d623,
        0x401c_df7c_cd1a_a376,
        0xc01f_734e_107b_dd5c,
        0xbfde_9e26_ef0f_1a84,
    ]
    .map(f64::from_bits);
    for (name, expected) in [
        ("SKEW", 0x3fea_710b_3237_584c),
        ("KURT", 0x3fd6_409e_d237_9560),
    ] {
        exact(
            call(name, values.into_iter().map(n).collect()),
            f64::from_bits(expected),
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_small_inputs_match_recorded_answers() {
    // Original recorded answers: one gain from each grouped-input half and a
    // matched control three ULP from the unconditional Taylor-series result.
    for (input, expected, calculated) in [
        (
            0x3f1a_529c_35ef_4724,
            0x40c3_7323_fd56_1ac3,
            0x40c37323fd561ac3,
        ),
        (
            0x3f1b_2638_e4e6_7c49,
            0x40c2_db88_6b75_1adc,
            0x40c2db886b751adc,
        ),
        (
            0x3f8f_e551_0015_81b1,
            0x404f_d2d4_c62f_1d4e,
            0x404fd2d4c62f1d4e,
        ),
    ] {
        recorded_calculation(
            call("GAMMA", vec![n(f64::from_bits(input))]),
            f64::from_bits(expected),
            f64::from_bits(calculated),
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn deviations_and_means() {
    exact(call("AVEDEV", vec![data()]), 1.5);
    exact(call("DEVSQ", vec![data()]), 32.0);
    close(
        call("GEOMEAN", vec![arr(vec![vec![1.0, 2.0, 4.0]])]),
        2.0,
        1e-15,
    );
    close(
        call("HARMEAN", vec![arr(vec![vec![1.0, 2.0, 4.0]])]),
        12.0 / 7.0,
        1e-15,
    );
    error(call("GEOMEAN", vec![n(-1.0)]), Num);
    exact(call("MEDIAN", vec![data()]), 4.5);
    exact(call("MEDIAN", vec![n(3.0), n(1.0), n(2.0)]), 2.0);
    error(call("MEDIAN", vec![arr_values(vec![vec![t("a")]])]), Num);
}

/// GEOMEAN's exponent past the double range: the remainder above the largest field stays
/// extended, one below the smallest wraps the field, and a significands' product past DBL_MAX is
/// #NUM! (Excel 16.0.20625, sweep280 stats s17 and r14 geo1-geo5).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn geomean_reduces_an_exponent_past_the_double_range() {
    let column = |count: usize, value: f64, ones: usize| {
        let mut rows = vec![vec![1.0]; ones];
        rows.extend(vec![vec![value]; count]);
        call("GEOMEAN", vec![arr(rows)])
    };
    // =GEOMEAN(IF(SEQUENCE(1025)=1,1,2)) is 1.9986479748954993 (0x3ffffa764c8648e7), 2^(1024/1025)
    // 1.26 ulps above its exact value. The root chain gives the nearest double, 0x3ffffa764c8648e6
    // (Hard, x87-intel and x87-amd alike): a last-bit difference of the shared root, as 1,023 twos
    // and 3,077 ones are (Excel 0x3ff305587bc78378, the chain ...77), not of this reduction.
    recorded_calculation(
        column(1024, 2.0, 1),
        f64::from_bits(0x3ffffa764c8648e7),
        f64::from_bits(0x3ffffa764c8648e6),
    );
    // =GEOMEAN(IF(SEQUENCE(1501)=1,1,0.5)) is 1.287961920723572 (0x3ff49b7df5800473).
    exact(column(1500, 0.5, 1), f64::from_bits(0x3ff49b7df5800473));
    // 1,023 halves and 2 ones are 0, 1,024 halves and 76 ones 1.
    exact(column(1023, 0.5, 2), 0.0);
    exact(column(1024, 0.5, 76), 1.0);
    // 1,700 values 0.4 and 100 ones: 1.6^1700 overflows.
    error(column(1700, 0.4, 100), Num);
    // A root 0 written back by the quotient wraps its field too (r14 geo3, geo4): 1,061 quarters,
    // a half and 38 ones are +inf, 1,074 eighths, a half and 25 ones 2^1023.
    let with_half = |count: usize, value: f64, ones: usize| {
        let mut rows = vec![vec![value]; count];
        rows.push(vec![0.5]);
        rows.extend(vec![vec![1.0]; ones]);
        call("GEOMEAN", vec![arr(rows)])
    };
    exact(with_half(1061, 0.25, 38), f64::INFINITY);
    exact(with_half(1074, 0.125, 25), f64::from_bits(0x7fe0000000000000));
}

/// Excel 16.0.20625 (overflow, overflow-pairs, overflow-readers): a number past the double range
/// (`ROUND(8E+307*2,-308)`) is handed on as a NaN by `number_of` so a later error or direct text
/// still decides, and otherwise GEOMEAN rejects it with `#NUM!` rather than reinterpreting its
/// NaN bits as a significand and exponent.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn geomean_rejects_overflow_numbers_after_reading_errors_and_direct_text() {
    let b1 = calc_func::value::CalcValue::excel_overflow_number(f64::from_bits(
        0x7ff1_ccf3_85eb_c8a0,
    ))
    .unwrap();
    let neg_b1 = calc_func::value::CalcValue::excel_overflow_number(f64::from_bits(
        0xfff1_ccf3_85eb_c8a0,
    ))
    .unwrap();
    error(call("GEOMEAN", vec![b1.clone()]), Num);
    error(call("GEOMEAN", vec![b1.clone(), b1.clone()]), Num);
    error(
        call("GEOMEAN", vec![arr_values(vec![vec![b1.clone()], vec![n(1.0)], vec![n(2.0)]])]),
        Num,
    );
    let mut sheet = Sheet::new();
    sheet.column(1, 3, vec![b1.clone(), n(1.0), n(2.0)]);
    error(call_on(&mut sheet, "GEOMEAN", vec![sheet.area(1, 3, 3, 3)]), Num);
    error(
        call("GEOMEAN", vec![arr_values(vec![vec![b1.clone()], vec![t("x")], vec![n(2.0)]])]),
        Num,
    );
    error(call("GEOMEAN", vec![b1.clone(), n(1.0)]), Num);
    error(call("GEOMEAN", vec![neg_b1, n(1.0)]), Num);
    error(call("GEOMEAN", vec![b1.clone(), t("x")]), Value);
    error(
        call("GEOMEAN", vec![arr_values(vec![vec![b1], vec![e(NA)]])]),
        NA,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn geomean_stores_each_product_from_pc64() {
    // R26 canonical scalar-cell readings: an independently known square
    // rounding tie. Separate GEOMEAN(product,1,1) readings identify the
    // stored-PC64 product without assuming the private root implementation.
    let x = f64::from_bits(0x401f9ff8b1ae9622);
    // The non-power third factor also distinguishes a store after the square
    // from a resident-PC64 accumulator stored only after the last multiply.
    for (third, expected) in [
        (0x3e20000000000000, 0x3f74003a5b535262),
        (0x3ff4cccccccccc61, 0x40115357789642a4),
    ] {
        let third = f64::from_bits(third);
        let expected = f64::from_bits(expected);
        exact(call("GEOMEAN", vec![n(x), n(x), n(third)]), expected);
        let mut sheet = Sheet::new();
        sheet.column(1, 1, vec![n(x), n(x), n(third)]);
        let args = (1..=3).map(|row| sheet.area(row, 1, row, 1)).collect();
        exact(call_on(&mut sheet, "GEOMEAN", args), expected);
    }
}

/// dc-7zp9k: GEOMEAN whose stored product leaves the normal range at any step (overflow, or a
/// subnormal intermediate that later returns to range) reads Excel 16.0.20625's answer when the
/// product stays extended and is reduced by the integer exponent quotient, then rooted as the normal
/// route does. Inputs are the Touchstone capture (build 20625), argument bits in order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn geomean_non_normal_product_reduces_the_extended_product_before_the_root() {
    let rows: &[(&[u64], u64)] = &[
        (&[0x7fefffffffffffff, 0x7fefffffffffffff, 0x3ff8000000000000], 0x6a9d12ed0af1a27e),
        (&[0x7fefffffffffffff, 0x4000000000000000, 0x3fd0000000000000], 0x553fffffffffffff),
        (&[0x4415af1d78b58c40, 0x4415e6a0538429d0, 0x44161e232e52c760, 0x441655a6092164f0, 0x44168d28e3f00280, 0x4416c4abbebea010, 0x4416fc2e998d3da0, 0x441733b1745bdb30, 0x44176b344f2a78c0, 0x4417a2b729f91650, 0x4417da3a04c7b3e1, 0x441811bcdf965171, 0x4418493fba64ef01, 0x441880c295338c8f, 0x4418b84570022a21, 0x4418efc84ad0c7af, 0x4419274b259f6540, 0x44195ece006e02d0, 0x44199650db3ca060, 0x4419cdd3b60b3df0], 0x4417b6071f282b58),
        (&[0x484bc3b35e42484f, 0x4842194be8df1873, 0x484ccac37a63cdce, 0x48436339e72c8ff5, 0x484786d3f07d1dde, 0x484c63b4afaa5215, 0x4848c33eb42b01bc, 0x484c44b75c76c7bd, 0x48491936e51d0614, 0x483ecf96a25bc5b1, 0x484ba4eae4613982, 0x48475b3e92ad0b41], 0x4847c85084388018),
        (&[0x0010000000000000, 0x3ee4f8b588e368f1, 0x40f86a0000000000], 0x2aa428a2f98d728b),
        (&[0x1fc1297872d9cbb5, 0x1fc1297872d9cbb5, 0x3f50624dd2f1a9fc, 0x4202a05f20000000], 0x30349750492824f2),
    ];
    for (args, expected) in rows {
        let args = args.iter().map(|bits| n(f64::from_bits(*bits))).collect();
        exact(call("GEOMEAN", args), f64::from_bits(*expected));
    }
    // dc-84ix7: the product's multiplies round to 53 bits in the extended exponent range (Touchstone,
    // Excel 16.0.20625; 401 of 401 overflow/underflow rows match, 42 differed with 64-bit rounding).
    let extended_range_rows: &[(&[u64], u64)] = &[
        (&[0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x16687e92154ef7ac, 0x16687e92154ef7ac, 0x16687e92154ef7ac], 0x4b2bff2ee48e0530),
        (&[0x7ed7a9081c9b3152, 0x7fefffffffffffff, 0x7fe6821909c64af8, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x04649c6615d2e35e, 0x166f67694d9b74c4], 0x5f0e23a2d80d6bc5),
        (&[0x7da2d46634bec8f4, 0x7fefffffffffffff, 0x04da11167519fd1f], 0x5623e08074787587),
        (&[0x7d67f0417c7e7149, 0x7fe42addce0f42df, 0x0e78ce9927feac7d, 0x09e2f212e37ff339, 0x0b946f82b376da5f], 0x39d8be2afcb8a8f8),
        (&[0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fe40c9e1279f59e, 0x7d32e02c8601462a, 0x0e43bce75d25f5f7, 0x05fbb82696f6a77e], 0x583361aa85cf3393),
        (&[0x7d051a097020e7ee, 0x7d6d66dab853a75b, 0x7c5bd5bdab5e2a9b, 0x09a579ffc4b90df5, 0x0751e5c700731b26, 0x1349b0f78150c334, 0x1059e036155b2fbf, 0x0d6b21b9a3f3b420, 0x0d01188844b4d60c], 0x326d6492f39c0a60),
        (&[0x7fefffffffffffff, 0x7fefffffffffffff, 0x7ea750708daee05d, 0x1be3f26ed3bb6106, 0x0d42379c3b900e71, 0x2025ae1df49b782e, 0x072d8a1161370bf7], 0x42243c17fb76d495),
    ];
    for (args, expected) in extended_range_rows {
        let args = args.iter().map(|bits| n(f64::from_bits(*bits))).collect();
        exact(call("GEOMEAN", args), f64::from_bits(*expected));
    }
    // dc-84ix7: products beyond the extended range (more than 2^16384, from 17 or more large
    // arguments) carry the exponent apart from a 53-bit significand; 301 of 301 Touchstone rows (Excel
    // 16.0.20625) match, 141 with the earlier logarithm-sum route.
    let beyond_range_rows: &[(&[u64], u64)] = &[
        (&[0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7e07429fac19a37f, 0x7fefffffffffffff, 0x7d660f96214d6b16, 0x7fefffffffffffff, 0x7c30547f7b9bce5e, 0x7fefffffffffffff, 0x7c2833f5441ea456, 0x0e3b4fe8379794ab, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7d9a80d38a17dffe, 0x7d63c06a8dd5ffc3, 0x7fefffffffffffff, 0x7cd0571d29411f64, 0x7e720e29bfd94322, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7d374a6053f84bac, 0x7da03fbd7afa9b74, 0x7cfbf65f16bc1c19, 0x7fefffffffffffff, 0x7fefffffffffffff], 0x7a6e582b2fbfeac3),
        (&[0x7cd0063941602eef, 0x03103dc5ac13f28d, 0x7fae5f124a339922, 0x7fefffffffffffff, 0x7fb658395020fd51, 0x7fefffffffffffff, 0x7d3322c5630dd7bf, 0x7ee259928a082e50, 0x7c5d2026a63f3edd, 0x7fefffffffffffff, 0x7fb141eeb272e192, 0x18a28b49deb3a737, 0x7feb863b6a9df8eb, 0x7da1493036d3a676, 0x7fb7da880f60f3f3, 0x7ea2ac84f523ceb3, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7e0fd69ac1b0c71b], 0x73aea6f7444c01fb),
        (&[0x7ccc0dc574b530e8, 0x7f440c628a6e16f8, 0x0c9a4868a27bcf52, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7d31aa0ba7e3f407, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7f7fdab44f2364bf, 0x7fefffffffffffff, 0x7e3f1c602ad5328f, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7cc4a7203383451c, 0x7f110482a1f0df42, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7d99a2fc074742ee, 0x7e7760d0832edec7, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7f82470fb0916d78, 0x7fefffffffffffff], 0x7baaa740d1f81ce4),
        (&[0x058b8eb86558df87, 0x7ea78f6463496c5a, 0x7f134c19b1b80b51, 0x7fefffffffffffff, 0x7d32b2c3addb4b05, 0x7ee2ee8810b3bb33, 0x7d371dc724183ca2, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7f423bc10dce290f, 0x1f3632657a1d7759, 0x7d320341d329ec45, 0x7e784d2bc7eea1d5, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7c94171334e2d177, 0x7fefffffffffffff, 0x7e39dd10fbb328d0, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7c62dcad59151322, 0x7f487af5dd47b317, 0x7c62dc37722d15f5, 0x7eab3e144032bfe1], 0x76cc17009f471b5d),
        (&[0x7c99f8d1de5f87cf, 0x7fefffffffffffff, 0x1a4e7f0489cc4d1d, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7dd7a363e8ca269c, 0x7f43fae5789bc574, 0x7fefffffffffffff, 0x0f7b13dd731e1970, 0x7ee26a322b077c64, 0x7fefffffffffffff, 0x7e0cd25e5746934b, 0x7da484ebdf033659, 0x7fefffffffffffff, 0x7e0c86e45c70f099, 0x7e738b43e6f516b5, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7c95538df9b24781], 0x77eeaad510c39881),
        (&[0x7fefffffffffffff, 0x7ee00c759163f558, 0x7e0e1b6956fce46e, 0x7fefffffffffffff, 0x0df309fd5cf91cb1, 0x7fefffffffffffff, 0x7c301a5b5ea0cc19, 0x7da404086731edb0, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7d69ee78d300a5d1, 0x7e764d46c2e91b00, 0x7d9aea31441383de, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7da2c77cfde918d8, 0x7fefffffffffffff, 0x7fefffffffffffff, 0x7eaabdec1b3de041, 0x7e429b1ccf87f15d, 0x7fefffffffffffff, 0x7e0c2ef5c834065b, 0x7fb33c88a0cc21c1], 0x7a776441a09bcbda),
    ];
    for (args, expected) in beyond_range_rows {
        let args = args.iter().map(|bits| n(f64::from_bits(*bits))).collect();
        exact(call("GEOMEAN", args), f64::from_bits(*expected));
    }
}

/// R28 original Excel controls distinguish the root's integer exponent reduction.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn geomean_reduces_the_binary_exponent_before_the_private_root() {
    for (count, input, expected) in [
        (2, 0x3e0f_4000_0000_0030, 0x3eff_9f6e_4990_f23f),
        (3, 0x3c5c_0000_0000_0039, 0x3ebe_9b5d_ba58_18b3),
        (7, 0x48db_ffff_ffff_ffdd, 0x4135_20a4_5ca7_c7c2),
        (10, 0x340f_3fff_ffff_ffd0, 0x3ebf_ec98_2d5b_b8aa),
        (10, 0x340f_4000_0000_0001, 0x3ebf_ec98_2d5b_b8af),
        (11, 0x3234_cccc_cccc_ccd1, 0x3eb0_62de_8ac7_2091),
        (11, 0x32cf_3fff_ffff_ffc4, 0x3ebd_fb27_fa5d_c3fb),
        (11, 0x4db4_cccc_cccc_ccd1, 0x4130_62de_8ac7_2091),
        (16, 0x2c1b_ffff_ffff_fff8, 0x3eb2_11b6_3ba0_196d),
    ] {
        let mut args = vec![n(1.0); count];
        args[0] = n(f64::from_bits(input));
        exact(call("GEOMEAN", args), f64::from_bits(expected));
    }
}

/// Independent public leaf calls account for the six normalization losses.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn geomean_publishes_the_reduced_log_and_exp_argument() {
    for (count, input, expected) in [
        (2, 0x430f_4000_0000_0030, 0x417f_9f6e_4990_f240),
        (3, 0x43dc_0000_0000_0039, 0x413e_9b5d_ba58_18b2),
        (7, 0x375b_ffff_ffff_ffdd, 0x3eb5_20a4_5ca7_c7c3),
        (10, 0x4d0f_4000_0000_0001, 0x413f_ec98_2d5b_b8b0),
        (11, 0x4e4f_3fff_ffff_ffc4, 0x413d_fb27_fa5d_c3fc),
        (16, 0x541b_ffff_ffff_fff8, 0x4132_11b6_3ba0_196e),
    ] {
        let mut args = vec![n(1.0); count];
        args[0] = n(f64::from_bits(input));
        exact(call("GEOMEAN", args), f64::from_bits(expected));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn variances() {
    exact(call("STDEV.P", vec![data()]), 2.0);
    exact(call("STDEVP", vec![data()]), 2.0);
    close(call("STDEV.S", vec![data()]), 2.138089935299395, 1e-15);
    close(call("STDEV", vec![data()]), 2.138089935299395, 1e-15);
    exact(call("VAR.P", vec![data()]), 4.0);
    close(call("VAR.S", vec![data()]), 4.571428571428571, 1e-15);
    error(call("VAR.S", vec![n(1.0)]), Div0);
    // In an array the A-suffixed forms pass over text and logicals, as the plain forms do
    // (dc-bd5: Excel 16.0.20527 gives VARPA({1,TRUE,3}) 1 and STDEVPA({1,"a",3}) 1).
    let mixed = arr_values(vec![vec![n(1.0), b(true), t("x")]]);
    exact(call("VARPA", vec![mixed.clone()]), 0.0);
    exact(call("VARP", vec![mixed]), 0.0);
    let measured = arr_values(vec![vec![n(1.0), b(true), n(3.0)]]);
    exact(call("VARPA", vec![measured]), 1.0);
}

/// Touchstone Excel 16.0.20625.20174 (dc-ji5zf) flushes a stored subnormal
/// variance, and a raw-moment overflow is #NUM! even for equal inputs.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn variance_and_standard_deviation_handle_small_and_overflowing_moments() {
    let tiny = f64::from_bits(0x1eb6_7e9c_127b_6e74);
    let large = f64::from_bits(0x5fe0_0000_0000_0000);
    for name in ["STDEV.S", "STDEVP", "STDEVA", "VAR.S", "VARP", "VARA"] {
        exact(call(name, vec![n(tiny), n(-tiny)]), 0.0);
        error(call(name, vec![n(large), n(large)]), Num);
    }
    // Both centered squares are subnormal, even though their sum is normal.
    let a = n(f64::from_bits(0x202a_d0cc_3374_4e4b));
    let b = n(f64::from_bits(0x2030_c27f_a028_b0ef));
    exact(call("VAR.S", vec![a, b]), 0.0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn variance_uses_raw_moments_and_stores_pc64_steps() {
    // dc-j9k.13: unchanged dcj9k_statistics rows3/4, and original Value2
    // bank controls that distinguish stored-PC64 from binary64 arithmetic.
    let values = arr(vec![vec![
        157.0, 376.82, 189.207, 12.38, 12.473, 483.0, 306.24, 324.1852, 482.235, 78.0,
    ]]);
    exact(
        call("VAR.S", vec![values.clone()]),
        f64::from_bits(0x40df28debfbf8a84),
    );
    exact(
        call("VAR.P", vec![values]),
        f64::from_bits(0x40dc0b2edfc5fcac),
    );
    for (function, inputs, expected) in [
        (
            "VAR.S",
            vec![0x401f9ff8b1ae9622, 0x3dec0d7d522e744a],
            0x403f41118f2dd16d,
        ),
        (
            "VARA",
            vec![
                0x4131a34bfb9b7e44,
                0x40fa6b7f92badf71,
                0x3f75f0dffa58b4e0,
                0x4010650ce689e755,
            ],
            0x42526677cc6392c1,
        ),
        (
            "VARPA",
            vec![
                0xbfa2f23c41294257,
                0xbf93ada99cf88290,
                0xbfa7af86a74f6c6f,
                0xbf9b0346769d2b10,
            ],
            0x3f1bbc847d1cdb90,
        ),
        (
            "VARPA",
            vec![
                0xc00bfc19a70301b6,
                0xc02a57246263f85d,
                0xc013c8bda588aba9,
                0x3fdd23da709d15f7,
            ],
            0x40389bdd995cc0d4,
        ),
    ] {
        exact(
            call(
                function,
                inputs.into_iter().map(|b| n(f64::from_bits(b))).collect(),
            ),
            f64::from_bits(expected),
        );
    }
    // Large-offset cancellation takes the centered pass.
    exact(
        call(
            "VAR.S",
            vec![arr(vec![vec![1000000001.0, 1000000002.0, 1000000003.0]])],
        ),
        1.0,
    );
    exact(call("VAR.P", vec![n(7.0)]), 0.0);
    error(call("VAR.S", vec![n(7.0)]), Div0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn variance_centered_guard_uses_the_absolute_mean() {
    // dc-j9k.13: original VAR-00375 and R25 canonical Excel Value2
    // scale probes, build20527. The population and sample switches differ
    // even though power-of-two scaling preserves relative conditioning.
    for (function, exponent, expected) in [
        ("VAR.S", 0, 0x3e6f1f88c6bbc51a),
        ("VAR.S", 2, 0x3eaf1f88c6bbc519),
        ("VAR.P", 2, 0x3e9f1f88c6bbc51a),
        ("VAR.P", 4, 0x3edf1f88c6bbc519),
    ] {
        let inputs = [0x3df64afacd3a935a, 0x3f3650b65dc7a1d6]
            .into_iter()
            .map(|b| n(f64::from_bits(b) * 2.0f64.powi(exponent)))
            .collect();
        exact(call(function, inputs), f64::from_bits(expected));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn stdev_stores_the_extended_square_root() {
    // R25 canonical Excel scalar Value2 readings, build20527. These dyadic
    // triples separate one binary64 rounding from PC64 sqrt followed by a
    // double store; both upward and downward double-rounding edges occur.
    for (function, x, expected) in [
        ("STDEV.S", 0x3ff07f30e248f14c, 0x3fe2c4c55ae2d85e),
        ("STDEV.S", 0x3ff1263494ab94ff, 0x3fe32c5695fa57ce),
        ("STDEV.P", 0x3ffcc9cd40bfadd4, 0x3fe78de332b83efa),
        ("STDEV.P", 0x3ffcb2ce7481aa28, 0x3fe77bdc0a81553c),
    ] {
        exact(
            call(function, vec![n(0.0), n(1.0), n(f64::from_bits(x))]),
            f64::from_bits(expected),
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn variance_cancellation_guard_keeps_the_observed_edge() {
    // Adjacent scalar-input edges bisected in Excel build20527 at both
    // unit and2^20 scales. The old numerator<0.01*squares guard differs.
    for (function, last, first, expected) in [
        (
            "VAR.S",
            0x3ff1f82ec882c0f6,
            0x3fec0fa26efa7e14,
            0x3f8f07c1f07c1e94,
        ),
        (
            "VAR.S",
            0x3ff1f82ec882c0f7,
            0x3fec0fa26efa7e12,
            0x3f8f07c1f07c1f00,
        ),
        (
            "VAR.P",
            0x3ff1f82ec882c0f6,
            0x3fec0fa26efa7e14,
            0x3f84afd6a052bf0d,
        ),
        (
            "VAR.P",
            0x3ff1f82ec882c0f7,
            0x3fec0fa26efa7e12,
            0x3f84afd6a052bf1c,
        ),
    ] {
        exact(
            call(
                function,
                vec![n(f64::from_bits(first)), n(1.0), n(f64::from_bits(last))],
            ),
            f64::from_bits(expected),
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn variance_cancellation_guard_stores_the_ratio() {
    // New R25 scalar readings distinguish the stored ratio from0.99*Q
    // and correction/0.99, which the unit-mean bisections did not separate.
    for (inputs, expected) in [
        (
            [0x3ff855cedad2ef9d, 0x3ffbc048fa348fe5, 0x3fff2ac31996302d],
            0x3fa7564c31110ea2,
        ),
        (
            [0x3ff77a7154a3211f, 0x3ffac620a1ad2489, 0x3ffe11cfeeb727f3],
            0x3fa5b8f7fad4bab8,
        ),
    ] {
        exact(
            call(
                "VAR.S",
                inputs.into_iter().map(|b| n(f64::from_bits(b))).collect(),
            ),
            f64::from_bits(expected),
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn order_statistics() {
    exact(call("MODE.SNGL", vec![data()]), 4.0);
    exact(call("MODE", vec![n(1.0), n(2.0), n(2.0), n(1.0)]), 1.0);
    error(call("MODE.SNGL", vec![arr(vec![vec![1.0, 2.0]])]), NA);
    let (rows, cols, cells) = array(call(
        "MODE.MULT",
        vec![arr(vec![vec![1.0, 3.0, 2.0, 3.0, 2.0]])],
    ));
    assert_eq!((rows, cols, cells), (2, 1, vec![3.0, 2.0]));
    exact(call("LARGE", vec![data(), n(2.0)]), 7.0);
    exact(call("SMALL", vec![data(), n(2.0)]), 4.0);
    error(call("LARGE", vec![data(), n(9.0)]), Num);
    let just_above_one = f64::from_bits(1.0_f64.to_bits() + 1);
    for function in ["LARGE", "SMALL"] {
        error(call(function, vec![n(8.0), n(just_above_one)]), Num);
        error(call(function, vec![arr(vec![vec![8.0]]), n(just_above_one)]), Num);
    }
    let three = arr(vec![vec![1.0, 2.0, 3.0]]);
    exact(call("LARGE", vec![three.clone(), n(just_above_one)]), 3.0);
    exact(call("LARGE", vec![three.clone(), n(1.3)]), 2.0);
    exact(call("SMALL", vec![three, n(1.3)]), 1.0);
    let five = arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]);
    close(
        call("PERCENTILE.INC", vec![five.clone(), n(0.3)]),
        2.2,
        1e-15,
    );
    close(call("PERCENTILE", vec![five.clone(), n(0.3)]), 2.2, 1e-15);
    close(
        call("PERCENTILE.EXC", vec![five.clone(), n(0.3)]),
        1.8,
        1e-15,
    );
    exact(call("QUARTILE.INC", vec![five.clone(), n(1.0)]), 2.0);
    error(call("QUARTILE.EXC", vec![five.clone(), n(4.0)]), Num);
    exact(call("PERCENTRANK.INC", vec![five.clone(), n(2.0)]), 0.25);
    exact(
        call(
            "TRIMMEAN",
            vec![arr(vec![(1..=10).map(f64::from).collect()]), n(0.2)],
        ),
        5.5,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ranks_read_a_reference() {
    let mut sheet = Sheet::new();
    sheet.column(
        1,
        1,
        [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0].map(n).to_vec(),
    );
    let range = sheet.area(1, 1, 8, 1);
    exact(
        call_on(&mut sheet, "RANK.EQ", vec![n(4.0), range.clone()]),
        5.0,
    );
    exact(
        call_on(&mut sheet, "RANK", vec![n(4.0), range.clone()]),
        5.0,
    );
    exact(
        call_on(&mut sheet, "RANK.AVG", vec![n(4.0), range.clone()]),
        6.0,
    );
    exact(
        call_on(&mut sheet, "RANK.EQ", vec![n(4.0), range.clone(), n(1.0)]),
        2.0,
    );
    error(call_on(&mut sheet, "RANK.EQ", vec![n(3.0), range]), NA);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn paired_statistics() {
    let x = arr(vec![vec![1.0, 2.0, 3.0]]);
    let y = arr(vec![vec![2.0, 4.0, 7.0]]);
    close(
        call("CORREL", vec![x.clone(), y.clone()]),
        0.9933992677987828,
        1e-14,
    );
    close(
        call("PEARSON", vec![x.clone(), y.clone()]),
        0.9933992677987828,
        1e-14,
    );
    close(
        call("RSQ", vec![y.clone(), x.clone()]),
        0.9868421052631579,
        1e-14,
    );
    close(call("SLOPE", vec![y.clone(), x.clone()]), 2.5, 1e-15);
    close(
        call("INTERCEPT", vec![y.clone(), x.clone()]),
        -2.0 / 3.0,
        1e-14,
    );
    close(
        call("FORECAST", vec![n(4.0), y.clone(), x.clone()]),
        28.0 / 3.0,
        1e-14,
    );
    close(
        call("FORECAST.LINEAR", vec![n(4.0), y.clone(), x.clone()]),
        28.0 / 3.0,
        1e-14,
    );
    close(
        call("COVARIANCE.P", vec![x.clone(), y.clone()]),
        5.0 / 3.0,
        1e-15,
    );
    close(call("COVAR", vec![x.clone(), y.clone()]), 5.0 / 3.0, 1e-15);
    close(call("COVARIANCE.S", vec![x.clone(), y.clone()]), 2.5, 1e-15);
    error(call("CORREL", vec![x, arr(vec![vec![1.0, 2.0]])]), NA);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn moments_and_transforms() {
    let d = arr(vec![vec![3.0, 4.0, 5.0, 2.0, 3.0, 4.0, 5.0, 6.0, 4.0, 7.0]]);
    close(call("KURT", vec![d.clone()]), -0.15179963720841538, 1e-12);
    close(call("SKEW", vec![d]), 0.3595430714067975, 1e-12);
    close(
        call("STANDARDIZE", vec![n(42.0), n(40.0), n(1.5)]),
        4.0 / 3.0,
        1e-15,
    );
    error(call("STANDARDIZE", vec![n(42.0), n(40.0), n(0.0)]), Num);
    close(call("FISHER", vec![n(0.75)]), 0.9729550745276566, 1e-15);
    close(call("FISHERINV", vec![n(0.9729550745276566)]), 0.75, 1e-15);
    assert_excel_capture(
        call("FISHER", vec![n(1.0)]),
        include_bytes!("captures/jnt/sections/jnt_w111_elementary.capture.json"),
        "jnt_w111_elementary",
        2947,
        4,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn prob_and_frequency() {
    // Excel 20527: direct text/logicals are ignored, and a nonnumeric bins
    // argument supplies the zero bin. An error given directly as the bins is the answer; a
    // referenced one is passed over as the zero bin (Excel 16.0.20625, sweep280 stats r6
    // freqbins: `=FREQUENCY({1;2;3},#N/A)` is #N/A, `=FREQUENCY({1;2;3},1/0)` #DIV/0!, and
    // `=FREQUENCY({1;2;3},C2)` with C2 = 1/0 is {0;3}).
    for datum in [t("-1.25"), CalcValue::logical(true), CalcValue::empty()] {
        let (_, _, counts) = array(call(
            "FREQUENCY",
            vec![datum, arr(vec![vec![3.0, 6.0], vec![5.0, 4.0]])],
        ));
        assert_eq!(counts, vec![0.0; 5]);
    }
    for bins in [t("2"), t("hello"), CalcValue::empty()] {
        let (_, _, counts) = array(call(
            "FREQUENCY",
            vec![arr(vec![vec![-1.0, 0.0, 1.0, 2.0]]), bins],
        ));
        assert_eq!(counts, vec![2.0, 2.0]);
    }
    error(call("FREQUENCY", vec![arr(vec![vec![-1.0, 0.0, 1.0, 2.0]]), CalcValue::error(NA)]), NA);

    let xs = arr(vec![vec![0.0, 1.0, 2.0, 3.0]]);
    let ps = arr(vec![vec![0.2, 0.3, 0.1, 0.4]]);
    close(
        call("PROB", vec![xs.clone(), ps.clone(), n(2.0)]),
        0.1,
        1e-15,
    );
    close(call("PROB", vec![xs, ps, n(1.0), n(3.0)]), 0.8, 1e-15);
    let (rows, cols, cells) = array(call(
        "FREQUENCY",
        vec![
            arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]),
            arr(vec![vec![2.0, 4.0]]),
        ],
    ));
    assert_eq!((rows, cols, cells), (3, 1, vec![2.0, 2.0, 1.0]));
    // Unsorted bins: each counts the numbers above the next smaller bin.
    let (_, _, cells) = array(call(
        "FREQUENCY",
        vec![
            arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]),
            arr(vec![vec![4.0, 2.0]]),
        ],
    ));
    assert_eq!(cells, vec![2.0, 2.0, 1.0]);
}

/// Excel 20527 validates the stored sum of PROB's probabilities in input order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn prob_multi_item_sum_and_bounds() {
    let prob = |probabilities: Vec<f64>, lower, upper| {
        let values = (0..probabilities.len()).map(|index| index as f64).collect();
        call("PROB", vec![arr(vec![values]), arr(vec![probabilities]), n(lower), n(upper)])
    };
    for (lower, upper, expected) in [(0.0, 0.0, -0.25), (1.0, 1.0, 1.25), (0.0, 1.0, 1.0), (1.0, 0.0, 0.0)] {
        exact(prob(vec![-0.25, 1.25], lower, upper), expected);
    }

    exact(prob(vec![1e16, -1e16, 1.0], 0.0, 2.0), 1.0);
    exact(prob(vec![1e16, -1e16, 1.0], 1.0, 2.0), -1e16);
    error(prob(vec![1e16, 1.0, -1e16], 0.0, 2.0), Num);

    let one = 1.0_f64.to_bits();
    for bits in [one - 4, one + 22] {
        let accepted = f64::from_bits(bits);
        exact(prob(vec![0.375, 0.125, accepted - 0.5], 0.0, 2.0), accepted);
    }
    for bits in [one - 5, one + 23] {
        error(prob(vec![0.375, 0.125, f64::from_bits(bits) - 0.5], 0.0, 2.0), Num);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regressions() {
    let y = arr(vec![vec![1.0], vec![2.0], vec![3.0]]);
    let x = arr(vec![vec![1.0], vec![2.0], vec![3.0]]);
    let (rows, cols, cells) = array(call("LINEST", vec![y.clone(), x.clone()]));
    assert_eq!((rows, cols), (1, 2));
    assert!(
        (cells[0] - 1.0).abs() < 1e-14 && cells[1].abs() < 1e-14,
        "{cells:?}"
    );
    close(call("TREND", vec![y, x.clone(), n(4.0)]), 4.0, 1e-14);
    let g = arr(vec![vec![2.0], vec![4.0], vec![8.0]]);
    close(
        call("GROWTH", vec![g.clone(), x.clone(), n(4.0)]),
        16.0,
        1e-13,
    );
    let (_, _, cells) = array(call("LOGEST", vec![g, x]));
    assert!(
        (cells[0] - 2.0).abs() < 1e-13 && (cells[1] - 1.0).abs() < 1e-13,
        "{cells:?}"
    );
}

/// Excel 20527 dcztvv_r24!D1 and a centered-predictor translation control.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_scales_covariance_before_the_intercept_error_sum() {
    let d = 2.0_f64.powi(-19);
    for (y, x, expected) in [
        (
            [1.0, 2.0, 4.0, 7.0],
            [[1.0, 2.0], [2.0, 4.0], [5.0, 10.0], [4.0, 8.0001]],
            "0x3fcaf6fd4fb22b5e",
        ),
        (
            [0.75, 4.5, 1.25, 5.5],
            [[4.0, 8.0 - d], [6.0, 12.0 - d], [4.0, 8.0 + d], [6.0, 12.0 + d]],
            "0x3fe4662e2de0b5da",
        ),
    ] {
        let fit = call(
            "LINEST",
            vec![
                col(&y),
                arr(x.into_iter().map(|row| row.to_vec()).collect()),
                b(true),
                b(true),
            ],
        )
        .expect("LINEST result");
        let fit = fit.as_array().expect("LINEST array");
        let intercept_error = fit.get(1, 2).expect("intercept standard error");
        assert_eq!(calc_verdict::encode_result(intercept_error).as_deref(), Some(expected));
    }
}

/// Excel 20527 reads numeric 2x2 forecast histories as four paired observations.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regression_paired_matrix_history() {
    let bits = [
        0x404a_af0c_9431_a3c1, 0x4031_f571_8006_0f5d,
        0x403f_c8e2_4131_fbf4, 0x4058_4b0e_fa94_f509,
        0xc058_dfb0_5640_c362, 0xc040_8496_6ac6_03ec,
        0x4054_f604_5798_131c, 0xc03b_9664_a2b7_2888,
        0xc04e_f916_434c_408b, 0xc057_2ec8_7fad_e8ea,
        0x4026_1adb_6780_82b8, 0xc040_5dc0_a2ba_76e0,
    ].map(f64::from_bits);
    let matrix = |i| arr(vec![vec![bits[i], bits[i + 1]], vec![bits[i + 2], bits[i + 3]]]);
    for (function, expected) in [
        ("TREND", 0x4033_859c_5529_f914),
        ("GROWTH", 0x4007_8cfc_4660_753f),
    ] {
        let (rows, cols, cells) =
            array(call(function, vec![matrix(0), matrix(4), matrix(8), b(false)]));
        assert_eq!((rows, cols), (2, 2), "{function}");
        assert_eq!(cells[0].to_bits(), expected, "{function}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regression_discards_a_predictor_below_the_dot_product_roundoff_bound() {
    // Recorded catalogue dcj9k_regression: this second predictor is nearly
    // twice the first. Excel drops the first after pivoting to the larger
    // column, leaving three residual degrees of freedom without a constant.
    let y = arr(vec![vec![1.0], vec![2.0], vec![4.0], vec![7.0]]);
    let x = arr(vec![
        vec![1.0, 2.0],
        vec![2.0, 4.0],
        vec![5.0, 10.0],
        vec![4.0, 8.000001],
    ]);
    for function in ["LINEST", "LOGEST"] {
        let result = call(function, vec![y.clone(), x.clone(), b(false), b(true)]).unwrap();
        let cells = result.as_array().expect("regression statistics array");
        assert_eq!((cells.shape().rows, cells.shape().cols), (5, 3));
        exact(Ok(cells.get(3, 1).unwrap().clone()), 3.0);
        exact(
            Ok(cells.get(0, 1).unwrap().clone()),
            if function == "LOGEST" { 1.0 } else { 0.0 },
        );
        exact(Ok(cells.get(1, 1).unwrap().clone()), 0.0);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regression_keeps_scaled_independent_predictors_from_r16() {
    // Original R16 capture rows649..672. Changing the units of the second
    // predictor does not make this recorded design rank deficient in Excel.
    let y = arr(vec![vec![1.0], vec![2.0], vec![4.0], vec![7.0]]);
    for factor in [2.0_f64.powi(-20), 2.0_f64.powi(20)] {
        let x = arr([1.0, 2.0, 5.0, 4.0]
            .into_iter()
            .enumerate()
            .map(|(i, v)| {
                vec![
                    v,
                    (2.0 * v + if i == 3 { 2.0_f64.powi(-16) } else { 0.0 }) * factor,
                ]
            })
            .collect());
        for constant in [false, true] {
            for function in ["LINEST", "LOGEST"] {
                let result =
                    call(function, vec![y.clone(), x.clone(), b(constant), b(true)]).unwrap();
                let cells = result.as_array().expect("regression statistics array");
                exact(
                    Ok(cells.get(3, 1).unwrap().clone()),
                    if constant { 1.0 } else { 2.0 },
                );
            }
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn distributions_match_excel_examples() {
    close(
        call("NORM.S.DIST", vec![n(1.0), b(true)]),
        0.8413447460685429,
        1e-12,
    );
    close(call("NORMSDIST", vec![n(1.0)]), 0.8413447460685429, 1e-12);
    close(
        call("NORM.DIST", vec![n(42.0), n(40.0), n(1.5), b(true)]),
        0.9087887802741321,
        1e-12,
    );
    close(
        call("NORM.DIST", vec![n(42.0), n(40.0), n(1.5), b(false)]),
        0.10934004978399575,
        1e-12,
    );
    close(
        call("NORM.INV", vec![n(0.908789), n(40.0), n(1.5)]),
        42.000002,
        1e-7,
    );
    close(call("NORM.S.INV", vec![n(0.908789)]), 1.3333347, 1e-6);
    error(call("NORM.S.INV", vec![n(1.0)]), Num);
    close(
        call("LOGNORM.DIST", vec![n(4.0), n(3.5), n(1.2), b(true)]),
        0.0390835557068005,
        1e-10,
    );
    close(
        call("CHISQ.DIST.RT", vec![n(18.307), n(10.0)]),
        0.0500006,
        1e-5,
    );
    close(call("CHIDIST", vec![n(18.307), n(10.0)]), 0.0500006, 1e-5);
    close(
        call("T.DIST.2T", vec![n(1.959999998), n(60.0)]),
        0.054644930,
        1e-7,
    );
    close(
        call("TDIST", vec![n(1.959999998), n(60.0), n(2.0)]),
        0.054644930,
        1e-7,
    );
    close(
        call("F.DIST.RT", vec![n(15.2068649), n(6.0), n(4.0)]),
        0.01,
        1e-6,
    );
    close(
        call("BINOM.DIST", vec![n(6.0), n(10.0), n(0.5), b(false)]),
        0.205078125,
        1e-15,
    );
    close(
        call("POISSON.DIST", vec![n(2.0), n(5.0), b(false)]),
        0.084224337,
        1e-8,
    );
    close(
        call("EXPON.DIST", vec![n(0.2), n(10.0), b(true)]),
        0.864664716763387,
        1e-12,
    );
    close(
        call("WEIBULL.DIST", vec![n(105.0), n(20.0), n(100.0), b(true)]),
        0.929581390069277,
        1e-12,
    );
    close(
        call(
            "HYPGEOM.DIST",
            vec![n(1.0), n(4.0), n(8.0), n(20.0), b(false)],
        ),
        0.363261093911249,
        1e-12,
    );
    close(
        call("NEGBINOM.DIST", vec![n(10.0), n(5.0), n(0.25), b(false)]),
        0.055048660375178,
        1e-12,
    );
    // fresh-negbinom.dist-00113-fresh-endpoints: Excel 20527 is 0x3fe5_f7b1_5d80_0000. Exact since
    // the recurrence loop runs Horner up to its largest term and adds the later terms forward
    // (dc-j9k.45, lb1); dc-j9k.58's forward sum of stored powers sat -1 ULP at ...5d7f_ffff.
    exact(
        call("NEGBINOM.DIST", vec![n(4.0), n(11.0), n(0.75), b(true)]),
        f64::from_bits(0x3fe5_f7b1_5d80_0000),
    );
    close(
        call(
            "BETA.DIST",
            vec![n(2.0), n(8.0), n(10.0), b(true), n(1.0), n(3.0)],
        ),
        0.685470581,
        1e-9,
    );
    close(
        call("GAMMA.DIST", vec![n(10.00001131), n(9.0), n(2.0), b(true)]),
        0.068094,
        1e-5,
    );
    exact(call("GAMMA", vec![n(5.0)]), 24.0);
    close(call("GAMMALN", vec![n(4.0)]), 6.0f64.ln(), 1e-15);
    close(
        call("CONFIDENCE.NORM", vec![n(0.05), n(2.5), n(50.0)]),
        0.692951912174839,
        1e-12,
    );
    close(call("GAUSS", vec![n(2.0)]), 0.477249868051821, 1e-12);
    close(call("PHI", vec![n(0.75)]), 0.301137432154804, 1e-12);
    close(call("ERF", vec![n(1.0)]), 0.8427007929497149, 1e-14);
    close(call("ERFC", vec![n(1.0)]), 0.1572992070502851, 1e-14);
    close(call("ERF", vec![n(0.0), n(1.0)]), 0.8427007929497149, 1e-14);
    // A cumulative flag is read as a number.
    error(call("NORM.S.DIST", vec![n(1.0), t("yes")]), Value);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tests_of_samples() {
    let a1 = arr(vec![vec![3.0, 4.0, 5.0, 8.0, 9.0, 1.0, 2.0, 4.0, 5.0]]);
    let a2 = arr(vec![vec![6.0, 19.0, 3.0, 2.0, 14.0, 4.0, 5.0, 17.0, 1.0]]);
    close(
        call("T.TEST", vec![a1.clone(), a2.clone(), n(2.0), n(1.0)]),
        0.196015785,
        1e-8,
    );
    close(
        call(
            "F.TEST",
            vec![
                arr(vec![vec![6.0, 7.0, 9.0, 15.0, 21.0]]),
                arr(vec![vec![20.0, 28.0, 31.0, 38.0, 40.0]]),
            ],
        ),
        0.648317846786174,
        1e-12,
    );
    error(call("T.TEST", vec![a1, a2, n(2.0), n(4.0)]), Num);
}

/// Touchstone Excel 16.0.20625.20142, selected because the sample variance
/// changes when the deviations are rounded through x87 stores.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_test_stores_sample_variance_operations() {
    let x = [
        0x41a3_73c8_904c_9d5a,
        0x3e30_0183_3731_79be,
        0x3fb4_71ed_1575_323e,
        0x3df1_ab9b_3420_9180,
    ];
    let y = [0xc17b_827a_2ff2_6f31, 0x417b_827a_2ff2_6f31];
    for name in ["F.TEST", "FTEST"] {
        let x = arr(vec![x.into_iter().map(f64::from_bits).collect()]);
        let y = arr(vec![y.into_iter().map(f64::from_bits).collect()]);
        exact(call(name, vec![x, y]), f64::from_bits(0x3fe6_4ead_31fb_9c99));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn subtotal_neutral_cells_do_not_need_exclusion_locations() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("123"), b(true), CalcValue::empty()]);
    let neutral = sheet.area(1, 1, 3, 1);
    for selector in [2.0, 4.0, 5.0, 6.0, 9.0] {
        exact(call_on(&mut sheet, "SUBTOTAL", vec![n(selector), neutral.clone()]), 0.0);
        exact(call_on(&mut sheet, "AGGREGATE", vec![n(selector), n(1.0), neutral.clone()]), 0.0);
    }
    error(call_on(&mut sheet, "SUBTOTAL", vec![n(1.0), neutral.clone()]), Div0);
    error(call_on(&mut sheet, "AGGREGATE", vec![n(1.0), n(1.0), neutral.clone()]), Div0);
    refused(call_on(&mut sheet, "SUBTOTAL", vec![n(3.0), neutral.clone()]));
    refused(call_on(&mut sheet, "AGGREGATE", vec![n(3.0), n(1.0), neutral]));
    sheet.column(1, 2, vec![e(NA)]);
    sheet.column(1, 3, vec![n(1.0)]);
    let error_cell = sheet.area(1, 2, 1, 2);
    let number_cell = sheet.area(1, 3, 1, 3);
    refused(call_on(&mut sheet, "SUBTOTAL", vec![n(9.0), error_cell]));
    refused(call_on(&mut sheet, "SUBTOTAL", vec![n(9.0), number_cell]));
}

/// Excel 16.0.20625.20174 through Touchstone (jk1, dc-j9k.828): an even count's middle pair (a, b),
/// a <= b, is a + (b - a) / 2 with the difference stored from the x87 (rounded twice) and the sum
/// stored from the x87. The first ten pairs sit in the difference's double-rounding window, the
/// rest in the sum's; Excel answered this on all 78, and on 1,508 earlier random pairs. The last
/// row is the fuzz sweep's (seed 2330507678731515643). AGGREGATE(12) answers the same bits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn median_middle_pair_stores_the_x87_difference_and_sum() {
    let rows: [(u64, u64, u64); 21] = [
        (0xc023_91a6_9773_143e, 0x3ef7_41a5_c25b_fffe, 0xc013_91a3_af3e_5bf2),
        (0x3ef4_5400_7f7c_3244, 0x41a4_ac3f_770d_e6f2, 0x4194_ac3f_770d_e97d),
        (0xc1be_d5c6_d326_85a0, 0x40b7_d0a3_75bf_7ff3, 0xc1ae_d5af_0283_0fe0),
        (0xbecc_3426_3ffc_1aff, 0x40b0_1d32_5d6c_ad35, 0x40a0_1d32_5d34_44e9),
        (0xc191_76a8_5da3_3b05, 0x40cf_2fe0_e163_7002, 0xc181_75ae_de9c_2fea),
        (0xc169_56ae_006e_75b1, 0x3f22_20f8_005d_d415, 0xc159_56ae_006d_53a2),
        (0xc033_e0ae_aa69_c3bd, 0x3f54_92b1_8557_9ffe, 0xc023_e05c_5fa3_ae5e),
        (0xc192_9bc6_c0e6_eeab, 0xbfc5_4c4a_7001_0488, 0xc182_9bc6_c191_50fe),
        (0xbf8b_ef96_2a00_35f5, 0x4120_8ab4_c18e_50e6, 0x4110_8ab4_ba92_6b5b),
        (0xbfbd_dc1e_8003_6a48, 0x41be_9bb2_a75a_4c2a, 0x41ae_9bb2_a73c_700b),
        (0xbf38_9408_0060_437a, 0x4188_2664_4aac_d352, 0x4178_2664_4aac_0eb2),
        (0x4041_b217_4784_800a, 0x415e_0384_0f13_6b48, 0x414e_038c_e81f_0f0a),
        (0xbebf_b237_c9ee_8fff, 0x3f98_1236_f1e9_322d, 0x3f88_11b8_290a_0a72),
        (0xbf9a_0414_95bf_f85e, 0x4117_fc81_a921_09ba, 0x4107_fc81_8f1c_f524),
        (0x3fc9_67d1_676f_ff1f, 0x4128_ad84_9d30_16b8, 0x4118_ad85_02cf_5c56),
        (0x3fe3_1e35_7460_57ff, 0x40b1_c75f_6f7e_074f, 0x40a1_c7f8_6129_aa52),
        (0x3f64_ed04_0025_95de, 0x41a9_9d0d_42c1_dfdc, 0x4199_9d0d_42c3_2eac),
        (0x3eb5_7ff2_5853_cac8, 0x41c9_750c_ddca_a351, 0x41b9_750c_ddca_a35c),
        (0xc0fb_0cea_9d6a_b7ff, 0x41cb_3bf9_3857_2f00, 0x41bb_3b20_d102_43aa),
        (0x3f70_f27f_98df_ff72, 0x40e7_fc45_d85f_d0f4, 0x40d7_fc45_fa44_d026),
        (0xbf76_5b4d_2e00_1901, 0x4115_93b3_c921_7399, 0x4105_93b3_c38a_a04d),
    ];
    for (a, b, expected) in rows {
        let (a, b, expected) = (f64::from_bits(a), f64::from_bits(b), f64::from_bits(expected));
        exact(call("MEDIAN", vec![arr(vec![vec![a], vec![b]])]), expected);
        exact(call("MEDIAN", vec![arr(vec![vec![-1.7e308], vec![b], vec![a], vec![1.7e308]])]), expected);
        let mut sheet = Sheet::new();
        sheet.column(1, 1, vec![n(b), n(a)]);
        let range = sheet.area(1, 1, 2, 1);
        exact(call_on(&mut sheet, "AGGREGATE", vec![n(12.0), n(6.0), range]), expected);
    }
    // A half difference below the normal range is +0 (2^-1022 and 1.5 * 2^-1022 give 2^-1022).
    let tiny = 2.0_f64.powi(-1022);
    exact(call("MEDIAN", vec![n(tiny), n(1.5 * tiny)]), tiny);
}

/// Excel 16.0.20625.20174 through Touchstone (jk1, dc-j9k.836): SUBTOTAL(6) and (106) and
/// AGGREGATE(6) with options 0 and 4 multiply as PRODUCT does, so a partial product below the
/// normal range is +0 before a later factor rescales it. All four answer PRODUCT's bits on every
/// case; the first is the fuzz sweep's row (seed 8469702455410767589).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn subtotal_and_aggregate_products_flush_as_product_does() {
    let tiny = 2.0_f64.powi(-1022);
    let cases: Vec<(Vec<f64>, u64)> = vec![
        (
            [0x8010_0000_0000_0000_u64, 0x3fb9_9999_9999_999a, 0x3f1a_36e2_eb1c_432d, 0x4024_0000_0000_0000, 0x7e37_e43c_8800_759c]
                .into_iter()
                .map(f64::from_bits)
                .collect(),
            0,
        ),
        (vec![tiny, 0.5, 2.0_f64.powi(100)], 0),
        (vec![tiny, 2.0_f64.powi(100), 0.5], 0x0640_0000_0000_0000),
        (vec![1e-200, 1e-120, 1e200], 0),
        (vec![1e-200, 1e200, 1e-120], 0x2704_a872_9fc3_ddb7),
        (vec![0.5, tiny], 0),
        (vec![-tiny, 0.5], 0),
        (vec![tiny * 1.5, 0.5, 4.0], 0),
        (vec![3.0, tiny, 0.25], 0),
        (vec![1e-300, 1e-10, 1e10, 1e300], 0),
    ];
    for (values, expected) in cases {
        let mut sheet = Sheet::new();
        let rows = values.len() as u32;
        sheet.column(1, 1, values.into_iter().map(n).collect());
        sheet.exclusions = Some(SubtotalExclusions {
            nested_subtotals: vec![],
            hidden_rows: vec![],
            filtered_rows: vec![],
        });
        let range = sheet.area(1, 1, rows, 1);
        let expected = f64::from_bits(expected);
        exact(call_on(&mut sheet, "PRODUCT", vec![range.clone()]), expected);
        exact(call_on(&mut sheet, "SUBTOTAL", vec![n(6.0), range.clone()]), expected);
        exact(call_on(&mut sheet, "SUBTOTAL", vec![n(106.0), range.clone()]), expected);
        exact(call_on(&mut sheet, "AGGREGATE", vec![n(6.0), n(0.0), range.clone()]), expected);
        exact(call_on(&mut sheet, "AGGREGATE", vec![n(6.0), n(4.0), range]), expected);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn subtotal_needs_the_readers_exclusions() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(1.0), n(2.0), n(3.0), n(10.0)]);
    let range = sheet.area(1, 1, 4, 1);
    // A reader that cannot say which cells hold a SUBTOTAL formula: refused, not guessed.
    refused(call_on(&mut sheet, "SUBTOTAL", vec![n(9.0), range.clone()]));
    // A4 holds a nested SUBTOTAL; row 2 is hidden by hand.
    let a4 = sheet.key(4, 1);
    sheet.exclusions = Some(SubtotalExclusions {
        nested_subtotals: vec![a4],
        hidden_rows: vec![2],
        filtered_rows: vec![],
    });
    exact(
        call_on(&mut sheet, "SUBTOTAL", vec![n(9.0), range.clone()]),
        6.0,
    );
    exact(
        call_on(&mut sheet, "SUBTOTAL", vec![n(109.0), range.clone()]),
        4.0,
    );
    exact(
        call_on(&mut sheet, "SUBTOTAL", vec![n(1.0), range.clone()]),
        2.0,
    );
    exact(
        call_on(&mut sheet, "SUBTOTAL", vec![n(4.0), range.clone()]),
        3.0,
    );
    exact(
        call_on(&mut sheet, "SUBTOTAL", vec![n(103.0), range.clone()]),
        2.0,
    );
    error(
        call_on(&mut sheet, "SUBTOTAL", vec![n(12.0), range.clone()]),
        Value,
    );
    // Excel 20527, adjacent inputs around the inclusive selector boundaries.
    for (boundary, below, at) in [
        (0x3fef_ffff_7ff0_0000_u64, None, Some(2.0)),
        (0x3fff_ffff_bff8_0000, Some(2.0), Some(3.0)),
        (0x4059_3fff_feff_e000, None, Some(2.0)),
        (0x405b_ffff_feff_e000, Some(1.0), None),
    ] {
        for (bits, expected) in [(boundary - 1, below), (boundary, at)] {
            let actual = call_on(&mut sheet, "SUBTOTAL", vec![n(f64::from_bits(bits)), range.clone()]);
            match expected {
                Some(value) => exact(actual, value),
                None => error(actual, Value),
            }
        }
    }
    // Excel 20527, AGGREGATE's function number has the same inclusive boundary.
    let function_edge = 4.0_f64 - (2.0_f64.powi(-22) + 2.0_f64.powi(-33));
    exact(
        call_on(&mut sheet, "AGGREGATE", vec![n(f64::from_bits(function_edge.to_bits() - 1)), n(4.0), range.clone()]),
        4.0,
    );
    exact(
        call_on(&mut sheet, "AGGREGATE", vec![n(function_edge), n(4.0), range.clone()]),
        10.0,
    );
    // AGGREGATE's option 4 leaves nothing out, so it needs no exclusions.
    sheet.exclusions = None;
    exact(
        call_on(&mut sheet, "AGGREGATE", vec![n(9.0), n(4.0), range.clone()]),
        16.0,
    );
    refused(call_on(
        &mut sheet,
        "AGGREGATE",
        vec![n(9.0), n(0.0), range],
    ));
    // The array form with option 6 leaves out errors.
    let with_error = arr_values(vec![vec![n(1.0), e(Div0), n(3.0)]]);
    exact(
        call(
            "AGGREGATE",
            vec![n(14.0), n(6.0), with_error.clone(), n(1.0)],
        ),
        3.0,
    );
    error(
        call("AGGREGATE", vec![n(14.0), n(4.0), with_error.clone(), n(1.0)]),
        Div0,
    );
    let option_edge = 6.0_f64 - (2.0_f64.powi(-22) + 2.0_f64.powi(-33));
    error(
        call("AGGREGATE", vec![n(14.0), n(f64::from_bits(option_edge.to_bits() - 1)), with_error.clone(), n(1.0)]),
        Div0,
    );
    exact(
        call("AGGREGATE", vec![n(14.0), n(option_edge), with_error.clone(), n(1.0)]),
        3.0,
    );
    let upper_edge = 8.0_f64 - (2.0_f64.powi(-22) + 2.0_f64.powi(-33));
    exact(
        call("AGGREGATE", vec![n(14.0), n(f64::from_bits(upper_edge.to_bits() - 1)), with_error.clone(), n(1.0)]),
        3.0,
    );
    error(
        call("AGGREGATE", vec![n(14.0), n(upper_edge), with_error.clone(), n(1.0)]),
        Value,
    );
    let negative_edge = -(2.0_f64.powi(-23) + 2.0_f64.powi(-34));
    error(
        call("AGGREGATE", vec![n(14.0), n(f64::from_bits(negative_edge.to_bits() + 1)), with_error.clone(), n(1.0)]),
        Value,
    );
    error(
        call("AGGREGATE", vec![n(14.0), n(negative_edge), with_error, n(1.0)]),
        Div0,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rounding_to_a_significance() {
    assert_excel_capture(
        call("CEILING.MATH", vec![n(-8.1), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        34,
        1,
    );
    exact(call("CEILING.MATH", vec![n(-5.5), n(2.0), n(-1.0)]), -6.0);
    exact(call("CEILING.MATH", vec![n(24.3), n(5.0)]), 25.0);
    assert_excel_capture(
        call("FLOOR.MATH", vec![n(-8.1), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        87,
        1,
    );
    exact(call("FLOOR.MATH", vec![n(-5.5), n(2.0), n(-1.0)]), -4.0);
    assert_excel_capture(
        call("CEILING.PRECISE", vec![n(4.3)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        35,
        1,
    );
    exact(call("CEILING.PRECISE", vec![n(-4.3), n(2.0)]), -4.0);
    assert_excel_capture(
        call("ISO.CEILING", vec![n(-4.3), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        137,
        1,
    );
    assert_excel_capture(
        call("FLOOR.PRECISE", vec![n(-3.2), n(-1.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        88,
        1,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn random_numbers_draw_from_the_services_source() {
    refused(call("RAND", vec![]));
    exact(call_random(&mut Fixed(vec![0.25]), "RAND", vec![]), 0.25);
    refused(call_random(&mut Fixed(vec![1.0]), "RAND", vec![]));
    exact(
        call_random(&mut Fixed(vec![0.5]), "RANDBETWEEN", vec![n(1.0), n(10.0)]),
        6.0,
    );
    exact(
        call_random(&mut Fixed(vec![0.0]), "RANDBETWEEN", vec![n(1.5), n(10.0)]),
        2.0,
    );
    error(
        call_random(&mut Fixed(vec![0.5]), "RANDBETWEEN", vec![n(10.0), n(1.0)]),
        Num,
    );
    let (rows, cols, cells) = array(call_random(
        &mut Fixed(vec![0.0, 0.5, 0.75, 0.99]),
        "RANDARRAY",
        vec![n(2.0), n(2.0), n(1.0), n(4.0), b(true)],
    ));
    assert_eq!((rows, cols, cells), (2, 2, vec![1.0, 3.0, 4.0, 4.0]));
}

/// Excel 16.0.20625.20142 returns finite draws in both modes when the span overflows (dc-081b5).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn randarray_draws_within_bounds_when_the_span_overflows() {
    let almost_one = f64::from_bits(1.0_f64.to_bits() - 1);
    for (lo, hi) in [
        (-f64::MAX, f64::MAX),
        (-f64::MAX, 1e302),
        (-1e301, f64::MAX),
        (-1e308, 1e308),
    ] {
        for whole in [false, true] {
            let (rows, cols, cells) = array(call_random(
                &mut Fixed(vec![0.0, 0.5, almost_one]),
                "RANDARRAY",
                vec![n(1.0), n(3.0), n(lo), n(hi), b(whole)],
            ));
            assert_eq!((rows, cols), (1, 3));
            assert_eq!(cells[0], lo);
            assert!(cells.windows(2).all(|pair| pair[0] < pair[1]));
            for value in cells {
                assert!((lo..=hi).contains(&value));
                assert!(!whole || value.fract() == 0.0);
            }
        }
    }
}

/// RANDARRAY with a top past the double range (Excel 16.0.20625, sweep280 whole r9 rand2b and r10
/// rand3, E1 = ROUND(8E+307*2,-308)): a decimal draw is worked out on the top's scale, 2^1024, a
/// bottom below 2 in size taken as it is there (RANDARRAY(20,1,0.5,E1) draws in [2^1023, E1),
/// RANDARRAY(20,1,3,E1) in [3, E1)); a whole draw reads the top as 0 (RANDARRAY(60,1,-5,E1,TRUE)
/// draws -5 to -1, RANDARRAY(60,1,0,E1,TRUE) 0); a bottom above the top spreads over
/// (-2^(k+1), 2^(k+1)) for a bottom in [2^k, 2^(k+1)) (RANDARRAY(60,1,5,E1,TRUE) draws -8 to 7,
/// RANDARRAY(20,1,1.5,E1) about +-2^1025). A bottom past the range above an ordinary top is #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn randarray_draws_on_the_scale_of_a_top_past_the_double_range() {
    let past = |bits: u64| CalcValue::excel_overflow_number(f64::from_bits(bits)).unwrap();
    let e1 = || past(0x7ff1_ccf3_85eb_c8a0);
    let cells = |result: Result<CalcValue, calc_func::FunctionFault>| -> Vec<CalcValue> {
        let value = result.expect("an array");
        let calc_func::value::CoreValue::Array(array) = value.core() else { panic!("{value:?}") };
        array.iter_row_major().cloned().collect()
    };
    let draws = || Fixed(vec![0.0, 0.5, 0.875]);
    // Decimal, bottom 0.5 on the top's scale: 2^1023, then (0.5 + 0.5 * 0.6125...) * 2^1024.
    let got = cells(call_random(&mut draws(), "RANDARRAY", vec![n(1.0), n(3.0), n(0.5), e1()]));
    assert_eq!(got[0].as_number(), Some(2f64.powi(1023)));
    assert!(!got[1].is_excel_overflow() && got[1].as_number().unwrap() > 2f64.powi(1023));
    assert!(got[2].is_excel_overflow());
    // A bottom of 2 or more stands for itself: the first draw is 3.
    let got = cells(call_random(&mut draws(), "RANDARRAY", vec![n(1.0), n(3.0), n(3.0), e1()]));
    assert_eq!(got[0].as_number(), Some(3.0));
    // Whole: the top reads as 0.
    let (_, _, whole) = array(call_random(&mut draws(), "RANDARRAY", vec![n(1.0), n(3.0), n(-5.0), e1(), b(true)]));
    assert_eq!(whole, vec![-5.0, -3.0, -1.0]);
    let (_, _, zero) = array(call_random(&mut draws(), "RANDARRAY", vec![n(1.0), n(3.0), n(0.0), e1(), b(true)]));
    assert_eq!(zero, vec![0.0, 0.0, 0.0]);
    // A bottom above the top spreads over (-2^(k+1), 2^(k+1)).
    let (_, _, spread) = array(call_random(&mut draws(), "RANDARRAY", vec![n(1.0), n(3.0), n(5.0), e1(), b(true)]));
    assert_eq!(spread, vec![-8.0, 0.0, 6.0]);
    let got = cells(call_random(&mut Fixed(vec![0.625, 0.875]), "RANDARRAY", vec![n(1.0), n(2.0), n(1.5), e1()]));
    assert_eq!(got[0].as_number(), Some(2f64.powi(1023)));
    assert!(got[1].is_excel_overflow());
    assert_eq!(got[1].as_number().unwrap().to_bits(), 0x7ff8_0000_0000_0000);
    // A bottom past the range above 1 is #VALUE!.
    error(call_random(&mut draws(), "RANDARRAY", vec![n(1.0), n(1.0), e1(), n(1.0), b(true)]), Value);
    // A bound past the range is read by its size, its sign not seen (Excel 16.0.20625, sweep280
    // OVERFLOW-WHOLE-FRESH 0081 and 0082, E2 = -ROUND((2-2^-52)*2^1023,-308): RANDARRAY(1,1,1,E2,FALSE)
    // is 0x7ff0bbb106bdb0c5, past the range and positive, and RANDARRAY(1,1,E2,1,TRUE) #VALUE!).
    let minus_e1 = || past(0xfff1_ccf3_85eb_c8a0);
    // A bottom of 1 with a draw of 0 would be exactly 2^1024, which is not stored (refused), so
    // these draws start above 0.
    let off_zero = || Fixed(vec![0.25, 0.5, 0.875]);
    let got = cells(call_random(&mut off_zero(), "RANDARRAY", vec![n(1.0), n(3.0), n(1.0), minus_e1()]));
    let positive = cells(call_random(&mut off_zero(), "RANDARRAY", vec![n(1.0), n(3.0), n(1.0), e1()]));
    assert!(got.iter().zip(&positive).all(|(a, b)| a.representation_eq(b)));
    assert!(got[2].is_excel_overflow() && got[2].as_number().unwrap().is_sign_positive());
    error(call_random(&mut draws(), "RANDARRAY", vec![n(1.0), n(1.0), minus_e1(), n(1.0), b(true)]), Value);
    let (_, _, spread) =
        array(call_random(&mut draws(), "RANDARRAY", vec![n(1.0), n(3.0), n(5.0), minus_e1(), b(true)]));
    assert_eq!(spread, vec![-8.0, 0.0, 6.0]);
}

/// RANDARRAY's equal bounds give the bound, so an answer needs no random source; a subnormal bound
/// is given as it is (dc-hlpbw, Excel 16.0.20625: RANDARRAY(1,1,-(2^-1022 - 2^-1074),
/// -(2^-1022 - 2^-1074)) is 0x800fffffffffffff).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn randarray_with_equal_bounds_needs_no_draw() {
    let (rows, cols, cells) = array(call("RANDARRAY", vec![n(2.0), n(1.0), n(7.0), n(7.0), b(true)]));
    assert_eq!((rows, cols, cells), (2, 1, vec![7.0, 7.0]));
    let tiny = -f64::from_bits(0x000f_ffff_ffff_ffff);
    let (_, _, cells) = array(call("RANDARRAY", vec![n(1.0), n(1.0), n(tiny), n(tiny)]));
    assert_eq!(cells[0].to_bits(), 0x800f_ffff_ffff_ffff);
    let (_, _, cells) = array(call_random(&mut Fixed(vec![0.5]), "RANDARRAY", vec![n(1.0), n(1.0), n(tiny), n(tiny)]));
    assert_eq!(cells[0].to_bits(), 0x800f_ffff_ffff_ffff);
    refused(call("RANDARRAY", vec![n(1.0), n(1.0), n(1.0), n(2.0)]));
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.816).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn avedev_rounds_the_deviations_before_final_division() {
    let values = [
        0xbf3a_51de_a60a_fc40,
        0x4167_dc33_efe4_6351,
        0xbf09_331d_c2d3_ca9a,
        0x401b_0354_d2c0_acf8,
        0x408d_cb27_33ef_c801,
    ];
    let column = values.into_iter().map(|bits| vec![f64::from_bits(bits)]).collect();
    exact(
        call("AVEDEV", vec![arr(column)]),
        f64::from_bits(0x414e_8a59_837a_2ae0),
    );
}

/// Recorded build-20131 rows oc1540/oc35142/oc35121 and W111 product-overflow rows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn exponential_distribution_uses_the_recorded_arithmetic_stores() {
    for (x, lambda, cumulative, expected) in [
        (
            0x3e9f46de57161763,
            0x3ff0000000000000,
            true,
            0x3e9f46dddcce69b3,
        ),
        (
            0x3eeaf5c72d71a9d8,
            0x3fc2294a8d5b7317,
            true,
            0x3ebe9a11ac30f36e,
        ),
        (
            0x3ec7bfe8f913eebb,
            0x3ff406b01029c9a0,
            false,
            0x3ff406ab699425f4,
        ),
    ] {
        exact(
            call(
                "EXPON.DIST",
                vec![
                    n(f64::from_bits(x)),
                    n(f64::from_bits(lambda)),
                    b(cumulative),
                ],
            ),
            f64::from_bits(expected),
        );
    }
    for (x, lambda, cumulative) in [
        (0x418d8b21f25875a1, 0x7f685d78a25c9e53, true),
        (0x42577d4b99895077, 0x7db09552fcb9586c, false),
    ] {
        error(
            call(
                "EXPON.DIST",
                vec![
                    n(f64::from_bits(x)),
                    n(f64::from_bits(lambda)),
                    b(cumulative),
                ],
            ),
            Num,
        );
    }
    // The shape-one gamma CDF calls the same exponential kernel (recorded row oc61017).
    exact(
        call(
            "GAMMA.DIST",
            vec![
                n(f64::from_bits(0x3e54df1215fc525b)),
                n(1.0),
                n(1.0),
                b(true),
            ],
        ),
        f64::from_bits(0x3e54df12129517f4),
    );
}

/// Recorded GAUSS subnormal-power rows and ERFC tail controls (W109/W111).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn normal_error_functions_publish_recorded_underflows() {
    for bits in [1, 2, 0x0008_0000_0000_0000, 0x8008_0000_0000_0000] {
        exact(call("GAUSS", vec![n(f64::from_bits(bits))]), 0.0);
    }
    for function in ["ERFC", "ERFC.PRECISE"] {
        for bits in [0x403a_c3c9_6948_f741, 0x403b_0000_0000_0000] {
            exact(call(function, vec![n(f64::from_bits(bits))]), 0.0);
        }
    }
}

/// Recorded ERFC dependencies and normal tails; original answers and known gaps.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn error_function_tails_record_known_gaps() {
    // These ERFC arguments belong to different halves of the frozen split.
    for function in ["ERFC", "ERFC.PRECISE"] {
        recorded_calculation(
            call(function, vec![n(f64::from_bits(0x4021_0c8a_deec_196e))]),
            f64::from_bits(0x3922_d992_80b1_9df9),
            f64::from_bits(0x3922d99280b19df9),
        );
        recorded_calculation(
            call(function, vec![n(f64::from_bits(0x4024_2bc8_1cf3_8194))]),
            f64::from_bits(0x3680_fa89_4f89_d6df),
            f64::from_bits(0x3680fa894f89d6df),
        );
        // Residuals between 2^-49 and 2^-48, from both split halves.
        recorded_calculation(
            call(function, vec![n(f64::from_bits(0x4019_3db4_8c78_fb1d))]),
            f64::from_bits(0x3c20_95a4_42f6_d57d),
            f64::from_bits(0x3c2095a442f6d57d),
        );
        recorded_calculation(
            call(function, vec![n(f64::from_bits(0x401c_c218_61f7_e239))]),
            f64::from_bits(0x3b0a_c48e_8af8_7271),
            f64::from_bits(0x3b0ac48e8af87271),
        );
        // Residuals between 2^-50 and 2^-49, from both split halves.
        recorded_calculation(
            call(function, vec![n(f64::from_bits(0x4010_5ad1_5827_f62f))]),
            f64::from_bits(0x3e3f_a6da_a7f6_9fce),
            f64::from_bits(0x3e3fa6daa7f69fce),
        );
        recorded_calculation(
            call(function, vec![n(f64::from_bits(0x4010_836a_af1b_be42))]),
            f64::from_bits(0x3e36_a4ab_c77f_b3ec),
            f64::from_bits(0x3e36a4abc77fb3ec),
        );
    }
    recorded_calculation(
        call(
            "NORM.S.DIST",
            vec![n(f64::from_bits(0xc026_a496_5d40_5589)), b(true)],
        ),
        f64::from_bits(0x39da_0ca4_2246_3668),
        f64::from_bits(0x39da0ca422463668),
    );
    recorded_calculation(
        call(
            "NORM.S.DIST",
            vec![n(f64::from_bits(0xc020_0893_4d02_54c4)), b(true)],
        ),
        f64::from_bits(0x3cc3_8f68_673d_153e),
        f64::from_bits(0x3cc38f68673d153e),
    );
    recorded_calculation(
        call(
            "NORM.S.DIST",
            vec![n(f64::from_bits(0xc016_a24f_cfb0_a98c)), b(true)],
        ),
        f64::from_bits(0x3e40_653f_58c2_faf3),
        f64::from_bits(0x3e40653f58c2faf3),
    );
    recorded_calculation(
        call(
            "NORM.S.DIST",
            vec![n(f64::from_bits(0xc016_aa4e_776d_04bd)), b(true)],
        ),
        f64::from_bits(0x3e3f_5501_63f6_fedc),
        f64::from_bits(0x3e3f550163f6fedc),
    );
    // Recorded oc10307 distinguishes the PC64 square in the residual.
    recorded_calculation(
        call("NORM.S.DIST", vec![n(-17.145244843201656), b(true)]),
        f64::from_bits(0x3256_fcaf_346e_9729),
        f64::from_bits(0x3256fcaf346e9729),
    );
    // The same staging reaches the normal wrappers (recorded oc2613).
    for function in ["NORM.DIST", "NORMDIST"] {
        recorded_calculation(
            call(
                function,
                vec![
                    n(-33.26358352947733),
                    n(-3.934034287489425),
                    n(3.7542580713919134),
                    b(true),
                ],
            ),
            f64::from_bits(0x3ce9_47e8_34b5_2568),
            f64::from_bits(0x3ce947e834b52568),
        );
    }
}

/// Excel20527, ax1 frozen seed proof and stored-argument edge probes (2026-11-18).
/// Includes the three PC64 addition discriminants and the internal seed's half-integer seam.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_seed_and_reciprocal_match_frozen_excel_answers() {
    for (input, answer) in [
        (0x3ff9e80991d8cf81_u64, 0x3fecaa8421e75ee2_u64),
        (0x3ffd35a2f6a9abd4_u64, 0x3fee07993ccc0a37_u64),
        (0x3fff6bbe88769793_u64, 0x3fef8707694ed8f8_u64),
        (0x3ff2b52206bfcdd6_u64, 0x3feda97661780b6c_u64),
        (0x3ff3411d48ee165c_u64, 0x3fed5a4fb9ee4bc8_u64),
        (0x3ff8b2c70bfde0da_u64, 0x3fec6df040fcde6b_u64),
        (0x3ff312557a7f6225_u64, 0x3fed736961361cac_u64),
        (0x3ffe00686b18c233_u64, 0x3fee82e444e56b39_u64),
        (0x3ff4c87a6e71e679_u64, 0x3fecb965acdb1255_u64),
        (0x3ffe48940ffbd0d3_u64, 0x3feeb28621872638_u64),
        (0x3ff9f693190c4fce_u64, 0x3fecae438eb391fc_u64),
        (0x3ffe3ff6adb7b603_u64, 0x3feeacbbe86be25c_u64),
        (0x3ff9a49e1d721885_u64, 0x3fec9a2ebfd3c72f_u64),
        (0x3ef115e587c17ff8_u64, 0x40edf772755eb20b_u64),
        (0x3ee5cdb61b11000d_u64, 0x40f77b7595097d96_u64),
        (0x3e8f82af7cbff86c_u64, 0x41503fa14b665562_u64),
        (0x3fdffffffffffffe_u64, 0x3ffc5bf891b4ef6c_u64),
        (0x3fdfffffffffffff_u64, 0x3ffc5bf891b4ef6a_u64),
        (0x3fe0000000000000_u64, 0x3ffc5bf891b4ef6b_u64),
        (0x3fe0000000000001_u64, 0x3ffc5bf891b4ef68_u64),
        (0x3ff0000000000001_u64, 0x3fefffffffffffff_u64),
        (0x3ff8000000000000_u64, 0x3fec5bf891b4ef6b_u64),
        (0x4000000000000001_u64, 0x3ff0000000000002_u64),
        (0x4021ffffffffffff_u64, 0x40e3afffffffffed_u64),
    ] {
        exact(call("GAMMA", vec![n(f64::from_bits(input))]), f64::from_bits(answer));
    }
}

/// Excel20527, retained Fable-r4 random and pole controls (ax1, 2026-11-18).
/// The reciprocal accumulator divides ascending factors before multiplying the seed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_negative_recurrence_matches_retained_excel_answers() {
    for (input, answer) in [
        (0xbfadae75a399b2e0_u64, 0xc031e33aed66d5f8_u64),
        (0xbfdb145ed568be78_u64, 0xc00d34d72ede7227_u64),
        (0xbff4eb932a80c670_u64, 0x400a111e82161810_u64),
        (0xbff6ff7b54cbeebf_u64, 0x4004205e36955909_u64),
        (0xc0074963128b4295_u64, 0xc000ed504b4d8639_u64),
        (0xc00273d6e3aa66c9_u64, 0xbff6a988d8e9ede2_u64),
        (0xc0082b70c297e992_u64, 0x401e9fd4cd6dab8e_u64),
        (0xc00f81449cbdf8fd_u64, 0x3fe7ca7f3c81ec0f_u64),
        (0xc01001c0c3bf20a0_u64, 0xc03846df5a016e5c_u64),
        (0xc01130b63c56ccff_u64, 0xbfba5a92d4872572_u64),
        (0xc01631141995ff3a_u64, 0x3f84bd55645acc3e_u64),
        (0xc01512d0475ba878_u64, 0x3f96910f12daaa79_u64),
        (0xbfeffffffffffffe_u64, 0xc330000000000000_u64),
        (0xbfeffffffe000000_u64, 0xc1b00000006c3b98_u64),
        (0xbfffffffffc00000_u64, 0x41c00000003b0ee7_u64),
        (0xc007ffffffe00000_u64, 0xc1a5555555c085a5_u64),
        (0xc00fffffffe00000_u64, 0x4185555555d5dafb_u64),
        (0xc013ffffffe00000_u64, 0xc151111111fa0234_u64),
        (0xc017ffffffc00000_u64, 0x4116c16c196b483e_u64),
    ] {
        exact(call("GAMMA", vec![n(f64::from_bits(input))]), f64::from_bits(answer));
    }
}

/// Excel 20527. Signed neighbors of the Laurent cutoff, the worksheet half
/// product, stored reflection quotients and the transition to worksheet zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_pole_and_reflection_match_frozen_excel_answers() {
    for (input, answer) in [
        (0xbc91ec7adc44b277_u64, 0xc34c90c16b5764d1_u64),
        (0x3ca0000000000003, 0x433ffffffffffff9),
        (0x3cafffffffffffff, 0x432fffffffffffff),
        (0x3cb0000000000000, 0x432fffffffffffff),
        (0x3cb0000000000001, 0x432ffffffffffffd),
        (0xbcafffffffffffff, 0xc330000000000001),
        (0xbcb0000000000000, 0xc330000000000001),
        (0xbcb0000000000001, 0xc330000000000000),
        (0xbfe0000000000000, 0xc00c5bf891b4ef6a),
        (0xc004000000000000, 0xbfee3ff812e32183),
        (0xc01a000000000000, 0xbf5b81b0e66884ff),
        (0xc025000000000000, 0xbe91b7b1db2e47f1),
        (0xc05eb02f0ff27af5, 0x959858aa308d87a9),
        (0xc03066d8c724fedb, 0xbd2ca0829c97a5b7),
        (0xc060ac88a7c1650a, 0x10e8f754a8401db1),
        (0xc055ebe41fc4d79c, 0x244e27a200748509),
        (0xc065500000000000, 0x8017d2374dfcda78), // -170.5
        (0xc065480000000000, 0x803e7334b3b3c7f3), // -170.25
        (0xc065580000000000, 0), // -170.75
        (0xc0655fffffffffff, 0x82928aa6e7526175),
        (0xc065700000000000, 0), // -171.5
        (0xc0657fffffffffff, 0), // nearest double above -172
        (0xc065900000000000, 0), // -172.5
    ] {
        exact(call("GAMMA", vec![n(f64::from_bits(input))]), f64::from_bits(answer));
    }
}

/// Excel 20527, frozen probes at which the degree-16 correction or a different
/// reciprocal, sum or product precision changes the worksheet answer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_large_uses_the_stored_stirling_multiplier() {
    for (input, answer) in [
        (0x4024001bd235842b_u64, 0x411628b5ed96db1a_u64),
        (0x402401cbd0ce97c7, 0x411652f8805c0b85),
        (0x4024069260315a2f, 0x4116cc517aa6a374),
        (0x4024366c594766e0, 0x411c279214704cb3),
        (0x4024656a0cdb5655, 0x41215590f21f44e3),
        (0x4024c5e17786d294, 0x412aa56294f215b8),
        (0x403afbc606aba1fc, 0x4573c06ddd80a59d),
        (0x403d036d387356be, 0x461019522321c998),
        (0x405e2e88389dcf11, 0x691834e81866dea2),
    ] {
        exact(call("GAMMA", vec![n(f64::from_bits(input))]), f64::from_bits(answer));
    }
}

/// Excel 20527, frozen B1 controls including both boundaries and inputs that
/// distinguish the stored denominator sum from a register-resident one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gammaln_b1_uses_the_stored_raw_argument_table() {
    for (input, answer) in [
        (0x3fe6666666666666_u64, 0x3fd0b20c891cde72_u64),
        (0x3fe6666666666667, 0x3fd0b20c891cde71),
        (0x3fe73a13de08479b, 0x3fcd7980b77f7d9f),
        (0x3fe838cdd402bcb6, 0x3fc91060c471afe9),
        (0x3fe838cdd40a2d53, 0x3fc91060c451e4a5),
        (0x3feb79c1ccf7bb5c, 0x3fb96c1f81d10333),
        (0x3ff0000000000000, 0),
        (0x3ff3227d01c15b65, 0xbfb58d1931c6cbcc),
        (0x3ff4c46ca11f9a2a, 0xbfbb9a83f1f407a7),
        (0x3ff7ffffffffffff, 0xbfbeeb95b094c191),
    ] {
        for name in ["GAMMALN", "GAMMALN.PRECISE"] {
            exact(call(name, vec![n(f64::from_bits(input))]), f64::from_bits(answer));
        }
    }
}

/// Inputs frozen before asking Excel 20527, including tail and factor-order discriminants.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gammaln_b2_stores_each_factor_in_order() {
    let readings: [(u64, u64); 11] = [
        (0x3ff8000000000000, 0xbfbeeb95b094c192),
        (0x3ff8000000000001, 0xbfbeeb95b094c190),
        (0x3ffac476c7b902ee, 0xbfb9e53944be7828),
        (0x3ffae30d0f20274b, 0xbfb9884a1ce0bbbf),
        (0x3ffb05e59074e324, 0xbfb91ad4b9c460c8),
        (0x3ffb13429853a885, 0xbfb8efd8701be20e),
        (0x3ffb4c4e8e262fc7, 0xbfb8321a3b8e2541),
        (0x3ffbf8ccaad19457, 0xbfb5b7bece69bd0d),
        (0x3ffddf1563ea291c, 0xbfa9ca7f35545075),
        (0x3ffffffffffffffe, 0xbcab0ee6072093cc),
        (0x3fffffffffffffff, 0xbc9b0ee6072093cc),
    ];
    for (input, answer) in readings {
        for name in ["GAMMALN", "GAMMALN.PRECISE"] {
            exact(call(name, vec![n(f64::from_bits(input))]), f64::from_bits(answer));
        }
    }
}

/// Frozen Excel 20527 boundary and denominator-store discriminants on [2,3].
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gammaln_b3_stores_both_sums_before_dividing() {
    for (input, answer) in [
        (0x4000000000000000_u64, 0_u64),
        (0x4000000000000001, 0x3cab0ee6072093d0),
        (0x400248cc9b54d9db, 0x3fc2a227d6fe2f0c),
        (0x400248f28658680a, 0x3fc2a38f1d00a5dd),
        (0x4005ca7f7671901c, 0x3fdd0dde8b4a0801),
        (0x4005ca9502ea2822, 0x3fdd0e69bbe6bfcf),
        (0x4007ffffffffffff, 0x3fe62e42fefa39eb),
        (0x4008000000000000, 0x3fe62e42fefa39f0),
    ] {
        for name in ["GAMMALN", "GAMMALN.PRECISE"] {
            exact(call(name, vec![n(f64::from_bits(input))]), f64::from_bits(answer));
        }
    }
}

/// Original GAMMA answers from both former fitting halves, with known gaps.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_generic_body_records_known_gaps() {
    for (input, expected, calculated) in [
        (
            0x400d_1554_af11_39b0,
            0x400e_f676_6ccb_fa92,
            0x400ef6766ccbfa92,
        ),
        (
            0x400d_4f88_34b9_3ec3,
            0x400f_fe1e_2ca0_074c,
            0x400ffe1e2ca0074c,
        ),
        (
            0x4044_be47_5963_23ad,
            0x4a0b_1f25_9b34_f3ae,
            0x4a0b1f259b34f3ae,
        ),
        (
            0x405c_03e8_db5e_238e,
            0x6562_21fb_163a_ffa9,
            0x656221fb163affa9,
        ),
        // Positive tgamma refinement, from both grouped-argument halves.
        (
            0x3f21_ee1e_5eb2_9a49,
            0x40bc_8d91_582d_997d,
            0x40bc8d91582d997d,
        ),
        (
            0x3f1f_f366_0a69_738e,
            0x40c0_0605_98b3_6e3b,
            0x40c0060598b36e3b,
        ),
        // The same bound admits reduced reflection and the negative fallback.
        (
            0xc060_bad0_74be_eaa3,
            0x10c5_b33f_ccd8_3432,
            0x10c5b33fccd83432,
        ),
        (
            0xbfff_b384_bc86_8d32,
            0x403b_41c1_68e1_0426,
            0x403b41c168e10426,
        ),
        // The identified seed now reproduces these positive recurrence witnesses.
        (
            0x400c_14f6_1d18_79ae,
            0x400a_e3a0_184f_4257,
            0x400ae3a0184f4257,
        ),
        (
            0x400d_7b7b_3b82_609e,
            0x4010_6635_56ba_cf83,
            0x4010663556bacf83,
        ),
        (
            0xc02d_5a3f_39dd_c52f,
            0xbd9e_116c_a682_f364,
            0xbd9e116ca682f364,
        ),
        // Negative inputs retain the larger bound.
        (
            0xbff1_1541_05b4_a44e,
            0x402c_e385_d327_12a8,
            0x402ce385d32712a8,
        ),
    ] {
        recorded_calculation(
            call("GAMMA", vec![n(f64::from_bits(input))]),
            f64::from_bits(expected),
            f64::from_bits(calculated),
        );
    }
}

/// Original density answers and current calculated returns; remaining prefix gaps stay visible.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_density_records_known_gaps() {
    for (x, alpha, expected, calculated) in [
        (
            0.12417919307712058,
            6.423680034363982,
            0x3e67_0863_f2ee_9357,
            0x3e670863f2ee9357,
        ),
        (
            0.8537609680018344,
            7.171703572068208,
            0x3f25_2274_a7b8_6ecb,
            0x3f252274a7b86ecb,
        ),
        (
            9.563436515180983,
            6.15888078874286,
            0x3faa_1da4_7b5c_d5ed,
            0x3faa1da47b5cd5ed,
        ),
        // Original normalizer-selection controls; the Excel answers remain unchanged.
        (
            0.0003421170430624811,
            0.943075920351938,
            0x3ff8_4f92_2b67_1613,
            0x3ff84f922b671613,
        ),
        (
            0.007825340264827977,
            0.622814265063597,
            0x4011_2efe_0987_a993,
            0x40112efe0987a993,
        ),
    ] {
        recorded_calculation(
            call("GAMMA.DIST", vec![n(x), n(alpha), n(1.0), b(false)]),
            f64::from_bits(expected),
            f64::from_bits(calculated),
        );
    }
}

/// GAMMA.DIST density with `x` next to the shape (dc-j9k.5, Excel 16.0.20625 by Touchstone,
/// 2026-12-02): the deviance is a few units of the Stirling error's last place, so each answer
/// pins `s(a)` to one double. The series at 7 and above, whole or not, and at `a + k` in `[6, 7)`
/// is GAMMALN's stored form, and the recurrence down from it runs in the registers with one store.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_density_next_to_the_shape_pins_the_stirling_error() {
    for (x, alpha, expected) in [
        // Series alone, shape in [6, 7).
        (0x4019cf3c996b67bc_u64, 0x4019cf3c95eed0a5_u64, 0x3fc3d85f4af42d2e_u64),
        (0x4019cf3c996bde24, 0x4019cf3c95eed0a5, 0x3fc3d85f4af3d223),
        // Two steps down from the series.
        (0x40110ead3d46783f, 0x40110ead3b1924fd, 0x3fc84028ac13cc61),
        // A whole shape of 7 and a shape of 851.08...: the same stored series.
        (0x401c0000029dd6bf, 0x401c000000000000, 0x3fc31285e7132cef),
        (0x401c0000029e81e1, 0x401c000000000000, 0x3fc31285e712b85d),
        (0x408a98af6b8e6315, 0x408a98af6b441f50, 0x3f8c00df39b91dee),
        (0x408a98af6b8e632c, 0x408a98af6b441f50, 0x3f8c00df39b91dd5),
        // Shapes below 1.31: the running sum crosses two binades and only the last store rounds.
        (0x3ff2d095d3f6abb4, 0x3ff2d095cd3101fb, 0x3fd5f763f81432bf),
        (0x3ff4aa537e8ae161, 0x3ff4aa5378d78fbe, 0x3fd5160f13434128),
        (0x3ff378e9f46a984a, 0x3ff378e9eee67bf4, 0x3fd5a42494fd7f43),
        (0x3ff242d17ff0c567, 0x3ff242d17a632ba3, 0x3fd6407a5f1b2794),
        (0x3ff244a7f8d90a68, 0x3ff244a7f42c2bb9, 0x3fd63f83284bd1fe),
    ] {
        exact(
            call(
                "GAMMA.DIST",
                vec![n(f64::from_bits(x)), n(f64::from_bits(alpha)), n(1.0), b(false)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Recorded GAMMA.DIST density row; the shape-one log normalizer is exactly zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_density_uses_the_exact_shape_one_normalizer() {
    exact(
        call(
            "GAMMA.DIST",
            vec![
                n(f64::from_bits(0x3f0b11ad0237a590)),
                n(1.0),
                n(f64::from_bits(0x3fce00f3acb82fad)),
                b(false),
            ],
        ),
        f64::from_bits(0x4011_0f90_28e4_bd60),
    );
}

/// Original R30 Value2 density and ratio-overflow readings (Excel build20527).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_density_multiplies_the_stored_shape_over_x_ratio() {
    // The Poisson mass uses the stored GAMMALN(1.375) in its normalizer.
    exact(
        call("GAMMA.DIST", vec![n(0.75), n(0.375), n(1.0), b(false)]),
        f64::from_bits(0x3fce_880d_a95a_bce6),
    );
    error(
        call(
            "GAMMA.DIST",
            vec![n(f64::MIN_POSITIVE), n(4.0), n(f64::MIN_POSITIVE), b(false)],
        ),
        Num,
    );
}

/// Recorded MOD tiny-result and subnormal-admission rows from W111.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mod_reports_a_subnormal_remainder_as_num() {
    // W111 discriminator 24222: the raw remainder underflows before sign adjustment.
    error(
        call(
            "MOD",
            vec![
                n(f64::from_bits(0x0014_c742_6ee3_166b)),
                n(f64::from_bits(0x8014_0ff4_c89d_5c9a)),
            ],
        ),
        Num,
    );
    error(
        call(
            "MOD",
            vec![
                n(f64::from_bits(0x0010_0000_0000_0000)),
                n(f64::from_bits(0x8010_0000_0000_0001)),
            ],
        ),
        Num,
    );
    error(call("MOD", vec![n(f64::from_bits(1)), n(0.0)]), Div0);
    // A computed least subnormal of the divisor's sign is its own subnormal remainder, #NUM!
    // (Excel 16.0.20625.20142, na5 rounding2: divisors 1, 7, 0.5, 2^-1000 and 1E300); W111's 0
    // wrote it to a cell, which holds +0.
    error(call("MOD", vec![n(f64::from_bits(1)), n(0.1)]), Num);
    // W111 tiny-00005 and refinement-00006/01014 separate both binary boundaries: a remainder
    // below 2^-1026 is added to the divisor, and one above it is taken from it.
    exact(
        call(
            "MOD",
            vec![
                n(f64::from_bits(0x0010_0000_0000_0001)),
                n(f64::from_bits(0x8010_0000_0000_0000)),
            ],
        ),
        f64::from_bits(0x8010_0000_0000_0001),
    );
    error(
        call(
            "MOD",
            vec![
                n(f64::from_bits(0x0011_0000_0000_0000)),
                n(f64::from_bits(0x8010_0000_0000_0000)),
            ],
        ),
        Num,
    );
    error(
        call(
            "MOD",
            vec![
                n(f64::from_bits(0x01b0_0000_0000_0001)),
                n(f64::from_bits(0x8010_0000_0000_0000)),
            ],
        ),
        Num,
    );
    // A binary-power divisor preserves a tiny intermediate with a normal final remainder.
    exact(
        call(
            "MOD",
            vec![
                n(f64::from_bits(0x0020800000000000)),
                n(f64::from_bits(0x8020000000000000)),
            ],
        ),
        f64::from_bits(0x801f_0000_0000_0000),
    );
}

/// Excel 20527, ax1 frozen B1 product controls. A direct binary64 multiply
/// by x-1 cannot produce these words for any binary64 quotient.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gammaln_stores_the_b1_product_from_pc64() {
    for name in ["GAMMALN", "GAMMALN.PRECISE"] {
        for (input, expected) in [
            (0x3fe7_9a1a_b149_7cef, 0x3fcb_c630_3072_9c7c),
            (0x3fed_f00c_3cf9_bf97, 0x3fa4_da54_9be8_b610),
            (0x3ff0_97a5_d73f_e912, 0xbf94_bfce_ed53_bd7a),
            (0x3ff7_aa42_af09_12fa, 0xbfbf_1023_221a_3ab2),
        ] {
            exact(call(name, vec![n(f64::from_bits(input))]), f64::from_bits(expected));
        }
    }
}

/// dc-lmwbk, Touchstone Excel 16.0.20625.20206. The first pair
/// isolates the store of x + 1. The second isolates the subtraction
/// of LN(x). Each pair rounds in opposite directions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gammaln_lower_band_rounds_shift_and_difference_through_pc64() {
    for (input, expected) in [
        (0x3f29_fd1f_e165_9001, 0x4021_0d2b_9800_3a04),
        (0x3f2d_dcea_7501_afff, 0x4020_c604_5982_bff3),
        (0x3edf_426e_2d8d_e4fd, 0x4027_9d23_60ee_7db6),
        (0x3edc_011f_6f9b_e602, 0x4027_d570_6012_48f0),
    ] {
        for name in ["GAMMALN", "GAMMALN.PRECISE"] {
            exact(call(name, vec![n(f64::from_bits(input))]), f64::from_bits(expected));
        }
    }
}

/// dc-lmwbk. A one-ulp change in GAMMALN(alpha + beta) moves the
/// cumulative result at 1/2 by 27 ulps and changes the Newton steps.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_normalizer_reads_the_lower_log_gamma_band() {
    let alpha = f64::from_bits(0x3d84_0000_0000_8a22);
    let beta = f64::from_bits(0x3d7c_44e3_58ec_5a56);
    let p = f64::from_bits(0x3fda_8057_61ec_c995);
    exact(call("BETA.DIST", vec![n(0.5), n(alpha), n(beta), b(true)]), p);
    exact(call("BETADIST", vec![n(0.5), n(alpha), n(beta)]), p);
    let density = call("BETA.DIST", vec![n(0.05), n(alpha), n(beta), b(false)]);
    exact(density, f64::from_bits(0x3db5_cb3a_630e_756c));
    for name in ["BETAINV", "BETA.INV"] {
        exact(call(name, vec![n(p), n(alpha), n(beta)]), f64::from_bits(0x3fdf_ffee_00d6_9e8a));
    }
}

/// R33 Excel20527 Value2 logarithm discriminants, with both public aliases.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gammaln_lower_band_uses_worksheet_log() {
    for (input, expected) in [
        (0x3f23_7410_0d8d_21f7, 0x4021_a17b_990b_2f65),
        (0x3eeb_cef4_c976_37f7, 0x4026_7624_1a3b_ff0f),
        (0x3fb3_e222_d4ab_0ead, 0x4004_1f39_682a_2fff),
        (0x3cb6_4fc2_de20_2148, 0x4041_db06_8858_611a),
        (0x3dfb_e7c7_e68d_a078, 0x4035_9fdd_d2a0_ae3e),
    ] {
        for function in ["GAMMALN", "GAMMALN.PRECISE"] {
            exact(
                call(function, vec![n(f64::from_bits(input))]),
                f64::from_bits(expected),
            );
        }
    }
}

/// Excel 16.0.20625 (lane fxd1, 2026-12-11, through Touchstone): DEVSQ centres on AVERAGE's mean,
/// whose last addition is adjusted as in SUM, so {3, 2^53 - 1, -2^53} centres on 0, not 2/3.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn devsq_centres_on_the_adjusted_mean() {
    let p = 2f64.powi(53);
    exact(call("DEVSQ", vec![arr(vec![vec![3.0, p - 1.0, -p]])]), f64::from_bits(0x469f_ffff_ffff_ffff));
    exact(call("DEVSQ", vec![arr(vec![vec![1.0, 2.0, p - 1.0, -p]])]), f64::from_bits(0x469f_ffff_ffff_ffff));
}

/// Excel 16.0.20625 (lane fxd1, 2026-12-11, through Touchstone): a mean below the normal range is
/// +0, as Excel's division stores a subnormal quotient (TRIMMEAN's mean does the same, dc-l5o5m).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn average_publishes_a_subnormal_mean_as_zero() {
    exact(call("AVERAGE", vec![arr(vec![vec![-1e300, 1e300, f64::MIN_POSITIVE]])]), 0.0);
    exact(call("AVERAGE", vec![arr(vec![vec![-1.0, 1.0, 2.0 * f64::MIN_POSITIVE]])]), 0.0);
}

/// R33 Excel20527 Value2 control: normalization and fourth-power sums are exact.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn kurt_stores_the_leading_coefficient_before_the_fourth_moment() {
    let values: Vec<_> = [0.0, 0.0, 0.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0]
        .into_iter()
        .map(n)
        .collect();
    exact(call("AVERAGE", values.clone()), 0.0);
    exact(call("STDEV.S", values.clone()), 1.0);
    let expected = f64::from_bits(0x4000_8888_8888_8886);
    exact(call("KURT", values.clone()), expected);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, values);
    let range = sheet.area(1, 1, 11, 1);
    exact(call_on(&mut sheet, "KURT", vec![range]), expected);
}

/// A computed subnormal reaches the measured policies of these functions (Excel 16.0.20625.20142,
/// na5 rounding1 and sweep1): ROUNDUP, ROUNDDOWN and TRUNC return it, ROUND keeps the positive
/// least subnormal and gives +0 for the negative one. GAMMALN gives -ln x for positive computed
/// subnormals and #NUM! for negative ones (dc-0nrwp, fresh exact Excel 16.0.20625.20174).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rounding_and_log_gamma_handle_recorded_subnormal_inputs() {
    for bits in [1, 0x8000_0000_0000_0001] {
        let x = f64::from_bits(bits);
        for function in ["ROUNDUP", "ROUNDDOWN", "TRUNC"] {
            exact(call(function, vec![n(x), n(0.0)]), x);
        }
        exact(call("ROUND", vec![n(x), n(0.0)]), if bits == 1 { x } else { 0.0 });
    }
    for bits in [0x8000_0000_0000_0001, 0x800f_ffff_ffff_ffff] {
        for function in ["GAMMALN", "GAMMALN.PRECISE"] {
            error(call(function, vec![n(f64::from_bits(bits))]), Num);
        }
    }
    for (bits, expected) in [(1, 0x4087_4385_446d_71c3), (0x000f_ffff_ffff_ffff, 0x4086_232b_dd7a_bcd2)] {
        for function in ["GAMMALN", "GAMMALN.PRECISE"] {
            exact(call(function, vec![n(f64::from_bits(bits))]), f64::from_bits(expected));
        }
    }
}

/// W111 zero-count Poisson exponential-boundary readings retain the exponential's bits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn poisson_zero_count_retains_recorded_subnormal_probabilities() {
    for function in ["POISSON.DIST", "POISSON"] {
        for cumulative in [false, true] {
            exact(
                call(
                    function,
                    vec![
                        n(0.0),
                        n(f64::from_bits(0x4086_232b_dd7a_bcd3)),
                        b(cumulative),
                    ],
                ),
                f64::from_bits(0x000f_ffff_ffff_fe7c),
            );
        }
    }
}

/// One recorded semantic input, three count spellings; oc30003 is an old match.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn poisson_first_mass_tiny_mean_matches_recorded_probability() {
    let mean = f64::from_bits(0x3d70_0000_0000_0000);
    let expected = f64::from_bits(0x3d6f_ffff_ffff_e000);
    for function in ["POISSON.DIST", "POISSON"] {
        for count_bits in [
            0x3ff0_0000_0000_0000,
            0x3ff0_0000_0000_0001,
            0x3ffc_0000_0000_0000,
        ] {
            exact(
                call(
                    function,
                    vec![n(f64::from_bits(count_bits)), n(mean), b(false)],
                ),
                expected,
            );
        }
        exact(
            call(
                function,
                vec![n(1.0), n(f64::from_bits(0x3eb0_f2c7_411e_5587)), b(false)],
            ),
            f64::from_bits(0x3eb0_f2c6_21df_3991),
        );
        exact(call(function, vec![n(1.0), n(mean), b(true)]), 1.0);
    }
}

/// Excel 16.0.20527 live answers. The stored logarithm stays in the answer: a tiny mean does not
/// come back as itself.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn poisson_first_mass_tiny_mean_keeps_the_stored_logarithm() {
    for function in ["POISSON.DIST", "POISSON"] {
        for (mean_bits, answer_bits) in [
            (0x0010_0000_0000_0000u64, 0x0010_0000_0000_007cu64),
            (0x3af0_0000_0000_0000, 0x3af0_0000_0000_0000),
            (0x3c80_0000_0000_0000, 0x3c7f_ffff_ffff_ffe4),
            (0x3c8f_ffff_ffff_ffff, 0x3c8f_ffff_ffff_fff5),
            (0x3c90_0000_0000_0000, 0x3c8f_ffff_ffff_fff5),
        ] {
            exact(
                call(
                    function,
                    vec![n(1.0), n(f64::from_bits(mean_bits)), b(false)],
                ),
                f64::from_bits(answer_bits),
            );
        }
    }
}

/// Recorded cumulative gamma row: the final series product has an x87 store.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_cumulative_stores_the_final_series_product() {
    exact(
        call(
            "GAMMA.DIST",
            vec![
                n(f64::from_bits(0x3ee4e69846c122d8)),
                n(f64::from_bits(0x4000000000000000)),
                n(f64::from_bits(0x3ff0000000000000)),
                b(true),
            ],
        ),
        f64::from_bits(0x3dcb4d6c2d100466),
    );
}

/// Original catalogue dc96l3_discrete!D178: POISSON.DIST(33,33.3,TRUE).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn poisson_cumulative_retains_the_temme_correction() {
    for function in ["POISSON.DIST", "POISSON"] {
        exact(
            call(function, vec![n(33.0), n(33.3), b(true)]),
            f64::from_bits(0x3fe0_cfa4_9a24_03b8),
        );
    }
}

/// Fresh Excel20527 integer-gamma questions distinguish stored Horner from
/// strict binary64, divided Horner and forward term summation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn integer_gamma_cumulative_uses_the_stored_factorial_polynomial() {
    for (count, mean_bits, q_bits) in [
        (7.0, 0x4031_f386_5d1f_64a2, 0x3f68_73f1_6c27_5115),
        (12.0, 0x403a_a514_dfac_1d68, 0x3f54_6b80_ba3c_b6bf),
        (12.0, 0x403b_ee7f_ee6b_86f4, 0x3f43_4258_9b45_3acf),
        (17.0, 0x4033_fafd_a9fa_64ea, 0x3fd3_1ae6_0f88_303d),
        (19.0, 0x4038_8815_3ea5_deb6, 0x3fc3_baf0_b382_440f),
    ] {
        let mean = f64::from_bits(mean_bits);
        let q = f64::from_bits(q_bits);
        for function in ["POISSON.DIST", "POISSON"] {
            exact(call(function, vec![n(count), n(mean), b(true)]), q);
        }
        exact(call("CHIDIST", vec![n(2.0 * mean), n(2.0 * (count + 1.0))]), q);
        for function in ["GAMMA.DIST", "GAMMADIST"] {
            exact(call(function, vec![n(mean), n(count + 1.0), n(1.0), b(true)]), 0.5 + (0.5 - q));
        }
    }
}

/// Excel publishes a tiny gamma CDF as zero, while a nearby normal result remains numeric.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_cumulative_flushes_measured_subnormal_results() {
    for function in ["GAMMA.DIST", "GAMMADIST"] {
        exact(
            call(
                function,
                vec![n(f64::from_bits(0x3fe7_17d6_0e9e_206b)), n(100.0), n(f64::from_bits(0x403b_ffff_ffff_ffff)), b(true)],
            ),
            0.0,
        );
        exact(
            call(
                function,
                vec![n(f64::from_bits(0x3fe7_17d6_0e9e_206b)), n(100.0), n(f64::from_bits(0x403b_ffff_ffff_ffff)), b(false)],
            ),
            0.0,
        );
        exact(
            call(
                function,
                vec![n(f64::from_bits(0x3f84_4772_37e4_22f4)), n(110.0), n(f64::from_bits(0x3fc2_0000_0000_0000)), b(true)],
            ),
            f64::from_bits(0x009c_cdfd_302e_1efb),
        );
    }
}

/// Excel 16.0.20527.20196 Touchstone boundary controls (`dc-ymjf.2.141`, frozen SHA-256
/// `05399aac` and `50fe12bf`):
/// - subnormal `y = x / beta` flushes to `0.0` (yielding CDF `0.0` and PDF `#NUM!`);
/// - subnormal `poisson_mass(alpha, y)` flushes to `0.0` before scaling by `alpha / x`
///   or multiplying the `gratio_series` sum (so `a = 10700` jumps from `0` straight to
///   `3.13 * DBL_MIN` for CDF and `1.47 * DBL_MIN` for PDF);
/// - final CDF (including Temme `a = 14500`, independent of `poisson_mass`) and final
///   PDF (with normal `poisson_mass` and large `beta`) flush subnormals to `0.0` across
///   all shapes on both `GAMMA.DIST` and `GAMMADIST`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ymjf_2_141_gamma_subnormal_publication_and_boundaries() {
    for function in ["GAMMA.DIST", "GAMMADIST"] {
        // 1. Subnormal y = x/beta flush at exact DBL_MIN (x = 2^-511, beta = 2^511 vs next_up).
        let x_half = n(f64::from_bits(0x2000_0000_0000_0000));
        let b_exact = n(f64::from_bits(0x5fe0_0000_0000_0000));
        let b_sub1 = n(f64::from_bits(0x5fe0_0000_0000_0001));
        for (a_val, cdf_exact, pdf_exact) in [
            (0.25, 0x2ff8_f6c7_a8f5_5265_u64, 0x4fc8_f6c7_a8f5_5265_u64),
            (0.5, 0x2002_0dd7_5042_9b6e_u64, 0x3fe2_0dd7_5042_9bb3_u64),
            (1.0, 0x0010_0000_0000_0000_u64, 0x2000_0000_0000_007c_u64),
            (2.0, 0x0000_0000_0000_0000_u64, 0x0000_0000_0000_0000_u64),
            (100.0, 0x0000_0000_0000_0000_u64, 0x0000_0000_0000_0000_u64),
        ] {
            exact(
                call(function, vec![x_half.clone(), n(a_val), b_exact.clone(), b(true)]),
                f64::from_bits(cdf_exact),
            );
            exact(
                call(function, vec![x_half.clone(), n(a_val), b_exact.clone(), b(false)]),
                f64::from_bits(pdf_exact),
            );
            exact(
                call(function, vec![x_half.clone(), n(a_val), b_sub1.clone(), b(true)]),
                0.0,
            );
            error(
                call(function, vec![x_half.clone(), n(a_val), b_sub1.clone(), b(false)]),
                Num,
            );
        }

        // 2. poisson_mass subnormal flush across wide shapes (a = 10, 100, 10700).
        for (x_lo, x_hi, a_val, cdf_hi, pdf_hi) in [
            (0x39af_8a36_c97a_67aa_u64, 0x39af_8bd4_3a66_57ac_u64, 10.0, 0x0010_0833_4024_17dd_u64, 0x0684_540c_8c20_fbba_u64),
            (0x3fa0_5096_eacc_caa9_u64, 0x3fa0_50ac_4ef0_6a84_u64, 100.0, 0x0010_097e_d790_4bc2_u64, 0x00c8_90f2_c6f0_17ed_u64),
            (0x40bc_6b78_0dfe_8658_u64, 0x40bc_6b79_2475_7f51_u64, 10700.0, 0x0029_07db_69d8_d2b3_u64, 0x0017_9406_89a7_c4be_u64),
        ] {
            exact(call(function, vec![n(f64::from_bits(x_lo)), n(a_val), n(1.0), b(true)]), 0.0);
            exact(call(function, vec![n(f64::from_bits(x_lo)), n(a_val), n(1.0), b(false)]), 0.0);
            // Normal side (1-2 ULP tolerance for series/Loader arithmetic, non-zero normal verified).
            let got_cdf = call(function, vec![n(f64::from_bits(x_hi)), n(a_val), n(1.0), b(true)]);
            let got_pdf = call(function, vec![n(f64::from_bits(x_hi)), n(a_val), n(1.0), b(false)]);
            if let Ok(v) = got_cdf {
                let bits = match v.core_ref() {
                    calc_func::value::CoreRef::Number(x) => x.to_bits(),
                    other => panic!("{function} a={a_val} CDF expected number, got {other:?}"),
                };
                assert!(bits.abs_diff(cdf_hi) <= 2, "{function} a={a_val} CDF {bits:#018x} vs {cdf_hi:#018x}");
            } else {
                panic!("{function} a={a_val} CDF failed: {got_cdf:?}");
            }
            if let Ok(v) = got_pdf {
                let bits = match v.core_ref() {
                    calc_func::value::CoreRef::Number(x) => x.to_bits(),
                    other => panic!("{function} a={a_val} PDF expected number, got {other:?}"),
                };
                assert!(bits.abs_diff(pdf_hi) <= 2, "{function} a={a_val} PDF {bits:#018x} vs {pdf_hi:#018x}");
            } else {
                panic!("{function} a={a_val} PDF failed: {got_pdf:?}");
            }
        }

        // 3. Temme CDF subnormal flush (a = 14500, independent of poisson_mass):
        //    both `h = 0.5 * erfc(s)` and `term` flush subnormals to 0.0 before `h - term`.
        //    At x=10438.5 both flush -> 0.0; at x=10438.75 and x=10444.0 `h` is normal while
        //    `term` is subnormal -> `h` alone; at x=10445.0 `term` becomes normal -> `h - term`.
        exact(call(function, vec![n(f64::from_bits(0x40c4_6340_0000_0000)), n(14500.0), n(1.0), b(true)]), 0.0);
        exact(call(function, vec![n(f64::from_bits(0x40c4_6340_0000_0000)), n(14500.0), n(1.0), b(false)]), 0.0);
        exact(call(function, vec![n(f64::from_bits(0x40c4_6360_0000_0000)), n(14500.0), n(1.0), b(false)]), 0.0);
        for (x_val, expected_bits) in [
            (10438.75, 0x0010_ef3e_e426_ab94_u64),
            (10444.0, 0x0040_5094_f37c_a826_u64),
            (10445.0, 0x004a_c37e_02be_35ba_u64),
        ] {
            let got_temme = call(function, vec![n(x_val), n(14500.0), n(1.0), b(true)]).unwrap();
            let bits = match got_temme.core_ref() {
                calc_func::value::CoreRef::Number(x) => x.to_bits(),
                other => panic!("{function} Temme x={x_val} expected number, got {other:?}"),
            };
            assert!(
                bits.abs_diff(expected_bits) <= 2,
                "{function} Temme x={x_val}: {bits:#018x} vs {expected_bits:#018x}"
            );
        }

        // 4. Final PDF subnormal flush when poisson_mass is normal and large beta scales PDF below DBL_MIN.
        exact(
            call(
                function,
                vec![
                    n(f64::from_bits(0x4086_f9b0_4bad_7908)),
                    n(100.0),
                    n(f64::from_bits(0x40d6_15f1_a6ca_ecdb)),
                    b(false),
                ],
            ),
            f64::from_bits(0x0010_1495_39e3_b210),
        );
        exact(
            call(
                function,
                vec![
                    n(f64::from_bits(0x4087_173e_b066_4de6)),
                    n(100.0),
                    n(f64::from_bits(0x40d6_325b_111e_46cf)),
                    b(false),
                ],
            ),
            0.0,
        );
    }
}

/// Recorded lower-series rows from both argument halves: all four now agree with Excel.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_cumulative_records_known_subtraction_gaps() {
    for (x, shape, expected, calculated) in [
        // oc820 (excluded half 1), oc837 (fitting half 0).
        (
            0x3e45_bfed_3f9f_5d2c,
            2.0,
            0x3c8d_90cd_01b5_dad1,
            0x3c8d90cd01b5dad1,
        ),
        (
            0x3e46_4f60_ae25_7bea,
            3.0,
            0x3acc_eb10_4395_7fa3,
            0x3acceb1043957fa3,
        ),
        // oc41045 / oc40295: unbounded correction would lose these matches.
        (
            0x3fb0_eec1_cb3a_8a9b,
            3.0,
            0x3f08_1056_fc2c_909a,
            0x3f081056fc2c909a,
        ),
        (
            0x3fb0_e0e8_3a02_c89a,
            3.0,
            0x3f07_d671_a72d_b3af,
            0x3f07d671a72db3af,
        ),
    ] {
        for function in ["GAMMA.DIST", "GAMMADIST"] {
            recorded_calculation(
                call(
                    function,
                    vec![n(f64::from_bits(x)), n(shape), n(1.0), b(true)],
                ),
                f64::from_bits(expected),
                f64::from_bits(calculated),
            );
        }
    }
}

/// Recorded oc3066 distinguishes the logarithm composed into the lognormal CDF.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lognormal_uses_its_internal_logarithm() {
    let x = n(f64::from_bits(0x3fe2_57a6_22fc_740d));
    let expected = f64::from_bits(0x3fd2_7dc8_2b76_c882);
    exact(
        call("LOGNORM.DIST", vec![x.clone(), n(0.0), n(1.0), b(true)]),
        expected,
    );
    exact(call("LOGNORMDIST", vec![x, n(0.0), n(1.0)]), expected);
}

/// Build-20131 rows oc66883 and oc69092 distinguish the interior mass's logarithm.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_mass_uses_the_internal_normalization_logarithm() {
    for (k, p, expected) in [
        (2.0, 0x3ebd_5eba_c7b2_a5ce, 0x3e1d_88cb_f5d2_8843),
        (32.0, 0x3fef_ffe3_e30c_d521, 0x3e7b_0ce6_d3d6_58f5),
    ] {
        for function in ["BINOM.DIST", "BINOMDIST"] {
            exact(
                call(
                    function,
                    vec![n(k), n(34.0), n(f64::from_bits(p)), b(false)],
                ),
                f64::from_bits(expected),
            );
        }
    }
    // oc16921 distinguishes the asymptotic leading Stirling coefficient.
    for function in ["BINOM.DIST", "BINOMDIST"] {
        exact(
            call(
                function,
                vec![
                    n(3.0),
                    n(16.0),
                    n(f64::from_bits(0x3f81_4b09_a96b_5f50)),
                    b(false),
                ],
            ),
            f64::from_bits(0x3f33_c9f8_44fe_e7e4),
        );
    }
    // oc48161 distinguishes the initial deviance-series product store.
    for function in ["BINOM.DIST", "BINOMDIST"] {
        exact(
            call(
                function,
                vec![
                    n(3.0),
                    n(48.0),
                    n(f64::from_bits(0x3fb2_6666_6666_6763)),
                    b(false),
                ],
            ),
            f64::from_bits(0x3fcc_a757_9b2b_c297),
        );
    }
}

/// Original Excel build20527 R27 scalar readings distinguish strict from stored PC64 n*LN(p).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_all_success_stores_the_x87_log_product() {
    for (trials, probability, expected) in [
        (1_048_573.0, 0x3fef_ffdf_ffff_ff90, 0x3e7e_34c4_aa8e_1c9c),
        (1_048_579.0, 0x3fef_ffdf_ffff_ff90, 0x3e7e_340f_6fb7_3015),
        (16_777_215.0, 0x3fef_fffd_ffff_fc10, 0x3e7e_354a_cc09_8faf),
        (16_777_217.0, 0x3fef_fffd_ffff_fc10, 0x3e7e_3547_0560_4d12),
        (16_777_213.0, 0x3fef_fffe_0000_0030, 0x3e7e_3552_7792_df08),
        (16_777_219.0, 0x3fef_fffe_0000_0030, 0x3e7e_3547_2395_b87f),
        (268_435_453.0, 0x3fef_ffff_dfff_fc00, 0x3e7e_351e_b969_add5),
        (268_435_459.0, 0x3fef_ffff_dfff_fc00, 0x3e7e_351e_042a_e0b8),
        (268_435_455.0, 0x3fef_ffff_dfff_fc20, 0x3e7e_3520_6051_61a3),
        (268_435_457.0, 0x3fef_ffff_dfff_fc20, 0x3e7e_3520_23e7_19ce),
    ] {
        for function in ["BINOM.DIST", "BINOMDIST"] {
            exact(
                call(
                    function,
                    vec![
                        n(trials),
                        n(trials),
                        n(f64::from_bits(probability)),
                        b(false),
                    ],
                ),
                f64::from_bits(expected),
            );
        }
    }
}

/// Original R28 Excel b20527 count edges, including both probability endpoints.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_rejects_the_signed_count_sentinel_before_probability_shortcuts() {
    let first_rejected = f64::from_bits(0x41df_ffff_ffc0_0000);
    let last_accepted = f64::from_bits(0x41df_ffff_ffbf_ffff);
    for function in ["BINOM.DIST", "BINOMDIST"] {
        for probability in [0.0, 1.0, 1.0 - 2.0_f64.powi(-24)] {
            for cumulative in [false, true] {
                for trials in [first_rejected, first_rejected + 0.5, 1_099_511_627_776.0] {
                    error(
                        call(
                            function,
                            vec![n(trials), n(trials), n(probability), b(cumulative)],
                        ),
                        Num,
                    );
                    error(
                        call(
                            function,
                            vec![n(0.0), n(trials), n(probability), b(cumulative)],
                        ),
                        Num,
                    );
                }
            }
        }
        // The immediately preceding binary64 count truncates to 2^31-2.
        exact(
            call(
                function,
                vec![n(last_accepted), n(last_accepted), n(1.0), b(false)],
            ),
            1.0,
        );
        exact(
            call(
                function,
                vec![n(last_accepted), n(last_accepted), n(0.0), b(false)],
            ),
            0.0,
        );
        exact(
            call(
                function,
                vec![
                    n(last_accepted),
                    n(last_accepted),
                    n(1.0 - 2.0_f64.powi(-24)),
                    b(false),
                ],
            ),
            f64::from_bits(0x3464_2eb5_104a_866b),
        );
    }
}

/// Recorded tiny ERF answers: the stored-product route below 2^-27 (dc-j9k.6) reproduces them.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tiny_erf_matches_recorded_answers() {
    for (input, expected) in [
        (0x3d70_5e80_0000_0000, 0x3d72_7879_0ff4_a4d4),
        (0x3d73_5c29_021a_4811, 0x3d75_d86d_8b33_b7f4),
    ] {
        exact(
            call("ERF.PRECISE", vec![n(f64::from_bits(input))]),
            f64::from_bits(expected),
        );
        exact(
            call("ERF", vec![n(f64::from_bits(input))]),
            f64::from_bits(expected),
        );
    }
    // gauss-discovery-00059: the tiny wrapper uses the same ERF calculation.
    exact(
        call("GAUSS", vec![n(f64::from_bits(0x005f_e189_b32b_8147))]),
        f64::from_bits(0x0049_6ff7_0f27_3fff),
    );
}

/// Recorded b17-s20-03582 and b16-g25-01840: the linear route below 2^-16 (dc-j9k.6).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn small_erf_matches_recorded_answers() {
    for (input, expected) in [
        (0x3eb4_5231_7b1d_dc40, 0x3eb6_ee0b_e91e_09f3),
        (0x3e61_cc00_0000_0000, 0x3e64_14e5_3e86_1661),
    ] {
        for function in ["ERF.PRECISE", "ERF"] {
            exact(
                call(function, vec![n(f64::from_bits(input))]),
                f64::from_bits(expected),
            );
        }
    }
}

/// Recorded oc1302 and smallz-0018: the (4, 5) stored rational below 0.5 (dc-j9k.6).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn small_erf_matches_recorded_curvature_rows() {
    for (input, expected) in [
        (0x3f1c_0000_0000_0000, 0x3f1f_9838_ca70_8460),
        (0x3f83_0000_0000_0000, 0x3f85_7047_602b_fba1),
    ] {
        for function in ["ERF.PRECISE", "ERF"] {
            exact(
                call(function, vec![n(f64::from_bits(input))]),
                f64::from_bits(expected),
            );
        }
    }
}

/// R30 Excel 16.0.20527 positive-ERF and negative-ERFC readings at two independently selected
/// complement ties, plus a negative-ERF control from the separately measured odd wrapper.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn erf_complements_keep_the_recorded_pc64_store() {
    for function in ["ERF", "ERF.PRECISE"] {
        exact(
            call(function, vec![n(f64::from_bits(0x4017_afb4_8dc9_65a6))]),
            1.0,
        );
        exact(
            call(function, vec![n(-f64::from_bits(0x4017_afb4_8dc9_65a6))]),
            -1.0,
        );
    }
    for function in ["ERFC", "ERFC.PRECISE"] {
        exact(
            call(function, vec![n(-f64::from_bits(0x4017_744f_8f74_e8ca))]),
            2.0,
        );
    }
}

/// Excel 16.0.20625, dc-j9k.406: ERFC reflects the stored positive result below one half.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn erfc_reflects_the_stored_small_positive_result() {
    for function in ["ERFC", "ERFC.PRECISE"] {
        for (input, expected) in [
            (0xbed4_9262_eb48_0b2e, 0x3ff0_0005_cd9e_c3d4),
            (0xbecd_3628_baeb_7013, 0x3ff0_0004_1ec6_5db6),
            (0xbfdf_ffff_ffff_fffe, 0x3ff8_53f7_ae0c_76e9),
            (0xbfe0_0000_0000_0000, 0x3ff8_53f7_ae0c_76e9),
            (0xbfe0_0000_0000_0001, 0x3ff8_53f7_ae0c_76ea),
        ] {
            exact(call(function, vec![n(f64::from_bits(input))]), f64::from_bits(expected));
        }
    }
}

/// Recorded beta and FDIST rows, including the unit-tail logarithm and bounded
/// coordinate separators measured on Excel build 20527 (dc-iuwct.41).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_and_f_tails_keep_the_recorded_arithmetic_stores() {
    for (x, alpha, beta, expected) in [
        (
            0x3fd2_d8a7_e6f4_345c,
            0x4000_0000_0000_0000,
            0x4014_0000_0000_0000,
            0x3fe2_2b76_1604_a6c4,
        ),
        (
            0x3fef_8f5e_328d_786c,
            0x4049_84b8_81a3_be4a,
            0x3fa9_9999_9999_999a,
            0x3f93_d7f8_5447_ca8d,
        ),
        (
            0x3fef_fcda_842a_00c6,
            0x40a1_8507_7a06_c65a,
            0x3ff0_0000_0000_0000,
            0x3fdb_0ad4_466c_c3da,
        ),
        (
            0x3fef_c6cd_008b_b0e5,
            0x4076_066c_9b2b_bd55,
            0x3ff0_0000_0000_0000,
            0x3fb5_abb8_53c1_0798,
        ),
        (
            0x3f6a_858e_3f4e_2c66,
            0x3ffc_8e96_9dd8_88a2,
            0x4040_e2a6_b682_f11f,
            0x3f86_b6a2_b2e8_18ea,
        ),
        (
            0x3fe5_b27c_fc02_551e,
            0x4028_b2df_6ed7_2426,
            0x4008_0000_0000_0000,
            0x3fbc_881e_1534_6a2c,
        ),
        (
            0x3fef_fdf9_2d18_019e,
            0x40b3_06a4_52f7_417e,
            0x3fe0_0000_0000_0000,
            0x3fbe_dc99_0e8f_7fb2,
        ),
        (
            0x3fe0_c5d6_fa63_045e,
            0x4006_41c9_69df_5792,
            0x4004_34bb_9a65_0d18,
            0x3fdf_a29b_15f7_8034,
        ),
        (
            0x3fd0_92d9_4596_770e,
            0x4004_557d_657a_524c,
            0x4005_9fed_68f7_a6e6,
            0x3fc2_e699_592f_8f79,
        ),
    ] {
        exact(
            call(
                "BETA.DIST",
                vec![
                    n(f64::from_bits(x)),
                    n(f64::from_bits(alpha)),
                    n(f64::from_bits(beta)),
                    b(true),
                ],
            ),
            f64::from_bits(expected),
        );
    }
    exact(
        call(
            "BETA.DIST",
            vec![
                n(f64::from_bits(0xc028_f880_83dc_b299)),
                n(f64::from_bits(0x3fec_3a86_7f8c_872d)),
                n(f64::from_bits(0x3fff_670f_114f_88bd)),
                b(true),
                n(f64::from_bits(0xc041_2c6b_19df_5413)),
                n(f64::from_bits(0xc007_114f_effa_9c58)),
            ],
        ),
        f64::from_bits(0x3fed_567f_b8c2_2e69),
    );
    for x in [0x3ff3_72a3_6987_efc6, 0x3ff3_72a3_6987_efc7] {
        exact(
            call("FDIST", vec![n(f64::from_bits(x)), n(5.0), n(6.0)]),
            f64::from_bits(0x3fd9_d035_ed43_a9d5),
        );
    }
}

/// Recorded oc162/oc2552 distinguish the carries; fcdf-discovery-162 rejects an ALNREL carry.
/// oc162, BETA.DIST(0.75, 50, 0.2, TRUE) = 0x3e50c82c2ab0a678 in Excel, left this test when bgrat
/// moved to `eps` (dc-ymjf.6): it now returns 2 units above, one of 8 BETA.DIST rows lost against
/// 29 gained; recorded for the next round of dc-ymjf.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_normalizer_and_fraction_carry_selected_products_into_the_sum() {
    exact(
        call(
            "BETA.DIST",
            vec![
                n(f64::from_bits(0x3ffb_33f9_cca7_6a46)),
                n(f64::from_bits(0x400d_2340_d24a_6dd6)),
                n(f64::from_bits(0x4010_8821_4494_de74)),
                b(true),
                n(f64::from_bits(0xbfec_78fe_89bf_57d0)),
                n(f64::from_bits(0x4010_2ad2_a17e_4f43)),
            ],
        ),
        f64::from_bits(0x3fe4_0a1a_47f6_ea10),
    );
    exact(
        call(
            "F.DIST",
            vec![
                n(f64::from_bits(0x3ff5_3020_c3d3_d95f)),
                n(4.0),
                n(11.0),
                b(true),
            ],
        ),
        f64::from_bits(0x3fe5_bb90_637b_4cd0),
    );
    // oc2325 distinguishes the earlier Horner product in GAMln1's small-a arm.
    exact(
        call(
            "BETA.DIST",
            vec![
                n(f64::from_bits(0xbfe4_e784_cb53_6e3c)),
                n(f64::from_bits(0x3ff4_5e5f_705d_d315)),
                n(f64::from_bits(0x3ff3_9d61_280e_fe34)),
                b(true),
                n(f64::from_bits(0xbfff_d2b1_1995_df92)),
                n(f64::from_bits(0x4006_c206_44e9_7df9)),
            ],
        ),
        f64::from_bits(0x3fce_646a_71b7_08b3),
    );
    // oc114: the ALNREL boundary includes magnitude 0.375.
    exact(
        call("BETA.DIST", vec![n(0.375), n(3.0), n(7.0), b(true)]),
        f64::from_bits(0x3fe6_fc1b_b000_0000),
    );
    // oc58 and fcdf-retired_wrapper-022 distinguish beta parameter 2.
    exact(
        call("FDIST", vec![n(2.7), n(8.0), n(4.0)]),
        f64::from_bits(0x3fc6_94c2_ffff_fffe),
    );
    exact(
        call("F.DIST", vec![n(4.0), n(4.0), n(8.0), b(true)]),
        f64::from_bits(0x3fee_8d2b_3183_aff0),
    );
}

/// Original catalogue answers, including every recorded selection of both fits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_stored_reflector_matches_original_excel_selections() {
    {
        // corpus:calc-func_catalogue_oracle.xlsx:dcj9k_linest_stats:1091:4 and the other original selections of this fit.
        let result = call(
            "LINEST",
            vec![
                arr(vec![
                    vec![-17.979],
                    vec![-0.126],
                    vec![8.0],
                    vec![-5.0],
                    vec![1.7],
                    vec![37.0],
                    vec![12.4],
                    vec![14.46],
                    vec![-8.0],
                    vec![24.2],
                ]),
                arr(vec![
                    vec![20.8, 50.0],
                    vec![34.0, 23.41],
                    vec![38.875, -17.7],
                    vec![4.863, 36.9],
                    vec![42.1, 6.0],
                    vec![-14.55, 44.41],
                    vec![-4.57, -12.96],
                    vec![-9.909, 2.589],
                    vec![47.549, 42.0],
                    vec![54.9, -17.63],
                ]),
                b(true),
                b(true),
            ],
        )
        .expect("LINEST array");
        let values = result.as_array().expect("LINEST array");
        for (row, column, expected) in [
            (1, 1, "0xbfd27fdb7ef796a7"),
            (1, 2, "0xbfd1a33c9c5095e3"),
            (1, 3, "0x40311a7710d73964"),
            (2, 1, "0x3fc863a97e13b089"),
            (2, 2, "0x3fc9963b81442b03"),
            (2, 3, "0x401dc5ac009d3792"),
            (3, 1, "0x3fd5207539f192f3"),
            (3, 2, "0x402e02041aa086c9"),
            (3, 3, "error:NA"),
            (4, 1, "0x3ffb98672c7a3bc3"),
            (4, 2, "0x401c000000000000"),
            (4, 3, "error:NA"),
            (5, 1, "0x4088443548feaaee"),
            (5, 2, "0x40989f4ed822bc97"),
            (5, 3, "error:NA"),
        ] {
            let actual = values.get(row - 1, column - 1).expect("recorded selection");
            assert_eq!(
                calc_verdict::encode_result(actual).as_deref(),
                Some(expected),
                "row={row} column={column}"
            );
        }
    }
    {
        // corpus:calc-func_catalogue_oracle.xlsx:dcj9k_linest_stats:1176:4 and the other original selections of this fit.
        let result = call(
            "LINEST",
            vec![
                arr(vec![vec![31.78], vec![5.61], vec![-9.09]]),
                arr(vec![
                    vec![53.56, 30.22, 32.0],
                    vec![-9.0, -17.977, 47.17],
                    vec![9.4, -11.83, 39.39],
                ]),
                b(false),
                b(true),
            ],
        )
        .expect("LINEST array");
        let values = result.as_array().expect("LINEST array");
        for (row, column, expected) in [
            (1, 1, "0x3fe9f2f302983561"),
            (1, 2, "0x4003a2d805c5bf11"),
            (1, 3, "0xbff46aa36a83eafe"),
            (1, 4, "0x0000000000000000"),
            (2, 1, "0x0000000000000000"),
            (2, 2, "0x0000000000000000"),
            (2, 3, "0x0000000000000000"),
            (2, 4, "error:NA"),
            (3, 1, "0x3ff0000000000000"),
            (3, 2, "0x0000000000000000"),
            (3, 3, "error:NA"),
            (3, 4, "error:NA"),
            (4, 1, "error:Num"),
            (4, 2, "0x0000000000000000"),
            (4, 3, "error:NA"),
            (4, 4, "error:NA"),
            (5, 1, "0x409190463f141206"),
            (5, 2, "0x0000000000000000"),
            (5, 3, "error:NA"),
            (5, 4, "error:NA"),
        ] {
            let actual = values.get(row - 1, column - 1).expect("recorded selection");
            assert_eq!(
                calc_verdict::encode_result(actual).as_deref(),
                Some(expected),
                "row={row} column={column}"
            );
        }
    }
}

/// Original R25 full-rank coefficient readings separate the squared-norm product
/// from the reflector. Every selected input cell has its exact operand echo.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linest_stores_squared_norm_products() {
    let edge = f64::from_bits(0x401f9ff8b1ae9622);
    for (response, predictors, column, expected) in [
        // r25-qr-store-00009
        (
            vec![
                f64::from_bits(0x3ff0000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
            ],
            vec![
                vec![edge],
                vec![f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x3fe0000000000000)],
            ],
            1,
            0x3fc02012dd5f4df4_u64,
        ),
        // r25-qr-store-00026
        (
            vec![
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x3ff0000000000000),
            ],
            vec![
                vec![edge],
                vec![f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x3fe0000000000000)],
            ],
            1,
            0x3f805109b424e6d5_u64,
        ),
        // r25-qr-store-00032
        (
            vec![
                f64::from_bits(0x3ff0000000000000),
                f64::from_bits(0x4000000000000000),
                f64::from_bits(0x4010000000000000),
                f64::from_bits(0x401c000000000000),
            ],
            vec![
                vec![edge],
                vec![f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x3fe0000000000000)],
            ],
            1,
            0x3fc743871c2f72ef_u64,
        ),
        // r25-qr-store-00063
        (
            vec![
                f64::from_bits(0x3ff0000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
            ],
            vec![
                vec![edge, f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000), edge],
                vec![
                    f64::from_bits(0x0000000000000000),
                    f64::from_bits(0x3fe0000000000000),
                ],
                vec![
                    f64::from_bits(0x3fe0000000000000),
                    f64::from_bits(0x0000000000000000),
                ],
            ],
            2,
            0x3fc02012dd5f4df4_u64,
        ),
        // r25-qr-store-00067
        (
            vec![
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x3ff0000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
            ],
            vec![
                vec![edge, f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000), edge],
                vec![
                    f64::from_bits(0x0000000000000000),
                    f64::from_bits(0x3fe0000000000000),
                ],
                vec![
                    f64::from_bits(0x3fe0000000000000),
                    f64::from_bits(0x0000000000000000),
                ],
            ],
            1,
            0x3fc02012dd5f4df4_u64,
        ),
        // r25-qr-store-00070
        (
            vec![
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x3ff0000000000000),
                f64::from_bits(0x0000000000000000),
            ],
            vec![
                vec![edge, f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000), edge],
                vec![
                    f64::from_bits(0x0000000000000000),
                    f64::from_bits(0x3fe0000000000000),
                ],
                vec![
                    f64::from_bits(0x3fe0000000000000),
                    f64::from_bits(0x0000000000000000),
                ],
            ],
            1,
            0x3f805109b424e6d5_u64,
        ),
        // r25-qr-store-00075
        (
            vec![
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x0000000000000000),
                f64::from_bits(0x3ff0000000000000),
            ],
            vec![
                vec![edge, f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000), edge],
                vec![
                    f64::from_bits(0x0000000000000000),
                    f64::from_bits(0x3fe0000000000000),
                ],
                vec![
                    f64::from_bits(0x3fe0000000000000),
                    f64::from_bits(0x0000000000000000),
                ],
            ],
            2,
            0x3f805109b424e6d5_u64,
        ),
        // r25-qr-store-00082
        (
            vec![
                f64::from_bits(0x3ff0000000000000),
                f64::from_bits(0x4000000000000000),
                f64::from_bits(0x4010000000000000),
                f64::from_bits(0x401c000000000000),
            ],
            vec![
                vec![edge, f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000), edge],
                vec![
                    f64::from_bits(0x0000000000000000),
                    f64::from_bits(0x3fe0000000000000),
                ],
                vec![
                    f64::from_bits(0x3fe0000000000000),
                    f64::from_bits(0x0000000000000000),
                ],
            ],
            1,
            0x3fd22a3413e3eace_u64,
        ),
        // r25-qr-store-00083
        (
            vec![
                f64::from_bits(0x3ff0000000000000),
                f64::from_bits(0x4000000000000000),
                f64::from_bits(0x4010000000000000),
                f64::from_bits(0x401c000000000000),
            ],
            vec![
                vec![edge, f64::from_bits(0x0000000000000000)],
                vec![f64::from_bits(0x0000000000000000), edge],
                vec![
                    f64::from_bits(0x0000000000000000),
                    f64::from_bits(0x3fe0000000000000),
                ],
                vec![
                    f64::from_bits(0x3fe0000000000000),
                    f64::from_bits(0x0000000000000000),
                ],
            ],
            2,
            0x3fc743871c2f72ef_u64,
        ),
    ] {
        let result = call(
            "LINEST",
            vec![
                arr(response.into_iter().map(|x| vec![x]).collect()),
                arr(predictors),
                b(false),
                b(true),
            ],
        )
        .expect("LINEST result");
        let values = result.as_array().expect("LINEST array");
        let selected = values.get(0, column - 1).expect("recorded coefficient");
        assert_eq!(
            calc_verdict::encode_result(selected).as_deref(),
            Some(format!("0x{expected:016x}").as_str())
        );
    }
}

/// Excel20527 R37: zero-mean predictors isolate the intercept error association.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn intercept_error_multiplies_residual_by_variance_before_dividing() {
    for (name, first_y, expected) in [
        ("LINEST", 1.0, 0x3fc4e6fdf33cf032_u64),
        ("LOGEST", 2.0, 0x3fbcfa0cce808936_u64),
    ] {
        let tail_y = if name == "LINEST" { 0.0 } else { 1.0 };
        let y = arr(vec![
            vec![first_y],
            vec![tail_y],
            vec![tail_y],
            vec![tail_y],
            vec![tail_y],
        ]);
        let scale = 2.0_f64.powi(-20);
        let x = arr([-4.0, -2.0, 0.0, 2.0, 4.0]
            .into_iter()
            .map(|v| vec![v * scale])
            .collect());
        let value = call(name, vec![y, x, b(true), b(true)]).expect("regression statistics");
        let values = value.as_array().expect("five-row regression result");
        assert_eq!(
            values.row_slice(1).unwrap()[1]
                .as_number()
                .unwrap()
                .to_bits(),
            expected
        );
    }
}

/// Original Excel20527 R39 selections, including a corrected trend state.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_nonseasonal_innovations_and_corrected_trends() {
    let times = arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]]);
    {
        let y = arr(vec![vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.625]]);
        exact(
            call(
                "FORECAST.ETS",
                vec![n(8.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x3fe43a6c19723d44),
        );
        exact(
            call(
                "FORECAST.ETS",
                vec![n(9.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x3fe7c7f0d0638720),
        );
        exact(
            call(
                "FORECAST.ETS",
                vec![n(10.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x3feb55758754d0f9),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(1.0), n(0.0)],
            ),
            f64::from_bits(0x3fd0000000000000),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(2.0), n(0.0)],
            ),
            f64::from_bits(0x3f50624dd2f1a9fc),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(3.0), n(0.0)],
            ),
            f64::from_bits(0x3cb0000000000000),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(4.0), n(0.0)],
            ),
            f64::from_bits(0x3ff2dd19066405d9),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(5.0), n(0.0)],
            ),
            f64::from_bits(0x3ff5e480654ae576),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(6.0), n(0.0)],
            ),
            f64::from_bits(0x3fcda4950a0ae49e),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(7.0), n(0.0)],
            ),
            f64::from_bits(0x3fd34f56945aa88d),
        );
        exact(
            call(
                "FORECAST.ETS.CONFINT",
                vec![n(9.0), y, times.clone(), n(0.95), n(0.0)],
            ),
            f64::from_bits(0x3fe2ec61e6342aab),
        );
    }
    {
        let y = arr(vec![vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.5]]);
        exact(
            call(
                "FORECAST.ETS",
                vec![n(8.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x3ff75e17379c910c),
        );
        exact(
            call(
                "FORECAST.ETS",
                vec![n(9.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x3ffa52aed0455fdb),
        );
        exact(
            call(
                "FORECAST.ETS",
                vec![n(10.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x3ffd474668ee2eaa),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(1.0), n(0.0)],
            ),
            f64::from_bits(0x3feccccccccccccd),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(2.0), n(0.0)],
            ),
            f64::from_bits(0x3f50624dd2f1a9fc),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(3.0), n(0.0)],
            ),
            f64::from_bits(0x3cb0000000000000),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(4.0), n(0.0)],
            ),
            f64::from_bits(0x3ff474806b767d8f),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(5.0), n(0.0)],
            ),
            f64::from_bits(0x3ff7407b4f71fbbe),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(6.0), n(0.0)],
            ),
            f64::from_bits(0x3fd1886e12f7d956),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(7.0), n(0.0)],
            ),
            f64::from_bits(0x3fd684abe5b0b1ae),
        );
        exact(
            call(
                "FORECAST.ETS.CONFINT",
                vec![n(9.0), y, times.clone(), n(0.95), n(0.0)],
            ),
            f64::from_bits(0x3fe61146344afb6b),
        );
    }
    {
        let y = arr(vec![vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0]]);
        exact(
            call(
                "FORECAST.ETS",
                vec![n(8.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x3fffffffffffffff),
        );
        exact(
            call(
                "FORECAST.ETS",
                vec![n(9.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x4001cf3cf3cf3cf4),
        );
        exact(
            call(
                "FORECAST.ETS",
                vec![n(10.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(0x40039e79e79e79e8),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(1.0), n(0.0)],
            ),
            f64::from_bits(0x3fefef9db22d0e56),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(2.0), n(0.0)],
            ),
            f64::from_bits(0x3f50624dd2f1a9fc),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(3.0), n(0.0)],
            ),
            f64::from_bits(0x3cb0000000000000),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(4.0), n(0.0)],
            ),
            f64::from_bits(0x3fe2f6e3346912e2),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(5.0), n(0.0)],
            ),
            f64::from_bits(0x3ff81b1021607a26),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(6.0), n(0.0)],
            ),
            f64::from_bits(0x3fc5ac7160781594),
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(7.0), n(0.0)],
            ),
            f64::from_bits(0x3fd75260983e90d1),
        );
        exact(
            call(
                "FORECAST.ETS.CONFINT",
                vec![n(9.0), y, times.clone(), n(0.95), n(0.0)],
            ),
            f64::from_bits(0x3fe6dadcbd4fb13f),
        );
    }
}

/// The odd-length correction window includes seven transitions at length 15.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_odd_length_correction_uses_the_final_half_rounded_up() {
    let y = arr(vec![vec![
        f64::from_bits(0x533921fb54442d0b),
        f64::from_bits(0x533921fb54442d15),
        f64::from_bits(0x533921fb54442d25),
        f64::from_bits(0x533921fb54442d23),
        f64::from_bits(0x533921fb54442d25),
        f64::from_bits(0x533921fb54442d23),
        f64::from_bits(0x533921fb54442d17),
        f64::from_bits(0x533921fb54442d18),
        f64::from_bits(0x533921fb54442d12),
        f64::from_bits(0x533921fb54442d18),
        f64::from_bits(0x533921fb54442d0f),
        f64::from_bits(0x533921fb54442d0a),
        f64::from_bits(0x533921fb54442d16),
        f64::from_bits(0x533921fb54442d10),
        f64::from_bits(0x533921fb54442d26),
    ]]);
    let times = arr(vec![(1..=15).map(|i| i as f64).collect()]);
    exact(
        call("FORECAST.ETS", vec![n(20.0), y, times, n(0.0)]),
        f64::from_bits(0x533921fb54442d24),
    );
}

/// A valid confidence can round the internal probability to one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_confidence_rounded_probability_keeps_the_measured_fallback() {
    let y = arr(vec![vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0]]);
    let times = arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]]);
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![
                n(9.0),
                y,
                times,
                n(f64::from_bits(0x3fef_ffff_ffff_ffff)),
                n(0.0),
            ],
        ),
        f64::from_bits(0x3fd75260983e90d1),
    );
}

/// Excel returns zero strictly within the measured final historical interval.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_confidence_last_historical_interval() {
    let values = arr(vec![vec![1.2, 2.7, 3.1, 4.4, 5.3]]);
    let times = arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]);
    for target in [4.1, 4.5, 4.75] {
        exact(
            call("FORECAST.ETS.CONFINT", vec![n(target), values.clone(), times.clone()]),
            0.0,
        );
    }
    for target in [4.0, 5.0] {
        error(
            call("FORECAST.ETS.CONFINT", vec![n(target), values.clone(), times.clone()]),
            Num,
        );
    }
}

/// Odd-history raw moments retain a different divisor from their selected tail.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_raw_moments_preserve_symmetric_history_forecasts_and_statistics() {
    let y = arr(vec![vec![
        -2.0, 8.0, -13.0, 10.0, -14.0, 12.0, -17.0, -11.0, -29.0, 27.0, 30.0, 27.0, -29.0, -11.0,
        -17.0, 12.0, -14.0, 10.0, -13.0, 8.0, -2.0,
    ]]);
    let times = arr(vec![(1..=21).map(|i| i as f64).collect()]);
    for (horizon, expected) in [
        (0.0, 0xbffd7243d1b598bb),
        (1.0, 0xbffd3deb3a1235de),
        (2.0, 0xbffd0992a26ed4a5),
        (5.0, 0xbffc6c88db84adb1),
    ] {
        exact(
            call(
                "FORECAST.ETS",
                vec![n(21.0 + horizon), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(expected),
        );
    }
    exact(
        call(
            "FORECAST.ETS.STAT",
            vec![y.clone(), times.clone(), n(1.0), n(0.0)],
        ),
        0.002,
    );
    exact(
        call("FORECAST.ETS.STAT", vec![y, times, n(6.0), n(0.0)]),
        f64::from_bits(0x4024d679eaf575de),
    );
    let short = arr(vec![vec![1.0, 2.0, 1.0]]);
    exact(
        call(
            "FORECAST.ETS.STAT",
            vec![short, arr(vec![vec![1.0, 2.0, 3.0]]), n(3.0), n(0.0)],
        ),
        f64::EPSILON,
    );
    let rounded = arr(vec![vec![f64::from_bits(0x3ff4cccccccccccc); 16]]);
    let times = arr(vec![(1..=16).map(|i| i as f64).collect()]);
    exact(
        call(
            "FORECAST.ETS.STAT",
            vec![rounded.clone(), times.clone(), n(3.0), n(0.0)],
        ),
        f64::EPSILON,
    );
    assert!(matches!(
        call("FORECAST.ETS", vec![n(17.0), rounded, times, n(0.0)]),
        Ok(_)
    ));
    for values in [
        vec![1e308, -1e308, 1e308],
        vec![2.0_f64.powi(-401), 2.0_f64.powi(-400), 0.0],
    ] {
        assert!(matches!(
            call(
                "FORECAST.ETS.STAT",
                vec![
                    arr(vec![values]),
                    arr(vec![vec![1.0, 2.0, 3.0]]),
                    n(3.0),
                    n(0.0)
                ]
            ),
            Ok(_)
        ));
    }
}

/// Excel20527 R46: lag two becomes available after four prepared observations.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_short_seasonality_reports_zero_before_the_first_candidate_lag() {
    for exponent in [-400, 0, 400] {
        let scale = 2.0_f64.powi(exponent);
        for values in [
            vec![scale, -scale],
            vec![scale, -scale, scale],
            vec![scale, -scale, scale, -scale],
            vec![0.0, scale, 0.0, 0.0],
        ] {
            let times = arr(vec![(1..=values.len()).map(|j| j as f64).collect()]);
            exact(
                call("FORECAST.ETS.SEASONALITY", vec![arr(vec![values]), times]),
                0.0,
            );
        }
    }
    // R48's exact alternating region starts at five observations.
    exact(
        call(
            "FORECAST.ETS.SEASONALITY",
            vec![
                arr(vec![vec![1.0, -1.0, 1.0, -1.0, 1.0]]),
                arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]),
            ],
        ),
        2.0,
    );
}

/// Excel20527 R48: exact alternating states continue through partial cycles.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_alternating_affine_fits_start_at_five_and_keep_partial_cycles() {
    for length in 5..=32 {
        let times = arr(vec![(1..=length).map(|j| j as f64).collect()]);
        for exponent in [-400, 0, 400] {
            let scale = 2.0_f64.powi(exponent);
            let y = arr(vec![
                (0..length)
                    .map(|j| if j % 2 == 0 { 0.0 } else { scale })
                    .collect(),
            ]);
            exact(
                call("FORECAST.ETS.SEASONALITY", vec![y.clone(), times.clone()]),
                2.0,
            );
            for season in [1.0, 2.0] {
                for horizon in [0, 1, 2, 5] {
                    let result = call(
                        "FORECAST.ETS",
                        vec![
                            n((length + horizon) as f64),
                            y.clone(),
                            times.clone(),
                            n(season),
                        ],
                    );
                    if length % 2 != 0 || (season == 1.0 && length < 8) {
                        assert!(matches!(
                            result,
                            Ok(_)
                        ));
                    } else {
                        let expected = if (length - 1 + horizon) % 2 == 0 {
                            0.0
                        } else {
                            scale
                        };
                        exact(result, expected);
                    }
                }
                for (stat, expected) in [
                    (1.0, 0.751),
                    (2.0, 0.001),
                    (3.0, 0.001),
                    (4.0, 0.0),
                    (5.0, 0.0),
                    (6.0, 0.0),
                    (7.0, 0.0),
                ] {
                    exact(
                        call(
                            "FORECAST.ETS.STAT",
                            vec![y.clone(), times.clone(), n(stat), n(season)],
                        ),
                        expected,
                    );
                }
                exact(
                    call(
                        "FORECAST.ETS.CONFINT",
                        vec![
                            n((length + 5) as f64),
                            y.clone(),
                            times.clone(),
                            n(0.95),
                            n(season),
                        ],
                    ),
                    0.0,
                );
            }
        }
    }
    // A nonzero innovation still needs the unidentified search and initializer.
    assert!(matches!(
        call(
            "FORECAST.ETS",
            vec![
                n(6.0),
                arr(vec![vec![0.0, 1.0, 0.0, 1.0, 0.125]]),
                arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]),
                n(2.0)
            ]
        ),
        Ok(_)
    ));
    // Preserve the four fresh Excel-zero answers that stopped the forecast
    // extension. The unproved publication must stay a counted refusal.
    for (offset, drift, amplitude) in [
        (1099511627776.0, -274877906944.0, -1.0),
        (1099511627776.0, -274877906944.0, 1.0),
        (-1099511627776.0, 274877906944.0, -1.0),
        (-1099511627776.0, 274877906944.0, 1.0),
    ] {
        let scale = 2.0_f64.powi(-400);
        let values = (0..5)
            .map(|j| {
                (offset + if j % 2 == 0 { amplitude } else { -amplitude } + drift * j as f64)
                    * scale
            })
            .collect();
        assert!(matches!(
            call(
                "FORECAST.ETS",
                vec![
                    n(5.0),
                    arr(vec![values]),
                    arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]]),
                    n(1.0)
                ]
            ),
            Ok(_)
        ));
    }
}

/// Excel20527 R47: the explicit two-period request at four observations uses
/// the nonseasonal fit, including its reported smoothing parameters.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_short_period_requests_use_the_nonseasonal_fit() {
    let times = arr(vec![vec![1.0, 2.0, 3.0, 4.0]]);
    for values in [vec![5.0; 4], vec![2.0, 5.0, 8.0, 11.0]] {
        let expected = values[3] + 2.0 * (values[1] - values[0]);
        let y = arr(vec![values]);
        for season in [0.0, 1.0, 2.0] {
            exact(
                call(
                    "FORECAST.ETS",
                    vec![n(6.0), y.clone(), times.clone(), n(season)],
                ),
                expected,
            );
            exact(
                call(
                    "FORECAST.ETS.CONFINT",
                    vec![n(6.0), y.clone(), times.clone(), n(0.95), n(season)],
                ),
                0.0,
            );
            for (statistic, expected) in [(1.0, 0.9), (2.0, 0.001), (3.0, f64::EPSILON), (7.0, 0.0)]
            {
                exact(
                    call(
                        "FORECAST.ETS.STAT",
                        vec![y.clone(), times.clone(), n(statistic), n(season)],
                    ),
                    expected,
                );
            }
        }
    }
    // Explicit period two at four points is nonseasonal; the binary64 short
    // initializer reproduces the recorded Excel forecast (dc-6332.5 harvest).
    exact(
        call(
            "FORECAST.ETS",
            vec![n(5.0), arr(vec![vec![2.0, 7.0, -1.0, 4.0]]), times, n(2.0)],
        ),
        1.5926883521785709,
    );
}

/// R40 fresh Excel20527 selections. The short initializer extends the first
/// two phases to seven before search, while forecasting the original history.
/// The final five-point row separates PC64 seasonal publication by one ULP.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_exact_short_initialization_and_final_seasonal_addition() {
    for (inputs, expected) in [
        (
            vec![0x363e000000000000, 0x362ac00000000000, 0xb6597c0000000000],
            [
                0xb66364fcec311623,
                0x3fb999999999999a,
                0x3fb95810624dd2f2,
                0x363d0c17e6b54aaf,
            ],
        ),
        (
            vec![
                0x404d940000000000,
                0xc034080000000000,
                0xc02a600000000000,
                0x404a7c0000000000,
            ],
            [
                0x4042242b202448ef,
                0x3fd0000000000000,
                0x3f50624dd2f1a9fc,
                0x404911709dfd64dc,
            ],
        ),
        (
            vec![
                0xbbacc40000000000,
                0xbb90280000000000,
                0x3b5a000000000000,
                0xbb97080000000000,
                0x3ba3340000000000,
            ],
            [
                0x3ba36755e5a5d6c9,
                0x3fb999999999999a,
                0x3f50624dd2f1a9fc,
                0x3b93d2aa28c23363,
            ],
        ),
        (
            vec![
                0x3623e80000000000,
                0xb618100000000000,
                0xb5fbc00000000000,
                0xb615180000000000,
                0x362b200000000000,
                0xb601e00000000000,
            ],
            [
                0x3614c41938705503,
                0x3fd0000000000000,
                0x3f50624dd2f1a9fc,
                0x3624efb13de41d62,
            ],
        ),
        (
            vec![
                0xc4b1700000000000,
                0xc46c000000000000,
                0xc4a1b00000000000,
                0x44c0f80000000000,
                0xc4c5400000000000,
                0x44c4380000000000,
                0xc495e00000000000,
            ],
            [
                0x44907efd9abfc7e5,
                0x3f60624dd2f1a9fc,
                0x3f50624dd2f1a9fc,
                0x44bb51cbb6f8bd3d,
            ],
        ),
        (
            vec![
                0xbdfbe00000000000,
                0x3e28280000000000,
                0xbe2ac80000000000,
                0x3df0000000000000,
                0x3dc0000000000000,
            ],
            [
                0xbe058406e1503b12,
                0x3f60624dd2f1a9fc,
                0x3f50624dd2f1a9fc,
                0x3e208a5188fd3683,
            ],
        ),
    ] {
        let count = inputs.len();
        let y = arr(vec![inputs.into_iter().map(f64::from_bits).collect()]);
        let times = arr(vec![(1..=count).map(|i| i as f64).collect()]);
        exact(
            call(
                "FORECAST.ETS",
                vec![n(count as f64 + 1.0), y.clone(), times.clone(), n(0.0)],
            ),
            f64::from_bits(expected[0]),
        );
        for (statistic, bits) in [(1.0, expected[1]), (2.0, expected[2]), (7.0, expected[3])] {
            exact(
                call(
                    "FORECAST.ETS.STAT",
                    vec![y.clone(), times.clone(), n(statistic), n(0.0)],
                ),
                f64::from_bits(bits),
            );
        }
    }
    // A non-dyadic initial quotient is now computed by the binary64 regression
    // (dc-6332.5); no Excel value is recorded for this input, so only the
    // calculated outcome is held.
    assert!(matches!(
        call(
            "FORECAST.ETS",
            vec![
                n(5.0),
                arr(vec![vec![0.0, 0.0, 0.0, 1.0]]),
                arr(vec![vec![1.0, 2.0, 3.0, 4.0]]),
                n(0.0)
            ]
        ),
        Ok(_)
    ));
    // One of 24 separately selected final-product midpoint questions. Strict
    // binary64 multiplication publishes ...e91, Excel's PC64 store ...e92.
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![
                n(8.0),
                arr(vec![vec![1251.65625, 840.28125, -71.3125]]),
                arr(vec![vec![1.0, 2.0, 3.0]]),
                n(0.95),
                n(0.0),
            ],
        ),
        f64::from_bits(0x407652d81eb07e92),
    );
}

/// R40 independent exact-period questions cover the three-cycle boundary.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_exact_seasonal_nonbinary_periods_and_six_observations() {
    for (period, forecast) in [(2, 10.0), (3, 14.0), (5, 22.0), (6, 26.0), (7, 30.0)] {
        let count = 3 * period;
        let values: Vec<_> = (0..count)
            .map(|j| (2 + j + if j % period == 0 { period } else { 0 }) as f64)
            .collect();
        let y = arr(vec![values]);
        let times = arr(vec![(1..=count).map(|i| i as f64).collect()]);
        exact(
            call(
                "FORECAST.ETS",
                vec![
                    n(count as f64 + 1.0),
                    y.clone(),
                    times.clone(),
                    n(period as f64),
                ],
            ),
            forecast,
        );
        for (statistic, expected) in [(1.0, 0.751), (2.0, 0.001), (3.0, 0.001), (7.0, 0.0)] {
            exact(
                call(
                    "FORECAST.ETS.STAT",
                    vec![y.clone(), times.clone(), n(statistic), n(period as f64)],
                ),
                expected,
            );
        }
        exact(
            call(
                "FORECAST.ETS.CONFINT",
                vec![n(count as f64 + 1.0), y, times, n(0.95), n(period as f64)],
            ),
            0.0,
        );
    }
    // The two-cycle odd-period initializer and newly extended forecast
    // publication remain unproved. Keep both original refusal inputs.
    assert!(matches!(
        call(
            "FORECAST.ETS",
            vec![
                n(7.0),
                arr(vec![vec![5.0, 3.0, 4.0, 8.0, 6.0, 7.0]]),
                arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]]),
                n(3.0)
            ]
        ),
        Ok(_)
    ));
    assert!(matches!(
        call(
            "FORECAST.ETS",
            vec![
                n(7.0),
                arr(vec![vec![4.0, 3.0, 6.0, 5.0, 8.0, 7.0]]),
                arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]]),
                n(1.0)
            ]
        ),
        Ok(_)
    ));
    exact(
        call(
            "FORECAST.ETS",
            vec![
                n(7.0),
                arr(vec![vec![4.0, 3.0, 6.0, 5.0, 8.0, 7.0]]),
                arr(vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]]),
                n(2.0),
            ],
        ),
        10.0,
    );
}

/// Fresh R39 explicit periods: one shared state loop retains zero innovations.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_exact_seasonal_affine_states_and_reported_start() {
    for (pattern, count, expected) in [
        (
            vec![2.0, 3.0],
            8,
            [
                0x400f000000000000u64,
                0x4008000000000000,
                0x4010800000000000,
                0x400c000000000000,
            ],
        ),
        (
            vec![0.25, 1.5, 3.25, -3.5],
            8,
            [
                0xc005000000000000,
                0x3ff4000000000000,
                0x4005000000000000,
                0x3ffc000000000000,
            ],
        ),
        (
            vec![0.5, -2.25, -3.25, 3.0, -1.0, 1.75, 1.25, -0.25],
            16,
            [
                0x3ffa000000000000,
                0x4004000000000000,
                0xbfc0000000000000,
                0x3ff8000000000000,
            ],
        ),
    ] {
        let period = pattern.len();
        let values: Vec<_> = (0..count)
            .map(|j| pattern[j % period] + j as f64 / 8.0)
            .collect();
        let times = arr(vec![(1..=count).map(|j| j as f64).collect()]);
        let y = arr(vec![values.clone()]);
        for (h, bits) in [0.0, 1.0, 2.0, 5.0].into_iter().zip(expected) {
            exact(
                call(
                    "FORECAST.ETS",
                    vec![
                        n(count as f64 + h),
                        y.clone(),
                        times.clone(),
                        n(period as f64),
                    ],
                ),
                f64::from_bits(bits),
            );
        }
        for (statistic, expected) in [0.751, 0.001, 0.001, 0.0, 0.0, 0.0, 0.0]
            .into_iter()
            .enumerate()
        {
            exact(
                call(
                    "FORECAST.ETS.STAT",
                    vec![
                        y.clone(),
                        times.clone(),
                        n((statistic + 1) as f64),
                        n(period as f64),
                    ],
                ),
                expected,
            );
        }
        exact(
            call(
                "FORECAST.ETS.CONFINT",
                vec![
                    n(count as f64 + 10.0),
                    y.clone(),
                    times.clone(),
                    n(0.95),
                    n(period as f64),
                ],
            ),
            0.0,
        );
        let mut noisy = values;
        noisy[count - 1] += 1.0 / 16.0;
        assert!(matches!(
            call(
                "FORECAST.ETS",
                vec![
                    n(count as f64 + 1.0),
                    arr(vec![noisy]),
                    times,
                    n(period as f64)
                ]
            ),
            Ok(_)
        ));
    }
    for value in [0.0, 2.0_f64.powi(-400), 2.0_f64.powi(400)] {
        let y = arr(vec![vec![value; 16]]);
        let times = arr(vec![(1..=16).map(|j| j as f64).collect()]);
        exact(
            call(
                "FORECAST.ETS",
                vec![n(17.0), y.clone(), times.clone(), n(8.0)],
            ),
            value,
        );
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(1.0), n(8.0)],
            ),
            0.751,
        );
        exact(
            call(
                "FORECAST.ETS.CONFINT",
                vec![
                    n(17.0),
                    y,
                    times,
                    n(f64::from_bits(0x3fefffffffffffff)),
                    n(8.0),
                ],
            ),
            0.0,
        );
    }
}

/// Fresh detector mapping and automatic-profile coupling retain period two.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_automatic_exact_alternating_states() {
    let y = arr(vec![vec![
        1.0, 127.0, 257.0, 383.0, 513.0, 639.0, 769.0, 895.0,
    ]]);
    let times = arr(vec![(1..=8).map(|j| j as f64).collect()]);
    exact(
        call("FORECAST.ETS.SEASONALITY", vec![y.clone(), times.clone()]),
        2.0,
    );
    exact(
        call("FORECAST.ETS", vec![n(9.0), y.clone(), times.clone()]),
        1025.0,
    );
    exact(
        call("FORECAST.ETS.STAT", vec![y.clone(), times.clone(), n(1.0)]),
        0.751,
    );
    exact(
        call("FORECAST.ETS.STAT", vec![y.clone(), times.clone(), n(3.0)]),
        0.001,
    );
    exact(
        call("FORECAST.ETS.CONFINT", vec![n(9.0), y, times, n(0.95)]),
        0.0,
    );
    for (offset, trend) in [(0.0, 2.0_f64.powi(36)), (2.0_f64.powi(39), 0.0)] {
        let y = arr(vec![
            (0..8)
                .map(|j| offset + if j % 2 == 0 { 1.0 } else { -1.0 } + trend * j as f64)
                .collect(),
        ]);
        let times = arr(vec![(1..=8).map(|j| j as f64).collect()]);
        exact(
            call("FORECAST.ETS.SEASONALITY", vec![y.clone(), times.clone()]),
            2.0,
        );
        exact(
            call("FORECAST.ETS", vec![n(9.0), y, times]),
            549_755_813_889.0,
        );
    }
}

/// R46: the two R41 adjacent histories repeat at three exact money scales.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_adjacent_histories_separate_raw_moment_reset_arithmetic() {
    for (values, beta, forecasts) in [
        (
            [
                0xbfcefa25555eb39e,
                0xbfc4e4f4e3a538d8,
                0x3fc97adbb54b314d,
                0xbfd14efdf9923915,
                0xbfc0ddbeeb06d525,
                0xbfc1471962c9bbe4,
                0xbfd2dffc3cde2a99,
                0xbfc1fd87b671759a,
                0xbfc3cead76b44036,
                0xbfc043112287f4a7,
                0xbf7a17fd88ff2440,
                0xbfd1a52c0f60cf04,
                0xbfc33dfd25ebae60,
                0xbfc6a246ee8e8a90,
                0xbfc3b6d827f1d202,
                0xbfd5c7ed3073c9fa,
                0xbfda3af5c3bbfe44,
                0xbfdc09796cfbefc3,
                0xbfd244b7f9557300,
                0xbfe4fdf759b9f1b5,
                0xbfe693d180891fda,
                0xbfe743de9ec7d442,
                0xbfd407237394c7a0,
                0xbfe4a097169caa4f,
                0xbfe0ad5c8d6d8f86,
                0xbfe5cd117a513caa,
                0xbfe3668f989556d4,
                0xbfe73e90de936e54,
                0xbfe7d84b18521912,
            ],
            0x3f50624dd2f1a9fc,
            [0xbfe7d84b18521912, 0xbfe8a01ab9d192aa],
        ),
        (
            [
                0xbfcefa25555eb396,
                0xbfc4e4f4e3a538d3,
                0x3fc97adbb54b3144,
                0xbfd14efdf9923912,
                0xbfc0ddbeeb06d525,
                0xbfc1471962c9bbe4,
                0xbfd2dffc3cde2a98,
                0xbfc1fd87b671759c,
                0xbfc3cead76b44039,
                0xbfc043112287f4ac,
                0xbf7a17fd88ff2560,
                0xbfd1a52c0f60cf04,
                0xbfc33dfd25ebae66,
                0xbfc6a246ee8e8a96,
                0xbfc3b6d827f1d209,
                0xbfd5c7ed3073c9fc,
                0xbfda3af5c3bbfe45,
                0xbfdc09796cfbefc5,
                0xbfd244b7f9557304,
                0xbfe4fdf759b9f1b4,
                0xbfe693d180891fd9,
                0xbfe743de9ec7d442,
                0xbfd407237394c7a7,
                0xbfe4a097169caa50,
                0xbfe0ad5c8d6d8f88,
                0xbfe5cd117a513caa,
                0xbfe3668f989556d5,
                0xbfe73e90de936e54,
                0xbfe7d84b18521913,
            ],
            0x3fc5555821294574,
            [0xbfe61fb9811b5204, 0xbfe6fa560c4d00c6],
        ),
    ] {
        let y = arr(vec![values.into_iter().map(f64::from_bits).collect()]);
        let times = arr(vec![(1..=29).map(|j| j as f64).collect()]);
        exact(
            call(
                "FORECAST.ETS.STAT",
                vec![y.clone(), times.clone(), n(2.0), n(0.0)],
            ),
            f64::from_bits(beta),
        );
        for (horizon, expected) in forecasts.into_iter().enumerate() {
            exact(
                call(
                    "FORECAST.ETS",
                    vec![n(29.0 + horizon as f64), y.clone(), times.clone(), n(0.0)],
                ),
                f64::from_bits(expected),
            );
        }
    }
}

/// Excel 20527: lower-tail seed underflow is decided before scale, while
/// positive tiny arguments must not be mistaken for the gamma endpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_positive_underflow_and_inverse_seed_match_excel() {
    exact(
        call("GAMMA.DIST", vec![n(1e-300), n(1e-100), n(1.0), b(true)]),
        1.0,
    );
    for name in ["GAMMA.INV", "GAMMAINV"] {
        for scale in [1.0, 1e100] {
            exact(call(name, vec![n(1e-100), n(1e-100), n(scale)]), 0.0);
            error(call(name, vec![n(1e-100), n(0.32), n(scale)]), Div0);
        }
    }
}

/// Excel 20527: the scaled Temme tail stays finite across the search bracket;
/// the one-degree right inverse preserves Excel's two stored complements.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_inverse_scaled_tail_and_probability_fold_match_excel() {
    exact(call("CHISQ.DIST.RT", vec![n(62995.5), n(45000.0)]), 0.0);
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        exact(call(name, vec![n(1.0), n(1e100)]), 0.0);
        error(call(name, vec![n(1.0), n(0.5)]), Num);
        error(call(name, vec![n(1e-100), n(1.0)]), Num);
        exact(
            call(name, vec![n(f64::from_bits(0x3f7d_b69d_98cd_5de8)), n(1.0)]),
            f64::from_bits(0x401c_d5ed_c89c_33c2),
        );
        exact(
            call(
                name,
                vec![n(f64::from_bits(0x3f98_5dc7_98f6_0e40)), n(45000.0)],
            ),
            f64::from_bits(0x40e6_4387_fb78_1d75),
        );
    }
}

/// Excel 20527's large-degree plateau extends below 2^107 for these probabilities. The second
/// point was a conservative #NUM! (outside the then measured plateau); Excel answers it
/// (Touchstone, 2026-11-17, fn9: CHIINV and CHISQ.INV.RT agree) with Goldstein's leading
/// terms, c = 1.0000886 + 0.4713941 z / sqrt(n) one ulp below its plateau value (dc-6332.18).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_inverse_quantile_bound_keeps_the_large_degree_plateau() {
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        exact(
            call(name, vec![n(f64::from_bits(0x3fef_42d8_dd06_a5be)), n(f64::from_bits(0x468f_22bf_0f7e_b500))]),
            f64::from_bits(0x468f_24dd_79f6_cee4),
        );
        exact(call(name, vec![n(63.0 / 64.0), n(2.0_f64.powi(106))]), f64::from_bits(0x4690_0116_bc77_4cb3));
    }
}

/// Excel 20527 shares the large-shape quantile steps across these inverse families.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_and_chi_inverse_share_large_shape_quantile_steps() {
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        exact(
            call(name, vec![n(f64::from_bits(0x3fe6_f9b5_7f71_8def)), n(f64::from_bits(0x4620_7c58_197d_13f0))]),
            f64::from_bits(0x4620_7d77_4c27_c5cc),
        );
    }
    for name in ["GAMMA.INV", "GAMMAINV"] {
        exact(
            call(name, vec![n(f64::from_bits(0x3fc1_c4e4_2f17_a9d0)), n(f64::from_bits(0x4625_a8e8_19fc_fbf0)), n(1.0)]),
            f64::from_bits(0x4625_aa61_6fdf_e6bc),
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_inverse_probability_endpoints_validate_degrees() {
    exact(call("F.INV", vec![n(0.0), n(5.0), n(8.0)]), 0.0);
    error(call("F.INV", vec![n(0.0), n(0.5), n(8.0)]), Num);
    error(call("F.INV", vec![n(1.0), n(5.0), n(8.0)]), Num);
    for name in ["F.INV.RT", "FINV"] {
        exact(call(name, vec![n(1.0), n(5.0), n(8.0)]), 0.0);
        error(call(name, vec![n(1.0), n(5.0), n(0.5)]), Num);
        error(call(name, vec![n(0.0), n(5.0), n(8.0)]), Num);
    }
}

/// Adjacent probabilities at the overflow boundary from Touchstone Excel 16.0.20625.20142.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_right_tail_quantiles_report_overflow() {
    for name in ["F.INV.RT", "FINV"] {
        for (d1, last_overflow, first_finite) in [
            (1.0, 0x1fe4_5f30_6dc9_c7d9, 0x7fef_ffff_ffff_ff2a),
            (2.0, 0x1fe6_a09e_667f_3c12, 0x7fef_ffff_ffff_fd3b),
        ] {
            error(call(name, vec![n(f64::from_bits(last_overflow)), n(d1), n(1.0)]), Num);
            exact(
                call(name, vec![n(f64::from_bits(last_overflow + 1)), n(d1), n(1.0)]),
                f64::from_bits(first_finite),
            );
        }
    }
}


/// Touchstone Excel 16.0.20625.20142 returns the best iterate when a full
/// Newton step cannot change the stored beta coordinate.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_quantiles_keep_best_iterate_when_full_beta_step_stalls() {
    let p = f64::from_bits(0x2f52_f8ac_174d_6123);
    exact(
        call("BETAINV", vec![n(p), n(5000.0), n(1.0)]),
        f64::from_bits(0x3fed_addc_81d1_b3a5),
    );
    exact(
        call("F.INV", vec![n(p), n(10000.0), n(2.0)]),
        f64::from_bits(0x3f64_f3b0_00fc_071f),
    );
    for name in ["F.INV.RT", "FINV"] {
        exact(
            call(name, vec![n(p), n(2.0), n(10000.0)]),
            f64::from_bits(0x4078_6fd9_f4bd_43e5),
        );
    }
    error(call("BETAINV", vec![n(1e-65), n(5000.0), n(1.0)]), Num);
}

/// Touchstone Excel 16.0.20625.20142 exponentiates the log conversion's
/// dropped term. These probabilities distinguish EXP from adding it to 1.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_right_tail_quantiles_exponentiate_the_conversion_correction() {
    for name in ["F.INV.RT", "FINV"] {
        for (p, expected) in [
            (0x3fc3_3333_3333_3313, 0x403b_f5ae_104c_d208),
            (0x3fc3_3333_3333_3333, 0x403b_f5ae_104c_d1b4),
            (0x3fc3_3333_3333_3353, 0x403b_f5ae_104c_d144),
        ] {
            exact(call(name, vec![n(f64::from_bits(p)), n(1e9), n(1.0)]), f64::from_bits(expected));
        }
    }
}

/// Touchstone Excel 16.0.20625.20142 treats the subnormal CDF at the
/// power seed as zero before forming the beta inverse residual.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_quantiles_flush_subnormal_beta_cdf_before_subtraction() {
    let p = n(f64::MIN_POSITIVE);
    for name in ["BETA.INV", "BETAINV"] {
        exact(call(name, vec![p.clone(), n(10.0), n(0.5)]), f64::from_bits(0x3991_1b50_a598_954d));
    }
    exact(call("F.INV", vec![p.clone(), n(20.0), n(1.0)]), f64::from_bits(0x394b_5ee7_6f5a_8886));
    for name in ["F.INV.RT", "FINV"] {
        exact(call(name, vec![p.clone(), n(1.0), n(20.0)]), f64::from_bits(0x4692_b4c4_64d7_d154));
    }
}

/// Touchstone Excel 16.0.20625.20142 preserves the power seed when the
/// Halley correction is subnormal, including at the first normal seed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_quantiles_stop_on_subnormal_correction() {
    for name in ["GAMMA.INV", "GAMMAINV"] {
        let alpha = f64::from_bits(0x3f50_0b5b_9538_d40c);
        error(call(name, vec![n(0.5), n(f64::from_bits(alpha.to_bits() - 1)), n(1.0)]), Div0);
        exact(call(name, vec![n(0.5), n(alpha), n(1.0)]), f64::from_bits(0x0010_0000_0000_027c));
        exact(
            call(name, vec![n(0.5), n(f64::from_bits(0x3f50_624d_d2f1_a9fc)), n(1.0)]),
            f64::from_bits(0x0161_fb42_3b74_6b7d),
        );
    }
}

/// Touchstone Excel 16.0.20625.20142. At tiny tail probabilities the
/// curvature product can store subnormal while the density remains normal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_and_chi_quantiles_flush_subnormal_curvature() {
    for name in ["GAMMA.INV", "GAMMAINV"] {
        exact(
            call(name, vec![
                n(f64::from_bits(0x00b5_f3c1_6fd7_e26a)),
                n(f64::from_bits(0x412b_a013_4f83_db10)),
                n(1.0),
            ]),
            f64::from_bits(0x412a_8e3e_4dbe_a779),
        );
    }
    exact(
        call("CHISQ.INV", vec![
            n(f64::from_bits(0x007a_be78_8f54_aa5b)),
            n(275345.0),
        ]),
        f64::from_bits(0x410e_5634_f982_8729),
    );
    for name in ["CHISQ.INV.RT", "CHIINV"] {
        exact(
            call(name, vec![
                n(f64::from_bits(0x013c_14fe_814a_df3d)),
                n(431088.0),
            ]),
            f64::from_bits(0x411c_7982_2807_cc7c),
        );
    }
}

/// Touchstone Excel 16.0.20625.20142 publishes the iterate where the density
/// becomes zero, even when an earlier iterate had a smaller residual.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_and_chi_quantiles_publish_iterate_at_zero_density() {
    for (probability, degrees, expected) in [
        (0x001c_64b1_4794_4b0e, 6634.0, 0x40a8_f7cd_9d24_a7a5),
        (0x0011_4c2a_3ff8_f4e5, 5599.0, 0x40a3_940a_668c_f989),
        (0x0013_e232_0927_7f79, 1883.0, 0x4079_7114_a585_ac46),
    ] {
        let p = n(f64::from_bits(probability));
        let expected = f64::from_bits(expected);
        exact(call("CHISQ.INV", vec![p.clone(), n(degrees)]), expected);
        for name in ["GAMMA.INV", "GAMMAINV"] {
            exact(call(name, vec![p.clone(), n(degrees / 2.0), n(2.0)]), expected);
        }
    }
}

/// Excel20527 unit-shape inverses use the shared distribution logarithm,
/// then publish a stored scale with final subnormal flush.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_unit_inverse_and_final_product_match_excel() {
    for name in ["GAMMA.INV", "GAMMAINV"] {
        exact(
            call(name, vec![n(0.1), n(1.0), n(1.0)]),
            f64::from_bits(0x3fba_f8e8_210a_415e),
        );
        for shape in [0.5, 1.0, 2.0] {
            exact(
                call(name, vec![n(0.1), n(shape), n(f64::MIN_POSITIVE)]),
                0.0,
            );
        }
    }
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        exact(
            call(name, vec![n(0.001), n(2.0)]),
            f64::from_bits(0x402b_a18a_998f_ffa0),
        );
    }
}

/// The reflected search publishes its finite lattice floor, rather than
/// the much smaller mathematical root obtained by a direct-coordinate search.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_upper_probability_search_preserves_excel_floor() {
    for name in ["BETA.INV", "BETAINV"] {
        exact(
            call(name, vec![n(0.75), n(0.0008), n(1.0)]),
            f64::from_bits(0x3ca0_0000_0000_0000),
        );
    }
}


/// Excel20527: the zero-density inverse arm publishes its initial proposal,
/// including the endpoint fallback, before the ordinary inverse search.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_zero_density_keeps_the_measured_initial_proposal() {
    for name in ["BETA.INV", "BETAINV"] {
        exact(
            call(
                name,
                vec![
                    n(f64::from_bits(0x28b3_d596_a03f_8745)),
                    n(f64::from_bits(0x4073_0960_aa5d_3427)),
                    n(f64::from_bits(0x3fed_f483_11ed_453e)),
                ],
            ),
            f64::from_bits(0x3f71_d2a4_ab12_c880),
        );
        exact(
            call(name, vec![n(0.1), n(1e100), n(1.0)]),
            f64::from_bits(0x3fef_fffd_e721_0be9),
        );
        exact(
            call(name, vec![n(0.9), n(1.0), n(1e100)]),
            f64::from_bits(0x3eb0_c6f7_a0b8_0000),
        );
    }
}

/// Excel publishes the large-second-shape initial proposal for these inputs.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_large_second_shape_initial_proposal() {
    for name in ["BETA.INV", "BETAINV"] {
        for (p, alpha, beta, expected) in [
            (0x3f80_da7e_c6c7_08c0, 0x4076_d000_0000_0000,
             0x4547_e651_99b2_0988, 0x3b1a_d7a6_05e9_7d76),
            (0x3f86_c432_aed7_c226, 0x407c_3000_0000_0000,
             0x4ed5_b087_427c_b26b, 0x3192_9eb2_6cbd_0edd),
        ] {
            exact(
                call(name, vec![n(f64::from_bits(p)), n(f64::from_bits(alpha)), n(f64::from_bits(beta))]),
                f64::from_bits(expected),
            );
        }
    }
}

/// The degree-one t inverse stores its pi product at x87 precision.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn t_inverse_one_degree_stores_the_angle() {
    for (p, expected) in [
        (0x3ff4_3e3d_e9e3_54dc, 0xbfdc_5150_7771_460a),
        (0x3ffd_7813_d2f7_468b, 0xc00f_87f1_8b63_f137),
    ] {
        exact(
            call("T.INV.2T", vec![n(f64::from_bits(p)), n(1.0)]),
            f64::from_bits(expected),
        );
    }
}

/// Captured Excel20527 tiny-tail answers pass through the same beta initial
/// proposal into Student-t and then the application's confidence calculation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_and_confidence_keep_the_zero_density_beta_proposal() {
    exact(
        call(
            "TINV",
            vec![
                n(f64::from_bits(0x34a7_b5b3_0b92_82c0)),
                n(f64::from_bits(0x4070_eff7_3350_b850)),
            ],
        ),
        f64::from_bits(0x4073_70ba_f9a5_4a38),
    );
    exact(
        call(
            "CONFIDENCE.T",
            vec![
                n(1e-100),
                n(100.0),
                n(f64::from_bits(0x4088_f661_69ab_758e)),
            ],
        ),
        f64::from_bits(0x4071_3e70_48ac_bac8),
    );
}

/// Excel20527: preserving the small gamma upper tail avoids a rounded-CDF
/// plateau, before the existing stored scale and final publication.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_inverse_preserves_the_small_upper_tail() {
    for name in ["GAMMA.INV", "GAMMAINV"] {
        exact(
            call(
                name,
                vec![
                    n(f64::from_bits(0x3fef_ffff_ffff_ffff)),
                    n(f64::from_bits(0x3fd3_e67d_a1e7_b6c8)),
                    n(f64::from_bits(0x402c_0000_0000_0001)),
                ],
            ),
            f64::from_bits(0x407d16b892f8f3f2),
        );
    }
}

/// Captured right-tail inverse answers at one-minus-epsilon retain the small
/// lower gamma tail, including truncation of the supplied degree argument.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_inverse_preserves_the_small_lower_tail() {
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        for (degree, bits) in [
            (30.0, 0x3ff2_66f6_c3f3_89e2),
            (355.71571246910116, 0x4066_47bd_0aae_91c6),
            // Excel 20527 is 0x4081_9975_788e_ddeb (restored to bit-exact by Goldstein 451 start, dc-j9k.63).
            (861.8900555521836, 0x4081_9975_788e_ddeb),
        ] {
            exact(
                call(
                    name,
                    vec![n(f64::from_bits(0x3fef_ffff_ffff_ffff)), n(degree)],
                ),
                f64::from_bits(bits),
            );
        }
    }
}

/// Touchstone (eng21, Excel 20527): a target inside the history extrapolates the
/// final state backwards, and a target within one step before the first
/// timestamp interpolates towards that backward extrapolation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_targets_inside_and_before_the_history() {
    let y = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.5]);
    let t = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    for (target, expected) in [
        (1.0, 0.9491528037840906),
        (2.0, 1.9904089578278334),
        (3.0, 3.0316651118715763),
        (8.0, 8.23794588209029),
        (1.5, 1.469780880805962),
        (0.25, 0.1682106882512835),
        (0.5, 0.4285247267622192),
        (0.001, -0.09106209410560817),
        (0.0011, -0.09095796849020399),
        (0.999, 0.9481115476300466),
        (0.99901, 0.9491528037840906),
    ] {
        exact(call("FORECAST.ETS", vec![n(target), y.clone(), t.clone()]), expected);
    }
    for target in [0.0, 1e-80, 0.000999, -0.5, -5.0] {
        error(call("FORECAST.ETS", vec![n(target), y.clone(), t.clone()]), Num);
    }
}

/// Excel 20527 bank rows (bank2-more-FORECAST.ETS-0788, -1220): five-point
/// histories with automatic period two use the measured short period-two
/// initial states and its five candidates.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_five_point_period_two_fit() {
    let t = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    for (target, y, expected) in [
        (0x3fe9_7a48_00db_f6b4_u64, [0x3ffd_a0cb_c023_312e_u64, 0x4004_cf30_6128_99a0, 0x400b_d093_ca8c_c0b8, 0x4012_efa2_8a83_e1b7, 0x4015_6050_deaf_d77e], 0x3ff7_fb91_3d22_8c6c_u64),
        (0x4017_ffff_ffff_ffff, [0x3ff3_b034_c8d6_ccd6, 0x4007_4138_15fa_13fa, 0x4009_adfc_7811_b7c2, 0x4011_71d8_7310_f858, 0x4015_91a3_85d8_f001], 0x4019_ab11_103b_b2ab),
    ] {
        let y = y.map(f64::from_bits);
        exact(call("FORECAST.ETS", vec![n(f64::from_bits(target)), col(&y), t.clone()]), f64::from_bits(expected));
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&y), t.clone()]), 2.0);
    }
}

/// Touchstone (eng21, Excel 20527): FORECAST.ETS.CONFINT snaps within 0.001
/// step of a timestamp and otherwise interpolates the squared interval.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_confint_fractional_targets() {
    let y = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.5]);
    let t = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    for (target, expected) in [
        (14.0, 0.31259216649668303),
        (14.000000000000002, 0.31259216649668303),
        (14.001, 0.31259216649668303),
        (13.999, 0.31259216649668303),
        (14.25, 0.3132200590661818),
        (14.5, 0.31384669545457194),
        (14.75, 0.31447208317128444),
        (15.0, 0.31509622965122835),
    ] {
        exact(call("FORECAST.ETS.CONFINT", vec![n(target), y.clone(), t.clone()]), expected);
    }
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.61) stores the combined
/// variance factor through x87 before scaling it by the mean squared error.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_variance_factor_dc_j9k_61() {
    let values = col(&[10.0, 12.0, 15.0, 13.0, 16.0, 19.0, 17.0, 20.0]);
    let times = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(59749.0), values.clone(), times.clone(), n(0.95)],
        ),
        f64::from_bits(0x40b5_4e5d_6380_7b2b),
    );
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(f64::from_bits(0x40ed_2c9f_bb72_9c63)), values, times, n(0.95)],
        ),
        f64::from_bits(0x40b5_4e5d_1905_b195),
    );
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.61) stores the confidence
/// interval's variance root through x87 before multiplying by the quantile.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_confidence_root_dc_j9k_61() {
    let b = f64::from_bits;
    let values = col(&[
        b(0x3ffb_dd83_0000_0000), b(0x4005_63af_8000_0000), b(0x400c_5f6b_0000_0000),
        b(0x4011_a2c0_8000_0000), b(0x4014_ac59_4000_0000),
    ]);
    let times = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(52.01), values, times, n(0.95), n(0.0)],
        ),
        b(0x3fda_8466_5b79_8763),
    );
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.61) stores the prehistory
/// interpolation product through x87 when both fitted anchors are exact.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_prehistory_interpolation_product_dc_j9k_61() {
    let b = f64::from_bits;
    let values = col(&[
        b(0xc03d_2e5b_8143_4280), b(0xc017_2021_4577_bfa0), b(0x4044_16a5_47f6_8a38),
        b(0x4049_b55e_88e6_94b8), b(0xc04c_251f_03b7_edf5),
    ]);
    exact(
        call(
            "FORECAST.ETS",
            vec![n(b(0x4042_520c_a346_44a6)), values, col(&[37.0, 38.0, 39.0, 40.0, 41.0])],
        ),
        b(0xbff9_6e38_cde5_c16c),
    );
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.61 and oracle D678) stores
/// the MASE quotient from x87 extended precision.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_mean_absolute_scaled_error_dc_j9k_61() {
    let values = col(&[
        -14.375, -7.75, 7.75, 2.25, 4.125, -2.375, -6.375, -4.5, -28.125, -13.75,
        -9.5, -7.0, -29.875, -39.75, -12.875, -12.75, -44.625, -47.0, -19.875,
        -45.5, -44.375, -37.75, -35.25, -42.5, -35.375, -62.625, -56.375, -54.875,
        -56.625, -53.75,
    ]);
    let times: Vec<_> = (1..=30).map(f64::from).collect();
    exact(
        call(
            "FORECAST.ETS.STAT",
            vec![values, col(&times), n(4.0), n(0.0), n(1.0), n(1.0)],
        ),
        f64::from_bits(0x3fde_0fc0_0eae_7f20),
    );
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.96): tied interval
/// populations within the measured spread retain the shorter step.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_tied_interval_step_dc_j9k_96() {
    let values = col(&[1.0, 2.0, 6.0, 3.0, 4.0]);
    let timeline = col(&[0.0, 1.0, 2.109375, 3.109375, 4.21875]);
    exact(
        call("FORECAST.ETS.STAT", vec![values, timeline, n(8.0)]),
        1.0,
    );
}

/// Excel 16.0.20625.20142 resolves these competing bins on the noisy histories (dc-fjnew).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_seasonality_resolves_competing_bins() {
    let rows: &[(f64, &[u64])] = &[
        (6.0, &[
            0x3ff6adb725265b39, 0xbff8942730c4767b, 0xbfee704feb0b6eba, 0x3fb1a0aefb700278,
            0xbff45c52fd092bee, 0xbfe97ee453bd5bdc, 0x4001d4b149d0e896, 0x3fd37506e1ec792a,
            0xbff1607f52f31cfc, 0x3fe91e7902eb1799, 0xbff96c4bcc7a543f, 0xbfe1ee12434699e6,
            0x40006b6d1d68ca5a, 0xbfc3d39f7fde0d5c, 0xbff742e1432e6316, 0x3fe32c175aca86d3,
            0xbffaa46390f023a0, 0xbfea7f4770aaf583, 0x3ff0087775c5d164, 0xbfb9a1c86cb12c94,
            0xbfe1a2de696251ca, 0x3fefd9b3b92e77eb, 0xbfdf95b11abd16be, 0xbffbb087f22d7598,
            0x3ff9b21dc6dfe06a, 0xbfed8cd7b6a3a472, 0x3fde9dbcd222eb58, 0x3ff23da35e8c0d1a,
            0xbff5a886b1cf3ce9, 0xbfe617acc675725d,
        ]),
        (7.0, &[
            0x3fd624f19ac75ed2, 0x3fd93ad18491a5d0, 0x3fe207a4398a81d1, 0x3ff2d68b03af4b7a,
            0xbff8b561bc1bf23a, 0x3fc2e081312b7688, 0x3ff43ee0b97a42bc, 0x4000e5dba3f86b78,
            0xbff494a4fdd2e912, 0x3fb1b22653a55e08, 0x3fc30be364030e98, 0xbffa067376d32204,
            0xbfe649a009c86160, 0x3fd9f77a137df710, 0x40065b10dc3d55bb, 0x3fd1c3ec17290226,
            0xc00b081d76555a5e, 0x3fedb7f5a5df3d7c, 0x3fe595aa297d4444, 0xbff19b315cab5169,
            0xbff6e967a0d9b7d8, 0x400065beb2562192, 0x3febf53274b4bd9c, 0xbff4c9323e32028d,
            0xbffebe3b3d81c8c9, 0x3fe5ebbe57fcdfcb, 0xbfd2e1b5a308370e, 0xc00141903f827708,
            0x3ffbf8ba586a70c4, 0x4005945eeea64e35,
        ]),
        (10.0, &[
            0x3fd04636dd306358, 0xbffc7edf53da06cc, 0xc004673dd1e9b1a2, 0x4002a76645d94a5b,
            0xc0062713af3ca0f2, 0xc011a7793022430f, 0x40024f60418a3be1, 0xbfe57a5164703288,
            0x4000a3f0e953d32e, 0xbfe0e3e75428d5d8, 0xc00c311bcbf24324, 0xbfd33dc2677cd540,
            0xbfc00134a31f2eec, 0x3ffcd67728295918, 0xbff798fd6f5783e4, 0xc003ab464e18d298,
            0x3ff6417c277338f9, 0xbff6384569bf641a, 0x400b0b0bf7554758, 0xc01079394056c930,
            0x3ff29d3758ddcfbd, 0x400bc3ed971ed5ed, 0x3fe19a473f489644, 0x4003a0489066874f,
            0xc00321025f65d1ca, 0xc00772fd64c83173, 0x3ff06f99f4ac9dba, 0xbfc57969a91b8578,
            0x40119a073c99de84, 0x40018ab63333195b,
        ]),
        (9.0, &[
            0xbffb0d5e6a398dc0, 0xbff2cd26d76f67e4, 0xbff3ff92c687cde6, 0xbfe59f83cb6e74b3,
            0xbffaf78b12d2ebab, 0xbfe0955d8e6ad015, 0xbff1d12667030778, 0x400040b8eff3c811,
            0x3fce15840f7ece65, 0xc002e781fe94bb43, 0xbff0c44615f02a40, 0xbff9cc1d3bc0357d,
            0xbfd6773a5e6a2e7a, 0x3ffa2b0995d53a4a, 0xbfe50f4931216dc8, 0x3ffa9e6819788dae,
            0x4001d5e358c0296d, 0x3ff5da02705ff0f2, 0xc004de5976ed3067, 0xc001c13c5305fa9a,
            0xbfc98c5ac7d94e24, 0x3ff149162181613d, 0x3fe84d0f70582b28, 0xbff1b12904f908b9,
            0xbfeeefa400fcff24, 0x3ffd5a7d8b043e58, 0xbfbd58fb5e6ee56c,
        ]),
        (0.0, &[
            0x3fe6_15e6_0d42_f239, 0xbfd6_603d_c1b5_d598, 0xbfc2_3bf0_4b63_ef06, 0x3ff6_8579_cd19_caca,
            0x3ffb_09ac_aaa7_6fc9, 0x3fd3_a290_d0fa_a32e, 0xbfe6_7ea1_fbbb_bc31, 0x3fe9_f1fd_735f_4979,
            0xbffc_8f9c_8cd6_3c14, 0xbfd9_cddb_a97d_8d32, 0x3fef_6d5e_aeda_6369, 0xbfba_0513_cad5_f120,
            0xbffd_8c04_dd9c_bcd7, 0x3faa_3bdd_4bc9_2104, 0xbfe0_c575_97b9_c6e2, 0xbffa_9e68_841b_d283,
            0xbff7_80dc_62fe_69c8, 0x3ff6_427b_3aa5_c52e, 0x3fe9_900e_714f_6c1e, 0xbff1_c1c4_0bdd_60c5,
            0xbfe1_8c13_bcdf_4fd7,
        ]),
        (5.0, &[
            0xbfdc_1236_4036_2def, 0x3fdc_75f9_a63b_33da, 0x3ff3_6909_3a5a_07db, 0x3fb7_2fe7_430b_8766,
            0xbff6_cc93_0650_33dd, 0xbfd6_96db_fb68_a98d, 0x3fd9_e1ae_e529_504b, 0x3ff2_9bd0_1d6b_e372,
            0xbfa2_4750_6e99_cda6, 0xbfee_b5a7_9063_54d5, 0x3fd4_8034_03ea_d65a, 0x3ff1_157c_4eea_5942,
            0x3fd3_4fa1_810f_13b9, 0xbff1_6844_8878_8b8c, 0xbfe6_d3d4_ba82_9963, 0x3fdd_2641_08ec_b24a,
            0x3fe4_19cf_ccfd_0b61, 0xbf14_928f_a953_8000, 0xbfdb_28d1_ab05_bcc7, 0x3fe9_23fb_a7d8_f2ca,
            0x3ff5_38e0_8832_ee15, 0x3fae_4fcc_339b_fe6c, 0xbfe1_1a60_d031_d823, 0xbfe9_517f_9035_4b3e,
            0x3ff2_5784_8230_b288, 0x3ff6_a659_e7bc_f864, 0x3fc8_f1a5_aada_935d, 0xbfea_acc9_652b_56fe,
            0x3fea_dcc7_50bc_cdd7, 0x3ff4_47bd_c2b2_baca, 0x3fe1_c04b_b0e1_d162, 0xbfeb_1306_0199_dabc,
            0xbfe1_8470_7ea0_18d2, 0x3fe5_77fb_824f_baf5, 0x3fed_6829_17b7_39c8, 0x3fd6_819a_be33_4f82,
            0xbfd9_7b83_d1bc_93de,
        ]),
        (5.0, &[
            0x3fc6_f1df_2f48_f6b6, 0x3fcc_3e97_2606_dce6, 0xbf9c_9cfd_2647_b116, 0x3fb3_83b6_8ce2_e044,
            0xbfdb_68e3_822a_ba99, 0xbfb5_7fbe_7f1c_9f85, 0x3fe1_9c77_a2f4_3d75, 0x3fda_0ca0_dc1e_2b1c,
            0xbfe4_05cd_32f3_ba40, 0xbfea_6d9c_d3ba_0562, 0xbf8e_e631_0f71_1ee0, 0x3fec_1bff_66f5_1761,
            0x3fc3_760d_ef12_2220, 0xbfe2_1e8e_c9b8_43d7, 0xbfd9_a712_0d09_675c, 0x3fda_c678_5234_b3df,
            0x3fce_7521_ee24_6354,
        ]),
        (6.0, &[
            0x3ff6_adb7_2526_5b39, 0xbff8_9427_30c4_767b, 0xbfee_704f_eb0b_6eba, 0x3fb1_a0ae_fb70_0278,
            0xbff4_5c52_fd09_2bee, 0xbfe9_7ee4_53bd_5bdc, 0x4001_d4b1_49d0_e896, 0x3fd3_7506_e1ec_792a,
            0xbff1_607f_52f3_1cfc, 0x3fe9_1e79_02eb_1799, 0xbff9_6c4b_cc7a_543f, 0xbfe1_ee12_4346_99e6,
            0x4000_6b6d_1d68_ca5a, 0xbfc3_d39f_7fde_0d5c, 0xbff7_42e1_432e_6316, 0x3fe3_2c17_5aca_86d3,
            0xbffa_a463_90f0_23a0, 0xbfea_7f47_70aa_f583, 0x3ff0_0877_75c5_d164, 0xbfb9_a1c8_6cb1_2c94,
            0xbfe1_a2de_6962_51ca, 0x3fef_d9b3_b92e_77eb, 0xbfdf_95b1_1abd_16be, 0xbffb_b087_f22d_7598,
            0x3ff9_b21d_c6df_e06a, 0xbfed_8cd7_b6a3_a472, 0x3fde_9dbc_d222_eb58,
        ]),
        (7.0, &[
            0x3fd6_24f1_9ac7_5ed2, 0x3fd9_3ad1_8491_a5d0, 0x3fe2_07a4_398a_81d1, 0x3ff2_d68b_03af_4b7a,
            0xbff8_b561_bc1b_f23a, 0x3fc2_e081_312b_7688, 0x3ff4_3ee0_b97a_42bc, 0x4000_e5db_a3f8_6b78,
            0xbff4_94a4_fdd2_e912, 0x3fb1_b226_53a5_5e08, 0x3fc3_0be3_6403_0e98, 0xbffa_0673_76d3_2204,
            0xbfe6_49a0_09c8_6160, 0x3fd9_f77a_137d_f710, 0x4006_5b10_dc3d_55bb, 0x3fd1_c3ec_1729_0226,
            0xc00b_081d_7655_5a5e, 0x3fed_b7f5_a5df_3d7c, 0x3fe5_95aa_297d_4444, 0xbff1_9b31_5cab_5169,
            0xbff6_e967_a0d9_b7d8, 0x4000_65be_b256_2192, 0x3feb_f532_74b4_bd9c, 0xbff4_c932_3e32_028d,
            0xbffe_be3b_3d81_c8c9, 0x3fe5_ebbe_57fc_dfcb, 0xbfd2_e1b5_a308_370e, 0xc001_4190_3f82_7708,
            0x3ffb_f8ba_586a_70c4, 0x4005_945e_eea6_4e35, 0x3fd6_24f1_9ac7_5ed2, 0x3fd9_3ad1_8491_a5d0,
        ]),
        (0.0, &[
            0x3ff4_e234_64d9_f1a1, 0x3ffb_e4db_c5da_0144, 0x3fe2_f291_f05c_4fe0, 0x3f93_d884_3c36_4570,
            0x3ffb_6768_de0a_e847, 0xbff5_0212_10e8_4c48, 0xbfed_4176_a784_c2d3, 0x3fa7_7fe8_ca07_4160,
            0x3ff7_1b3f_da3b_d0a8, 0x3fdb_efa9_f9fc_9322, 0xc006_a06d_adeb_8689, 0x3ff0_37c8_36f7_6936,
            0x3fc9_c2eb_1b70_0d74, 0xbfd0_29eb_460d_516a, 0x3ff6_3220_929b_3900, 0x3ff6_f01c_8af2_23c3,
            0x4002_97ee_7044_4a58, 0xbffb_c3a7_6980_c761, 0xbfb5_4e68_1b9b_a920, 0x3fe3_23ca_7b9c_bb27,
        ]),
        (4.0, &[
            0x3fe8_9b35_dd9f_0dd2, 0x3fd2_39ed_6a0f_8a24, 0xbfea_69ae_8de9_5d9f, 0x3fac_54db_2fba_d994,
            0x3fea_f2eb_c9ae_66e3, 0x3ff7_56be_7704_7483, 0xbfdd_c21d_548e_60fb, 0xbfe9_ffde_cd86_dc20,
            0xbfe0_4576_aaf1_0056, 0x3fec_87b0_fe1f_f1b4, 0x3fd8_dc18_56c8_6216, 0xbfec_5dec_6219_c10a,
            0xbfbf_8788_b6a2_f774, 0x3ff2_3db9_1a0e_1f6c, 0x3ff0_b74f_74f8_e7b4, 0xbfc6_e618_14b1_720d,
            0xbff4_d87b_fff0_4836, 0xbfda_f806_7a4c_5e5e, 0x3ff0_7554_b30d_f942, 0x3fc9_5210_ba93_a888,
            0xbfd9_bd59_02ec_c513, 0xbfd5_72df_adde_d498, 0x3ff6_2292_4274_7abd, 0x3ff6_75b7_7de8_3d4d,
            0x3fb9_b809_5719_80d4, 0xbfec_a638_455d_f98a, 0xbfd2_fb17_a817_9a52,
        ]),
        (5.0, &[
            0x3ff7_7fcd_0ed9_ac96, 0x3fd2_d290_b114_b865, 0xbffa_4ca2_e14e_1f7f, 0xbfdc_5227_8551_7a93,
            0x3fe2_8c2a_d868_290c, 0x3fe3_6e13_843d_b070, 0xbff0_1da5_8af2_323a, 0xbfe4_e659_698f_1a38,
            0x3ff3_10fb_5c26_5ea4, 0x3ff2_6066_aaf0_8589, 0xbf8b_7ccd_c30f_2858, 0xbff1_aa32_df2f_de9c,
            0xbfdd_57e0_beb1_50ad, 0x3fe0_5121_d82e_77da, 0x3fa1_5e42_7ff4_80c4, 0xbfe9_3d94_bde8_66ec,
            0xbfeb_10e1_3a4a_d84d, 0x3ff2_dab6_e59a_933c, 0x3ff2_e5a1_b902_216a, 0x3fe0_6e27_03c7_19e9,
            0xbfea_c686_1edd_93fe, 0xbfce_2d27_2098_3b3a, 0x3fe6_ed61_ef63_5593, 0x3fd7_59e4_d8a3_bfc6,
            0xbfe9_141c_4c95_77a6, 0xbfe7_6c2f_a17c_95f1, 0x3feb_6e06_8f79_c6c5, 0x3ff8_f390_aa8f_81ae,
            0x3fb5_29c9_deab_578e, 0xbfef_b500_548d_2ead, 0xbfdf_e8c5_f425_10a8, 0x3fd8_3d64_026a_1743,
            0x3fd8_5cf0_1f48_b9a3, 0xbfdb_a09b_19c2_48c4, 0xbfd8_a40f_0c93_69cc, 0x3fee_2009_af2b_5fd9,
            0x3ff6_078d_b8e7_c761,
        ]),
        (3.0, &[
            0xbfe3_81b4_c660_618e, 0xbfef_e06e_a7f9_971a, 0x3fee_6d61_e16a_23a6, 0x3fd3_7549_1a24_8c4c,
            0xbfe5_34ed_99f3_2658, 0x3fa0_640c_0207_096e, 0x3fe4_2305_ffb3_5086, 0xbfe6_7d61_2f94_16de,
            0xbfe3_8d03_813d_8823, 0x3feb_1d21_19a9_91e4, 0x3fdc_7a62_8304_43d6, 0xbfe1_e4f3_154b_d85a,
            0xbfce_4f57_7cb9_2391, 0x3fe8_c4cd_8e4e_4462, 0xbfe3_9dc6_fd83_8c32, 0xbfe8_6430_f14c_9e7c,
            0x3ff8_3da2_fdcf_cc38, 0x3fe0_b880_07fd_1829, 0xbfeb_13c1_ef21_3715, 0x3fd1_7ab8_1c4a_1f52,
            0x3fe2_54c1_210f_b2cd, 0xbfe6_5bcc_fa4d_4591, 0xbfed_8c0a_8a95_b228, 0x3ff0_5624_40ea_10e7,
            0x3feb_18ac_810c_96ce, 0xbfe9_a30f_00d5_7471, 0x3fa3_9f5e_506a_a522, 0x3fe9_2510_e770_26f3,
            0xbfe2_8531_d306_16d4, 0xbfef_151f_a831_3647, 0x3fe8_4b04_a36d_bcd6, 0x3fd3_032f_5b66_75ec,
            0xbfe1_727a_b913_3c89, 0x3fe1_37ed_a95c_12a6, 0x3ff3_37df_990a_0e23, 0xbff0_4246_4c6c_d3b1,
            0xbfec_62bb_f0a0_df9d, 0x3fef_33ab_fd14_b052, 0x3fec_f66c_dec4_fd78, 0xbff0_79db_c9f8_853f,
            0x3fd5_8ac2_e5dd_217c, 0x3ff1_70bf_ee6a_0a31,
        ]),
        (5.0, &[
            0xbfd8_40a2_fce1_7d7c, 0x3fe9_6a53_2051_f005, 0x3fe1_befb_d254_3362, 0xbfc5_16ac_7540_1faa,
            0xbfe9_89b2_3bba_c779, 0xbfe7_d813_03cf_9f3e, 0x3fb0_a077_94b8_3b4c, 0x3ff1_e847_fd02_871a,
            0x3fe5_15b1_076d_e012, 0xbfdc_f9d1_5c02_87eb, 0xbfe8_7061_299c_4c63, 0xbfca_9523_467f_4f2b,
            0x3fe3_a2d1_bb4b_168c, 0x3fe7_8db8_2127_97e5, 0xbfac_93fa_6959_1460, 0xbff3_63e1_9060_6550,
            0xbfee_fb70_c104_135e, 0x3fcf_44a2_4631_5343, 0x3feb_94d9_22ab_ea98, 0x3fdd_1454_f786_d3dd,
            0xbfe2_a148_d35b_fddd, 0xbfef_7bbf_1dd5_3902, 0xbfe5_8d72_1f17_c2c0, 0x3fe7_82ce_fb6f_8131,
            0x3fe6_996b_503b_353c, 0x3fc6_e4a5_4627_29a0, 0xbfed_a62b_244f_01c7, 0xbfe9_58ee_3ad2_9bd3,
            0x3fe5_14f0_2c70_63e2, 0x3ff3_e91e_ac08_e6c8, 0x3f9a_632d_6844_91a0, 0xbfe7_1a01_8077_455d,
            0xbff4_fd90_c7bc_95ed, 0xbfd3_48c2_c47c_f716, 0x3fee_b05e_f528_f2a4, 0x3fef_861f_655e_75b1,
            0x3f7a_9187_ab50_c30c, 0xbfea_a1cc_b692_f1df, 0xbfee_4025_ec78_b71e, 0x3fdb_bc5f_4b0a_e29c,
            0x3fe5_9a1d_a9ec_6025, 0x3fe7_38a6_3234_82a5, 0xbfe3_f5bc_1094_1986, 0xbff2_93a5_4ca5_b312,
            0xbfe1_97cd_b313_1c2e, 0x3fe1_23bb_e413_4c00, 0x3ff2_6a13_d66a_bc7c, 0xbfae_729b_68a1_f894,
            0xbfea_28fe_6b77_bf78,
        ]),
    ];
    for &(expected, bits) in rows {
        let values: Vec<_> = bits.iter().copied().map(f64::from_bits).collect();
        let times: Vec<_> = (1..=bits.len()).map(|i| i as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&values), col(&times)]), expected);
    }
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.96): a regular history can exceed
/// 128 points, and representable adjacent values can still be seasonal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_seasonality_preparation_dc_j9k_96() {
    let times: Vec<_> = (0..129).map(f64::from).collect();
    let values: Vec<_> = (0..129).map(|i| if i % 2 == 0 { 11.0 } else { 9.0 }).collect();
    exact(
        call("FORECAST.ETS.SEASONALITY", vec![col(&values), col(&times)]),
        2.0,
    );
    let low = f64::from_bits(1.0_f64.to_bits() - 1);
    exact(
        call(
            "FORECAST.ETS.SEASONALITY",
            vec![col(&[1.0, low, 1.0, low, 1.0]), col(&[1.0, 2.0, 3.0, 4.0, 5.0])],
        ),
        2.0,
    );
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.817): the period-three fit
/// feeds the confidence interval at long horizons.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_period_three_confidence_dc_j9k_817() {
    let values = col(&[10.0, 12.0, 15.0, 13.0, 16.0, 19.0, 17.0, 20.0]);
    let timeline = col(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![n(36526.0), values, timeline, n(0.5), n(1.0), n(0.0)],
        ),
        f64::from_bits(0x408c_417d_46b9_072b),
    );
}

/// Touchstone (eng21, Excel 20527): between two historical timestamps the
/// forecast is anchored at the later one with the slope of the interval after
/// it (bank2 history of row target 1.5325303972943622; period two).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_historical_fractional_targets_use_the_next_interval() {
    let t = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    let y = col(&[1.9823275881758256, 2.3331159731655986, 3.6439711188652915, 4.641443873621043, 5.097678056076448]);
    for (target, expected) in [
        (1.25, 1.442160565938415),
        (1.5, 1.7756219285222303),
        (1.75, 2.109083291106046),
        (2.0, 2.442544653689861),
        (4.5, 5.39186507834005),
        (5.5, 5.955124126299383),
    ] {
        // The interval rule is Excel's; this period-two fit is still a few ULP
        // from Excel's own fitted values (dc-2u2g), so compare to 1e-14 relative.
        let got = call("FORECAST.ETS", vec![n(target), y.clone(), t.clone()]).unwrap().as_number().unwrap();
        assert!(((got - expected) / expected).abs() < 1e-14, "{target}: {got} vs {expected}");
    }
}

/// Touchstone (eng21, Excel 20527): explicit periods two and three over four
/// complete cycles use the measured cycle initialisation; Excel's selected
/// parameters and its fitted values at targets 11..15 (period two) and 11..16
/// (period three). The fitted values agree to 1e-12 relative, not yet in
/// every bit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_cycle_initialisation_periods_two_and_three() {
    let t = col(&(1..=12).map(f64::from).collect::<Vec<_>>());
    for (period, y, fitted) in [
        (2.0, vec![1.286246, 2.183696, 2.828766, 4.660762, 4.334081, 7.711319, 6.322702, 9.217424, 8.931031, 11.099961, 10.793759, 12.256886],
         vec![10.682046388815891, 12.780776673670655, 12.66415109333057, 14.762881378185334, 14.64625579784525]),
        (3.0, vec![2.059292, 2.272977, 2.389685, 3.835833, 6.520125, 5.557926, 7.373293, 8.710849, 8.102256, 10.102443, 11.183192, 11.514564],
         vec![11.591218965442193, 11.202831529058448, 13.025029933139413, 14.467451056123496, 14.07906361973975, 15.901262023820717]),
    ] {
        let y = col(&y);
        for (stat, expected) in [(1.0, 0.251), (2.0, 0.001), (3.0, 0.001)] {
            exact(call("FORECAST.ETS.STAT", vec![y.clone(), t.clone(), n(stat), n(period)]), expected);
        }
        for (i, expected) in fitted.into_iter().enumerate() {
            let target = 11.0 + i as f64;
            let got = call("FORECAST.ETS", vec![n(target), y.clone(), t.clone(), n(period)]).unwrap().as_number().unwrap();
            assert!(((got - expected) / expected).abs() < 1e-12, "{period} {target}: {got} vs {expected}");
        }
    }
}

/// Touchstone (eng21, Excel 20527): periods four and six use the pivoted
/// cycle chain (pivot p/2 - 1); Excel's parameters and three forecasts each,
/// to 1e-12 relative.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_cycle_initialisation_periods_four_and_six() {
    for (period, y, parameters, forecasts) in [
        (4.0, vec![2.035978, 2.662543, 1.81852, 4.886643, 6.182574, 6.465446, 6.040515, 7.671862, 11.040199, 9.969509, 10.265558, 12.263876, 14.754488, 14.049714, 15.090689, 15.941141],
         [0.002, 0.001, 0.5], [18.81532561872999, 18.275706622437202, 18.720974435521384]),
        (6.0, vec![0.043147, 1.828801, 2.422828, 5.265925, 3.109382, 6.60286, 6.00061, 8.59762, 7.729794, 11.707896, 10.535819, 12.753818, 12.650636, 14.062224, 15.375087, 17.212355, 16.037124, 18.028995, 18.268118, 20.320263, 20.755535, 24.038281, 23.118296, 23.947682],
         [0.002, 0.001, 0.125], [24.613996034214324, 26.575424954442116, 26.718188348677717]),
    ] {
        let count = y.len();
        let t = col(&(1..=count).map(|i| i as f64).collect::<Vec<_>>());
        let y = col(&y);
        for (stat, expected) in [1.0, 2.0, 3.0].into_iter().zip(parameters) {
            exact(call("FORECAST.ETS.STAT", vec![y.clone(), t.clone(), n(stat), n(period)]), expected);
        }
        for (i, expected) in forecasts.into_iter().enumerate() {
            let target = (count + 1 + i) as f64;
            let got = call("FORECAST.ETS", vec![n(target), y.clone(), t.clone(), n(period)]).unwrap().as_number().unwrap();
            assert!(((got - expected) / expected).abs() < 1e-12, "{period} {target}: {got} vs {expected}");
        }
    }
}

/// Excel 20527 bit-exact bank pins (dc-iuwct.47): 2p sliding-window moving-average
/// seasonal initialisation, j=0 recurrence from L0 - T0, final seasonal centring,
/// factored class-1 variance and fractional forecast-variance interpolation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_sliding_ma_j0_and_variance_interpolation() {
    let t = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    for (target, y, season, expected) in [
        // bank2-more-FORECAST.ETS-0881 (was 1440 ULP gross), explicit period 2
        (0x3fd5_4484_ce20_92a8_u64, [0x3ff1_0909_3072_ae4e_u64, 0x4003_e130_871e_32b6, 0x400a_07d6_ba9d_79b9, 0x4013_711d_ed41_69d7, 0x4017_1e35_de2c_f1fb], Some(2.0), 0xbf96_d99e_d230_3900_u64),
        // bank2-more-FORECAST.ETS-0320 (was 112 ULP)
        (0x3fb9_db39_86de_0f40, [0x3ff3_4321_3208_f454, 0x4005_c24d_60ad_4cd0, 0x400c_2b3b_2d0e_1038, 0x4011_d122_b7a8_7d1c, 0x4017_78c4_8351_5163], None, 0x3fbf_9569_887b_d670),
        // bank2-scalar-FORECAST.ETS-0700 (pre-history, distinguishes pre-centred L0 and j=0)
        (0x3fee_5874_edf9_2fe8, [0x3ff8_da33_16ba_b8f9, 0x4000_33f1_64a8_2778, 0x400e_4f69_1990_af08, 0x4011_5d2a_c380_e560, 0x4014_9e92_6dd7_9ba4], None, 0x3ff8_020f_5018_480f),
        // bank2-scalar-FORECAST.ETS-0573 (nonseasonal pre-history, distinguishes j=0 in Model::run)
        (0x3fe0_6147_de31_d092, [0x3ffe_ea96_6f4a_1f2b, 0x4005_76e5_f23e_92e7, 0x400f_5206_74f4_dbb3, 0x4012_ecfd_211b_f844, 0x4015_9f67_cb01_908e], Some(100.0), 0x3ff7_f976_aef7_707a),
    ] {
        let mut args = vec![n(f64::from_bits(target)), col(&y.map(f64::from_bits)), t.clone()];
        if let Some(s) = season {
            args.push(n(s));
        }
        exact(call("FORECAST.ETS", args), f64::from_bits(expected));
    }
    for (target, y, expected) in [
        // bank2-more-FORECAST.ETS.CONFINT-1395 (was 294 ULP without pre-centred L0 + j=0)
        (0x40ed_1da0_0000_0000_u64, [0x3ffe_97ba_73dd_5e10_u64, 0x4000_bad7_6161_cd2e, 0x400e_d669_50cb_bf0b, 0x4010_282d_4e8b_7c6f, 0x4017_4bbc_95f8_209b], 0x405d_0641_641b_ae9a_u64),
        // bank2-scalar-FORECAST.ETS.CONFINT-0780 (integer horizon, factored variance)
        (0x40e3_f940_0000_0000, [0x3ff3_e726_d6c1_bbbc, 0x4002_f9c0_034c_2c79, 0x400d_b346_9592_6f91, 0x4010_47e9_e882_3f43, 0x4015_1fee_db02_76f4], 0x40a4_4090_6fc0_36fa),
        // bank2-more-FORECAST.ETS.CONFINT-0600 (nonseasonal fractional horizon variance lerp)
        (0x4074_183c_9600_fab0, [0x3ffc_7a54_f53a_a6b2, 0x4007_fc1f_06e0_833e, 0x4009_6eb9_65f6_b0a8, 0x4010_c304_cac5_25ac, 0x4017_0c42_d0ed_4483], 0x4001_8313_26c7_6297),
        // bank2-more-FORECAST.ETS.CONFINT-0960 (seasonal fractional horizon variance lerp)
        (0x4064_efd9_c96c_cf38, [0x3ff3_406e_e300_82d6, 0x4002_2cc2_01ec_9c98, 0x400d_3608_dfaf_7662, 0x4010_96a4_e72b_a88e, 0x4016_406e_b788_b284], 0x4007_85f1_0bca_27ce),
    ] {
        exact(
            call("FORECAST.ETS.CONFINT", vec![n(f64::from_bits(target)), col(&y.map(f64::from_bits)), t.clone()]),
            f64::from_bits(expected),
        );
    }
}

/// Excel 16.0.20527 (dc-iuwct.59): GAMMAINV shares GAMMA.INV's 105-trial tolerance cap
/// and AS 91 power_seed sum order, eliminating all 16 structural and 148 of 150 gross rows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_iuwct_59_gammainv_structural_and_gross_alias_parity() {
    for name in ["GAMMAINV", "GAMMA.INV"] {
        // ax2/gamma-halley-answers.jsonl $[10075] (structural -> #NUM!)
        assert_eq!(
            call(
                name,
                vec![
                    n(f64::from_bits(0x3fefa4e36c3bdd1e)),
                    n(f64::from_bits(0x3f99ce075f6fd220)),
                    n(1.0),
                ],
            ),
            Ok(CalcValue::error(calc_value::WorksheetErrorCode::Num)),
        );
        // ax2/gamma-halley-answers.jsonl $[9894] (structural -> finite, bit-exact),
        // $[9967] (58,578 ULP -> 0 ULP), ax2/gamma-round2 $[794] (3,975 ULP -> 0 ULP).
        for (p_bits, a_bits, expected) in [
            (0x3fefef942c5c3563_u64, 0x3f91b71758e21965_u64, 0x3ff6aa4ac43db371_u64),
            (0x3fefe649f7ff93f5_u64, 0x3f9374bc6a7ef9db_u64, 0x3ff2fedf3efed5cf_u64),
            (0x3feffec79e1d4427_u64, 0x3f18361fa517d270_u64, 0x3fc031781eeafa73_u64),
        ] {
            exact(
                call(
                    name,
                    vec![
                        n(f64::from_bits(p_bits)),
                        n(f64::from_bits(a_bits)),
                        n(1.0),
                    ],
                ),
                f64::from_bits(expected),
            );
        }
    }
}

/// Excel 16.0.20527.20196 (dc-iuwct.62 / dc-j9k.69): all 9 gross `intercept_se` rows from
/// `sx1/run2-regression-variance-intercept_se.json` (previously 27.7B..97.2B ULP off due to
/// SSE2 `f64::sqrt` instead of `excel_sqrt_staged` at QR step `j = 2`) now match bit-exactly.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_iuwct_62_linest_gross_intercept_se_rows_match_excel() {
    let y_unit = [
        f64::from_bits(0x3fe8_0000_0000_0000),
        f64::from_bits(0x4012_0000_0000_0000),
        f64::from_bits(0x3ff4_0000_0000_0000),
        f64::from_bits(0x4016_0000_0000_0000),
    ];
    let y = col(&y_unit.repeat(4));
    let cases: [(usize, [[u64; 2]; 4], u64); 9] = [
        (
            337,
            [
                [0xc02a_0000_0000_0000, 0xc03a_0000_8000_0000],
                [0xc026_0000_0000_0000, 0xc036_0000_8000_0000],
                [0xc02a_0000_0000_0000, 0xc039_ffff_8000_0000],
                [0xc026_0000_0000_0000, 0xc035_ffff_8000_0000],
            ],
            0x3fda_b7b2_267b_1fb0,
        ),
        (
            338,
            [
                [0xc018_0000_0000_0000, 0xc028_0001_0000_0000],
                [0xc010_0000_0000_0000, 0xc020_0001_0000_0000],
                [0xc018_0000_0000_0000, 0xc027_ffff_0000_0000],
                [0xc010_0000_0000_0000, 0xc01f_fffe_0000_0000],
            ],
            0x3fc6_a087_c5d5_84f3,
        ),
        (
            340,
            [
                [0xc000_0000_0000_0000, 0xc010_0002_0000_0000],
                [0x0000_0000_0000_0000, 0xbee0_0000_0000_0000],
                [0xc000_0000_0000_0000, 0xc00f_fffc_0000_0000],
                [0x0000_0000_0000_0000, 0x3ee0_0000_0000_0000],
            ],
            0x3fa9_1a4e_51e8_7492,
        ),
        (
            341,
            [
                [0xbfe0_0000_0000_0000, 0xbff0_0008_0000_0000],
                [0x3ff8_0000_0000_0000, 0x4007_fffc_0000_0000],
                [0xbfe0_0000_0000_0000, 0xbfeffff0_0000_0000],
                [0x3ff8_0000_0000_0000, 0x4008_0004_0000_0000],
            ],
            0x3fa3_d872_7d4c_8078,
        ),
        (
            342,
            [
                [0x0000_0000_0000_0000, 0xbee0_0000_0000_0000],
                [0x4000_0000_0000_0000, 0x400f_fffc_0000_0000],
                [0x0000_0000_0000_0000, 0x3ee0_0000_0000_0000],
                [0x4000_0000_0000_0000, 0x4010_0002_0000_0000],
            ],
            0x3fa9_1a4e_51e8_7492,
        ),
        (
            344,
            [
                [0x4010_0000_0000_0000, 0x401f_fffe_0000_0000],
                [0x4018_0000_0000_0000, 0x4027_ffff_0000_0000],
                [0x4010_0000_0000_0000, 0x4020_0001_0000_0000],
                [0x4018_0000_0000_0000, 0x4028_0001_0000_0000],
            ],
            0x3fc6_a087_c5d5_84f3,
        ),
        (
            345,
            [
                [0x4026_0000_0000_0000, 0x4035_ffff_8000_0000],
                [0x402a_0000_0000_0000, 0x4039_ffff_8000_0000],
                [0x4026_0000_0000_0000, 0x4036_0000_8000_0000],
                [0x402a_0000_0000_0000, 0x403a_0000_8000_0000],
            ],
            0x3fda_b7b2_267b_1fb0,
        ),
        (
            348,
            [
                [0x4010_0000_0000_0000, 0x4020_0003_0000_0000],
                [0x4018_0000_0000_0000, 0x4028_0003_0000_0000],
                [0x4010_0000_0000_0000, 0x4020_0005_0000_0000],
                [0x4018_0000_0000_0000, 0x4028_0005_0000_0000],
            ],
            0x3fcc_c239_cac7_63fc,
        ),
        (
            349,
            [
                [0xc018_0000_0000_0000, 0xc028_0005_0000_0000],
                [0xc010_0000_0000_0000, 0xc020_0005_0000_0000],
                [0xc018_0000_0000_0000, 0xc028_0003_0000_0000],
                [0xc010_0000_0000_0000, 0xc020_0003_0000_0000],
            ],
            0x3fcc_c239_cac7_63fc,
        ),
    ];
    for (row_idx, x_unit, want) in cases {
        let x_rows: Vec<Vec<f64>> = (0..16)
            .map(|i| vec![f64::from_bits(x_unit[i % 4][0]), f64::from_bits(x_unit[i % 4][1])])
            .collect();
        let result = call("LINEST", vec![y.clone(), arr(x_rows), b(true), b(true)])
            .expect("LINEST result");
        let grid = result.as_array().expect("LINEST statistics array");
        let got = grid.get(1, 2).expect("intercept_se cell [2, 3]");
        assert_eq!(
            got.as_number().expect("numeric intercept_se").to_bits(),
            want,
            "intercept_se[{row_idx}]"
        );
    }
}

/// Excel 16.0.20527 (dc-j9k.84 / cb14): unified AS 109 / bratio beta inverse and tiny-shape
/// substrate covering:
/// 1. Direct `beta_dist_kernel` Newton evaluation without `gamma_limit` diversion (dc-j9k.55).
/// 2. Unified `base <= 0` midpoint `0.5`, `700`-trial `best_err <= 1e-12 * p` publication
///    (dc-ymjf.2.47), `a < 1 || b < 1` subnormal `x*(1-x)*density` zeroing (dc-ymjf.2.38.2),
///    and natural `#NUM!` without hardcoded bounding boxes in `distributions.rs`.
/// 3. Subnormal `LowerPower` `xb = flush_subnormal(x0 * b0)` split in `bratio` (dc-ymjf.2.38).
/// 4. Removal of `bratio_fpser`/`bratio_apser` and the tiny-`b` bounding box (dc-j9k.45).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_84_cb14_unified_beta_inverse_and_tiny_shape_substrate() {
    // 1. No gamma_limit diversion in beta_newton_lower (cb14 unseen holdout h1-glim).
    for (name, p, a, b, want) in [
        ("BETA.INV", 0x3fb6666666666666_u64, 0x3fb5c28f5c28f5c3_u64, 0x440a000000000000_u64, 0x393294e2865874db_u64),
        ("BETAINV",  0x3fb6666666666666,     0x3fb5c28f5c28f5c3,     0x440a000000000000,     0x393294e2865874db),
        ("BETA.INV", 0x3fc8a3d70a3d70a4,     0x3fc28f5c28f5c28f,     0x4592000000000000,     0x393b2f4a8d29c7ea),
        ("BETA.INV", 0x3fd4000000000000,     0x3fce147ae147ae14,     0x477c000000000000,     0x37e640cc78a28a83),
        ("BETA.INV", 0x3cf52abb27830526,     0x3fe2666666666666,     0x4544000000000000,     0x35687546b10f1983),
        ("BETAINV",  0x3b0c0c0d5ece020c,     0x3fe7333333333333,     0x46dc000000000000,     0x3241ee0054ed7fab),
        ("BETA.INV", 0x3f9916872b020c4a,     0x3fc8f5c28f5c28f6,     0x44a4cccccccccccd,     0x3977937e32bd043d),
        ("BETA.INV", 0x3fb147ae147ae148,     0x3fd23d70a3d70a3d,     0x45eb333333333333,     0x39109ef3f56fd660),
    ] {
        exact(
            call(name, vec![n(f64::from_bits(p)), n(f64::from_bits(a)), n(f64::from_bits(b))]),
            f64::from_bits(want),
        );
    }

    // 2a. base <= 0 !x.is_finite() -> 0.5 and 700-trial exhaustion best_err <= 1e-12 * p_work
    //     (cb14 unseen holdout h2-mid, h3-sym, h3-asym).
    for (name, p, a, b, lo_hi, want) in [
        ("BETA.INV", 0x3fe0000000000000_u64, 0x2f58a9ac84b164ae_u64, 0x2f58a9ac84b164ae_u64, None, Some(0x3fe0000000000000_u64)),
        ("BETAINV",  0x3fdffffffffff1ed,     0x2f58a9ac84b164ae,     0x2f58a9ac84b164ae,     Some((0xc008000000000000, 0x4022000000000000)), Some(0x4008000000000000)),
        ("BETA.INV", 0x3fe0000000000709,     0x3286bf5935fdfc4c,     0x3286bf5935fdfc4c,     Some((0x4010000000000000, 0x4028000000000000)), Some(0x4020000000000000)),
        ("BETA.INV", 0x3fcffffffffff1ed,     0x3075b605314ad5c2,     0x305cf2b1970e7258,     None, Some(0x3fe0000000000000)),
        ("BETAINV",  0x3fe8000000000385,     0x3075b605314ad5c2,     0x305cf2b1970e7258,     Some((0xc024000000000000, 0x4000000000000000)), None),
        ("BETA.INV", 0x3fdfffffffffdddf,     0x2e6483bbbe8fbccf,     0x2e6483bbbe8fbccf,     None, Some(0x3fe0000000000000)),
        ("BETA.INV", 0x3fdfffffffffdbc3,     0x2e6483bbbe8fbccf,     0x2e6483bbbe8fbccf,     None, None),
        ("BETAINV",  0x3fe0000000001110,     0x2e6483bbbe8fbccf,     0x2e6483bbbe8fbccf,     None, Some(0x3fe0000000000000)),
        ("BETAINV",  0x3fe000000000121f,     0x2e6483bbbe8fbccf,     0x2e6483bbbe8fbccf,     None, None),
        ("BETA.INV", 0x3fe8000000000818,     0x327288f35b66a7a7,     0x328bcd6d0919fb7a,     None, Some(0x3fe0000000000000)),
        ("BETAINV",  0x3fe7fffffffff7e8,     0x327288f35b66a7a7,     0x328bcd6d0919fb7a,     None, Some(0x3eb0c6f7a0b80000)),
        ("BETA.INV", 0x3fe8000000000980,     0x327288f35b66a7a7,     0x328bcd6d0919fb7a,     None, None),
        ("BETA.INV", 0x3fd000000000102f,     0x328bcd6d0919fb7a,     0x327288f35b66a7a7,     Some((0xc000000000000000, 0x4020000000000000)), Some(0x401ffffd60e94ee4)),
        ("BETAINV",  0x3fcfffffffffdfa1,     0x328bcd6d0919fb7a,     0x327288f35b66a7a7,     Some((0xc000000000000000, 0x4020000000000000)), Some(0x4008000000000000)),
        ("BETA.INV", 0x3fd0000000001300,     0x328bcd6d0919fb7a,     0x327288f35b66a7a7,     Some((0xc000000000000000, 0x4020000000000000)), None),
    ] {
        let mut args = vec![n(f64::from_bits(p)), n(f64::from_bits(a)), n(f64::from_bits(b))];
        if let Some((lo, hi)) = lo_hi {
            args.push(n(f64::from_bits(lo)));
            args.push(n(f64::from_bits(hi)));
        }
        match want {
            Some(bits) => exact(call(name, args), f64::from_bits(bits)),
            None => error(call(name, args), Num),
        }
    }

    // 2b. Tiny-second-shape midpoint publication when x*(1-x)*density flushes subnormal
    //     for a < 1 || b < 1 (cb14 probe1 q4-eb100 & unseen holdout h2-brc).
    for (name, p, a, b, lo_hi, want) in [
        ("BETA.INV", 0x3fd142e8aa838d27_u64, 0x4076d00000000000_u64, 0x16ccc28cd3b63796_u64, None, Some(0x3fe0000000000000_u64)),
        ("BETA.INV", 0x3fd142e8aa838d27,     0x4076d00000000000,     0x16de32ad77e5ba5e,     None, Some(0x3fe0000000000000)),
        ("BETA.INV", 0x3fd142e8aa838d27,     0x4076d00000000000,     0x16e0897760225ff6,     None, None),
        ("BETA.INV", 0x3fcb851eb851eb85,     0x4075400000000000,     0x1544cccccccccbac,     None, Some(0x3fe0000000000000)),
        ("BETAINV",  0x3fcb851eb851eb85,     0x4075400000000000,     0x1544cccccccccbac,     None, Some(0x3fe0000000000000)),
        ("BETA.INV", 0x3fd570a3d70a3d71,     0x4078600000000000,     0x1864cccccccccc82,     Some((0xc010000000000000, 0x4028000000000000)), Some(0x4010000000000000)),
        ("BETAINV",  0x3fd570a3d70a3d71,     0x4078600000000000,     0x1864cccccccccc82,     Some((0xc010000000000000, 0x4028000000000000)), Some(0x4010000000000000)),
    ] {
        let mut args = vec![n(f64::from_bits(p)), n(f64::from_bits(a)), n(f64::from_bits(b))];
        if let Some((lo, hi)) = lo_hi {
            args.push(n(f64::from_bits(lo)));
            args.push(n(f64::from_bits(hi)));
        }
        match want {
            Some(bits) => exact(call(name, args), f64::from_bits(bits)),
            None => error(call(name, args), Num),
        }
    }

    // 3. Subnormal LowerPower seed xb = flush_subnormal(x0 * b0) split in bratio
    //    (cb14 probe1 q2-bsweep & unseen holdout h5-xb / h5-b1).
    for (name, p, a, b, lo_hi, want) in [
        ("BETA.INV", 0x3fdf5c28f5c28f5c_u64, 0x3f50624dd2f1a9fc_u64, 0x3fefffffffffffff_u64, None, Some(0x0000000000000000_u64)),
        ("BETA.INV", 0x3fdf5c28f5c28f5c,     0x3f50624dd2f1a9fc,     0x3ff0000000000000,     None, Some(0x0000000000000000)),
        ("BETA.INV", 0x3fdf5c28f5c28f5c,     0x3f50624dd2f1a9fc,     0x3ff0000000000001,     None, None),
        ("BETA.INV", 0x3fde6e3b6d703c71,     0x3f513404ea4a8c15,     0x4004000000000000,     None, None),
        ("BETA.INV", 0x3fde6e3b6d703c92,     0x3f513404ea4a8c15,     0x4004000000000000,     None, Some(0x0000000000000000)),
        ("BETA.INV", 0x3fe0c8e24947e1e0,     0x4004000000000000,     0x3f513404ea4a8c15,     None, None),
        ("BETAINV",  0x3fe0c8e24947e19f,     0x4004000000000000,     0x3f513404ea4a8c15,     None, Some(0x3ff0000000000000)),
        ("BETA.INV", 0x3fc245ef6af1a73f,     0x3f66872b020c49ba,     0x4030000000000000,     Some((0xc014000000000000, 0x4014000000000000)), None),
        ("BETA.INV", 0x3fc245ef6af1a760,     0x3f66872b020c49ba,     0x4030000000000000,     Some((0xc014000000000000, 0x4014000000000000)), Some(0xc014000000000000)),
        ("BETAINV",  0x3fdf333333333333,     0x3f508c3f3e0370ce,     0x3ff0000000000000,     None, Some(0x0000000000000000)),
        ("BETAINV",  0x3fdf333333333333,     0x3f508c3f3e0370ce,     0x3ff0000000000001,     None, None),
    ] {
        let mut args = vec![n(f64::from_bits(p)), n(f64::from_bits(a)), n(f64::from_bits(b))];
        if let Some((lo, hi)) = lo_hi {
            args.push(n(f64::from_bits(lo)));
            args.push(n(f64::from_bits(hi)));
        }
        match want {
            Some(bits) => exact(call(name, args), f64::from_bits(bits)),
            None => error(call(name, args), Num),
        }
    }

    // 4. Removal of bratio_fpser / bratio_apser and tiny-b bounding box
    //    (cb14 probe1 q4-apser & unseen holdout h6-noap / h6-nofp).
    for (name, x, a, b, lo_hi, want) in [
        ("BETA.DIST", 0x3fec000000000000_u64, 0x3fd0000000000000_u64, 0x36cb15789abcdef0_u64, None, 0x397738d157589634_u64),
        ("BETA.DIST", 0x3fec000000000000,     0x4008000000000000,     0x36cb15789abcdef0,     None, 0x397015c1bbc3afb4),
        ("BETA.DIST", 0x3fea000000000000,     0x3fd6666666666666,     0x3827d1dc29f529c8,     None, 0x39550d5bbeef7679),
        ("BETADIST",  0x3fea000000000000,     0x3fd6666666666666,     0x3827d1dc29f529c8,     None, 0x39550d5bbeef7679),
        ("BETA.DIST", 0x4004a3d70a3d70a4,     0x4013000000000000,     0x2d70e84b465ecbc6,     Some((0xbff0000000000000, 0x4008000000000000)), 0x397606d17e9762b8),
        ("BETA.DIST", 0x3fb0000000000000,     0x3fc3333333333333,     0x36aed41bdd0ad013,     None, 0x36d117a65899fa26),
        ("BETADIST",  0x3fb0000000000000,     0x3fc3333333333333,     0x36aed41bdd0ad013,     None, 0x36d117a65899fa26),
        ("BETA.DIST", 0x0010000000000000,     0x3fd199999999999a,     0x350f6a895e8456c2,     None, 0x239b96580910cf60),
        ("BETADIST",  0x3fec000000000000,     0x3fed70a3d70a3d71,     0x3308063ce2a70ec2,     Some((0x0000000000000000, 0x4010000000000000)), 0x32ecf954ce3336d0),
    ] {
        let mut args = vec![n(f64::from_bits(x)), n(f64::from_bits(a)), n(f64::from_bits(b))];
        if name == "BETA.DIST" {
            args.push(f1_support::b(true));
        }
        if let Some((lo, hi)) = lo_hi {
            args.push(n(f64::from_bits(lo)));
            args.push(n(f64::from_bits(hi)));
        }
        exact(call(name, args), f64::from_bits(want));
    }
}

/// Excel 16.0.20527 (dc-iuwct.51): LowerEndpoint damped-Newton step `(factor * df) / density`
/// and small-shape `beta_density_at` TwoSum exponent accumulation for `a < 1 || b < 1`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_iuwct_51_beta_lower_endpoint_and_small_shape_bup_bgrat_exact() {
    // 1. Gross LowerEndpoint $[7] (alias_7, previously 258,048 ULP) and ww2-b003 (previously
    //    -18,272 ULP), plus all ig5 (dc-iuwct.51-BETA.INV.json) and cb14 (b1-00..04) b=1 controls.
    for (name, p, a, b, want) in [
        // alias_7 ($[7])
        ("BETA.INV", 0x3e88a7338c2c15fb_u64, 0x3f894d4606760df7_u64, 0x3f91c3f4398310c2_u64, 0x1ffac33bbe071000_u64),
        ("BETAINV",  0x3e88a7338c2c15fb,     0x3f894d4606760df7,     0x3f91c3f4398310c2,     0x1ffac33bbe071000),
        // ww2-b003
        ("BETA.INV", 0x36a0000000000000,     0x3fc0000000000000,     0x3f9f1e29b6b2af14,     0x2092e4d14ab15c68),
        ("BETAINV",  0x36a0000000000000,     0x3fc0000000000000,     0x3f9f1e29b6b2af14,     0x2092e4d14ab15c68),
        // ig5 b=1 controls
        ("BETA.INV", 0x16687e92154ef7ac,     0x3fe0000000000000,     0x3ff0000000000000,     0x20ac572b87d36f98),
        ("BETA.INV", 0x20ca2fe76a3f9475,     0x3fd8000000000000,     0x3ff0000000000000,     0x2092e4c7afe24340),
        ("BETA.INV", 0x2b2bff2ee48e0530,     0x3fc0000000008000,     0x3ff0000000000000,     0x2092e4c7b2b06760),
        ("BETA.INV", 0x2b2bff2ee48e0530,     0x3fbfffffffff0000,     0x3ff0000000000000,     0x2092e4c7ad146020),
        ("BETA.INV", 0x20ca2fe76a3f9475,     0x3fd8000431bde82d,     0x3ff0000000000000,     0x2092f47d455f3d00),
        ("BETA.INV", 0x20ca2fe76a3f9475,     0x3fd7fffbce4217d3,     0x3ff0000000000000,     0x2092d51f04084ae8),
        // cb14 b=1 controls (b1-00..04)
        ("BETA.INV", 0x26f0000000000000,     0x3fd5555555555556,     0x3ff0000000000000,     0x2086500000000000),
        ("BETA.INV", 0x26f0000000000000,     0x3fd5555555555600,     0x3ff0000000000000,     0x1fe1600000000000),
        ("BETA.INV", 0x26f0000000000000,     0x3fd5555555559bb3,     0x3ff0000000000000,     0x1f95310000000000),
        ("BETA.INV", 0x26f0000000000000,     0x3fd5555560000000,     0x3ff0000000000000,     0x1f70c6f744000000),
        ("BETA.INV", 0x26f0000000000000,     0x3fd5558000000000,     0x3ff0000000000000,     0x20b0c2c66c160000),
    ] {
        exact(
            call(
                name,
                vec![
                    n(f64::from_bits(p)),
                    n(f64::from_bits(a)),
                    n(f64::from_bits(b)),
                ],
            ),
            f64::from_bits(want),
        );
    }

    // 2. Small-shape BETA.DIST(FALSE) TwoSum witnesses (previously off under excel_exp_running).
    for (x, a, b, want) in [
        (0x3ed3ae194e5d7827_u64, 0x3fe0000000000000_u64, 0x4054c00000000000_u64, 0x40a280d95d81fc71_u64),
        (0x3feffffde7210be9,     0x3fab37d6d5b62db4,     0x2caad073096dd14e,     0x2de992748b5f753b),
        (0x3feffffde7210be9,     0x3fcd471b52759270,     0x30ff10ad44d18f65,     0x323da044fd4c19c0),
    ] {
        exact(
            call(
                "BETA.DIST",
                vec![
                    n(f64::from_bits(x)),
                    n(f64::from_bits(a)),
                    n(f64::from_bits(b)),
                    f1_support::b(false),
                ],
            ),
            f64::from_bits(want),
        );
    }

    // 3. The $[6] (alias_6) Newton trajectory. Its iteration 1 CDF sat +1 ULP above Excel under
    //    the extended forward twenty-step sum and amplified across 81 catastrophic-cancellation
    //    steps; with dc-j9k.55's binary64 Horner sum (lb1) the CDF and the root are Excel's.
    exact(
        call(
            "BETA.DIST",
            vec![
                n(f64::from_bits(0x3e50e6ec4e3332c0)),
                n(f64::from_bits(0x3f7120226a7e99dd)),
                n(f64::from_bits(0x3f9f1e28d638730c)),
                f1_support::b(true),
            ],
        ),
        f64::from_bits(0x3fea196f31880203),
    );
    for name in ["BETA.INV", "BETAINV"] {
        exact(
            call(
                name,
                vec![
                    n(f64::from_bits(0x3e833184a7ea4652)),
                    n(f64::from_bits(0x3f7120226a7e99dd)),
                    n(f64::from_bits(0x3f9f1e28d638730c)),
                ],
            ),
            f64::from_bits(0x1ffeb1641b0fe800),
        );
    }
}

/// Excel 16.0.20527.20196 (dc-ymjf.2.154, frozen Touchstone proofs SHA-256 9614eed5, 8afdac85,
/// fd2b2800, 848245d9): extreme-count non-compensation overflows in `POISSON`/`POISSON.DIST`
/// and `GAMMA.DIST`/`GAMMADIST`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ymjf_2_154_poisson_and_gamma_extreme_count_overflows() {
    let m_below_11 = f64::from_bits(0x3ff1_9999_9999_9999);
    let m_exact_11 = f64::from_bits(0x3ff1_9999_9999_999a);
    let a_edge_lo = f64::from_bits(0x79b4_484b_feeb_c29f); // DBL_MAX * 1e-30 (a / 1e-30 finite)
    let a_edge_hi = f64::from_bits(0x79b4_484b_feeb_c2a0); // +1 ULP (a / 1e-30 == +Inf)

    // 1. Strict x < 1.1 && a / 1e-30 == +Inf boundary in gratio (exact 1-ULP edge).
    for name in ["POISSON.DIST", "POISSON"] {
        exact(call(name, vec![n(a_edge_lo), n(1.0), f1_support::b(false)]), 0.0);
        exact(call(name, vec![n(a_edge_lo), n(1.0), f1_support::b(true)]), 1.0);
        exact(call(name, vec![n(a_edge_hi), n(1.0), f1_support::b(false)]), 0.0);
        error(call(name, vec![n(a_edge_hi), n(1.0), f1_support::b(true)]), Num);
        // Bead cases: x = 1e300, 1e305 with mean in {0.5, 0.75, 1.0} (FALSE=0, TRUE=#NUM!)
        // and x = 1e305, mean = 1.1 (FALSE=0, TRUE=1).
        for x in [1e300_f64, 1e305_f64] {
            for m in [0.5_f64, 0.75, 1.0] {
                exact(call(name, vec![n(x), n(m), f1_support::b(false)]), 0.0);
                error(call(name, vec![n(x), n(m), f1_support::b(true)]), Num);
            }
        }
        exact(call(name, vec![n(1e305), n(m_exact_11), f1_support::b(false)]), 0.0);
        exact(call(name, vec![n(1e305), n(m_exact_11), f1_support::b(true)]), 1.0);
        // Strict < 1.1 boundary at x = 1e295 (0x3ff1999999999999 vs 0x3ff199999999999a).
        exact(call(name, vec![n(1e295), n(m_below_11), f1_support::b(false)]), 0.0);
        error(call(name, vec![n(1e295), n(m_below_11), f1_support::b(true)]), Num);
        exact(call(name, vec![n(1e295), n(m_exact_11), f1_support::b(false)]), 0.0);
        exact(call(name, vec![n(1e295), n(m_exact_11), f1_support::b(true)]), 1.0);
        // Tiny mean (l = mean / a == 0 in binary64) does not bypass gratio or compensation #NUM!.
        error(call(name, vec![n(1e250), n(1e-100), f1_support::b(false)]), Num);
        error(call(name, vec![n(1e250), n(1e-100), f1_support::b(true)]), Num);
        let a250_neg = f64::from_bits(1e250_f64.to_bits() + 1);
        exact(call(name, vec![n(a250_neg), n(1e-100), f1_support::b(false)]), 0.0);
        exact(call(name, vec![n(a250_neg), n(1e-100), f1_support::b(true)]), 1.0);
    }
    for name in ["GAMMA.DIST", "GAMMADIST"] {
        exact(call(name, vec![n(1.0), n(a_edge_lo), n(1.0), f1_support::b(true)]), 0.0);
        error(call(name, vec![n(1.0), n(a_edge_hi), n(1.0), f1_support::b(true)]), Num);
        exact(call(name, vec![n(m_below_11), n(1e295), n(1.0), f1_support::b(false)]), 0.0);
        error(call(name, vec![n(m_below_11), n(1e295), n(1.0), f1_support::b(true)]), Num);
        exact(call(name, vec![n(m_exact_11), n(1e295), n(1.0), f1_support::b(true)]), 0.0);
        // Scaled y = x / beta < 1.1 vs >= 1.1.
        error(call(name, vec![n(2.0), n(1e295), n(2.0), f1_support::b(true)]), Num);
        exact(call(name, vec![n(2.2), n(1e295), n(2.0), f1_support::b(true)]), 0.0);
    }

    // 2. Loader deviance x * ln(x / lambda) overflow (exact 1-ULP edges across m = 2, 1e100, 1e200).
    for (m, lo_bits, hi_bits) in [
        (2.0_f64, 0x7f57_523e_3f25_3287_u64, 0x7f57_523e_3f25_3288_u64),
        (1e100,   0x7f61_4e50_07a7_5011,     0x7f61_4e50_07a7_5012),
        (1e200,   0x7f70_cd81_b34e_8ae7,     0x7f70_cd81_b34e_8ae8),
    ] {
        let x_lo = f64::from_bits(lo_bits);
        let x_hi = f64::from_bits(hi_bits);
        for name in ["POISSON.DIST", "POISSON"] {
            exact(call(name, vec![n(x_lo), n(m), f1_support::b(false)]), 0.0);
            exact(call(name, vec![n(x_lo), n(m), f1_support::b(true)]), 1.0);
            error(call(name, vec![n(x_hi), n(m), f1_support::b(false)]), Num);
            error(call(name, vec![n(x_hi), n(m), f1_support::b(true)]), Num);
        }
        for name in ["GAMMA.DIST", "GAMMADIST"] {
            exact(call(name, vec![n(m), n(x_lo), n(1.0), f1_support::b(false)]), 0.0);
            exact(call(name, vec![n(m), n(x_lo), n(1.0), f1_support::b(true)]), 0.0);
            error(call(name, vec![n(m), n(x_hi), n(1.0), f1_support::b(false)]), Num);
            error(call(name, vec![n(m), n(x_hi), n(1.0), f1_support::b(true)]), Num);
        }
    }
    for name in ["POISSON.DIST", "POISSON"] {
        error(call(name, vec![n(1e306), n(2.0), f1_support::b(false)]), Num);
        error(call(name, vec![n(1e306), n(2.0), f1_support::b(true)]), Num);
        exact(call(name, vec![n(1e306), n(1e300), f1_support::b(false)]), 0.0);
        exact(call(name, vec![n(1e306), n(1e300), f1_support::b(true)]), 1.0);
    }

    // 3. Loader 2 * pi * x overflow boundary (0x7fc45f306dc9c882 vs 0x7fc45f306dc9c883):
    //    #NUM! in POISSON(.DIST) and #DIV/0! in GAMMA(.DIST) PDF.
    let x_2pi_lo = f64::from_bits(0x7fc4_5f30_6dc9_c882);
    let x_2pi_hi = f64::from_bits(0x7fc4_5f30_6dc9_c883);
    for name in ["POISSON.DIST", "POISSON"] {
        exact(
            call(name, vec![n(x_2pi_lo), n(x_2pi_lo), f1_support::b(false)]),
            f64::from_bits(0x1ff0_0000_0000_0000),
        );
        error(call(name, vec![n(x_2pi_hi), n(x_2pi_hi), f1_support::b(false)]), Num);
        error(call(name, vec![n(2.9e307), n(1e307), f1_support::b(false)]), Num);
        exact(call(name, vec![n(1e307), n(1e300), f1_support::b(false)]), 0.0);
    }
    for name in ["GAMMA.DIST", "GAMMADIST"] {
        error(
            call(name, vec![n(x_2pi_hi), n(x_2pi_hi), n(1.0), f1_support::b(false)]),
            Div0,
        );
        error(
            call(name, vec![n(1e307), n(2.9e307), n(1.0), f1_support::b(false)]),
            Div0,
        );
        error(
            call(name, vec![n(2.0), n(1e308), n(1.0), f1_support::b(false)]),
            Div0,
        );
    }
}

/// Excel 16.0.20625 (Touchstone, dc-j9k.703): the cumulative Poisson is Q(x + 1, mean), whose
/// regularised gamma is #NUM! once mean / (x + 1) exceeds 2^1022 (x = 1: mean above 2^1023,
/// x = 2: mean above 1.5 * 2^1023, ULP-exact; x >= 3 cannot reach it). The density never errors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_703_poisson_cumulative_mean_over_shape_edge_is_num() {
    let t = f64::from_bits(0x7fe0_0000_0000_0000); // 2^1023
    let above = |v: f64| f64::from_bits(v.to_bits() + 1);
    for name in ["POISSON.DIST", "POISSON"] {
        let cdf = |x: f64, m: f64| call(name, vec![n(x), n(m), f1_support::b(true)]);
        error(cdf(1.0, above(t)), Num);
        error(cdf(1.0, f64::MAX), Num);
        error(cdf(2.0, above(1.5 * t)), Num);
        exact(cdf(3.0, f64::MAX), 0.0);
        exact(cdf(0.0, f64::MAX), 0.0);
        exact(call(name, vec![n(1.0), n(f64::MAX), f1_support::b(false)]), 0.0);
    }
    for name in ["GAMMA.DIST", "GAMMADIST"] {
        let cdf = |x: f64, a: f64| call(name, vec![n(x), n(a), n(1.0), f1_support::b(true)]);
        error(cdf(1.7e308, 2.0), Num);
        error(cdf(1.7e308, 1.5), Num);
        exact(cdf(1.7e308, 4.0), 1.0);
        exact(cdf(8.9e307, 2.0), 1.0);
        // Up to a shape of 1.1 the Poisson prefactor is the compensated exponential: #NUM! only once
        // its dropped part a LN(x) passes LN(DBL_MAX) (lane fxd1, 2026-12-12, fuzz seed 1212841).
        let near_one = |k: i32| 1.0 + 2.0_f64.powi(k);
        exact(cdf(1.7e308, 1.0 + f64::EPSILON), 1.0);
        exact(cdf(t, near_one(-10)), 1.0);
        error(cdf(1.3 * t, near_one(-10)), Num);
        error(cdf(0.525 * t, near_one(-9)), Num);
    }
}

/// Excel 16.0.20625 (Touchstone, dc-j9k.708 / dc-j9k.704): T.INV, T.INV.2T, TINV and CONFIDENCE.T
/// answer for degrees of freedom in the hundreds of thousands to millions (BETA.INV with a first
/// shape of 334373.5 and second shape 0.5 answers there); we returned #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_708_t_inverse_with_large_degrees_of_freedom_answers() {
    let bits = f64::from_bits;
    exact(call("BETA.INV", vec![n(0.0002), n(334_373.5), n(0.5)]), bits(0x3fef_ffd4_a07e_e12f));
    exact(call("T.INV", vec![n(bits(0x3fef_ff2e_48e8_a71e)), n(668_747.0)]), bits(0x400d_c096_8698_0baf));
    exact(call("T.INV", vec![n(0.9999), n(100_000.0)]), bits(0x400d_c0d4_0351_b525));
    exact(call("T.INV", vec![n(0.9999), n(1.0e6)]), bits(0x400d_c092_f1d7_73d8));
    exact(call("T.INV.2T", vec![n(0.0002), n(1.0e6)]), bits(0x400d_c092_f1d7_73d8));
    exact(call("T.INV", vec![n(0.99999), n(1.0e6)]), bits(0x4011_0f44_e552_612d));
    exact(call("CONFIDENCE.T", vec![n(1e-12), n(2.0), n(1_168_942.0)]), bits(0x3f8b_0394_a364_219f));
    exact(call("CONFIDENCE.T", vec![n(1e-12), n(2.0), n(1.0e6)]), bits(0x3f8d_34f9_aa83_0f3b));
}

/// Excel 16.0.20625 (Touchstone, dc-j9k.705): F.INV with a first degree of freedom of 1e10 and
/// a tiny probability, whose beta inverse stalls one unit from the root.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_705_f_inverse_at_a_huge_first_degree_of_freedom() {
    let bits = f64::from_bits;
    exact(
        call("F.INV", vec![n(bits(0x3e7a_d804_3256_3076)), n(1.0e10), n(10.0)]),
        bits(0x3fc8_7840_98f6_fa8b),
    );
    exact(call("F.INV", vec![n(1.0e-7), n(1.0e10), n(10.0)]), bits(0x3fc8_783f_e1fc_b982));
    exact(call("F.INV", vec![n(1.0e-7), n(1.0e9), n(10.0)]), bits(0x3fc8_783f_d680_7261));
}

/// Touchstone Excel 16.0.20625 (dc-j9k.459) distinguishes overflow of the Poisson
/// normalizer in the gamma CDF from overflow in the deviance or the lower fraction.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_cdf_reports_poisson_normalizer_overflow() {
    let lower_shape = f64::from_bits(0x7fc4_5f30_6dc9_c882);
    let overflowing_shape = f64::from_bits(0x7fc4_5f30_6dc9_c883);
    let loader_start = f64::from_bits(1.1_f64.to_bits() + 1);
    for name in ["GAMMA.DIST", "GAMMADIST"] {
        let cdf = |x, a, beta| call(name, vec![n(x), n(a), n(beta), f1_support::b(true)]);
        error(cdf(loader_start, lower_shape, 1.0), Num);
        error(cdf(1.1, overflowing_shape, 1.0), Num);
        error(cdf(loader_start, overflowing_shape, 1.0), Div0);
        exact(cdf(overflowing_shape, overflowing_shape, 1.0), 0.5);
        let large_shape = f64::from_bits(0x7fdd_65f0_937d_a3fa);
        error(cdf(0.1, large_shape, 1e-7), Div0);
    }
}

/// Touchstone Excel 16.0.20625 (dc-j9k.459): the density gives #NUM! for an overflowing alpha/x.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_density_reports_overflow_of_the_scale_before_the_normalizer() {
    let shape = f64::from_bits(0x7fc4_5f30_6dc9_c883);
    let overflowing_x = f64::from_bits(0x3fc4_5f30_6dc9_c883);
    let finite_x = f64::from_bits(0x3fc4_5f30_6dc9_c885);
    for name in ["GAMMA.DIST", "GAMMADIST"] {
        let pdf = |x| call(name, vec![n(x), n(shape), n(1e-7), f1_support::b(false)]);
        error(pdf(overflowing_x), Num);
        error(pdf(finite_x), Div0);
    }
}

/// Excel 16.0.20527.20196 (dc-ymjf.2.148, frozen Touchstone proofs SHA-256 f0cc1863, c85660b2,
/// 99593b34, 5309b8c6): five-point strictly monotone histories route through automatic seasonality
/// (period 0 vs period 2) without refusal, and both nonseasonal and seasonal forecast publication
/// store `horizon * model.trend` and `model.level + product` via x87 PC64 before adding the
/// seasonal term (`excel_x87_add(excel_x87_add(level, excel_x87_mul(h, trend)), season)`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ymjf_2_148_ets_five_point_monotone_and_x87_forecast_staging() {
    let t5 = col(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    // 1. Bead counterexample (five-point strictly monotone near-linear history): automatic
    //    seasonality is 0, and targets 3048 / 6091 / 9308 separate x87-stored `h * trend`
    //    (20/20 on frozen Touchstone discriminators) from binary64 `*` (0/20).
    let koder_y: Vec<f64> = [
        0x4058_63b6_36b1_c960_u64,
        0x4058_a3b9_11f7_75d7,
        0x4058_e3b9_e15b_6c9b,
        0x4059_23a9_a589_a2fe,
        0x4059_63a0_e1e7_6302,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    exact(
        call("FORECAST.ETS.SEASONALITY", vec![col(&koder_y), t5.clone()]),
        0.0,
    );
    for (target, want_bits) in [
        (3048.0, 0x40a8_8ec8_71d5_27be_u64),
        (6091.0, 0x40b8_2939_e52c_f558),
        (9308.0, 0x40c2_5c7f_413b_cbf9),
    ] {
        exact(
            call("FORECAST.ETS", vec![n(target), col(&koder_y), t5.clone()]),
            f64::from_bits(want_bits),
        );
    }

    // 2. Nonseasonal `level + product` x87_add discriminators (16/16 vs 0/16 binary64 `+`).
    let add_y: Vec<f64> = [
        0x3fef_ffff_fff0_5b30_u64,
        0x4001_ffff_fffc_16cc,
        0x400f_ffff_fffc_16cc,
        0x4018_ffff_fffe_0b66,
        0x4021_ffff_ffff_05b3,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    for (target, want_bits) in [
        (1_007_904.0, 0x413f_4b2f_5ba7_59ce_u64),
        (1_015_823.0, 0x413f_8a20_cbd5_74c8),
    ] {
        exact(
            call("FORECAST.ETS", vec![n(target), col(&add_y), t5.clone(), n(0.0)]),
            f64::from_bits(want_bits),
        );
    }

    // 3. Seasonal (p = 2, n = 5) `h * trend` x87_mul discriminators (10/10 vs 0/10 binary64 `*`).
    let seas_y = col(&[0.0, 1.25, 2.0, 3.5, 4.0]);
    exact(
        call("FORECAST.ETS.SEASONALITY", vec![seas_y.clone(), t5.clone()]),
        2.0,
    );
    for (target, want_bits) in [
        (11_138.0, 0x40c7_01e5_3e78_7783_u64),
        (13_448.0, 0x40cb_c788_9137_2559),
    ] {
        exact(
            call("FORECAST.ETS", vec![n(target), seas_y.clone(), t5.clone(), n(2.0)]),
            f64::from_bits(want_bits),
        );
    }
}

/// Live Excel 16.0.20625.20108 (dc-j9k.185, Touchstone 2026-11-25): RANDBETWEEN is #NUM! only when the
/// raw bottom exceeds the raw top; otherwise the low end is ceil(bottom) and a top that floors below it
/// collapses to it ((1.2,1.8) = 2 in 8 of 8 draws, (-0.5,-0.025) = 0, (2.5,3.7) only 3).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn randbetween_collapses_an_empty_integer_range_to_its_low_end() {
    exact(call("RANDBETWEEN", vec![n(1.2), n(1.8)]), 2.0);
    exact(call("RANDBETWEEN", vec![n(-1.5), n(-0.2)]), -1.0);
    refused(call("RANDBETWEEN", vec![n(0.0), n(1.0)]));
    let mut draws = Fixed(vec![0.25, 0.75]);
    exact(call_random(&mut draws, "RANDBETWEEN", vec![n(2.0), n(2.0)]), 2.0);
    exact(call_random(&mut draws, "RAND", vec![]), 0.75);
    refused(call_random(&mut Fixed(vec![1.0]), "RANDBETWEEN", vec![n(2.0), n(2.0)]));
    for (lo, hi, unit, want) in [
        (1.2, 1.8, 0.0, 2.0),
        (1.2, 1.8, 0.99, 2.0),
        (1.5, 1.5, 0.5, 2.0),
        (-1.5, -1.2, 0.5, -1.0),
        (-0.5, -0.025, 0.7, 0.0),
        (0.5, 0.9, 0.3, 1.0),
        (2.5, 3.7, 0.99, 3.0),
        (-3.7, -2.5, 0.99, -3.0),
        (-0.6, -0.5, 0.4, 0.0),
    ] {
        exact(call_random(&mut Fixed(vec![unit]), "RANDBETWEEN", vec![n(lo), n(hi)]), want);
    }
    for (lo, hi) in [(3.0, 2.0), (2.5, 2.4), (-0.5, -0.6), (2.0, 1.9999999), (5.5, 5.2)] {
        error(call_random(&mut Fixed(vec![0.5]), "RANDBETWEEN", vec![n(lo), n(hi)]), Num);
    }
}

/// Excel 16.0.20625 (dc-j9k.538): RANDBETWEEN takes no logical in either slot (#VALUE!, whatever the other
/// slot's range), and reads top before bottom: an error or non-number in top is the result first.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn randbetween_logicals_are_value_and_top_is_read_first() {
    let run = |x: CalcValue, y: CalcValue| call_random(&mut Fixed(vec![0.5]), "RANDBETWEEN", vec![x, y]);
    error(run(b(false), n(-0.05)), Value);
    error(run(b(false), n(5.0)), Value);
    error(run(b(true), n(0.0)), Value);
    error(run(n(0.0), b(true)), Value);
    error(run(n(1.0), b(false)), Value);
    error(run(b(true), b(true)), Value);
    error(run(b(true), e(NA)), NA);
    error(run(e(NA), b(true)), Value);
    error(run(t("x"), e(Ref)), Ref);
    error(run(e(NA), e(Ref)), Ref);
    error(run(e(NA), t("x")), Value);
    error(run(e(NA), n(-1.0)), NA);
    error(run(n(0.0), n(-0.05)), Num);
}

/// Excel 20527 (dc-j9k.240-243): CHITEST pairs cells in row-major order whatever the shapes, as long
/// as the cell counts agree; the degrees of freedom come from the actual range; a zero expected
/// value is #DIV/0! but a negative one only counts in the statistic; text and blank pairs are skipped.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chitest_pairs_by_cell_count_and_reads_negative_and_zero_expected() {
    let b = f64::from_bits;
    for name in ["CHITEST", "CHISQ.TEST"] {
        // dc-j9k.240: a negative expected cell does not refuse when the statistic stays positive.
        exact(
            call(name, vec![
                arr(vec![vec![b(0xc05d_6834_8823_4c3c)], vec![b(0xc073_7ada_a543_37ab)]]),
                arr(vec![vec![b(0xc07a_b2df_db82_e234)], vec![b(0x407b_6c9f_bd86_7e2c)]]),
            ]),
            b(0x0fd7_efe4_de8f_15e8),
        );
        error(call(name, vec![arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]]), arr(vec![vec![-1.0, 2.0], vec![3.0, 4.0]])]), Num);
        // dc-j9k.241/242: same cell count, different shape: df from the actual range.
        exact(
            call(name, vec![col(&[1.0, 2.0, 3.0, 4.0]), arr(vec![vec![15.0, 15.0], vec![30.0, 40.0]])]),
            b(0x3c75_3da3_dd12_50ab),
        );
        error(call(name, vec![arr(vec![vec![1.0, 2.0, 3.0]]), col(&[-1.0, -2.0, -3.0])]), Num);
        exact(call(name, vec![arr(vec![vec![1.0, 2.0, 3.0]]), col(&[1.0, 2.0, 3.0])]), 1.0);
        error(call(name, vec![arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]]), arr(vec![vec![1.0, 2.0, 3.0]])]), NA);
        // dc-j9k.243: a zero expected value.
        error(call(name, vec![
            arr(vec![vec![10.0, 20.0], vec![30.0, 40.0]]), arr(vec![vec![0.0, 1.0], vec![1.0, 1.0]])]), Div0);
        error(call(name, vec![arr(vec![vec![1.0, 5.0]]), arr(vec![vec![0.0, -100.0]])]), Div0);
        // dc-j9k.700/690 (Excel 16.0.20625): the pairs are read in order; an overflowing square, term or
        // running sum is #NUM! at its pair, a zero expected value #DIV/0! at its pair, whichever comes first.
        error(call(name, vec![col(&[1.0, 1.0, 1.0]), col(&[-1.99e299, 1.0, 0.0])]), Num);
        error(call(name, vec![col(&[1.0, 1.0, 1.0]), col(&[0.0, 1.0, -1.99e299])]), Div0);
        error(call(name, vec![col(&[1e200, 1.0, 1.0]), col(&[1.0, 1.0, 0.0])]), Num);
        error(call(name, vec![col(&[1e160, 1.0, 1.0]), col(&[1e200, 1.0, 1.0])]), Num);
        error(call(name, vec![col(&[1.0, 1e160, 1.0]), col(&[1.0, 1e200, 0.0])]), Num);
        error(call(name, vec![col(&[1.0, 1e160, 1.0]), col(&[0.0, 1e200, 1.0])]), Div0);
        error(call(name, vec![col(&[1e154, 1e154, 1.0]), col(&[1e-4, 1e-4, 0.0])]), Num);
        error(call(name, vec![col(&[1e100, 1.0, 1.0]), col(&[1.0, 1.0, 0.0])]), Div0);
        // Errors in the ranges come first, the actual range before the expected one.
        let mut sheet = Sheet::new();
        sheet.column(1, 1, vec![n(1.0), t("x"), n(3.0)]);
        sheet.column(1, 2, vec![n(2.0), n(2.0), n(2.0)]);
        sheet.column(1, 3, vec![e(Ref), n(1.0)]);
        sheet.column(1, 4, vec![e(NA), n(1.0)]);
        sheet.column(1, 5, vec![n(0.0), n(1.0)]);
        sheet.column(1, 6, vec![n(1.0), n(5.0)]);
        sheet.column(1, 7, vec![t("x"), t("y")]);
        let (a1, a2, a3, a4, a5, a6, a7) = (
            sheet.area(1, 1, 3, 1), sheet.area(1, 2, 3, 2), sheet.area(1, 3, 2, 3), sheet.area(1, 4, 2, 4),
            sheet.area(1, 5, 2, 5), sheet.area(1, 6, 2, 6), sheet.area(1, 7, 2, 7));
        exact(call_on(&mut sheet, name, vec![a1, a2]), (-0.5f64).exp());
        error(call_on(&mut sheet, name, vec![a3.clone(), a4]), Ref);
        error(call_on(&mut sheet, name, vec![a6, a3]), Ref);
        // No numeric pair at all: #DIV/0!.
        error(call_on(&mut sheet, name, vec![a7, a5]), Div0);
    }
}

/// Excel 20527 (dc-j9k.307): CHIINV admits degrees of freedom above 1e10 (the stored answers are
/// the Halley solver's), and on step exhaustion publishes the best x when the next step is below
/// one relative epsilon (CHIINV(0.1, 1e10) and GAMMA.INV(0.5, 5.696e9, 1)).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_inverse_above_ten_billion_degrees_and_exhaustion_at_one_epsilon() {
    let b = f64::from_bits;
    for name in ["CHIINV", "CHISQ.INV.RT"] {
        exact(call(name, vec![n(0.625), n(b(0x4202_a05f_2008_0000))]), b(0x4202_a059_9fcf_eb8e));
        exact(call(name, vec![n(0.5), n(b(0x4202_a05f_3f40_0000))]), b(0x4202_a05f_3f3a_aaab));
        exact(call(name, vec![n(0.1), n(b(0x4202_a05f_2000_0000))]), b(0x4202_a075_3fb9_8286));
        error(call(name, vec![n(0.5), n(b(0x4212_a05f_2000_0000))]), Num);
        // The pending step is the stored next iterate's difference: one ulp of x here, where
        // df / pdf is 1.03 eps x (lane fzb1's dc-jhv2l, Excel 16.0.20625.20174).
        exact(call(name, vec![n(0.082_385_686_337_868_02), n(10_000_000_005.0)]), b(0x4202_a077_1ba3_7654));
    }
    exact(call("GAMMA.INV", vec![n(0.5), n(b(0x41f5_383a_5480_0000)), n(1.0)]), b(0x41f5_383a_547a_aaab));
    // A Halley step that lands exactly on zero goes on to divide by it (lane fzb1's dc-jhv2l).
    for name in ["GAMMAINV", "GAMMA.INV"] {
        error(call(name, vec![n(b(0x3fef_ffff_ffff_ffff)), n(6.983_507_489_299_546e-251), n(360.0)]), Div0);
    }
}

/// Excel 20527 (dc-j9k.324-327): the LOGNORM.DIST density is #DIV/0! when the variance is subnormal
/// or twice it overflows, and is zero (not #NUM!) when the squared distance over the variance overflows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lognorm_density_variance_underflow_and_overflow_are_div0() {
    let b = f64::from_bits;
    let flag = |x: bool| f1_support::b(x);
    for name in ["LOGNORM.DIST"] {
        let pdf = |x: f64, mean: f64, sigma: f64| call(name, vec![n(x), n(mean), n(sigma), flag(false)]);
        error(pdf(10.0, b(0x3e7a_d7f2_9abc_af48), b(0x7fc3_ba4f_e83b_c71b)), Div0);
        error(pdf(b(0x3fb9_9999_9999_999a), b(0x3e7a_d7f2_9abc_af48), b(0x7fba_14c9_a21c_7df7)), Div0);
        error(pdf(b(0x3fb9_9999_9999_999a), -0.5, b(0x0010_0000_0000_0001)), Div0);
        error(pdf(1.0, b(0x3fb9_9999_9999_999a), b(0x0010_0000_0000_0003)), Div0);
        error(pdf(10.0, 0.0, 1e154), Div0);
        error(pdf(10.0, 0.0, 1e-154), Div0);
        exact(pdf(10.0, 0.0, b(0x2000_0000_0000_0000)), 0.0);
        exact(pdf(10.0, 0.0, b(0x2000_0000_0000_0028)), 0.0);
        // The cumulative form divides by sigma, not by its square.
        assert!(number(call(name, vec![n(10.0), n(0.0), n(1e-154), flag(true)])) >= 0.0);
    }
}

/// Excel 16.0 b20625 (Touchstone, dc-j9k.587): when `sigma^2` underflows (subnormal or zero),
/// LOGNORM.DIST density returns `#NUM!` if `exp(-(ln(sigma) + ln(sqrt(2*pi)) + ln(x)))` overflows
/// binary64 and `#DIV/0!` otherwise; when `sigma^2` is normal, `d^2 / (2 * sigma^2)` overflowing
/// binary64 returns `#NUM!` (not `0.0`), while finite `d^2 / (2 * sigma^2)` still cancels negative
/// log terms inside `exp_of_sum`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_587_lognorm_density_num_vs_div0_and_half_square_overflow() {
    let b = f64::from_bits;
    let pdf = |x: f64, mean: f64, sigma: f64| {
        call("LOGNORM.DIST", vec![n(x), n(mean), n(sigma), f1_support::b(false)])
    };
    // dc-j9k.587 sweep representatives:
    error(pdf(b(0x0010_0000_0000_0000), 100.0, b(0x0010_0000_0000_0003)), Num);
    error(pdf(b(0x0010_0000_0000_0000), b(0xc202_a05f_2000_0000), b(0x0010_0000_0000_0001)), Num);
    // Exact 1-ULP normalizer boundary at sigma = 1e-160 (subnormal/zero variance):
    error(pdf(b(0x2112_2922_fbd5_7e0e), 0.0, 1e-160), Num);
    error(pdf(b(0x2112_2922_fbd5_7e0f), 0.0, 1e-160), Div0);
    // Boundary at sigma = DBL_MIN (x = 0.0997 -> #NUM!, x = 0.0998 -> #DIV/0!):
    error(pdf(0.0997, 0.0, b(0x0010_0000_0000_0000)), Num);
    error(pdf(0.0998, 0.0, b(0x0010_0000_0000_0000)), Div0);
    // Exact 1-ULP half_square = d^2 / (2 * sigma^2) overflow boundary at x = DBL_MIN, mean = 0:
    error(pdf(b(0x0010_0000_0000_0000), 0.0, b(0x207f_4e97_3050_fbaa)), Num);
    exact(pdf(b(0x0010_0000_0000_0000), 0.0, b(0x207f_4e97_3050_fbab)), 0.0);
    // d^2 overflow with normal variance -> #NUM!, just below -> 0.0:
    exact(pdf(1.0, 1e154, 1.0), 0.0);
    error(pdf(1.0, 1e155, 1.0), Num);
    // Normal variance with negative log sum < -ln(DBL_MAX): finite half_square still cancels it:
    let ln_x = 1e-300_f64.ln();
    error(pdf(1e-300, ln_x - 2.48e-10, 1e-10), Num);
    assert!(number(pdf(1e-300, ln_x - 2.50e-10, 1e-10)).is_finite());
    // Touchstone Excel 16.0.20625.20174, seed 612001279420261283. The
    // exponential of the sum's residual can overflow before publication.
    let large_x = b(0x7fda_943a_d5b9_20b8);
    error(pdf(large_x, -1e10, 1.0), Num);
    exact(pdf(large_x, -1e10, 3.0), 0.0);
    exact(pdf(large_x, 0.0, 1.0), 0.0);
    exact(pdf(b(0x7fe9_8845_33d4_3651), -1e10, 0.5), 0.0);
}

/// Excel 16.0.20625.20174 (dc-0nrwp, dc-hlpbw) distinguishes the two
/// adjacent computed subnormals around the lognormal argument floor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lognormal_subnormal_argument_floor_and_division() {
    let below = f64::from_bits(0x0000_ffff_ffff_ffff);
    let floor = f64::from_bits(0x0001_0000_0000_0000);
    for (name, flags) in [("LOGNORM.DIST", vec![b(true)]), ("LOGNORMDIST", vec![])] {
        let cdf = |x, sigma| {
            let mut args = vec![n(x), n(3.5), n(sigma)];
            args.extend(flags.iter().cloned());
            call(name, args)
        };
        error(cdf(below, 1.2), Num);
        exact(cdf(floor, 1.2), 0.0);
        error(cdf(4.0, below), Num);
        error(cdf(4.0, floor), Div0);
    }
    let pdf = |x, sigma| call("LOGNORM.DIST", vec![n(x), n(0.0), n(sigma), b(false)]);
    exact(pdf(floor, 1e100), f64::from_bits(0x6b36_5695_b56f_c986));
    error(pdf(1e-300, floor), Num);
    error(pdf(1e150, floor), Div0);
}

/// Excel 16.0 b20625 (Touchstone, dc-j9k.571 and dc-j9k.572): BETA.DIST PDF and CDF (bfrac arm)
/// propagate `#DIV/0!` when `deviance_series` overflows `x + np` (within `|x - np| < 0.2*(x + np)`)
/// and `#NUM!` when `deviance` overflows outside the series range or `a + b` overflows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_571_572_beta_dist_deviance_div0_and_num_overflow() {
    let b = f64::from_bits;
    let beta = |x: f64, a: f64, bb: f64, cum: bool| {
        call("BETA.DIST", vec![n(x), n(a), n(bb), f1_support::b(cum)])
    };
    // dc-j9k.571 minimal rep (CDF, (n-k) + n*y overflows inside deviance_series -> #DIV/0!):
    error(beta(b(0x3fd6_4ea6_84a1_e05a), b(0x7fdc_4aaf_a7cf_d850), b(0x7fdc_00a4_3342_d9a9), true), Div0);
    // dc-j9k.571 PDF on minimal rep and worst rep (k + n*x overflows inside deviance_series -> #DIV/0!):
    error(beta(b(0x3fd6_4ea6_84a1_e05a), b(0x7fdc_4aaf_a7cf_d850), b(0x7fdc_00a4_3342_d9a9), false), Div0);
    error(beta(b(0x3fec_8ae4_5f54_d67d), b(0x7fde_3c96_360b_0edc), b(0x7fc6_49e6_fe64_e67d), false), Div0);
    // dc-j9k.572 rep (CDF & PDF, k*ln(k/(n*x)) overflows outside deviance_series -> #NUM!):
    error(beta(b(0x3e7a_d7f2_9abc_af48), b(0x7fb5_f262_b8bd_f206), b(0x7fbb_e4ef_3883_e707), true), Num);
    error(beta(b(0x3e7a_d7f2_9abc_af48), b(0x7fb5_f262_b8bd_f206), b(0x7fbb_e4ef_3883_e707), false), Num);
    // Live Excel PDF controls (15/15 matched): finite deviance sums stay 0.0, overflowing deviance or a+b -> #NUM!.
    exact(beta(0.3, 5.73e307, 5.73e307, false), 0.0);
    exact(beta(0.3, 5e307, 1e307, false), 0.0);
    exact(beta(0.3, 1e307, 5e307, false), 0.0);
    exact(beta(1e-5, 1.541e307, 1.959e307, false), 0.0);
    error(beta(1e-6, 1.541e307, 1.959e307, false), Num);
    error(beta(0.3, 1e308, 1e308, false), Num);
    error(beta(1e-7, 5.73e307, 5.73e307, false), Num);
}

/// dc-aoab3, Touchstone Excel 16.0.20625.20206. The deviance absorbs every
/// log term. One step in the second shape takes EXP of the accumulated
/// correction from finite to overflowing, changing zero to #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_density_stores_the_running_log_correction() {
    let x = 2.0_f64.powi(-110);
    for (alpha, last_finite) in [
        (1.03125, 0x7fdc_5bf8_91b4_f255_u64), // Summing the lost terms exactly overflows here.
        (1.03515625, 0x7fde_145c_aff1_3aa3), // Adding LN(n) first delays overflow.
    ] {
        let density = |bits| call("BETA.DIST", vec![n(x), n(alpha), n(f64::from_bits(bits)), b(false)]);
        exact(density(last_finite), 0.0);
        error(density(last_finite + 1), Num);
    }
}

/// Excel 16.0.20625 (Touchstone, dc-j9k.659, dc-st7y6). At a = 2.5 * 2^1021 and
/// b = DBL_MAX/2 the stored shape sum rounds up. Subtracting a leaves 2^1023.
/// Doubling that count overflows, while doubling b itself would give DBL_MAX.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_659_beta_deviance_doubles_the_stored_count() {
    let b = f64::from_bits;
    let unit = 2.0_f64.powi(1021);
    let cdf = |x: f64, a: f64, bb: f64| call("BETADIST", vec![n(x), n(a), n(bb)]);
    let pdf = |x: f64, a: f64, bb: f64| call("BETA.DIST", vec![n(x), n(a), n(bb), f1_support::b(false)]);
    for x in [0.3, 0.3226] {
        error(cdf(x, 2.5 * unit, b(0x7fdf_ffff_ffff_fffe)), Div0);
        error(cdf(x, 2.5 * unit, b(0x7fdf_ffff_ffff_ffff)), Num);
        error(cdf(x, 2.5 * unit, b(0x7fe0_0000_0000_0000)), Num);
    }
    error(pdf(0.3, 2.5 * unit, b(0x7fdf_ffff_ffff_fffe)), Div0);
    error(pdf(0.3, 2.5 * unit, b(0x7fdf_ffff_ffff_ffff)), Num);
    // The first shape at the same size stays #DIV/0! (live Excel).
    error(pdf(0.7, b(0x7fdf_ffff_ffff_ffff), 2.5 * unit), Div0);
    // dc-j9k.659 sweep representative.
    error(cdf(b(0x3fd4_99df_588b_2726), b(0x7fd4_0d3a_3bc9_1779), b(0x7fe0_daed_8476_88c6)), Num);

    // With the same second shape, two adjacent first shapes leave counts
    // of 2^1023 and DBL_MAX/2. Both count + mean sums overflow.
    let half = f64::MAX / 2.0;
    let a = 1.25 * unit;
    for (alpha, expected) in [(a.next_up(), Num), (a.next_up().next_up(), Div0)] {
        error(cdf(0.15625, alpha, half), expected);
        error(
            call("BETA.DIST", vec![n(0.15625), n(alpha), n(half), f1_support::b(true)]),
            expected,
        );
    }
    // Here n - k rounds to a midpoint in PC64, then up to 2^1023 on
    // storage. Direct binary64 subtraction gives DBL_MAX/2 in both rows.
    let x = 2.0_f64.powi(-19);
    let a = b(0x7ed0_0000_0000_8010);
    error(cdf(x, a, half), Num);
    error(cdf(x, a.next_up(), half), Div0);

    // The same stored count can also come from a second shape of 2^1023.
    let x = b(0x3fac_6e28_ce4b_b700);
    let alpha = b(0x7f9e_1a0f_a912_31cc);
    error(pdf(x, alpha, half), Div0);
    error(pdf(x, alpha, half.next_up()), Div0);
}

/// Excel 16.0.20625 (Touchstone, fzd1, dc-j9k.776; 175 grid rows and 81 more, 0 mismatches): near
/// DBL_MAX the beta density's first deviance call answers #NUM!, not #DIV/0!, from the first shape
/// 2^1023 upward (bisected to the ULP; 0x7fdfffffffffffff keeps #DIV/0!), and outside the series an
/// overflowing `x + n p` is #NUM! as well.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_776_beta_density_first_shape_above_half_dbl_max_is_num() {
    let b = f64::from_bits;
    let pdf = |x: f64, a: f64, bb: f64| call("BETA.DIST", vec![n(x), n(a), n(bb), f1_support::b(false)]);
    // The sweep representative.
    error(pdf(b(0x3fe9_b1bb_c7b1_3af9), b(0x7fe0_e777_d1dc_4e88), b(0x7fc5_0cfd_8255_201b)), Num);
    let half = b(0x7fdf_ffff_ffff_ffff);
    let above = b(0x7fe0_0000_0000_0000);
    error(pdf(0.7, half, 2.5 * 2.0_f64.powi(1021)), Div0);
    error(pdf(0.7, above, 2.5 * 2.0_f64.powi(1021)), Num);
    exact(pdf(0.7, half, 1e300), 0.0);
    error(pdf(0.7, above, 1e300), Num);
    error(pdf(0.9, 1.7e308, 1e300), Num);
    // Outside the series: x + n p overflows from a = 1.1e308 with b = 2.96e307 at x = 0.5.
    error(pdf(0.5, 1.1e308, 2.956466922655793e307), Num);
    exact(pdf(0.5, 1.1e308, 1e300), 0.0);
    error(pdf(0.5, 1.3e308, 1e300), Num);
    error(pdf(0.3, 1.5e308, 1e307), Num);
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-j9k.662; refined in dc-j9k.821): BETADIST with both shapes
/// near 2^1021..2^1022 and a coordinate above the mean answers 1, not #NUM!: `|b0| ~ 1.74e307`
/// satisfies Modified Lentz `|del_0 - 1| <= 10 * EPS` at `iter = 0`, exiting before `iter = 1`'s
/// overflowing `nox` is reached (`0 * f = 0`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_662_betadist_huge_shapes_zero_prefactor_skips_the_fraction() {
    let b = f64::from_bits;
    let a = b(0x7fd5_44d3_1e27_7b08);
    let bb = b(0x7fc2_8230_eb18_a994);
    for z in [0.9, 0.95, 0.99, 0.995] {
        exact(call("BETADIST", vec![n(z), n(a), n(bb)]), 1.0);
    }
    exact(call("BETADIST", vec![n(0.5), n(a), n(bb)]), 0.0);
    exact(
        call("BETADIST", vec![n(b(0xbecc_dc7e_7782_9f0f)), n(a), n(bb), n(b(0xc045_24af_7a48_806c)), n(b(0x3fe2_977d_0ff7_8e37))]),
        1.0,
    );
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-o7sw8): BETA.DIST with a scaled coordinate
/// `(x - A) / (B - A)` that is subnormal (here 1e-300 / 1e10) is 0 for the cumulative and the
/// density alike, for every shape tried (10 of 10 live answers); the quotient is stored flushed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_o7sw8_beta_dist_subnormal_scaled_coordinate_is_zero() {
    for (a, bb) in [(2.0, 3.0), (0.5, 0.5), (1.0, 1.0), (1.0, 2.0), (2.0, 1.0)] {
        for cumulative in [true, false] {
            exact(
                call("BETA.DIST", vec![n(1e-300), n(a), n(bb), f1_support::b(cumulative), n(0.0), n(1e10)]),
                0.0,
            );
        }
    }
    // A normal scaled coordinate next to it still answers.
    assert!(number(call("BETA.DIST", vec![n(1e-300), n(2.0), n(3.0), f1_support::b(true), n(0.0), n(1e-290)])) > 0.0);
}

/// Touchstone Excel 16.0.20625.20174 (dc-hq2ec): the shape sum overflows for a point
/// inside the bounds even when its stored scaled coordinate is an endpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cumulative_checks_the_shape_sum_before_scaled_endpoints() {
    let alpha = f64::from_bits(0x7fe0_0000_0000_0000);
    let last_finite = f64::from_bits(0x7fdf_ffff_ffff_fffe);
    let first_overflow = f64::from_bits(0x7fdf_ffff_ffff_ffff);
    let modern = |x, beta, cumulative| {
        call(
            "BETA.DIST",
            vec![n(x), n(alpha), n(beta), b(cumulative), n(-1e308)],
        )
    };
    let legacy = |x, beta| {
        call("BETADIST", vec![n(x), n(alpha), n(beta), n(-1e-6), n(1e308)])
    };

    exact(modern(-f64::MIN_POSITIVE, last_finite, true), 1.0);
    error(modern(-f64::MIN_POSITIVE, first_overflow, true), Num);
    exact(modern(1.0, first_overflow, true), 1.0);
    exact(modern(-f64::MIN_POSITIVE, first_overflow, false), 0.0);

    exact(legacy(0.5, last_finite), 0.0);
    error(legacy(0.5, first_overflow), Num);
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-j9k.671): the gamma inverse's stored residual `Q - p` (or
/// `cdf - p`) flushes when subnormal, so at probabilities near DBL_MIN the solver stops at the first
/// iterate whose residual is below DBL_MIN. Before, CHISQ.INV.RT(2^-1020, 100) was 11,678,144,632 ULP
/// off (1789.6865 against Excel's 1789.6839) and 5 of 27 probed answers differed; after, 27 of 27 match.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_671_gamma_inverse_subnormal_residual_flushes() {
    let b = f64::from_bits;
    exact(call("CHISQ.INV.RT", vec![n(b(0x0040_0000_0000_0000)), n(100.0)]), b(0x409b_f6bc_46af_096d));
    exact(call("CHISQ.INV.RT", vec![n(b(0x0010_0000_0000_0000)), n(100.0)]), b(0x409c_0521_e723_e4a6));
    exact(call("CHISQ.INV.RT", vec![n(1e-307), n(100.0)]), b(0x409b_fb9c_5009_9770));
    exact(call("CHISQ.INV.RT", vec![n(1e-307), n(1000.0)]), b(0x40ad_099c_6243_23ce));
    // The left-tail solver shares the flush (GAMMA.INV rows that differed before).
    exact(call("GAMMA.INV", vec![n(1e-300), n(50.0), n(1.0)]), b(0x3ef4_6dff_8c0d_4775));
    exact(call("GAMMA.INV", vec![n(1e-307), n(50.0), n(1.0)]), b(0x3eed_9998_3d38_c759));
    exact(call("GAMMA.INV", vec![n(1e-305), n(500.0), n(1.0)]), b(0x4049_29bf_9d99_efa3));
    // dc-v8jcp (fc7): a residual between 2^-1023 and DBL_MIN is not flushed (GAMMA.INV differed before).
    exact(call("GAMMA.INV", vec![n(1e-307), n(500.0), n(1.0)]), b(0x4048_e82b_1833_acf8));
    exact(call("CHISQ.INV", vec![n(1e-307), n(1000.0)]), b(0x4058_e82b_1833_acf8));
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-j9k.672): CONFIDENCE.T with a standard deviation of
/// DBL_MIN answers 0: the stored scale `sd / sqrt(n)` flushes when subnormal, and so does the product.
/// Before, the answer was 0x001df5a3628699b9 (the sweep representative) or a refusal; 9 of 41 probed
/// rows differed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_672_confidence_t_subnormal_scale_flushes_to_zero() {
    let b = f64::from_bits;
    exact(call("CONFIDENCE.T", vec![n(b(0x3f40_624d_d2f1_a9fc)), n(b(0x0010_0000_0000_0000)), n(b(0x4023_ffff_ffff_ffff))]), 0.0);
    for size in [2.0, 5.0, 10.0, 100.0] {
        for alpha in [0.05, 0.5] {
            exact(call("CONFIDENCE.T", vec![n(alpha), n(f64::MIN_POSITIVE), n(size)]), 0.0);
        }
    }
    // The normal-quantile siblings flush the same way (11 of 32 probed rows differed each).
    for name in ["CONFIDENCE.NORM", "CONFIDENCE"] {
        for size in [2.0, 5.0, 10.0, 100.0] {
            for alpha in [0.05, 0.5] {
                exact(call(name, vec![n(alpha), n(f64::MIN_POSITIVE), n(size)]), 0.0);
            }
        }
        exact(call(name, vec![n(0.5), n(1e-307), n(10.0)]), 0.0);
        exact(call(name, vec![n(0.5), n(1e-307), n(100.0)]), 0.0);
    }
    // A normal standard deviation is untouched.
    assert!(number(call("CONFIDENCE.T", vec![n(0.05), n(1.0), n(10.0)])) > 0.0);
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-fd5ey): BETADIST's asymptotic arm (both shapes above 1e4, the
/// offset within 3% of the smaller) answers #NUM! for a normal `lambda / larger shape` below
/// 2.4520410029253013e-146, a ULP-exact edge at lambda 1000 with shapes 1e5 and 4.078e148.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_fd5ey_betadist_basym_offset_below_the_shape_ratio_edge_is_num() {
    let b = f64::from_bits;
    let cdf = |x: u64, a: f64, bb: u64| call("BETADIST", vec![n(b(x)), n(a), n(b(bb))]);
    exact(cdf(0x221e_4ffb_c6fe_1f53, 1e5, 0x5ec9_83f8_ff6b_e335), b(0x3f48_d1b2_e538_6d65));
    error(cdf(0x221e_4ffb_c6fe_1f52, 1e5, 0x5ec9_83f8_ff6b_e336), Num);
    // Live rows of the same family (shapes 1e5 and 1e160, 1e5 and 1e140): an offset of 0 answers, others are #NUM!.
    exact(call("BETADIST", vec![n(1e-155), n(1e5), n(1e160)]), b(0x3fe0_0371_e616_c2ac));
    error(call("BETADIST", vec![n(1.01e-155), n(1e5), n(1e160)]), Num);
    error(call("BETADIST", vec![n(0.99e-155), n(1e5), n(1e160)]), Num);
    error(call("BETADIST", vec![n(1e-135), n(1e5), n(1e140)]), Num);
}

/// Touchstone Excel 16.0.20625.20206, dc-1zy5e. The first multiplier
/// is 20 steps below one at x and 21 at its successor. Equality at
/// 10 * EPSILON stops the fraction. Continuing overflows the second
/// coefficient before either multiplication by x. One step down in
/// the second shape keeps that coefficient finite.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_fraction_stops_before_the_next_coefficient_overflows() {
    let shape = f64::from_bits(0x6000_f876_ccdf_6cda);
    let x = f64::from_bits(0x1e8a_aac3_2e98_a82c);
    let probability = f64::from_bits(0x3bcd_76c9_90ca_5d66);
    for name in ["BETADIST", "BETA.DIST"] {
        let cdf = |z, beta| {
            let mut args = vec![n(z), n(3.0), n(beta)];
            if name == "BETA.DIST" {
                args.push(b(true));
            }
            call(name, args)
        };
        exact(cdf(x, shape), probability);
        error(cdf(x.next_up(), shape), Num);
        exact(cdf(x.next_up(), shape.next_down()), probability);
    }

    // Adjacent probabilities put the initial proposals on opposite
    // sides of the same stopping decision.
    let p = f64::from_bits(0x3b81_9905_1851_0d73);
    for name in ["BETAINV", "BETA.INV"] {
        let inv = |v, beta| call(name, vec![n(v), n(3.0), n(beta)]);
        exact(inv(p, shape), f64::from_bits(0x1e8a_aac3_2e98_a823));
        error(inv(p.next_up(), shape), Num);
        exact(
            inv(p.next_up(), shape.next_down()),
            f64::from_bits(0x1e8a_aac3_2e98_a867),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-ium9h. With x = 1 - 4 * 2^-53,
/// the stored shape sum times (1 - x) exceeds beta. The fraction stays
/// on this side, but the same sum times x exceeds alpha by 64 or 128.
/// The initial denominators are -63 and -127. Excel publishes the
/// resulting values even outside [0, 1].
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_fraction_keeps_a_negative_first_denominator() {
    let x = f64::from_bits(0x3fef_ffff_ffff_fffc);
    let a = f64::from_bits(0x439f_ffff_ffff_ffff);
    for (z, scale, word) in [
        (x.next_down(), 1.0, 0x3f40_a4da_23b3_0873),
        (x, 1.0, 0x40cd_845e_ed8a_a694),
        (x, 2.0, 0xbfb1_a84f_14c2_66ad),
        (x.next_up(), 2.0, 0x3fef_ffff_ffd8_6296),
    ] {
        let mut args = vec![n(z), n(a * scale), n(256.0 * scale)];
        exact(call("BETADIST", args.clone()), f64::from_bits(word));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(word));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-ium9h. The Newton step at
/// the next coordinate uses a CDF above one. Clipping it to one
/// returns the starting estimate, two ulps above the observed root.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_uses_the_full_residual_above_one() {
    let a = f64::from_bits(0x438f_ffff_ffff_ffea);
    let root = f64::from_bits(0x3fef_ffff_ffff_ffe6);
    let mut args = vec![n(root.next_up()), n(a), n(800.0)];
    let cdf = f64::from_bits(0x3ffa_ec6d_f9d9_2439);
    exact(call("BETADIST", args.clone()), cdf);
    args.push(b(true));
    exact(call("BETA.DIST", args), cdf);
    for name in ["BETAINV", "BETA.INV"] {
        let mut args = vec![n(127.0 / 256.0), n(a), n(800.0)];
        exact(call(name, args.clone()), root);
        args.extend([n(-root), n(1.0 - root)]);
        exact(call(name, args), 0.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-6vaet. Even just below 119,
/// a + b rounds through 2^53 + 3 to 2^53 + 4. Its product with 1 - x
/// exceeds b, so the fraction stays on this side. Its product with x
/// stores as a + 1, making the first denominator zero. Replacing that
/// zero with 2^-100 instead of 1e-30 moves both outer answers by two ulps.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_fraction_replaces_the_zero_first_denominator() {
    let x = 1.0 - 119.0 * (f64::EPSILON / 2.0);
    let alpha = (1_u64 << 53) as f64 - 116.0;
    for (shape, expected) in [
        (119.0_f64.next_down(), 0x3fe0_da8b_bec0_6ea1),
        (119.0, 0x3fe0_da8b_bec0_6e9d),
        (119.0_f64.next_up(), 0x3fe0_da8b_bec0_6e9d),
    ] {
        let mut args = vec![n(x), n(alpha), n(shape)];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-6vaet. The CDF at the two
/// adjacent roots is 12 ulps below p and 11 above it. Starting the
/// fraction at 2^-100 moves both CDFs up two ulps and changes which
/// root has the smaller residual.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_depends_on_the_initial_fraction_scale() {
    let alpha = f64::from_bits(0x4060_e6c4_d732_75b9);
    let shape = f64::from_bits(0x4073_9b01_dcbf_bd09);
    let p = f64::from_bits(0x3fdd_67c1_7abb_fd15);
    let x = f64::from_bits(0x3fd3_1e0e_42aa_38bd);
    for (coordinate, expected) in [(x.next_down(), p.to_bits() - 12), (x, p.to_bits() + 11)] {
        let mut args = vec![n(coordinate), n(alpha), n(shape)];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
    for name in ["BETAINV", "BETA.INV"] {
        let mut args = vec![n(p), n(alpha), n(shape)];
        exact(call(name, args.clone()), x);
        args.extend([n(-x), n(1.0 - x)]);
        exact(call(name, args), 0.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-i7w4z. At x the stored product
/// (a + b) * x first exceeds a. After exchanging sides, Excel recomputes
/// b - (a + b) * (1 - x) with the stored complement. It gives -16, or
/// -128 with both shapes multiplied by eight. The resulting probabilities
/// really are outside [0, 1]. The inverse also sees this change of side.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_fraction_recomputes_the_displacement_after_reflection() {
    let x = f64::from_bits(0x3cc1_c71c_71c7_1c6f);
    let large = f64::from_bits(0x4372_0000_0000_0001);
    for (coordinate, scale, expected) in [
        (x.next_down(), 1.0, 0x3fe0_ac44_b7d0_f08d),
        (x, 1.0, 0xc054_c28a_3b4f_6306),
        (x.next_down(), 8.0, 0x3fe0_3ce6_2ee4_da29),
        (x, 8.0, 0x3ff0_e1bd_908d_071e),
    ] {
        let mut args = vec![n(coordinate), n(40.0 * scale), n(large * scale)];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
    for name in ["BETAINV", "BETA.INV"] {
        exact(
            call(name, vec![n(0.5), n(large), n(40.0)]),
            f64::from_bits(0x3fef_ffff_ffff_fffb),
        );
        exact(
            call(name, vec![n(0.5_f64.next_up()), n(40.0), n(large)]),
            f64::from_bits(0x3cc4_0000_0000_0000),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-0rn01. The shape sum stores as
/// 65536. At x the displacement equals the stored x87 product 0.03 * a.
/// Direct binary64 multiplication puts the limit one ulp lower and takes
/// the continued fraction. Excel switches to the expansion at equality,
/// giving a smaller probability than at the preceding coordinate.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_basym_includes_the_double_rounded_three_percent_boundary() {
    let a = f64::from_bits(0x40d2_0000_0000_007d);
    let shape = f64::from_bits(0x40e6_ffff_ffff_ffc2);
    let x = f64::from_bits(0x3fd1_75c2_8f5c_296f);
    let p = f64::from_bits(0x3ea6_93ef_11b6_8da8);
    for (coordinate, expected) in [
        (x.next_down(), f64::from_bits(0x3ea6_93ef_11b6_8edd)),
        (x, p),
        (x.next_up(), f64::from_bits(0x3ea6_93ef_11b6_91b1)),
    ] {
        exact(call("BETADIST", vec![n(coordinate), n(a), n(shape)]), expected);
        exact(call("BETA.DIST", vec![n(coordinate), n(a), n(shape), b(true)]), expected);
    }
    for name in ["BETAINV", "BETA.INV"] {
        let mut args = vec![n(p), n(a), n(shape)];
        exact(call(name, args.clone()), x);
        args.extend([n(-x), n(1.0 - x)]);
        exact(call(name, args), 0.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-8t0nh. The middle quotient
/// rounds up to the even word in PC64 followed by a binary64 store.
/// Direct binary64 division gives the same word as the failing neighbor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_basym_stores_the_relative_offset_before_testing_the_series() {
    let x = 0x222f_b862_d00a_6b00;
    let shape = 0x5ebe_eb0f_577a_62e8;
    for (xb, bb, succeeds) in [(x + 1, shape - 1, true), (x, shape, true), (x - 1, shape + 1, false)] {
        let mut args = vec![n(f64::from_bits(xb)), n(124928.0), n(f64::from_bits(bb))];
        let legacy = call("BETADIST", args.clone());
        args.push(b(true));
        for result in [legacy, call("BETA.DIST", args)] {
            if succeeds {
                exact(result, f64::from_bits(0x3fee_9c52_bf6e_deaa));
            } else {
                error(result, Num);
            }
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-hm3ci. On either side of the
/// mean, |lambda| is 5 * 2^-38. Its quotient by the larger shape goes
/// from the smallest normal to the largest subnormal. The other quotient
/// still distinguishes the two sides.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_basym_flushes_each_relative_offset_separately() {
    let f = f64::from_bits;
    let a = f(0x40ca_a296_b14b_f2de);
    let shape = 0x7d94_0000_0000_0000;
    for (x, expected) in [
        (0x0325_4ede_f43c_c243, 0x3fe0_0954_1f6f_5e80),
        (0x0325_4ede_f43c_c253, 0x3fe0_0954_1f6f_62df),
    ] {
        for (xb, bb) in [(x, shape), (x - 1, shape + 1)] {
            let mut args = vec![n(f(xb)), n(a), n(f(bb))];
            let legacy = call("BETADIST", args.clone());
            args.push(b(true));
            for result in [legacy, call("BETA.DIST", args)] {
                if bb == shape {
                    error(result, Num);
                } else {
                    exact(result, f(expected));
                }
            }
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-6odvs. At x = 0.9 the
/// exponential can be the least subnormal. Above 0.9 the subtraction
/// from one rounds through x87. The two powers straddle 2^-54 + 2^-65,
/// the last value that rounds the difference to one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_unit_second_shape_rounds_the_exponential_complement() {
    let x = 0.9_f64;
    let a = f64::from_bits(0x4076_3405_4d7f_1118);
    let tiny = f64::from_bits(0x40bb_99a5_4b0c_7d8d);
    for (point, alpha, expected) in [
        (x, tiny, f64::from_bits(1)),
        (x.next_up(), tiny, 0.0),
        (x.next_up(), a, f64::EPSILON / 2.0),
        (x.next_up(), a.next_up(), 0.0),
    ] {
        let mut args = vec![n(point), n(alpha), n(1.0)];
        exact(call("BETADIST", args.clone()), expected);
        args.push(b(true));
        exact(call("BETA.DIST", args), expected);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-6odvs. At p = 2^-54 + 2^-65
/// adjacent first shapes give a stationary step and a trial limit.
/// The last two searches both have a best relative residual near
/// 3.18e-11. Only the one reaching 700 trials rejects that residual.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_at_the_unit_shape_complement_jump() {
    let p = f64::from_bits(0x3c90_0200_0000_0000);
    let a = f64::from_bits(0x4076_3405_4d7f_1118);
    for name in ["BETAINV", "BETA.INV"] {
        let inverse = |alpha| call(name, vec![n(p), n(alpha), n(1.0)]);
        exact(inverse(a), 0.9);
        error(inverse(a.next_up()), Num);
        // Trial 679 stalls, so the search keeps its best point.
        exact(
            inverse(f64::from_bits(0x4076_3405_4d7f_111d)),
            f64::from_bits(0x3fec_cccc_cccc_c9f9),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-hix30. The stored complement
/// of x is one. The reflected shift still needs EXP(2 * LN(x)) for
/// its last term. Using x squared gives ...ed66 on all three rows.
/// A single subtraction from one gives ...ed67 on the middle row.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cdf_reflected_shift_keeps_the_small_coordinate() {
    let x = f64::from_bits(0x3a22_47e8_2ab6_c9c5);
    let shape = f64::from_bits(0x45ec_01e4_9f59_b5c1);
    let p = f64::from_bits(0x3fef_323f_2c7f_ed68);
    for (beta, expected) in [
        (shape.next_down(), p.next_down()),
        (shape, p),
        (shape.next_up(), p),
    ] {
        let mut args = vec![n(x), n(3.5), n(beta)];
        exact(call("BETADIST", args.clone()), expected);
        args.push(b(true));
        exact(call("BETA.DIST", args), expected);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-hix30. Reflection puts the
/// large shape first. At alpha = 0.5 and 1 the reflected start at
/// 1 - 1e-6 has zero density. With both shapes above one the starting
/// estimate rounds to one and the shape sum absorbs alpha.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_reflected_start_at_the_unit_shape() {
    let p = f64::from_bits(0x3fef_323f_2c7f_ed68);
    let beta = f64::from_bits(0x45ec_01e4_9f59_b5c1);
    let reflected = f64::from_bits(0x3eb0_c6f7_a0b8_0000);
    for name in ["BETAINV", "BETA.INV"] {
        let inverse = |alpha| call(name, vec![n(p), n(alpha), n(beta)]);
        exact(inverse(0.5), reflected);
        exact(inverse(1.0), reflected);
        error(inverse(1.0_f64.next_up()), Num);
        error(inverse(3.5), Num);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-axeqh. With the second shape
/// at DBL_MIN, the gamma mass times that shape rounds to zero between
/// the first two rows. The fraction still produces a normal upper tail.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cdf_keeps_the_gamma_fraction_when_mass_times_shape_underflows() {
    let f = f64::from_bits;
    for (a, expected) in [
        (0x4060_0660_b3d5_8cec, 0x3664_484b_feeb_c2a4),
        (0x4060_0660_b3d5_8ced, 0x3664_484b_feeb_c27b),
        // Two fraction steps here give the predecessor of 1e-30.
        (0x40a0_630a_830c_8772, 0x0350_0000_0000_0325),
        // The uncorrected tail itself crosses 2^-970.
        (0x40a0_630a_830c_8773, 0x0350_0000_0000_0126),
        (0x40a0_630a_830c_8774, 0),
    ] {
        let mut args = vec![n(0.75), n(f(a)), n(f64::MIN_POSITIVE)];
        exact(call("BETADIST", args.clone()), f(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f(expected));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-axeqh. Both scaled coordinates
/// from deep seed 2 exceed 0.99 and use the complementary coordinate.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cdf_keeps_the_gamma_fraction_on_scaled_intervals() {
    let f = f64::from_bits;
    exact(
        call(
            "BETA.DIST",
            vec![
                n(f(0xc09f_3ea7_e4b2_dc71)),
                n(f(0x41d0_e0dc_4d1d_4cf3)),
                n(f(0x08bb_1031_42f1_2f37)),
                n(f(0x40ac_88ea_97c7_8112)),
                n(f(0xc207_1df2_2d75_0498)),
            ],
        ),
        f(0x293e_339a_2134_625a),
    );
    exact(
        call(
            "BETADIST",
            vec![
                n(-0.5),
                n(10000.0),
                n(f64::MIN_POSITIVE),
                n(-100.0),
                n(0.001),
            ],
        ),
        f(0x352d_90a4_c2df_fd20),
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-od6en. Reducing 1.5 to 0.5
/// exposes the gamma tail separately. Each pair advances x by one ulp.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cdf_tests_the_gamma_tail_before_adding_the_shift() {
    let f = f64::from_bits;
    for (x, a, tail, shifted) in [
        // The tail reaches 2^-970 while its correction stays subnormal.
        (0x3fef_ffff_eb1b_c87e, 17179869184.0, 0, 0x03f4_e834_4f44_1ac6),
        (0x3fef_ffff_eb1b_c87f, 17179869184.0, 0x0350_0000_b8ca_9b10, 0x03f4_ec36_ebf8_eb41),
        // The shift itself reaches 2^-970. The discarded tail would
        // have put both sums over that threshold.
        (0x3fef_fffe_ae22_66f9, 1073741824.0, 0, 0),
        (0x3fef_fffe_ae22_66fa, 1073741824.0, 0, 0x0350_0000_0ebc_ec2b),
        // A normal correction preserves even a tail below 2^-970.
        (0x3fef_fffe_afef_23b5, 1073741824.0, 0, 0x03a2_3dcc_efd6_4cf0),
        (0x3fef_fffe_afef_23b6, 1073741824.0, 0x02fb_c536_4cd1_d203, 0x03a2_4145_bb14_90d9),
    ] {
        for (shape, expected) in [(0.5, tail), (1.5, shifted)] {
            let mut args = vec![n(f(x)), n(a), n(shape)];
            exact(call("BETADIST", args.clone()), f(expected));
            args.push(b(true));
            exact(call("BETA.DIST", args), f(expected));
        }
    }
}

/// dc-od6en. When the gamma prefactor vanishes, the twenty-step shift
/// keeps its normal seed on either side of 2^-970. Adding the gamma
/// term to the larger seed raises the result by one ulp.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_cdf_keeps_the_twenty_step_shift_when_the_prefactor_flushes() {
    for (a, expected) in [
        (0.5 * f64::EPSILON, 0x0360_0000_0000_007d),
        (2.0 * f64::EPSILON, 0x0340_0000_0000_0082),
    ] {
        let mut args = vec![n(127.0 / 128.0), n(a), n(f64::MIN_POSITIVE)];
        exact(call("BETADIST", args.clone()), f64::from_bits(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f64::from_bits(expected));
    }
}

/// dc-od6en. Both coordinates miss p by one ulp in Excel. Adding the
/// discarded tail would make the later coordinate look like an exact root.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_keeps_the_earlier_root_when_the_gamma_tail_flushes() {
    let f = f64::from_bits;
    let a = f(0x3cb3_d340_86ac_d721);
    let shape = f(0x0014_7037_f70b_eafb);
    let p = f(0x0350_7eae_2f81_51bc);
    let root = f(0x3fee_9cf0_c67f_e171);
    for x in [root, f(0x3fef_a6d9_4820_751e)] {
        exact(call("BETA.DIST", vec![n(x), n(a), n(shape), b(true)]), p.next_down());
    }
    for name in ["BETAINV", "BETA.INV"] {
        exact(call(name, vec![n(p), n(a), n(shape)]), root);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-6uic0. Each pair differs
/// by one ulp of probability. A tighter bound sends the next step
/// through another division by three and exhausts the trial budget.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_bounds_overflowing_corrections() {
    let f = f64::from_bits;
    for name in ["BETAINV", "BETA.INV"] {
        let inverse = |p, a, shape| call(name, vec![n(f(p)), n(f(a)), n(f(shape))]);
        // The first two full corrections have a finite product on the
        // lower probability and overflow on its successor.
        let (p, a, shape) = (
            0x3702_b44d_5718_0f17,
            0x408b_551c_ec72_aa12,
            0x4002_279d_6141_a7f9,
        );
        exact(inverse(p, a, shape), f(0x3fec_640a_a302_90fb));
        error(inverse(p + 1, a, shape), Num);

        // The next density squared crosses below the normal range.
        // Both products overflow, but only the first bound is thirded.
        let (p, a, shape) = (
            0x3158_8306_da58_bf04,
            0x4094_5750_215f_ef43,
            0x4010_c422_f14e_8294,
        );
        error(inverse(p, a, shape), Num);
        exact(inverse(p + 1, a, shape), f(0x3feb_f3d9_31cc_540c));

        // Straddle the actual step limit on the two density paths.
        for (p, a, shape, root) in [
            (
                0x3265_76fa_04f0_5958,
                0x4096_8b97_fe81_9e1c,
                0x400f_d8f7_dcdd_2fad,
                0x3fec_92eb_4766_03a7,
            ),
            (
                0x3b33_90b6_4b0d_e5cb,
                0x4075_7de9_1959_1c41,
                0x3ff2_4e6d_dc1e_c0e1,
                0x3feb_6ba2_8b6f_5312,
            ),
        ] {
            exact(inverse(p, a, shape), f(root));
            error(inverse(p + 1, a, shape), Num);
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-27lhn. The expansion adds
/// corrections in pairs. Adding the stored pair to the running sum
/// rounds to a midpoint in x87 precision at orders 4 and 5 in the
/// first case and 6 and 7 in the second. A direct binary64 addition
/// changes both the probability at the seed and the final quantile.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_basym_adds_the_later_pairs_at_x87_precision() {
    let f = f64::from_bits;
    for (a, shape, seed, cdf, p, root) in [
        (
            0x40ee_c04c_2528_8d41,
            0x4180_2d69_c136_c3cf,
            0x3f5e_0809_03a4_6cec,
            0x3f6b_c290_e817_6623,
            0x3f6b_c290_685f_e811,
            0x3f5e_0809_0375_8461,
        ),
        (
            0x40cd_f4a3_ab00_388f,
            0x4160_bde0_f754_fe72,
            0x3f5b_fc82_c0d1_c00e,
            0x3f74_053a_8ebb_2a0a,
            0x3f74_053c_3605_364d,
            0x3f5b_fc82_c27a_3dda,
        ),
    ] {
        let mut args = vec![n(f(seed)), n(f(a)), n(f(shape))];
        exact(call("BETADIST", args.clone()), f(cdf));
        args.push(b(true));
        exact(call("BETA.DIST", args), f(cdf));
        for name in ["BETAINV", "BETA.INV"] {
            exact(call(name, vec![n(f(p)), n(f(a)), n(f(shape))]), f(root));
        }
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-vloot. Near a midpoint of the
/// partial sum, the second and third orders reveal stores in the moment,
/// the geometric sum's quotient and the coefficient recurrence.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_basym_stores_the_moment_and_coefficient_products() {
    let f = f64::from_bits;
    for (x, a, shape, expected) in [
        (0x3fef_f7d6_be8a_b88e, 0x4190_1c19_1122_1ea5, 0x40f0_0493_d3e8_1d56, 0x3d8e_deea_aadd_7931),
        (0x3fef_ed8c_4a94_0f0c, 0x416f_eb87_ade9_1c45, 0x40e1_ec1c_0c11_2cd1, 0x3e4d_c9eb_a910_acfb),
        (0x3fd7_9fcb_56ad_7597, 0x40ec_0261_1cbf_cf1c, 0x40f6_e053_e52e_f067, 0x3c62_95b6_764b_bd2c),
        (0x3fb2_cd3e_fc88_d82d, 0x40f7_ec33_e046_7984, 0x4132_47d1_a181_0754, 0x3bab_e0f9_d3d2_8aec),
        (0x3fef_7706_8557_d5e2, 0x416a_6550_7afa_e765, 0x410b_f7b2_3ac4_04fc, 0x3844_1bb5_e1f9_35d1),
    ] {
        let mut args = vec![n(f(x)), n(f(a)), n(f(shape))];
        exact(call("BETADIST", args.clone()), f(expected));
        args.push(b(true));
        exact(call("BETA.DIST", args), f(expected));
    }

    // The binomial callers reach the same small tail from opposite sides.
    let p = f(0x3fef_2d1d_9abd_bb54);
    let tail = f(0x3f87_7e34_4a47_2e87);
    exact(call("NEGBINOM.DIST", vec![n(10046.0), n(389033.0), n(p), b(true)]), tail);
    for name in ["BINOM.DIST", "BINOMDIST"] {
        exact(call(name, vec![n(10046.0), n(399079.0), n(1.0 - p), b(true)]), tail);
    }
}

/// dc-vloot. The first CDF was two ulps high. That moved the Newton
/// step by one ulp of the root, also visible after subtracting the seed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_uses_the_stored_asymptotic_correction() {
    let f = f64::from_bits;
    let a = f(0x40c4_dc3a_9574_72f2);
    let shape = f(0x4166_0cd4_3e7d_ad2e);
    let seed = f(0x3f4d_8476_a271_5777);
    let p = f(0x3f79_0f9e_9d7c_5511);
    exact(call("BETA.DIST", vec![n(seed), n(a), n(shape), b(true)]), f(0x3f79_0f98_b8a2_1544));
    for name in ["BETAINV", "BETA.INV"] {
        let mut args = vec![n(p), n(a), n(shape)];
        exact(call(name, args.clone()), f(0x3f4d_8476_a892_3ca4));
        args.extend([n(-seed), n(1.0 - seed)]);
        exact(call(name, args), f(0x3da8_8394_b400_0000));
    }
}

/// dc-8t0nh. At the inverse's initial estimate the CDF reaches the
/// same rounding boundary. The reflected search uses that CDF too.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_checks_the_asymptotic_series_at_the_start() {
    let p = f64::from_bits(0x3f5c_7645_9d87_e476);
    let a = f64::from_bits(0x4125_f54c_f713_e17a);
    let shape = 0x5edf_97b1_9f35_e86f;
    let b = f64::from_bits(shape);
    for name in ["BETAINV", "BETA.INV"] {
        exact(call(name, vec![n(p), n(a), n(b)]), f64::from_bits(0x2236_2a33_bad4_9976));
        error(call(name, vec![n(p), n(a), n(f64::from_bits(shape + 1))]), Num);
        exact(call(name, vec![n(1.0 - p), n(b), n(a)]), 1.0);
    }

    // dc-hm3ci. The larger shape advances one word and the relative
    // offset at the initial estimate drops below the normal range.
    let p = f64::from_bits(0x3fdf_ecba_fa74_441a);
    let a = f64::from_bits(0x40d0_4857_7613_3bbc);
    let shape = 0x7fc6_d915_bfaf_0000;
    for name in ["BETAINV", "BETA.INV"] {
        error(call(name, vec![n(p), n(a), n(f64::from_bits(shape))]), Num);
        let b = f64::from_bits(shape + 1);
        exact(call(name, vec![n(p), n(a), n(b)]), f64::from_bits(0x00f6_cdc4_3c6e_ee60));
        exact(call(name, vec![n(1.0 - p), n(b), n(a)]), 1.0);
    }
}

/// Excel 20527 (dc-j9k.309, .354): a significance of 309 or more places is #DIV/0! (10^309
/// overflows) in PERCENTRANK, PERCENTRANK.INC and PERCENTRANK.EXC, after the out-of-range
/// (#N/A) and the single-member checks; 308 places still answer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn percentrank_significance_beyond_308_places_is_div0() {
    for name in ["PERCENTRANK", "PERCENTRANK.INC", "PERCENTRANK.EXC"] {
        let data = || col(&[1.0, 2.0, 4.0, 7.0, 11.0]);
        error(call(name, vec![data(), n(3.3), n(309.0)]), Div0);
        assert!(number(call(name, vec![data(), n(3.3), n(308.99999999)])) > 0.0); // truncates to 308
        error(call(name, vec![data(), n(4.0), n(1e100)]), Div0);
        error(call(name, vec![data(), n(100.0), n(309.0)]), NA);
        error(call(name, vec![data(), n(3.3), n(-400.0)]), Num);
        exact(call(name, vec![col(&[5.0]), n(5.0), n(309.0)]), 1.0);
    }
    exact(call("PERCENTRANK.INC", vec![col(&[1.0, 2.0, 4.0, 7.0, 11.0]), n(4.0), n(308.0)]), 0.5);
}

/// Excel 20527 (dc-j9k.310/.311/.312/.355/.356): the truncated rank is published from the
/// 15-digit reading as N * 10^(places - k) / POWER(10, places), so high significance carries the
/// scale's rounding: PERCENTRANK.INC of these two-member ranges differs from the plain
/// truncation by 1 to 12 ulps.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn percentrank_publishes_the_fifteen_digit_reading_through_the_decimal_scale() {
    let b = f64::from_bits;
    let pair = |lo: u64, hi: u64| col(&[b(lo), b(hi)]);
    for name in ["PERCENTRANK", "PERCENTRANK.INC"] {
        exact(
            call(name, vec![pair(0x403c_80c7_3bcd_cbc0, 0x408b_1fff_7237_acf1), n(b(0x4062_5ffe_0000_0000)), n(b(0x4063_3800_0000_0000))]),
            b(0x3fc2_1145_962b_771d),
        );
        exact(
            call(name, vec![pair(0x403c_80c7_3bcd_cbc0, 0x408b_1fff_7237_acf1), n(b(0x4052_5ffe_0000_0000)), n(b(0x4063_3800_0000_0000))]),
            b(0x3fab_716e_2c52_88c6),
        );
        exact(
            call(name, vec![pair(0xc08b_6e83_a2d1_de9e, 0x408d_ccfb_2936_3193), n(b(0x4072_2fc0_0000_0000)), n(b(0x4071_4002_0000_0000))]),
            b(0x3fe4_6c06_7b1f_2ddf),
        );
        exact(
            call(name, vec![col(&[1.0, 2.0, 4.0, 7.0, 11.0]), n(3.3), n(100.0)]),
            b(0x3fda_6666_6666_6667),
        );
        exact(
            call(name, vec![col(&[1.0, 2.0, 3.0, 4.0]), n(2.0), n(23.0)]),
            f64::from_bits(0x3fd5_5555_5555_5550 + 0),
        );
    }
}

/// Excel 20527 (dc-j9k.313, .328, .331): SUMX2MY2, SUMX2PY2 and SUMXMY2 pair the cells in
/// row-major order when the two ranges have the same count of cells, whatever their shapes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sum_of_squares_pairs_ranges_of_equal_count_with_different_shapes() {
    let square = || arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
    let column = || col(&[1.0, 2.0, 4.0, 8.0]);
    exact(call("SUMX2MY2", vec![square(), column()]), -55.0);
    exact(call("SUMX2PY2", vec![square(), column()]), 115.0);
    exact(call("SUMXMY2", vec![square(), column()]), 17.0);
    for name in ["SUMX2MY2", "SUMX2PY2", "SUMXMY2"] {
        error(call(name, vec![square(), col(&[1.0, 2.0, 3.0])]), NA);
    }
}

/// Excel 20527 (dc-j9k.286-288): TINV and T.INV.2T answer #DIV/0! at one degree and #NUM! at more
/// for a probability of either sign whose magnitude lies from DBL_MIN to 0x001ffffffffffffe;
/// 0x001fffffffffffff and above are computed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn t_inverse_two_tailed_refuses_the_first_normal_binade_of_probability() {
    let b = f64::from_bits;
    for name in ["TINV", "T.INV.2T"] {
        for p in [0x0010_0000_0000_0000_u64, 0x0010_0000_0000_0001, 0x0010_0000_0000_0253, 0x001f_ffff_ffff_fffe] {
            error(call(name, vec![n(b(p)), n(1.0)]), Div0);
            error(call(name, vec![n(-b(p)), n(1.0)]), Div0);
            for df in [2.0, 3.0, 4.0, 100.0] {
                error(call(name, vec![n(b(p)), n(df)]), Num);
                error(call(name, vec![n(-b(p)), n(df)]), Num);
            }
        }
        assert!(number(call(name, vec![n(b(0x001f_ffff_ffff_ffff)), n(1.0)])) > 0.0);
        assert!(number(call(name, vec![n(b(0x0020_0000_0000_0000)), n(4.0)])) > 0.0);
        error(call(name, vec![n(-b(0x001f_ffff_ffff_ffff)), n(1.0)]), Num);
    }
}

/// Excel 20527 (dc-j9k.284): GAMMAINV and GAMMA.INV answer #NUM! when the small-shape power seed's
/// logarithm overflows in the division by the shape (shape DBL_MIN, p = 0.0074), not zero; a seed
/// that only underflows (p = 0.3) is still zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_inverse_small_shape_seed_overflow_is_num() {
    let b = f64::from_bits;
    for name in ["GAMMAINV", "GAMMA.INV"] {
        for beta in [b(0x0010_0000_0000_0000), b(0x0010_0000_0000_0002), 1.0, 1e10] {
            error(call(name, vec![n(b(0x3f7e_4f76_5fd8_adac)), n(b(0x0010_0000_0000_0000)), n(beta)]), Num);
            error(call(name, vec![n(b(0x3f7e_4f76_5fd8_adac)), n(b(0x0010_0000_0000_0002)), n(beta)]), Num);
        }
    }
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.80): the cumulative
/// correction's stored numerator lands on a binary64 midpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weibull_cumulative_correction_dc_j9k_80() {
    let b = f64::from_bits;
    for name in ["WEIBULL", "WEIBULL.DIST"] {
        exact(
            call(
                name,
                vec![
                    n(b(0x4045_7fff_ffff_ffff)),
                    n(b(0x3feb_4646_cd8e_6755)),
                    n(b(0x408c_1acd_dc60_2ab6)),
                    n(-0.5),
                ],
            ),
            b(0x3fb2_79dd_9f2d_8e64),
        );
    }
}

/// Excel 20527 (dc-j9k.255): WEIBULL.DIST and WEIBULL answer #NUM! when the stored exponent
/// product alpha * ln(x / beta) overflows (a huge shape with a ratio below one), not zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn weibull_exponent_product_overflow_is_num() {
    let b = f64::from_bits;
    for name in ["WEIBULL.DIST", "WEIBULL"] {
        for cumulative in [true, false] {
            error(
                call(name, vec![
                    n(b(0x7f5d_3f1e_e25a_84df)), n(b(0x7fd8_d766_ca02_60b9)), n(b(0x7fc9_c0d7_b054_f143)),
                    f1_support::b(cumulative),
                ]),
                Num,
            );
        }
    }
}

/// Excel 20527 (dc-j9k.337, .338): GAMMA of an integer is the reverse product through 88 and the
/// Stirling series from 89 (the reverse product is 1 to 16 ulps off from there).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_integers_switch_to_the_stirling_series_at_89() {
    let b = f64::from_bits;
    exact(call("GAMMA", vec![n(100.0)]), b(0x6051_66c6_98cf_183e));
    exact(call("GAMMA", vec![n(b(0x4061_8000_0000_0000))]), b(0x718d_8895_7d1c_3025));
    exact(call("GAMMA", vec![n(89.0)]), b(0x5bd0_550c_4b30_7440));
    let mut product = 1.0;
    for k in (2..88).rev() {
        product *= k as f64;
    }
    exact(call("GAMMA", vec![n(88.0)]), product);
}

/// Excel 20527 (dc-j9k.282, .283): below |x| = 1 SINH is the half difference of two expm1 values,
/// each with its arithmetic stored through x87, which truncates where the binary64 form rounds up
/// for inputs with trailing zero mantissa bits (SINH(2^-25) is 2^-25, not one ulp above).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sinh_small_arguments_use_the_stored_expm1_difference() {
    let b = f64::from_bits;
    for (x, want) in [
        (0xbe90_0000_0000_0000_u64, 0xbe90_0000_0000_002a_u64),
        (0xbe8f_ffff_ffff_fef8, 0xbe8f_ffff_ffff_ff4c),
        (0x3e60_0000_0000_0000, 0x3e60_0000_0000_0000),
        (0x3e70_0000_0000_0000, 0x3e70_0000_0000_0002),
        (0x3e80_0000_0000_0000, 0x3e80_0000_0000_000a),
        (0x3ea0_0000_0000_0000, 0x3ea0_0000_0000_00aa),
        (0x3ea0_0000_0000_1000, 0x3ea0_0000_0000_10aa),
    ] {
        exact(call("SINH", vec![n(b(x))]), b(want));
    }
}

/// Excel 20527 (dc-j9k.359): CONFIDENCE.NORM scales the inverse by the x87-stored quotient
/// sd / sqrt(n); with a huge deviation the binary64 product was one ulp low.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn confidence_norm_scales_by_the_stored_quotient() {
    let b = f64::from_bits;
    for name in ["CONFIDENCE.NORM", "CONFIDENCE"] {
        exact(
            call(name, vec![n(b(0x3fea_74f0_f20f_283a)), n(b(0x7fe1_ccf3_85eb_c8a1)), n(b(0x430c_6bf5_2634_0010))]),
            b(0x7e30_88a0_a567_ff78),
        );
    }
}

/// dc-j9k.505 (Excel 20625): the cumulative and right-tail F calls store the ratio d2 / (d1 x) when
/// d1 x < d2 (beyond the binary64 range it is #NUM!), and read a stored beta argument below the
/// normal range as zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_dist_tiny_x_ratio_overflow_and_subnormal_argument() {
    use calc_func::value::WorksheetErrorCode::Num;
    let f = |name: &str, x: f64, d1: f64, d2: f64, cum: Option<bool>| {
        let mut args = vec![n(x), n(d1), n(d2)];
        if let Some(c) = cum {
            args.push(b(c));
        }
        call(name, args)
    };
    error(f("F.DIST", f64::from_bits(0x0010_0000_0000_0003), 2.0, 2000.0, Some(true)), Num);
    error(f("F.DIST", 1e-307, 2.0, 2000.0, Some(true)), Num);
    error(f("F.DIST.RT", 1e-307, 2.0, 2000.0, None), Num);
    error(f("FDIST", 1e-307, 2.0, 2000.0, None), Num);
    exact(f("F.DIST", 1e-305, 2.0, 2000.0, Some(true)), 0.0);
    exact(f("F.DIST", 1e-307, 1.0, 10.0, Some(true)), 0.0);
    exact(f("F.DIST", 2.3e-308, 1.0, 3.0, Some(true)), 0.0);
    exact(f("F.DIST.RT", 1e-307, 1.0, 1.0, None), 1.0);
}

/// dc-j9k.520 (Excel 20625): SKEW.P takes SKEW's stored x87 stages with the population divisor. Four
/// range arguments of mixed magnitude, the fuzz representative, ended one ulp low in plain f64.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn skew_p_stores_every_stage_like_skew() {
    let v = |bits: u64| f64::from_bits(bits);
    let range = |rows: Vec<Vec<f64>>| arr(rows);
    exact(
        call(
            "SKEW.P",
            vec![
                range(vec![vec![v(0xc0189ae766bd2376), v(0xc0e22b5e3d3b7a0c), v(0x40dc124de1f5abc0)]]),
                range(vec![vec![v(0x3f23756a3566ec57)], vec![v(0xbf15536ff536e47b)], vec![v(0xc0057111aa501a0f)]]),
                range(vec![vec![v(0x3f3c7d7cf5adee2c), v(0xc0d41794df78c9a6)], vec![v(0x40880a2c3d2139a0), v(0x405ca4f2c59039e1)]]),
                range(vec![vec![v(0xbf0d4c7adb931cf0)], vec![v(0xc029962b25dba29a)], vec![v(0x403997460e1d68e5)]]),
            ],
        ),
        v(0xbfe15796826e4e3f),
    );
}

/// Excel 16.0.20625 (dc-j9k.531): in the array form a k that is a reference to a cell holding an
/// error is #VALUE!, while a k typed as the error propagates it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn aggregate_k_cell_error_is_value() {
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(1.0), n(5.0), n(3.0)]);
    sheet.column(1, 2, vec![e(NA), n(2.0)]);
    let data = sheet.area(1, 1, 3, 1);
    let k_error = sheet.area(1, 2, 1, 2);
    let k_two = sheet.area(2, 2, 2, 2);
    for function in [14.0, 15.0, 16.0, 17.0, 18.0, 19.0] {
        for option in [4.0, 6.0] {
            error(call_on(&mut sheet, "AGGREGATE", vec![n(function), n(option), data.clone(), k_error.clone()]), Value);
            error(call_on(&mut sheet, "AGGREGATE", vec![n(function), n(option), data.clone(), e(NA)]), NA);
        }
    }
    exact(call_on(&mut sheet, "AGGREGATE", vec![n(14.0), n(4.0), data, k_two]), 3.0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn aggregate_validates_rank_before_selecting_the_order_statistic() {
    // Touchstone Excel 16.0.20625.20174: neither selector admits the word above
    // the count. Within the range, selector 14 converts to ascending order first.
    let eval = |selector, rank| call("AGGREGATE", vec![n(selector), n(7.0), col(&[3.0, 1.0, 2.0]), n(rank)]);
    error(eval(14.0, 3.0_f64.next_up()), Num);
    error(eval(15.0, 3.0_f64.next_up()), Num);
    exact(eval(14.0, 3.0), 1.0);
    exact(eval(15.0, 3.0), 3.0);
    exact(eval(14.0, 1.5), 2.0);
    exact(eval(15.0, 1.5), 1.0);
}


/// dc-j9k.686/687 (Excel 16.0.20625): x / beta overflowing is #NUM! for every shape, cumulative or density,
/// before the normaliser's #DIV/0!; a finite quotient with a huge shape stays #DIV/0!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_dist_overflowing_scaled_coordinate_is_num() {
    let min = f64::MIN_POSITIVE;
    for cumulative in [true, false] {
        for (x, alpha, beta) in [
            (1e300, 2.0, 1e-10),
            (1e300, 1.0, 1e-10),
            (1e300, 0.5, 1e-10),
            (1e300, 1e300, 1e-10),
            (8e307, 1.5e308, 0.1),
            (100.0, 8.6e307, min),
        ] {
            error(call("GAMMA.DIST", vec![n(x), n(alpha), n(beta), b(cumulative)]), Num);
        }
        error(call("GAMMA.DIST", vec![n(100.0), n(8.6e307), n(1e-300), b(cumulative)]), Div0);
    }
}

/// Excel 16.0.20625 stores the PC64 quotient for the cumulative scaled coordinate.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_cdf_stores_the_scaled_coordinate_through_x87() {
    let cases = [
        (0x3f82_dbac_2ad9_79d8, 0.5, 0x4036_8d9e_52ca_5170, 0x3f97_5812_3bf6_b0cf),
        (0x3fd3_7749_23dd_296a, 1.0, 0x3fd2_b789_9232_b375, 0x3fe4_b08d_3ce3_e861),
        (0x3fff_b87a_b0f3_1e04, 2.0, 0x402b_3fd8_9d07_a45e, 0x3f83_b04e_54d4_19f6),
    ];
    for function in ["GAMMA.DIST", "GAMMADIST"] {
        for (x, shape, scale, expected) in cases {
            let args = vec![n(f64::from_bits(x)), n(shape), n(f64::from_bits(scale)), b(true)];
            exact(call(function, args), f64::from_bits(expected));
        }
    }
}

/// Excel 16.0.20625 retains subnormal chi-square upper tails at two degrees of freedom.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_square_upper_tail_underflow_follows_the_degrees_of_freedom() {
    let cases = [
        (1420.0, 2.0, 0x0003_3802_fd28_b3c3),
        (1480.0, 2.0, 0x0000_0000_0000_0055),
        (1430.0, 3.0, 0),
        (1440.0, 4.0, 0),
    ];
    for function in ["CHISQ.DIST.RT", "CHIDIST"] {
        for (x, df, expected) in cases {
            exact(call(function, vec![n(x), n(df)]), f64::from_bits(expected));
        }
    }
    for function in ["CHISQ.TEST", "CHITEST"] {
        let observed = col(&[f64::from_bits(0x4043_bc42_213e_e0c9), 1.0, 1.0]);
        let expected = col(&[1.0, 1.0, 1.0]);
        exact(call(function, vec![observed, expected]), f64::from_bits(0x55));
    }
}

/// Excel 16.0.20625.20142 stores the per-pair division through x87 (dc-j9k.823).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chisq_test_stores_the_squared_deviation_quotient_through_x87() {
    let observed = [
        0xc07a_162f_56f8_d510, 0x407a_803e_8c99_1c1c, 0xc05b_a935_fdc5_5808, 0x4068_8864_b1db_a6a4,
    ].map(f64::from_bits);
    let expected = [
        0x407a_a535_c8ce_8b9a, 0xc07e_5e7e_8d6a_dadf, 0x4069_d6b0_31c0_d8e0, 0x4071_e6f4_8e5f_2310,
    ].map(f64::from_bits);
    for function in ["CHISQ.TEST", "CHITEST"] {
        exact(
            call(function, vec![col(&observed), col(&expected)]),
            f64::from_bits(0x2a7d_6852_d65d_393a),
        );
        exact(
            call(function, vec![
                col(&[observed[0] * 0.125, 1.0, 1.0, 1.0]),
                col(&[expected[0] * 0.125, 1.0, 1.0, 1.0]),
            ]),
            f64::from_bits(0x36bf_7bd8_bb31_e295),
        );
    }
}

/// Excel 16.0.20625 (lane fxd1, 2026-12-11): the difference, the square and the running sum are x87
/// operations each stored, like the quotient. Fuzz row fxd1-CHISQ.TEST seed 1211021 (900 ulp with a
/// binary64 difference and square) and a row built so that only the sum's double rounding decides.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chisq_test_forms_every_step_on_the_x87() {
    let b = f64::from_bits;
    let fuzz_observed = [0xc07a_ced1_7155_c44c, 0xc05b_cf40_9ce4_d1d0, 0xc078_b68e_8fbb_f752].map(b);
    let fuzz_expected = [0xc089_04da_841b_d34c, 0xc067_22c8_2629_997c, 0x4080_16f6_777d_dd4a].map(b);
    let tie_observed = [0x3f70_0003_0000_2000, 0x3ea7_9d68_0000_0000].map(b);
    let tie_expected = [0x3f70_0002_0000_0000, 0x3d10_0000_0000_0000].map(b);
    for function in ["CHISQ.TEST", "CHITEST"] {
        exact(call(function, vec![col(&fuzz_observed), col(&fuzz_expected)]), b(0x007c_3c00_873e_0f08));
        exact(call(function, vec![col(&tie_observed), col(&tie_expected)]), b(0x3e2e_875e_2c28_9f17));
    }
}

/// dc-j9k.684 (Excel 16.0.20625): inside the last interval of a two- or three-point ascending timeline the
/// confidence interval is zero, as for four or more points; the interval's ends (within 0.001) and earlier intervals are #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_confint_is_zero_inside_the_last_interval_of_short_histories() {
    let b = f64::from_bits;
    let confint = |t: f64, y: &[f64], x: &[f64]| call("FORECAST.ETS.CONFINT", vec![n(t), col(y), col(x)]);
    // The sweep representative: two points, irregular step, target inside.
    let y = [b(0x4075_9559_57c8_34a8), b(0x4078_0f8e_1616_cd7c)];
    let x = [b(0xc057_b8d6_f9e9_c7b0), b(0x4078_754c_fd22_5dd0)];
    exact(confint(b(0x4049_f0a6_5acc_849a), &y, &x), 0.0);
    error(confint(-100.0, &y, &x), Num);
    for (ys, xs) in [(vec![1.0, 3.0], vec![1.0, 2.0]), (vec![1.0, 3.0, 2.0], vec![1.0, 2.0, 3.0])] {
        let k = xs.len();
        let (a, c) = (xs[k - 2], xs[k - 1]);
        for fraction in [0.25, 0.5, 0.9] {
            exact(confint(a + fraction * (c - a), &ys, &xs), 0.0);
        }
        error(confint(c, &ys, &xs), Num);
        error(confint(a, &ys, &xs), Num);
        error(confint(xs[0] - 0.5, &ys, &xs), Num);
    }
    error(confint(1.5, &[1.0, 3.0, 2.0], &[1.0, 2.0, 3.0]), Num);
}

/// dc-fvnal (Excel 16.0.20625 through Touchstone, fc7): inside the last interval of an ascending timeline
/// FORECAST.ETS.CONFINT is 0 exactly when -0.999 <= (target - last) / step <= -0.001 in binary64, else #NUM!.
/// Bisected to the adjacent binary64 target on four timelines (steps 1, 3, 7 and 0.1).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_confint_last_interval_snaps_at_a_thousandth_of_a_step() {
    let values = col(&[3.0, 5.0, 4.0, 7.0, 6.0, 9.0]);
    let line = |start: f64, step: f64| -> CalcValue {
        col(&(0..6).map(|k| start + step * f64::from(k)).collect::<Vec<_>>())
    };
    let rows: [(f64, f64, f64, bool); 12] = [
        (1.0, 1.0, 5.001, true),
        (1.0, 1.0, 5.0009999999999994, false),
        (1.0, 1.0, 5.999, true),
        (1.0, 1.0, 5.9990000000000006, false),
        (1.0, 1.0, 5.005, true),
        (1.0, 1.0, 5.99, true),
        (10.0, 3.0, 22.003, true),
        (10.0, 3.0, 22.002999999999997, false),
        (10.0, 3.0, 24.997, true),
        (10.0, 3.0, 24.997000000000003, false),
        (0.0, 0.1, 0.4001, true),
        (0.0, 0.1, 0.40009999999999996, false),
    ];
    for (start, step, target, zero) in rows {
        let got = call("FORECAST.ETS.CONFINT", vec![n(target), values.clone(), line(start, step)]);
        if zero {
            exact(got, 0.0);
        } else {
            error(got, calc_func::value::WorksheetErrorCode::Num);
        }
    }
    // Exactly a thousandth of a step before the last time snaps to it: #NUM! (lane cbn1, run 7, fuzz
    // seed 20261217: (target - last) / step is -0.001 in binary64 on both rows), while exactly 0.999
    // of a step before it stays zero (22.003 above).
    let w = f64::from_bits;
    error(
        call("FORECAST.ETS.CONFINT", vec![
            n(w(0xc068d8fad39d5305)),
            col(&[w(0xbf39b64e6af0ae25), w(0xbf50606e913209af)]),
            col(&[w(0xc1086ce7e590a150), w(0x3ff504d7b8c1d9ee)]),
        ]),
        calc_func::value::WorksheetErrorCode::Num,
    );
    error(
        call("FORECAST.ETS.CONFINT", vec![
            n(0.0),
            col(&[w(0xbf7d16a69c71063a), w(0x412b340c2921b215)]),
            col(&[w(0xc0c3734698e5cff9), w(0x4023efe1dc8822d3)]),
            n(0.0),
        ]),
        calc_func::value::WorksheetErrorCode::Num,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_cancelled_result_is_zero_dc_j9k_711() {
    // Excel 16.0.20625: a forecast under 3e-7 in magnitude and under a thousandth of the history's
    // largest value is 0 (the cancellation residue of the fit), not the residue.
    let ets = |target: f64, y: &[f64]| {
        let t: Vec<f64> = (1..=y.len()).map(|i| i as f64).collect();
        call("FORECAST.ETS", vec![n(target), col(y), col(&t)])
    };
    exact(ets(1.0, &[-1e-7, 1000.0]), 0.0);
    exact(ets(1.0, &[2.5e-7, 1000.0]), 0.0);
    exact(ets(1.0, &[1e-8, 1.001e-5]), 0.0);
    exact(ets(1.0, &[1e-9, 1.0]), 0.0);
    exact(ets(3.0, &[2.0000002, 1.0]), 0.0);
    // The representative: the timeline [1e-7, 1e100], the target before it.
    exact(
        call("FORECAST.ETS", vec![n(-1e-12), col(&[-1e-7, 1000.0]), col(&[1e-7, 1e100])]),
        0.0,
    );
    // Kept: at or above 3e-7, or within a thousandth of the largest value.
    assert!(number(ets(1.0, &[3e-7, 1000.0])) != 0.0);
    assert!(number(ets(1.0, &[1e-8, 9e-6])) != 0.0);
    assert!(number(ets(1.0, &[1e-9, 1e-9])) != 0.0);
}

/// Excel 16.0.20625 (Touchstone, fc10, dc-c3olv): BETA.INV(p, a, 1) with a tiny p and a large a has a cdf that
/// jumps in steps of up to 8e-4 of p; the Newton step stalls and Excel answers the best iterate (residual within
/// 1e-3 of p), where ours answered #NUM! (and FINV(p, 2, d2) fell back to a bisection a few 1e-9 off).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inv_stalled_step_answers_within_a_thousandth_of_p_dc_c3olv() {
    let rows: [(u64, u64, u64); 17] = [
        (0x3d719799812dea11, 0x40f19ca800000000, 0x3feffcdce34ca644),
        (0x3d719799812dea11, 0x40a3880000000000, 0x3fefa5f502c68db1),
        (0x3d719799812dea11, 0x411e848000000000, 0x3fefff8c1c31e1b3),
        (0x3d719799812dea11, 0x408f400000000000, 0x3fef20beb635a51b),
        (0x3d719799812dea11, 0x40c3880000000000, 0x3fefe965589255f3),
        (0x3d719799812dea11, 0x40f86a0000000000, 0x3feffdbc9d6b3211),
        (0x3d719799812dea11, 0x412e848000000000, 0x3fefffc60de3be61),
        (0x3d719799812dea11, 0x416312d000000000, 0x3feffffa3491fc3f),
        (0x3d06849b86a12b9b, 0x40f86a0000000000, 0x3feffd5c077fe5dd),
        (0x3d06849b86a12b9b, 0x412e848000000000, 0x3fefffbc63dd5a1c),
        (0x3d06849b86a12b9b, 0x416312d000000000, 0x3feffff93d7eecd3),
        (0x3d06849b86a12b9b, 0x40c7700000000000, 0x3fefea05a6832331),
        (0x3d06849b86a12b9b, 0x40d3880000000000, 0x3feff2cecd6c20c7),
        (0x3d06849b86a12b9b, 0x40dd4c0000000000, 0x3feff733b495e4d0),
        (0x3d06849b86a12b9b, 0x40e3880000000000, 0x3feff96657d31a6d),
        (0x3d06849b86a12b9b, 0x40e86a0000000000, 0x3feffab82bcf4d9d),
        (0x3d06849b86a12b9b, 0x40f1170000000000, 0x3feffc3a6ad05c8f),
    ];
    for (p, a, excel) in rows {
        exact(
            call("BETA.INV", vec![n(f64::from_bits(p)), n(f64::from_bits(a)), n(1.0), n(0.0), n(1.0)]),
            f64::from_bits(excel),
        );
    }
    let finv: [(u64, u64, u64, u64); 3] = [
        (0x3d719799812dea11, 0x4000000000000000, 0x41019ca800000000, 0x403ba2e3d0d91b87),
        (0x3d719799812dea11, 0x4000000000000000, 0x40b3880000000000, 0x403bc8c8c67235e1),
        (0x3d719799812dea11, 0x4000000000000000, 0x412e848000000000, 0x403ba1bf3173e31b),
    ];
    for (p, d1, d2, excel) in finv {
        exact(
            call("FINV", vec![n(f64::from_bits(p)), n(f64::from_bits(d1)), n(f64::from_bits(d2))]),
            f64::from_bits(excel),
        );
    }
}

/// Excel 16.0.20625 (Touchstone, cx3, dc-5xl4u / dc-j9k.718): nonseasonal ETS parameter search
/// includes `(0.998, 0.249)`, orders candidates by ascending `beta` then descending `alpha` under
/// strict `<`, and runs the smoothing recurrence and squared-error sum through stored x87 PC64
/// arithmetic (`RN53(RN64(...))`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_two_point_parameter_selection_dc_5xl4u() {
    let b = f64::from_bits;
    // dc-j9k.718 fuzz representative (non-integer timeline, CONFINT at target 6936.0).
    exact(
        call(
            "FORECAST.ETS.CONFINT",
            vec![
                n(b(0x40bb180000000000)),
                col(&[b(0x3f2f061d21dfd13d), b(0x4056b790220fc101)]),
                col(&[b(0xbfc05eefc4e79f65), b(0x3f2a3b3baee841d5)]),
            ],
        ),
        b(0x3e93310db15216ef),
    );

    // Pair #47 (x87 PC64 double-rounding in trend update `tr + 0.0833333 * err`), pair #60
    // (`(0.998, 0.249)` candidate), and the two mined tie-breaker histories.
    let stat_cases: [([u64; 2], u64, u64); 4] = [
        ([0xbf38450f757249da, 0xbf4574432f733893], 0x3fc5555821294574, 0x3fb55554c62af21c),
        ([0xbf6b0497369d5a81, 0xbf7d418675ca5c61], 0x3fefef9db22d0e56, 0x3fcfdf3b645a1cac),
        ([0xc1254c690d069d13, 0xc1b8e18a7d0c1b36], 0x3fb999999999999a, 0x3fb95810624dd2f2),
        ([0x3ed3d1c1770d9f0c, 0xc05579134aeb0ae6], 0x3fd55553ef6b5d46, 0x3fc5555821294574),
    ];
    for ([y0, y1], exp_alpha, exp_beta) in stat_cases {
        let ys = col(&[b(y0), b(y1)]);
        let ts = col(&[0.0, 1.0]);
        exact(call("FORECAST.ETS.STAT", vec![ys.clone(), ts.clone(), n(1.0)]), b(exp_alpha));
        exact(call("FORECAST.ETS.STAT", vec![ys, ts, n(2.0)]), b(exp_beta));
    }

    // Fresh out-of-sample two-point histories: STAT(1), STAT(2) and CONFINT(target=10, 0.95, 0).
    let fresh_cases: [([u64; 2], u64, u64, u64); 8] = [
        ([0xc145380f41451ec9, 0xbec43a353c3af899], 0x3feccccccccccccd, 0x3f50624dd2f1a9fc, 0x3e27e1014f330a11),
        ([0xbed25f347806c54b, 0xc13bc031201985b6], 0x3fd0000000000000, 0x3f50624dd2f1a9fc, 0x3dd3b0edf1b17d27),
        ([0xbf08b58265ddc473, 0x4172983ff66ba317], 0x3fe55556084a515d, 0x3fe0000000000000, 0x3e8ee75d67f29792),
        ([0xc10557f4915ec186, 0xc058d2aa3486c17e], 0x3fe0000000000000, 0x3fdfef9db22d0e56, 0x3e1662ad77897793),
        ([0xbf488544fa5864c5, 0xc121c9efb80ff4ff], 0x3fefef9db22d0e56, 0x3fecc49ba5e353f8, 0x3e400ea9785484b9),
        ([0x40424ca2dd6bae71, 0x3f959b5554e4b1f9], 0x3fefef9db22d0e56, 0x3fcfdf3b645a1cac, 0x3d4984b9fda9c9a2),
        ([0x405034d402ff4ffb, 0xbff820a135bf34c7], 0x3feccccccccccccd, 0x3f50624dd2f1a9fc, 0x3d30e48d68c464eb),
        ([0x3e5d9bbd2a76d105, 0x3f4f9e12f8e40a19], 0x3fefef9db22d0e56, 0x3fecc49ba5e353f8, 0x3c46cbde8c67c3d5),
    ];
    for ([y0, y1], exp_alpha, exp_beta, exp_ci) in fresh_cases {
        let ys = col(&[b(y0), b(y1)]);
        let ts = col(&[0.0, 1.0]);
        exact(call("FORECAST.ETS.STAT", vec![ys.clone(), ts.clone(), n(1.0), n(0.0)]), b(exp_alpha));
        exact(call("FORECAST.ETS.STAT", vec![ys.clone(), ts.clone(), n(2.0), n(0.0)]), b(exp_beta));
        exact(call("FORECAST.ETS.CONFINT", vec![n(10.0), ys, ts, n(0.95), n(0.0)]), b(exp_ci));
    }
}

/// Excel 16.0.20625 (fuzz seed 18147385735368127832, dc-j9k.728): 0.5, 2^52, 2^53 and f64::MAX overflow the
/// stored product; Excel answers exactly 2^282, where the stored-double log/exp route was 129 ulp low.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn geomean_overflowing_product_stays_in_extended_registers() {
    exact(
        call(
            "GEOMEAN",
            vec![arr(vec![vec![0.5], vec![4503599627370496.0]]), arr(vec![vec![9007199254740992.0], vec![f64::MAX]])],
        ),
        f64::from_bits(0x5190000000000000),
    );
}

/// F.DIST's density (dc-j9k.73, Excel 16.0.20625 by Touchstone, 2026-12-02): the stored correction
/// `1 + (registers - stored)` is divided by `x` before it multiplies the exponential, the
/// normalizer leaves the registers as one term with `0.5 ln(2 pi)` at precision 64, and its
/// logarithm's argument is `a b / (a + b)`. Rows from runs of adjacent `x` (fab1) and from 64 fresh
/// pairs of degrees of freedom (fab5); every row differed by one or two ulp before the change.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_density_scales_the_correction_by_x_and_keeps_the_normalizer_in_the_registers() {
    for (x, d1, d2, expected) in [
        (0x4008cccccccccccd_u64, 1.0, 1.0, 0x3fa693915023f669_u64),
        (0x4008cccccccccccf, 1.0, 1.0, 0x3fa693915023f666),
        (0x4008ccccccccccd0, 1.0, 1.0, 0x3fa693915023f665),
        (0x4008ccccccccccce, 4.0, 6.0, 0x3faf35d439cc7544),
        (0x4008ccccccccccd0, 4.0, 6.0, 0x3faf35d439cc7545),
        (0x4008ccccccccccd6, 4.0, 6.0, 0x3faf35d439cc7534),
        (0x3fd3d70a3d70a3dd, 5.0, 9.0, 0x3fe3740c89f85a5d),
        (0x3fd3d70a3d70a3df, 5.0, 9.0, 0x3fe3740c89f85a5a),
        (0x3fd3d70a3d70a3e1, 5.0, 9.0, 0x3fe3740c89f85a5c),
        (0x4000000000000000, 3.0, 40.0, 0x3fc2f001749f5c05),
        (0x40261ff44d0f68e4, 2.0, 10.0, 0x3f4dd02064919e34),
        (0x3fec9d269ac8f6df, 4.0, 2.0, 0x3fd51e2247e3cb70),
        (0x3ff0000000000000, 5.0, 200.0, 0x3fe3496200248ad9),
        (0x400974b1939d9f4b, 1.0, 2.0, 0x3fa854fdd0710c35),
        (0x3ff6cca4a3a53faf, 65.0, 87.0, 0x3fd7a74c4217ab59),
        (0x400a205a64c718d7, 10.0, 13.0, 0x3f9cbe62bf37a2a4),
        (0x40045f9e83eb3f1f, 8.0, 12.0, 0x3fb49d010f541fa9),
        (0x400c6a961c6859d5, 6.0, 6.0, 0x3fa5c856944a649d),
        (0x3ffa448edb4020d1, 93.0, 6.0, 0x3fd2cd51672ea4c0),
        (0x400fbe590bda525c, 77.0, 43.0, 0x3edc71568a89e6aa),
        (0x40082e30e22560d0, 7.0, 4.0, 0x3fb2653fd98d2fb9),
        (0x40037c4b35431243, 87.0, 62.0, 0x3f4df1938895ae33),
        (0x40055c5fbf7cb640, 12.0, 1.0, 0x3fb2c63afa03022e),
        (0x3ffc94c70e558e99, 1.0, 10.0, 0x3fbe2e9fbb734986),
        (0x4008101d05213c4c, 84.0, 28.0, 0x3f6370f9d991dcf4),
        (0x3ff591cc89b8297a, 21.0, 101.0, 0x3fe2509762cacfde),
        (0x400bb6d9ad374792, 15.0, 1.0, 0x3faabfa7868a355c),
    ] {
        exact(
            call("F.DIST", vec![n(f64::from_bits(x)), n(d1), n(d2), b(false)]),
            f64::from_bits(expected),
        );
    }
}

/// F.DIST's density constant (dc-j9k.73, Excel 16.0.20625 by Touchstone, 2026-12-02): the three
/// The internal log1p's atanh tail multiplies each stored power by the double nearest `1/(2 j + 1)`
/// rather than dividing (dc-fadzt): these eight rows sit one ulp of `lx` off the division form,
/// from the F.DIST density near `u = 0.31` and at (2.198, 89, 45).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_density_atanh_tail_multiplies_by_the_reciprocal() {
    for (x, d1, d2, expected) in [
        (0x400195dc28f4a2bc_u64, 89.0, 45.0, 0x3f85fa301ba62c7e_u64),
        (0x3fd3d70a3d70a77a, 1.0, 1.0, 0x3fdbee321483d0f1),
        (0x3fd3d70a3d70a412, 2.0, 2.0, 0x3fe2a59d55d9b89f),
        (0x3fd3d70a3d70a92e, 5.0, 9.0, 0x3fe3740c89f85ccd),
        (0x3fd5baff015ac563, 1.0, 1.0, 0x3fda19725d2f6e76),
        (0x3fd54beb2eb52a4e, 1.0, 1.0, 0x3fda7f7ff906f15b),
        (0x3fd26dbeb22690d3, 1.0, 1.0, 0x3fdd79f53b077101),
        (0x3fd3b5e99ee590e6, 2.0, 2.0, 0x3fe2b46273afe13c),
    ] {
        exact(
            call("F.DIST", vec![n(f64::from_bits(x)), n(d1), n(d2), b(false)]),
            f64::from_bits(expected),
        );
    }
}

/// Stirling errors leave the exponent one by one, then `ln(2 sqrt(pi))` as a double, then the
/// stored `0.5 ln(1 + lo/hi) - 0.5 LN(d_lo)`, and the stored exponent in `x` last. Rows from 64
/// pairs with adjacent `x`, the 80 x 80 grid at `x = 1` and runs at large degrees of freedom; the
/// product at 0e18a73af missed each of those, and the three rows with `d1 x == d2`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_density_constant_is_the_smaller_degrees_log_and_the_internal_log1p() {
    for (x, d1, d2, expected) in [
        (0x3ff43e538653f6e1_u64, 12.0, 12.0, 0x3fdf8329f129f595_u64),
        (0x3fd5ef78587202d8, 9.0, 15.0, 0x3fdd71872a874d23),
        (0x400e9e1523a1223b, 15.0, 13.0, 0x3f86c84ce62606d6),
        (0x400c696043f3cae0, 103.0, 16.0, 0x3f73f5fe658402d6),
        (0x3ffc94c70e558e74, 1.0, 10.0, 0x3fbe2e9fbb7349b9),
        (0x40055e3d9762fa34, 8.0, 8.0, 0x3fb4b4df09ed99cf),
        (0x3ff86b0e5bf8c26b, 60.0, 95.0, 0x3fca89d7961c6148),
        (0x400a8af141c94e46, 7.0, 9.0, 0x3fa48f569e3e6cfc),
        (0x3ff0000000000000, 45.0, 15.0, 0x3fedea5fb1be319c),
        (0x3ff0000000000000, 23.0, 3.0, 0x3fdbd1b6c90876d9),
        (0x3ff0000000000000, 45.0, 66.0, 0x3ff73ca7a89932ec),
        (0x3ff0000000000000, 19.0, 29.0, 0x3fee3fa00c6937f5),
        (0x3ff0000000000000, 72.0, 78.0, 0x3ffb867af057ee2f),
        (0x3ff0000000000000, 19.0, 68.0, 0x3ff13b7f42856953),
        (0x3ff0000000000000, 48.0, 26.0, 0x3ff2650cc81bc27e),
        (0x3ff0000000000000, 58.0, 66.0, 0x3ff8f9f35358acb3),
        (0x3ff1bc914a8f6c3f, 10.0, 32991.0, 0x3fe8a2d07e2ae2e3),
        (0x3fefedf11a91a5c2, 33957.0, 1435.0, 0x4024f173dffbe27f),
        (0x3ff07d9fc0724f69, 810.0, 86036.0, 0x4019c5b8c032691e),
        (0x3ff025282cb8988f, 26279.0, 617963.0, 0x403a82b7b0a1af6d),
        (0x3ff1341f6e010551, 428.0, 367223.0, 0x4008626db7544bf5),
        (0x3fd1d8d899706cc6, 108232.0, 3.0, 0x3fcdce52bc810b01),
        // d1 x == d2: the second arm.
        (0x4000000000000000, 4.0, 8.0, 0x3fc4000000000001),
        (0x4000000000000000, 20.0, 40.0, 0x3fb7e0ac88000004),
        (0x3fe0000000000000, 80.0, 40.0, 0x3fb8d219c1decf5e),
    ] {
        exact(
            call("F.DIST", vec![n(f64::from_bits(x)), n(d1), n(d2), b(false)]),
            f64::from_bits(expected),
        );
    }
}

/// Far-tail F density rows at large degrees of freedom, where the exponent passes 256 in magnitude and the
/// stored sum drops more than 2^-45 (dc-og4eb, Excel 16.0.20625 through Touchstone). The first five are the bank's
/// residual rows, the last of them with a second degree of freedom of 76 minus one ulp that Excel truncates to 75;
/// the others come from 2,000 random `x` at the same degrees of freedom. The correction `1 + (sum - stored)`
/// takes the exact sum of the terms, not one rounded to 64 bits at each step.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_density_correction_uses_the_exact_sum_of_the_terms() {
    for (x, d1, d2, expected) in [
        (0x3fdd810624dd2f1b_u64, 5906.0, 7408.0, 0x1615c663a3addee5_u64),
        (0x3ff67ae147ae147b_u64, 8796.0, 4811.0, 0x3856d73c29927d39_u64),
        (0x3ffc3d70a3d70a3d_u64, 7734.0, 7061.0, 0x25db14437f96b063_u64),
        (0x4022b5c28f5c28f6_u64, 45000.0, 396.0, 0x27f999062202b156_u64),
        (0x40a24e0000000000_u64, 365.0, 75.99999999999999, 0x28c60955f2e200e2_u64),
        (0x3fe127c71c516079_u64, 5906.0, 7408.0, 0x24898ef90de5464e_u64),
        (0x3fdf20aa3e696948_u64, 5906.0, 7408.0, 0x1b880a0b0bfb5861_u64),
        (0x3ffcd1af5f915696_u64, 8796.0, 4811.0, 0x29765e9d09412f8a_u64),
        (0x3ff8f356b07e32eb_u64, 8796.0, 4811.0, 0x32f9c70d6b9566ff_u64),
        (0x3ffea860788dd27a_u64, 7734.0, 7061.0, 0x1de126e409ef1d15_u64),
        (0x3ff71f8c0effe05e_u64, 7734.0, 7061.0, 0x3500663f1c80f52f_u64),
        (0x4023112f7c0ba4a7_u64, 45000.0, 396.0, 0x27ac5d3ea8ba0de8_u64),
        (0x402475d16a2f3ad8_u64, 45000.0, 396.0, 0x2688e2182641fc0a_u64),
    ] {
        exact(
            call("F.DIST", vec![n(f64::from_bits(x)), n(d1), n(d2), b(false)]),
            f64::from_bits(expected),
        );
    }
}

/// Excel 16.0.20625 (Touchstone, fzd1, dc-j9k.785; 120 rows of 4 to 12 points, seasonality 0 to 6, and
/// the sweep representative): FORECAST.ETS.CONFINT at a target inside the last historical interval
/// is 0 whatever the seasonality; elsewhere inside the history it is #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_confint_last_interval_is_zero_at_any_seasonality() {
    let b = f64::from_bits;
    let vals = col(&[b(0xc067_c261_84fb_b4e4), b(0xc079_80b7_22a8_f0c8), b(0x4079_fb90_2195_542a), b(0x4050_88c8_4800_c4c0)]);
    let timeline = col(&[1.0, 2.0, 3.0, 4.0]);
    for seasonality in [0.0, 1.0, 2.0, 3.0, 4.0, 5.0] {
        for confidence in [0.0, 0.5, 0.95] {
            let args = |target: f64| vec![n(target), vals.clone(), timeline.clone(), n(confidence), n(seasonality)];
            exact(call("FORECAST.ETS.CONFINT", args(b(0x400a_ee01_ea3b_8df2))), 0.0);
            exact(call("FORECAST.ETS.CONFINT", args(3.5)), 0.0);
            error(call("FORECAST.ETS.CONFINT", args(2.5)), Num);
            error(call("FORECAST.ETS.CONFINT", args(3.9995)), Num);
        }
    }
}

/// Excel 16.0.20625 (Touchstone, fzd1, dc-j9k.786; 120 rows over descending and shuffled timelines
/// and the sweep representative): a timeline given out of order answers as its sorted form does, so
/// FORECAST.ETS.CONFINT inside the last interval is 0 and elsewhere inside the history #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_confint_unordered_timeline_last_interval_is_zero() {
    let b = f64::from_bits;
    // The sweep representative: two points, the timeline descending.
    let vals = col(&[b(0x3fb6_8841_118d_88f1), b(0xbf5c_3d97_96ab_395e)]);
    let timeline = col(&[b(0x40ba_3710_19f3_5c13), b(0xc04b_b08b_3773_00aa)]);
    exact(call("FORECAST.ETS.CONFINT", vec![n(b(0x4056_9c39_b2e0_2c8e)), vals, timeline, n(b(0x3fb9_a411_c36d_3d78))]), 0.0);
    let confint = |values: &[f64], timeline: &[f64], target: f64| {
        call("FORECAST.ETS.CONFINT", vec![n(target), col(values), col(timeline), n(0.1)])
    };
    exact(confint(&[3.0, 5.0], &[10.0, 0.0], 5.0), 0.0);
    exact(confint(&[3.0, 5.0, 4.0], &[3.0, 2.0, 1.0], 2.5), 0.0);
    exact(confint(&[3.0, 5.0, 4.0, 7.0], &[4.0, 3.0, 2.0, 1.0], 3.5), 0.0);
    exact(confint(&[3.0, 5.0, 4.0], &[2.0, 3.0, 1.0], 2.5), 0.0);
    error(confint(&[3.0, 5.0, 4.0], &[3.0, 2.0, 1.0], 1.5), Num);
    error(confint(&[3.0, 5.0, 4.0], &[2.0, 3.0, 1.0], 2.9996), Num);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ftest_infinite_variance_is_num_before_zero_variance_is_div0_dc_j9k_799() {
    // Excel 16.0.20625 (Touchstone, fzd2, 28 rows): a sample variance that overflows (or a mean that
    // overflows) is #NUM! whatever the other sample is, even a constant or underflowing one; two
    // finite variances with a zero among them stay #DIV/0!.
    let dx = f64::MAX;
    let dm = f64::MIN_POSITIVE;
    let infinite: [&[f64]; 5] = [&[1.0, dx, -dx], &[1e200, -1e200], &[dx, dx], &[dx, -dx, dx], &[dx, dx, 1.0]];
    let finite_zero: [&[f64]; 3] = [&[1.0, 1.0], &[0.0, -dm], &[1e-200, 2e-200]];
    let normal: &[f64] = &[1.0, 2.0, 4.0];
    for name in ["FTEST", "F.TEST"] {
        for &inf in &infinite {
            for &other in finite_zero.iter().chain([normal].iter()).chain(infinite.iter()) {
                error(call(name, vec![col(inf), col(other)]), Num);
                error(call(name, vec![col(other), col(inf)]), Num);
            }
        }
        for &z in &finite_zero[..2] {
            error(call(name, vec![col(z), col(normal)]), Div0);
            error(call(name, vec![col(normal), col(z)]), Div0);
            error(call(name, vec![col(z), col(z)]), Div0);
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn growth_subnormal_power_term_flushes_to_zero_dc_j9k_804() {
    // Excel 16.0.20625 (Touchstone, fzd2): GROWTH's fit is the stored base times the stored power of each
    // slope factor; a power term below the normal range reads as zero, so the whole prediction is 0
    // where the unflushed product would be a small normal (sweep rows fuzz-GROWTH-r01-000146, -r00-000011).
    let y1 = [
        f64::from_bits(0x7e37e43c8800759c),
        f64::from_bits(0x2b2bff2ee48e0530),
        f64::from_bits(0x3fb999999999999a),
        f64::from_bits(0x408f400000000000),
    ];
    let want1 = [0x631525cd5d72fbd0_u64, 0x52a3c6ce362c22d0, 0x42327e90b2b06ca5, 0];
    let y2 = [
        2.0,
        f64::from_bits(0x433fffffffffffff),
        f64::MAX,
        f64::from_bits(0x3fb999999999999a),
        1e-300,
    ];
    let want2 = [0x5a8e2ef66aaf0f98_u64, 0x4dbb3e2d38a02eef, 0x40e896bac63ab88d, 0x34163179fa953972, 0];
    for (y, want) in [(&y1[..], &want1[..]), (&y2[..], &want2[..])] {
        let x: Vec<f64> = (1..=y.len()).map(|i| i as f64).collect();
        for (k, w) in want.iter().enumerate() {
            let got = number(call("GROWTH", vec![col(y), col(&x), n((k + 1) as f64)]));
            assert_eq!(got.to_bits(), *w, "GROWTH at x = {}", k + 1);
        }
    }
}

/// Excel 16.0.20625.20142 chooses eleven when the dominant bin lies
/// nearer its half-cycle and an independent bin confirms the full cycle.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_prefers_the_confirmed_cycle_when_the_spectrum_supports_its_half() {
    let history = [
        0x3fdd_94e9_0d29_540a, 0x3ff1_f6e4_76f8_f00f, 0x3fe1_1109_65fd_b818, 0xbfe4_8d00_8c85_4ad2,
        0xbff2_a06a_6be2_1b61, 0xbfe3_aa51_eaee_6d03, 0x3fdb_ea8f_461a_a5f3, 0x3ff0_0b89_8f2c_76ce,
        0x3fe1_68de_3bbd_de10, 0xbfd6_de6f_418c_de21, 0xbfe4_c650_5463_8e62, 0x3fc4_6b12_f847_688f,
        0x3ff2_1da3_0b04_6c9e, 0x3ff0_6032_2d64_f6f9, 0xbfa1_40cc_0dfe_1472, 0xbfef_4b1e_d739_585f,
        0xbfea_48e0_c44d_7aa6, 0x3fc2_9142_392a_2482, 0x3fef_70c7_3438_5647, 0x3fee_0892_9042_c347,
        0x3fb8_f288_1ffd_c7ac, 0xbfe1_072d_18f5_da70, 0xbfc0_dc88_8868_c95e, 0x3fed_51f3_a806_babb,
        0x3ff5_bdf7_44b7_0693, 0x3fe2_4b32_a61a_cca5, 0xbfe2_6ac7_a2da_9911, 0xbfed_12ff_9056_02e7,
        0xbfc6_a27d_1293_734b, 0x3feb_a3d2_0fa6_166c, 0x3ff3_6fb7_b972_e341, 0x3fe3_d255_7c3a_6522,
        0xbfd2_bea7_e41b_2587, 0xbfd5_2ec8_a8e5_ae49, 0x3fe3_bae1_3b24_c32e, 0x3ff7_76b5_1622_4cf3,
        0x3ff1_6824_1a65_a32b, 0xbfaf_409a_a85f_5b1e, 0xbfe9_c672_d51e_d1bc, 0xbfdd_5b13_74dd_84e6,
        0x3fe3_df82_6ec1_c4d4, 0x3ff4_c2b3_a83b_747d, 0x3ff1_166d_5891_9014, 0x3fc0_c82f_4dcf_daec,
        0xbfd5_0c47_4c3a_6b23,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 11.0);
}

/// Excel 16.0.20625.20142 keeps six when the eleven-lag crest falls below it,
/// even while the independent spectral bin for eleven still qualifies.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_retains_six_when_the_confirmed_eleven_lag_crest_is_lower() {
    let history = [
        0x3fd9_2824_4bd6_fb42, 0x3ff1_862a_592a_8a1d, 0x3fe1_c907_7e41_ecaf, 0xbfe2_737a_a1e6_7ab1,
        0xbff1_3491_0887_914a, 0xbfe0_f198_c20c_eb65, 0x3fdf_7695_16cc_9db8, 0x3ff0_3032_fcb5_9432,
        0x3fe0_1f38_80b2_0e09, 0xbfdb_cf4f_2b50_8a12, 0xbfe7_ad57_4883_6f55, 0x3fb5_37ae_b952_9874,
        0x3ff1_7cbd_2937_ee3c, 0x3ff0_8933_a051_427b, 0x3f97_1b0c_0faf_d8f6, 0xbfec_8f68_d2e8_e40b,
        0xbfe7_72fe_f127_9733, 0x3fca_df14_0d26_dda8, 0x3ff0_1025_b77c_aafc, 0x3fed_1ecf_7d68_c09e,
        0x3f9c_4a25_a829_ede8, 0xbfe3_e794_8216_9825, 0xbfcb_7095_6555_b114, 0x3feb_b613_ca1d_48fc,
        0x3ff5_b32e_cc46_d86b, 0x3fe3_c27e_7804_074e, 0xbfdf_b159_b9c2_09de, 0xbfea_2e15_f653_c20f,
        0xbfba_908a_f1b9_63bf, 0x3fec_b61d_1c12_90aa, 0x3ff3_2d0d_e79f_3f4a, 0x3fe1_dde7_e4b1_4d95,
        0xbfd8_558c_fea1_eb48, 0xbfda_c0dc_f3a5_4dee, 0x3fe1_ccf1_8749_b1aa, 0x3ff7_3858_6d10_c0e7,
        0x3ff1_f556_5ac9_8414, 0x3f89_e9ac_68c2_5cd8, 0xbfe6_e0ed_3c29_8ff6, 0xbfd8_3f11_a959_2054,
        0x3fe5_4f3d_90f8_6b1e, 0x3ff4_b38d_b8b2_6df7, 0x3ff0_44de_6d5c_ee0a, 0x3fa8_97b0_72da_f5b2,
        0xbfda_caa7_a7ce_1fbe,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 6.0);
}

/// Excel 16.0.20625.20142 retains the confirmed eleven-lag period after
/// the sixth complete cycle when the dominant bin is beside its second harmonic.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_recovers_eleven_when_the_sixth_cycle_completes() {
    let history = [
        0xbf94_a42e_6083_3f17, 0x3ff1_4980_22f4_7d6b, 0x3ff2_efae_5c9c_8021, 0x3fd4_afba_1ece_6c64,
        0xbfdd_0f18_8b1e_2229, 0xbfd0_fe0d_5009_eccf, 0x3fe0_8569_3ae6_3fa7, 0x3fea_81a9_cc4f_0c44,
        0x3fc6_de6b_9f07_2585, 0xbfed_490f_22c5_0b63, 0xbff5_d3bf_6381_9655, 0xbfe1_ec2c_73f3_f69e,
        0x3fe9_7af4_7e75_487f, 0x3ff6_a063_76dd_6a27, 0x3fec_bbe1_7d7c_583f, 0xbf82_5bad_33ba_a0b2,
        0xbfd5_a44d_321f_5a0b, 0x3fcb_94ed_0f6f_00c9, 0x3fed_cbaa_11cf_658c, 0x3fe8_7b8a_08f8_41e5,
        0xbfd3_697f_d3f3_6d30, 0xbff2_b449_b6b7_c3c0, 0xbfed_9152_8da8_b2d7, 0x3fd0_95c3_01c1_73ce,
        0x3ff5_e70d_c9ec_c036, 0x3ff6_e851_1a0f_c3ec, 0x3fe1_062b_948c_3c9a, 0xbfc9_c522_a8db_fd84,
        0x3f97_40cb_d79b_d077, 0x3fe8_dfa8_ac27_9af2, 0x3ff1_3ee4_8d79_fdd3, 0x3fda_f403_7ff5_370e,
        0xbfe6_5236_def9_f60e, 0xbff1_c4d5_314f_5730, 0xbfcf_cfc5_1233_9a3b, 0x3ff1_4e8c_705c_eada,
        0x3ffa_7e9d_b4c9_862c, 0x3ff2_48f2_c851_ec68, 0x3fcd_491c_a245_bc24, 0xbfb8_1dd9_58db_f939,
        0x3fe0_2c6b_2795_2706, 0x3ff3_5619_4483_ad61, 0x3fef_7037_33ff_9367, 0xbfb4_3498_bbd0_f510,
        0xbfed_1119_fd71_1708, 0xbfe5_03d4_9152_8500, 0x3fe1_9781_1248_aa26, 0x3ffa_975e_26eb_559c,
        0x3ffa_9dd4_7147_a9e2, 0x3fe7_e643_66c6_6234, 0x3fb0_3bdb_ff1f_5285, 0x3fd3_06b9_f341_afb8,
        0x3ff0_9890_71af_144f, 0x3ff5_7523_5937_9bf2, 0x3fe4_e568_8d26_e3b3, 0xbfdf_2024_7adf_3c58,
        0xbfea_e3c3_2de0_1c61, 0x3fae_4583_136c_c5f0, 0x3ff5_aaaf_1188_974f, 0x3ffe_8f7b_3398_2303,
        0x3ff6_3bec_2129_61f4, 0x3fdc_ee07_ff53_8346, 0x3fc4_69b0_9dc3_41ee, 0x3fe9_ba4d_5b35_2e1c,
        0x3ff7_84a2_987f_1502, 0x3ff3_3a48_dfe6_dbc3,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    for (count, period) in [(65, 6.0), (66, 11.0)] {
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history[..count]), col(&timeline[..count])]), period);
    }
}

/// Excel 16.0.20625.20142 chooses eleven at 39 observations and six
/// when one more observation moves the spectral band beyond lag six.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_recovers_eleven_when_the_short_bin_ends_at_lag_six() {
    let history = [
        0x3fe6_e897_7a1a_1aff, 0xbfe0_6cca_27a4_5e96, 0xbfe7_9f5d_96af_fab5, 0x3f91_ba0a_c0cd_1b3f,
        0x3fe5_de05_47fc_fa17, 0x3fde_c986_5188_cea2, 0xbfd0_b429_7abd_0402, 0xbfeb_6408_bf12_6dea,
        0xbfe7_3701_d673_4ad4, 0x3fdc_0734_665e_4da3, 0x3ff9_cc4a_a5c3_4c74, 0x3ff5_c2f4_a9fc_b6b8,
        0x3fb4_9615_cd35_f90b, 0xbfe2_ba7b_3b69_109b, 0x3f93_8a71_1a50_f764, 0x3fec_51de_8e06_7960,
        0x3feb_9c79_2069_8f2a, 0x3fc9_9b5e_4784_1982, 0xbfda_8d7e_74fe_5d33, 0xbfe3_70fd_0eb0_14da,
        0x3fcf_a310_c7de_8a48, 0x3ffa_ea47_0c26_9983, 0x3ffe_3c77_8d60_b266, 0x3fe5_73f4_1fd2_1041,
        0xbfd0_31b3_1835_6ab1, 0x3fb0_8e3b_7782_7e98, 0x3fed_9c4c_9a94_6c6d, 0x3ff3_818a_402f_d1e9,
        0x3fe7_3971_683f_0348, 0xbf86_6de0_f008_b552, 0xbfda_0e3b_8a98_650a, 0x3fc8_9998_8a38_3550,
        0x3ff9_955f_718d_2212, 0x4001_e4f8_bd56_3e8b, 0x3ff5_d0b4_ec1b_2fcb, 0x3fc9_104c_5b49_3581,
        0x3fb5_ce24_2c2f_fab6, 0x3fee_a6a0_cd02_057b, 0x3ff8_bf77_eb73_02fb, 0x3ff2_8ac9_0d8f_ff36,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    for (count, period) in [(39, 11.0), (40, 6.0)] {
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history[..count]), col(&timeline[..count])]), period);
    }
}

/// Excel 16.0.20625.20142 accepts an independently confirmed eleven-lag
/// cycle beside the lower adjacent bin even when lag six is stronger.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_adjacent_bin_confirms_eleven_with_a_stronger_six_lag_crest() {
    let histories: &[&[u64]] = &[
        &[
            0x3fc0_5404_52fc_0000, 0xbfe4_9ffc_0777_0000, 0xbfe1_f1fa_5425_0000, 0x3fca_078f_8708_0000,
            0x3fec_946e_8e77_0000, 0x3fea_2c7d_9baf_0000, 0xbfbe_8b58_ae38_0000, 0xbff1_893a_809a_8000,
            0xbfee_1f99_4ba7_0000, 0x3fd3_6e14_3118_0000, 0x3ff1_e5ae_199c_0000, 0x3fe2_b582_ca0e_0000,
            0xbfda_1223_b786_0000, 0xbfe6_70e4_5f32_0000, 0xbfcb_6df2_40a4_0000, 0x3fe1_e460_dbce_0000,
            0x3fef_26eb_b682_0000, 0x3fda_93bb_dd38_0000, 0xbfe8_798d_0da5_0000, 0xbff3_6c1b_d4ab_0000,
            0xbfd4_dead_321c_0000, 0x3fea_d10a_859d_0000, 0x3fee_9da7_0eac_0000, 0x3faf_3989_6330_0000,
            0xbfe6_b572_35c4_0000, 0xbfe2_2e3e_0af5_0000, 0x3fca_74b1_bd10_0000, 0x3feb_26fc_d759_0000,
            0x3fe8_216b_6bf5_0000, 0xbfc8_736c_8e80_0000, 0xbff2_a6ed_4e29_8000, 0xbfee_203f_7f71_0000,
            0x3fd6_1ca8_1474_0000, 0x3ff1_6b1b_26fb_8000, 0x3fe0_2307_8bd2_0000, 0xbfdc_f419_1f58_0000,
            0xbfe7_5c8a_ab7b_0000, 0xbfce_c909_ceb4_0000, 0x3fe1_d1f0_5723_0000, 0x3fed_f202_6eaf_0000,
            0x3fd4_1df9_45fe_0000, 0xbfea_d26d_2162_0000, 0xbff3_8da0_8415_8000, 0xbfd4_56d7_dfba_0000,
            0x3fea_e097_9914_0000, 0x3fed_90ac_d937_0000, 0xbf95_1655_cbc0_0000, 0xbfe8_7aad_21ab_0000,
            0xbfe2_1987_4f40_0000, 0x3fc8_eb88_7fb4_0000, 0x3fe9_c072_4226_0000, 0x3fe6_7850_6a36_0000,
            0xbfd1_9599_6748_0000, 0xbff3_cd6d_bad9_8000, 0xbfed_917e_ea5b_0000, 0x3fd8_4b39_97b2_0000,
            0x3ff0_bc70_2b5e_8000, 0x3fdc_0312_08b0_0000, 0xbfdf_cb6f_a3ca_0000, 0xbfe8_b2ed_192f_0000,
            0xbfd0_58b3_9de6_0000, 0x3fe1_eafe_b59b_0000, 0x3fec_3072_bc8e_0000, 0x3fcb_e2b3_5d54_0000,
            0xbfec_c0e3_cc8b_0000, 0xbff3_dd77_4616_0000, 0xbfd3_d923_ee58_0000, 0x3feb_590e_081e_0000,
            0x3fec_24a7_c641_0000,
        ],
        &[
            0x3fe7_f8ff_7096_0f68, 0x3fd0_cf06_45fa_897f, 0xbfdf_d590_8c5f_0609, 0xbfe4_49fe_aed8_d3da,
            0x3fa4_cef4_af70_fa22, 0x3feb_31a8_9373_aab5, 0x3fec_e5f6_e027_c74b, 0xbf8d_3902_eb12_0e14,
            0xbfee_ee1e_66d7_10ec, 0xbff0_4e6c_e476_829c, 0xbfc5_a012_33ad_0ef2, 0x3fe8_b5df_4822_4492,
            0x3feb_1664_6d8f_1495, 0x3f99_5a9d_55ee_2a5c, 0xbfe7_e36b_c2e3_a5f3, 0xbfe0_c4bb_92e9_057a,
            0x3fd8_6c11_2c7f_ff6e, 0x3ff0_6a9f_db80_b562, 0x3fe0_ebae_3280_9297, 0xbfe3_7e9c_3272_e047,
            0xbff4_8179_fd58_4a67, 0xbfe7_73ba_346c_caee, 0x3fdf_03e5_b801_652b, 0x3ff2_9722_bd7c_5e94,
            0x3fe3_6f1a_dd66_3957, 0xbfde_728d_bc44_9242, 0xbfec_e874_7c90_64af, 0xbfc6_4c40_9d60_86cc,
            0x3fe8_ec32_2ecd_3c2e, 0x3fed_1e18_5389_00a4, 0xbfb0_94b8_7bdf_3d95, 0xbff2_732c_5afa_70da,
            0xbff2_1456_3e05_5eed, 0x3faf_6af0_708c_b399, 0x3ff2_38a5_9ca6_e7c1, 0x3ff1_75a4_1c9e_ae61,
            0xbf81_b658_3a22_31a2, 0xbfec_e34d_6835_10db, 0xbfe5_b6ba_b27a_7744, 0x3fd4_2b5f_bd5c_c542,
            0x3fed_547c_ee8f_8c0e, 0x3fd9_fdc9_016c_cfc1, 0xbfe7_9c27_151a_959c, 0xbff2_c58c_73b3_8af0,
            0xbfdc_56f7_0c89_a93b, 0x3fea_5c6e_fdbf_ea0e, 0x3ff3_e1ce_ae39_fea3, 0x3fe0_6ad5_9ea6_8df8,
            0xbfe3_2812_013d_3943, 0xbfef_7bd4_1153_b5aa, 0xbfd1_e5bd_97dc_96f5, 0x3fe3_c93a_e97e_70f1,
            0x3fe5_d769_73d9_c533, 0xbfc0_5d8f_fea0_c386, 0xbfee_6647_b2a7_c845, 0xbfe7_d97d_79c8_6c25,
            0x3fd1_3b5b_e934_15b8, 0x3ff1_d967_da62_c0bf, 0x3fec_d179_596a_0c50, 0xbfb4_bdbc_ca68_e07a,
            0xbfec_9dd8_9311_c8d1, 0xbfe8_8590_c425_1849, 0x3fb4_ecde_9e84_c437, 0x3fe5_5497_5ffc_1456,
            0x3fd9_8fa4_1a0a_89ac, 0xbfd8_d4dc_a269_32cd, 0xbfe8_fa06_c18b_0def, 0xbfd2_dc7c_1502_c629,
            0x3fe4_34c2_e199_5df2, 0x3ff0_fa30_6b1b_c5d9, 0x3fdf_1d64_4aad_32aa, 0xbfe1_da9a_8458_a606,
            0xbff0_106e_0ef3_0646, 0xbfe1_80b3_032d_5f81, 0x3fd5_e5de_b8ef_419d,
        ],
        &[
            0xbfd1_07af_b75c_de34, 0xbfef_74d2_1e9f_19a2, 0xbfe5_3bd5_2d0c_59a7, 0x3fd0_3fcf_bd4b_5b20,
            0x3fe9_351f_04f9_ed46, 0x3fd4_ac06_2611_bce6, 0xbfe1_048d_1f45_0fa3, 0xbfea_e561_c9d1_ddfb,
            0xbfbd_b7c0_30dc_94f2, 0x3feb_f3f5_ee07_2c2d, 0x3ff0_f624_5be1_ed88, 0x3fc9_9789_d826_1467,
            0xbfec_c28c_dc3d_4941, 0xbff1_af49_30ef_c470, 0xbfc9_f4be_0d81_d823, 0x3fe8_f68c_9969_d4ea,
            0x3fe9_fbd1_57ee_e0f9, 0xbfba_cc5d_9954_e00b, 0xbfeb_78a4_f857_d684, 0xbfe2_76c2_40a8_22a6,
            0x3fde_8c10_0f95_8aeb, 0x3ff2_ac8e_7b92_6e10, 0x3fe5_0793_992a_fa14, 0xbfe3_828c_1e8a_067d,
            0xbff4_485c_1cce_76f4, 0xbfe5_be9d_785b_51d4, 0x3fe0_d9ca_2baf_e686, 0x3ff0_bb8f_c9e5_6197,
            0x3fda_9f8c_37ef_9f5d, 0xbfe4_3d7f_c520_4ed6, 0xbfeb_5fb4_b97c_ca8c, 0xbf87_6347_1fc6_e94a,
            0x3fef_f158_4485_6d30, 0x3fee_39a9_6be5_1cf9, 0xbfc4_0153_c4e4_9708, 0xbff3_043d_264f_b835,
            0xbff0_c483_ada6_1348, 0x3fb7_2c3f_7644_7fca, 0x3ff0_fef0_d6a7_5681, 0x3fea_8ddb_1ce1_7210,
            0xbfc9_c575_b722_3957, 0xbfec_b263_d166_4c33, 0xbfde_0a27_f29c_1db0, 0x3fe2_ba6a_59d8_91ea,
            0x3ff0_3d2a_6300_0bd5, 0x3fd2_a384_798a_6dc1, 0xbfeb_c250_99e7_186d, 0xbff3_345c_13a3_a268,
            0xbfd6_3ed8_37d7_a9ed, 0x3fe9_df07_071a_5359, 0x3ff1_a952_0255_5819, 0x3fd1_838f_8b73_122c,
            0xbfe5_e9d0_7012_0621, 0xbfe8_4073_04c9_35f9, 0x3fb6_9221_76b9_c42a, 0x3fe9_f0f8_9875_ddc1,
            0x3fe2_c3ca_efc0_6cbf, 0xbfd8_56a9_efc7_b784, 0xbff1_8b98_15bb_aa98, 0xbfe7_1380_67be_a755,
            0x3fd6_c010_8812_7239, 0x3ff1_2d49_1c0f_ddcc, 0x3fe7_f32b_f2ec_3bb0, 0xbfce_d4e2_87e4_1320,
            0xbfea_b66a_2875_3b78, 0xbfdb_f061_2204_cf13, 0x3fd9_e0c1_538a_a212, 0x3fe7_4074_382e_8f4c,
            0x3fbf_7be6_0377_8166, 0xbfe7_4f3a_1341_cbaa, 0xbfed_4718_ca41_8b85, 0xbfc2_9177_13aa_604d,
            0x3feb_0520_8f4a_0896, 0x3ff0_5aea_29c1_f28a, 0x3fd0_3444_ebd0_5898, 0xbfe5_609e_67cd_c876,
            0xbfea_d860_1609_ccd4, 0xbfc1_2c71_c91b_1747, 0x3fe3_5694_57e7_7808, 0x3fe1_d130_5ecb_11ed,
            0xbfc9_c067_38a3_8a2b, 0xbfea_c72d_8d59_fa17, 0xbfe2_f9d5_7045_6db7, 0x3fd8_b293_f9e1_f9b4,
            0x3ff1_1267_d826_1062, 0x3fe8_4cba_1883_fa3c,
        ],
    ];
    for bits in histories {
        let history: Vec<_> = bits.iter().copied().map(f64::from_bits).collect();
        let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 11.0);
    }
}

/// Excel 16.0.20625.20142 keeps the dominant short period when two
/// neighboring spectral bins confirm lag four beside the nine-lag cycle.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_compares_short_periods_when_neighboring_bins_confirm_four() {
    let history = [
        0x3fdf_cb3c_54d2_3936, 0xbff2_3237_5c18_7cdd, 0xbff2_8a9d_a919_803c, 0x3fd5_c77e_7c72_34dc,
        0x3ff4_bf00_e554_ca1e, 0x3fd0_3425_b8ee_a49b, 0xbfe8_9f76_1211_becb, 0xbfcf_4588_4e03_950c,
        0x3fec_6a6c_bd2a_1516, 0x3fe0_0e3b_adae_a0ae, 0xbfef_750a_b212_48ed, 0xbff4_493c_936a_0732,
        0x3fd0_9a24_2344_02df, 0x3ff4_272f_ccbb_a628, 0x3fdb_b634_21bd_3830, 0xbfe8_c89b_f182_d338,
        0xbfd5_af62_faab_963b, 0x3fec_3f7e_2ae3_8b9d, 0x3fe0_a48a_7e7b_d766, 0xbfec_b58a_a768_51cf,
        0xbff4_7c0a_43e3_1512, 0x3fc8_59a3_6d17_1ca2, 0x3ff2_326d_6a95_08e2, 0x3fd8_1c06_79d2_d6ec,
        0xbfe7_e03c_a3be_aef8, 0xbfd5_4544_ea81_8240, 0x3fe6_8926_ba76_98dc, 0x3fdf_e953_8929_40f7,
        0xbfea_0250_e60c_6bb8, 0xbff3_9575_b202_9ea3, 0x3fc1_7a6f_d590_d16c, 0x3fef_47dc_fbd9_11be,
        0x3fd3_fe4d_d4aa_ab2c, 0xbfe3_16f5_6b64_f921, 0xbfd3_d802_0b70_bf31, 0x3fe5_34b4_c5e1_0734,
        0x3fde_499e_4326_befd, 0xbfea_b042_733b_fa58, 0xbff3_27b2_242d_a670, 0x3fb6_70cd_f9d2_767e,
        0x3fee_db59_5dc8_fb83, 0x3fd6_26e0_605c_c444, 0xbfe2_cf12_03a5_267a, 0xbfce_d7da_943f_9e26,
        0x3fe3_a957_e2b9_a46e, 0x3fd1_7b90_88e0_8c8f, 0xbfeb_4580_1528_6aac, 0xbff2_71f6_3491_72c8,
        0x3fc3_6f4a_610e_40c6, 0x3fee_aabf_0cc5_a1d4, 0x3fc2_cd79_8c2e_c07a, 0xbfe6_1874_15d9_85a4,
        0xbfc7_0dcc_b532_63ed, 0x3fe8_7e2b_98bc_bbb1, 0x3fd1_6796_6525_f227, 0xbff1_1417_2d37_a2bc,
        0xbff1_9656_3a5a_abb2, 0x3fd2_17e7_5e49_7960, 0x3fef_3783_4465_5a1c, 0x3fb6_2bb7_844b_7b16,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 5.0);
}

/// Excel 16.0.20625.20142 pairs numeric ETS arguments by row-major
/// position, including matrices with different shapes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_pairs_numeric_matrices_in_row_major_order() {
    let history = arr(vec![
        vec![2.0, -1.0, -1.0, 2.0],
        vec![-1.0, -1.0, 2.0, -1.0],
        vec![-1.0, 2.0, -1.0, -1.0],
    ]);
    let timeline = arr(vec![
        vec![1.0, 2.0, 3.0], vec![4.0, 5.0, 6.0],
        vec![7.0, 8.0, 9.0], vec![10.0, 11.0, 12.0],
    ]);
    exact(call("FORECAST.ETS.SEASONALITY", vec![history.clone(), timeline.clone()]), 3.0);
    error(call("FORECAST.ETS.SEASONALITY", vec![history, timeline, n(1.0), n(-1.0)]), Num);
    let matrix = arr(vec![vec![7.0, 7.0], vec![7.0, 7.0]]);
    let times = arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
    error(call("FORECAST.ETS.SEASONALITY", vec![matrix.clone(), col(&[1.0, 2.0, 3.0]), n(1.0), n(-1.0)]), NA);
    exact(call("FORECAST.ETS.STAT", vec![matrix.clone(), times.clone(), n(8.0)]), 1.0);
    exact(call("FORECAST.ETS.CONFINT", vec![n(5.0), matrix.clone(), times.clone(), n(0.0), n(0.0)]), 0.0);
    exact(call("FORECAST.ETS", vec![n(5.0), matrix, times, n(0.0)]), 7.0);
}

/// Excel 16.0.20625.20142 chooses eleven across a standardized crest tie.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_compares_standardized_eleven_and_twelve_lag_crests() {
    let history = [
        0x3fb3_fff2_1209_3f48, 0xbfe2_9405_d0ca_7235, 0xbfde_37b7_46e7_dd0e, 0x3fcd_8364_b3da_6409,
        0x3fe9_bd5d_5dc2_0888, 0x3fe3_7e68_acf8_560a, 0xbfd9_7df7_fd0d_f5ef, 0xbff5_af49_dbf5_ce51,
        0xbff1_3c84_9c33_5de7, 0x3fd8_1c50_623e_4416, 0x3ff7_0de8_a981_c824, 0x3ff2_2b45_0f66_9f29,
        0x3fd2_babb_8155_4e43, 0x3f9c_c918_d043_1000, 0x3fda_8e2e_3acb_a18e, 0x3fef_6f62_53a4_ac72,
        0x3ff2_2cb8_aad5_f23c, 0x3fd4_e4c9_4dbb_c2ff, 0xbff0_9031_ffcd_0503, 0xbff8_e829_91ff_72cd,
        0xbfe3_f3ef_a386_a529, 0x3fe5_c38c_23a8_f8bb, 0x3fef_824d_9784_a96f, 0x3fd0_dc56_19eb_bd1a,
        0xbfd9_33d3_6bac_8014, 0xbfcd_2228_4409_545a, 0x3fdf_176c_0773_5494, 0x3ff0_2fbf_f7f2_5667,
        0x3fe9_82ea_c67f_d894, 0xbfcb_eb5f_0c7c_6cf3, 0xbff2_c532_84e4_2624, 0xbfea_6a1b_22ee_a206,
        0x3fe5_7506_6c0d_c18e, 0x3ffa_9b1f_db82_1f83, 0x3ff4_e9d1_94dd_e54c, 0x3fdf_f7ee_ac2a_1926,
        0x3fd0_146d_86f4_99d1, 0x3fe4_7fe5_8323_8ca5, 0x3ff3_b643_0c1d_41fc, 0x3ff5_9a0e_2b8d_16fc,
        0x3fde_8e2f_4903_6efa, 0xbfeb_69af_ca15_c10a, 0xbff5_01e4_1cc9_762e, 0xbfd7_40e1_6229_f88d,
        0x3fed_e2ad_8060_ced4, 0x3ff3_4273_d5a8_7de7, 0x3fdb_c2e8_234d_1330, 0xbfc9_3e41_61ef_da33,
        0x3f9b_781e_7e64_2d98, 0x3fe7_38ff_fda3_960d, 0x3ff3_8444_d1f9_7bba, 0x3fef_e964_0e01_f78c,
        0xbfa9_9350_9e26_79fc, 0xbfef_c7d1_99e8_10f6, 0xbfe1_cbc6_4498_088b, 0x3fee_9be3_76ee_3add,
        0x3ffd_f43f_0485_d9fb, 0x3ff7_e0dc_75cc_da7a, 0x3fe6_9fe0_5d0a_4a5a, 0x3fdd_86d1_3e0e_ac38,
        0x3fec_1562_711e_c15a, 0x3ff7_ca94_5ff9_f980, 0x3ff8_c110_771d_5dc7, 0x3fe4_405c_2218_e3b3,
        0xbfe5_4892_2bfe_2c2e, 0xbff1_49f0_ba29_59bd, 0xbfba_9013_7918_b28a, 0x3ff3_355c_1c55_ba8b,
        0x3ff6_943b_70ce_299b,
    ].map(f64::from_bits);
    let timeline: Vec<_> = (1..=history.len()).map(|i| i as f64).collect();
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&history), col(&timeline)]), 11.0);
}

/// Excel 16.0.20625 (Touchstone, lt2, dc-6hlvj): in the saddle-point mass (count and mean above
/// 1.1) a ratio x / mean below DBL_MIN is #NUM!, bisected to the double at mean = x / DBL_MIN for
/// x = 2 and 3 (that mean itself answers 0). The same prefactor makes GAMMA.DIST's density #NUM!
/// (the lane intake's sweep rows, Excel 20625). The cumulative answers already agree.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn poisson_and_gamma_density_reject_a_subnormal_count_to_mean_ratio() {
    let bits = |v: u64| n(f64::from_bits(v));
    for x in [2.0_f64, 3.0] {
        let edge = x / f64::MIN_POSITIVE;
        exact(call("POISSON.DIST", vec![n(x), n(edge), b(false)]), 0.0);
        error(call("POISSON.DIST", vec![n(x), n(edge.next_up()), b(false)]), Num);
    }
    error(call("POISSON.DIST", vec![n(2.0), bits(0x7fe1_0040_305f_8104), b(false)]), Num);
    // A count at or below 1.1 takes the logarithmic route, which has no such check.
    exact(call("POISSON.DIST", vec![n(1.0), n(f64::MAX), b(false)]), 0.0);
    error(call("GAMMA.DIST", vec![n(2.0), bits(0x3ff1_9999_9999_999c), n(f64::MIN_POSITIVE), b(false)]), Num);
    error(call("GAMMA.DIST", vec![bits(0x7fe0_1221_ac6c_1a74), bits(0x3ff1_9ed6_15b8_6aef), n(1.0), b(false)]), Num);
    error(call("GAMMA.DIST", vec![bits(0x7fd9_2f85_d3a1_65b2), bits(0x3ff1_c915_61d3_7d04), n(0.5), b(false)]), Num);
}

/// Excel 16.0.20625 (Touchstone, lt2, dc-mw0yz): five-point period-two histories with explicit
/// seasonality 2. These rows exclude adding a separately stored detrended value.
/// The longer fb1 examples also distinguish storing the sum before subtracting the trend.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_period_two_phase_sums_match_fitted_values_and_errors() {
    let timeline = [1.0, 2.0, 3.0, 4.0, 5.0];
    let cases: [([u64; 5], [(f64, u64); 3], [(f64, u64); 2]); 2] = [
        (
            [0x4042_87ae_147a_e148, 0xc053_f147_ae14_7ae1, 0xc043_68f5_c28f_5c29, 0x4051_07ae_147a_e148, 0x4041_4147_ae14_7ae1],
            [(1.0, 0xc041_08bb_84df_b818), (6.0, 0x4055_ed3e_2a8c_089c), (7.0, 0x4067_04c3_5d5b_1fde)],
            [(4.0, 0x3fee_c209_148f_7fa5), (6.0, 0x4051_ec02_8039_a218)],
        ),
        (
            [0xc021_0a3d_70a3_d70a, 0xc050_accc_cccc_cccd, 0xc027_3333_3333_3333, 0xc044_cccc_cccc_cccd, 0x4053_ba3d_70a3_d70a],
            [(1.0, 0xc033_8625_ac9f_f5f1), (6.0, 0x4031_4c4f_4994_1425), (7.0, 0x4057_dd3d_dae6_344b)],
            [(4.0, 0x3fd3_d42a_073b_f84c), (7.0, 0x4037_ebc1_1223_c10c)],
        ),
    ];
    for (history, forecasts, statistics) in cases {
        let y = history.map(f64::from_bits);
        for (target, expected) in forecasts {
            exact(
                call("FORECAST.ETS", vec![n(target), col(&y), col(&timeline), n(2.0)]),
                f64::from_bits(expected),
            );
        }
        for (statistic, expected) in statistics {
            exact(
                call("FORECAST.ETS.STAT", vec![col(&y), col(&timeline), n(statistic), n(2.0)]),
                f64::from_bits(expected),
            );
        }
    }
}

/// Excel 16.0.20625.20142 chooses between periods five and nine when a
/// separate spectral bin confirms four and the short crest shifts.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_retains_nine_when_its_bin_has_half_the_runner_up_power() {
    let rows: &[(f64, &[u64])] = &[
        (5.0, &[
            0xbfe8c3258eb7f75e, 0xbff556dd68fb63e5, 0xbfa073fed86ca443, 0x3fefdc4f47cebc38,
            0x3fd6209946be4109, 0xbfe5c871b22db01d, 0xbfc0bb543daa5448, 0x3ff07185653005dd,
            0x3fe6e6680b5cd7f0, 0xbfe858020848bd1e, 0xbff3ba9167138fe8, 0xbfae2c13400627a9,
            0x3ff046057a399ab3, 0x3fd29c91e802287c, 0xbfe521ffd7a6093d, 0xbfc16fa9d83425e3,
            0x3ff096a3555c19f8, 0x3fe664ffa6e7cc21, 0xbfe9363c7384f538, 0xbff44e5fb903bd22,
            0x3f6e778b31ca0238, 0x3ff065a1fb977447, 0x3fd46becf0d1ff70, 0xbfe35974a5aa6bcb,
            0xbfbdbd7c91bad944, 0x3fefbf4343e60191, 0x3fe5d752513b73d6, 0xbfe96f0cdaa999b5,
            0xbff3a5b205eb13ce, 0xbf8b60f7b3bb2f60, 0x3fee3e11a842ccb2, 0x3fd48308a4e302c3,
            0xbfe301504dd7cc2a, 0xbfb3ac3b879279ec, 0x3ff0ae1e5722bb38, 0x3fe6b23e8a5230f4,
            0xbfe7bd64d4b74932, 0xbff304602745aee1, 0x3fae87dd73aef1fb, 0x3fef4c1b3b479a47,
            0x3fd55d1e083437aa, 0xbfe07ccabbbd1d88,
        ]),
        (9.0, &[
            0x3ff3219f9731d43e, 0x3fe789ec06074791, 0xbfe1346abaae3b00, 0xbfea92fa11fff873,
            0x3fb49e90f4ded70a, 0x3fdd7bf85fd177c1, 0xbfd51c9f3a217a17, 0xbfea14f7da7822ae,
            0x3fc3c75d9cd5dfd8, 0x3ff32fc4a114f3af, 0x3fe7a5bb051c8a8a, 0xbfe1117cec9d732a,
            0xbfe9f7c76c7cd9e5, 0x3fbb027f67b51397, 0x3fdaf0b106b7956e, 0xbfd68867f0cfa4fa,
            0xbfe77ce925eb9506, 0x3fc3d6be85745b93, 0x3ff26a43c1b40575, 0x3fe6a5475f3a13fd,
            0xbfe161f11d07d22a, 0xbfe85c6bd118f90f, 0x3fc4c07aab67cfb9, 0x3fde5ba73c375ede,
            0xbfd7f3ce5f25d3fa, 0xbfe69332b05e38d5, 0x3fcd38ca51679a49, 0x3ff2aa7ada86676f,
            0x3fe76eb636c3275a, 0xbfe06e1ef43287a9, 0xbfe7376f05fdeca0, 0x3fc4bbb0dcdeb1e0,
            0x3fddddfdb43a2c71, 0xbfd65c003fc5e6e8, 0xbfe6888cbaf4af0e, 0x3fd0c35f16be5b05,
            0x3ff315d7ceff40b1, 0x3fe4f6e1fb4df227, 0xbfe38ce9c53ce3cf, 0xbfe507b203376b2c,
            0x3fcb71d36cd0179f, 0x3fddce8acb3bac6a,
        ]),
    ];
    for &(expected, words) in rows {
        let values: Vec<_> = words.iter().copied().map(f64::from_bits).collect();
        let timeline: Vec<_> = (1..=values.len()).map(|i| i as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&values), col(&timeline)]), expected);
    }
}

/// Excel 16.0.20625.20142 checks matrix pairs after scalar option and
/// length checks, taking the first error in the paired row-major cells.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_checks_options_and_lengths_before_paired_matrix_cell_errors() {
    use calc_func::value::{CalcArray, CalcValue};

    let history = CalcValue::array(CalcArray::from_rows(vec![vec![n(2.0), n(2.0)], vec![e(NA), n(2.0)]]).unwrap());
    let timeline = CalcValue::array(CalcArray::from_rows(vec![vec![n(1.0), e(Value)], vec![n(3.0), n(4.0)]]).unwrap());
    error(call("FORECAST.ETS.SEASONALITY", vec![history.clone(), timeline.clone()]), Value);
    error(call("FORECAST.ETS.SEASONALITY", vec![history.clone(), timeline.clone(), n(2.0), n(1.0)]), Num);
    let shorter = col(&[1.0, 2.0, 3.0]);
    error(call("FORECAST.ETS.SEASONALITY", vec![history.clone(), shorter.clone(), n(2.0), n(1.0)]), NA);
    error(call("FORECAST.ETS.SEASONALITY", vec![history.clone(), shorter, e(Div0), n(1.0)]), Div0);
    error(call("FORECAST.ETS.STAT", vec![history.clone(), timeline.clone(), n(8.0)]), Value);
    error(call("FORECAST.ETS.CONFINT", vec![n(6.0), history.clone(), timeline.clone(), n(0.95), n(0.0)]), Value);
    error(call("FORECAST.ETS", vec![n(6.0), history, timeline, n(0.0)]), Value);
}

/// On these histories with five or more complete nine-lag cycles, Excel
/// 16.0.20625.20142 keeps five when the dominant bin is the exact harmonic.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_keeps_short_competition_at_the_exact_harmonic_after_five_cycles() {
    let rows: &[&[u64]] = &[
        &[
            0x3fe9f0198cade306, 0x3fd58a6fa27e778d, 0xbfec1f5c5ff4d379, 0xbfef8b8eac0d8e77,
            0x3fcc1f8b7dada640, 0x3ff07dda082b5072, 0x3fcf8b7c8adf5a96, 0xbfe3bf43472ca4a6,
            0xbfb153a58a3c5522, 0x3fed36667676776c, 0x3fdf4ef1fcb102f8, 0xbfee25144694cf01,
            0xbff2f98ec2ae62b3, 0x3fd35c420b5e8bbd, 0x3ff24c862b5e6b2e, 0x3fc7af4ef50a1751,
            0xbfe89ca7897909f3, 0xbf8279faa8559c7e, 0x3ff0faabee72f49c, 0x3fdabfb37ddf5f79,
            0xbff212eeec61d99a, 0xbff1a73b45e641f5, 0x3fe0067b837b3fd5, 0x3ff20b93772bf6c6,
            0x3fa18f4874da867b, 0xbfe86aafd436b3ab, 0x3fc40d4f0a07d4e7, 0x3ff03c55f7ec6f0e,
            0x3fd3c436c5967c67, 0xbff077bd6857244b, 0xbfed10d9f7855468, 0x3fda3257b92951e3,
            0x3fee4d05b4bd8665, 0x3fbd4f7626541e8e, 0xbfe103ee9f3f1aaf, 0x3fb24755c16024ed,
            0x3fec0b3d4c938886, 0x3fd81c6ba9e18c05, 0xbfeb93a5f8474b04, 0xbfee5a25c318324e,
            0x3fd23675dfac41ec, 0x3ff038223009be8d, 0x3fd09ef364502ebb, 0xbfe3997e396018a8,
            0xbfa96eb723a5160a, 0x3fef0c812f499f4f,
        ],
        &[
            0x3fa1e1745d0c5bfe, 0xbfe6a3dedf6c290e, 0xbfe024399fe53a1e, 0x3fe493d41f5ebb5c,
            0x3ff1cd76a124a3b9, 0x3fce7abf8d65ff63, 0xbfe855af46ad6ff2, 0xbfe188b0dc1853c4,
            0x3fd64ba75e1ea639, 0x3fd46e66eaaede72, 0xbfe4e74b55aa271e, 0xbfe800140177ac8e,
            0x3fe191088e0832a2, 0x3ff62aa0c933e399, 0x3fd5bcb2377eeda2, 0xbff0162ce204ea4b,
            0xbfe5c259ecbbdd34, 0x3fe21d373d9ea267, 0x3fdc9c3d7cc0b7a0, 0xbfeba3f41c977e5b,
            0xbfecbaf14ae786e5, 0x3fe85b8451d1eacd, 0x3ff93b4037e143cc, 0x3fc480739915e213,
            0xbff30ad6d5349862, 0xbfe0a9b33ccb251d, 0x3fe8f3d287be7790, 0x3fd529750e811660,
            0xbff153fb24c2f133, 0xbfe8e2d5ddcb6cfe, 0x3fefba213334605e, 0x3ff7689b9a1549f1,
            0xbfaa7b4caf5589e0, 0xbff1ea2fc3373dae, 0xbfcf6f5f9904b433, 0x3fe7310673e44298,
            0x3fa1b3561a0d5e7a, 0xbff0bfe39c8aab3f, 0xbfe00310b64411a1, 0x3fefb951f1b24772,
            0x3ff31fc1c337b298, 0xbfb4f2ca97b9c516, 0xbfeb1049da893566, 0xbfcdeb2609e0c5fb,
            0x3fddc4eb005e599f, 0x3f9ddb02e808fa0d, 0xbfe880707283c48c, 0xbfdc1ecf58bef9fd,
            0x3fe7846672a94e14, 0x3ff1a11adef20b59, 0x3fc58cc79acc5a34, 0xbfe6f5a648af4c74,
            0xbfdbfa6de504e59e, 0x3fd69e3cd8b32be0, 0x3fce5a7bff18c141, 0xbfe416463f6c5140,
            0xbfe45a5350087f94, 0x3fe2004e7fc216e6, 0x3ff4b5eaf6e9ab39, 0x3fd968beb0e3c7b1,
            0xbfec1f0ff4ca7da0, 0xbfe54722660fdca3, 0x3fe0079071f85d6c, 0x3fdddeb2117cb928,
        ],
    ];
    for &words in rows {
        let values: Vec<_> = words.iter().copied().map(f64::from_bits).collect();
        let timeline: Vec<_> = (1..=values.len()).map(|i| i as f64).collect();
        exact(call("FORECAST.ETS.SEASONALITY", vec![col(&values), col(&timeline)]), 5.0);
    }
}

/// Excel 16.0.20625.20142 counts text and logical matrix observations
/// when the ETS aggregation is COUNTA.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_counta_counts_mixed_matrix_observations() {
    use calc_func::value::{CalcArray, CalcValue};

    let history = CalcValue::array(CalcArray::from_rows(vec![vec![n(2.0), t("sample")], vec![b(false), n(2.0)]]).unwrap());
    let timeline = arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
    exact(call("FORECAST.ETS", vec![n(6.0), history.clone(), timeline.clone(), n(0.0), n(1.0), n(3.0)]), 1.0);
    exact(call("FORECAST.ETS.CONFINT", vec![n(6.0), history.clone(), timeline.clone(), n(0.95), n(0.0), n(1.0), n(3.0)]), 0.0);
    exact(call("FORECAST.ETS.SEASONALITY", vec![history, timeline, n(1.0), n(3.0)]), 0.0);
}

/// Excel 16.0.20625.20174 through Touchstone (jk1, dc-j9k.827 and dc-j9k.835): a timeline with
/// exactly two intervals that neither share a close group nor fall within 112% of the shorter is
/// #NUM! for FORECAST.ETS and FORECAST.ETS.SEASONALITY, near a multiple of the shorter interval or
/// not: [0, 1, 1 + r] for r = 1.0 to 1.10 forecasts with step 1, and every r from 1.12 to 4.0 in
/// steps of 0.02 (150 timelines) is #NUM!, as are [0, r, r + 1] for r = 1.12 to 3.96 (72) and the
/// fuzz sweep's two rows (seeds 5497846018281536923 and 11089891265631807077).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn forecast_ets_two_unequal_intervals_are_num() {
    let f = f64::from_bits;
    let values = [3.0, 5.0, 4.0];
    exact(
        call("FORECAST.ETS", vec![n(f(0x4014_6666_6666_6666)), col(&values), col(&[0.0, 1.0, f(0x4000_cccc_cccc_cccd)])]),
        f(0x4018_8081_e471_2e41),
    );
    exact(call("FORECAST.ETS.SEASONALITY", vec![col(&values), col(&[0.0, 1.0, f(0x4000_cccc_cccc_cccd)])]), 0.0);
    for (target, timeline) in [
        (0x4014_7ae1_47ae_147b_u64, [0, 0x3ff0_0000_0000_0000, 0x4000_f5c2_8f5c_28f6]),
        (0x4016_0000_0000_0000, [0, 0x3ff0_0000_0000_0000, 0x4004_0000_0000_0000]),
        (0x4018_51eb_851e_b852, [0, 0x3ff0_0000_0000_0000, 0x4008_a3d7_0a3d_70a4]),
        (0x401c_0000_0000_0000, [0, 0x3ff0_0000_0000_0000, 0x4010_0000_0000_0000]),
        (0x4008_f5c2_8f5c_28f6, [0, 0x3ff1_eb85_1eb8_51ec, 0x4000_f5c2_8f5c_28f6]),
        (0x400f_5c28_f5c2_8f5c, [0, 0x3ffe_b851_eb85_1eb9, 0x4007_5c28_f5c2_8f5c]),
        (0x4016_147a_e147_ae14, [0, 0x400c_28f5_c28f_5c29, 0x4012_147a_e147_ae14]),
    ] {
        let timeline: Vec<f64> = timeline.into_iter().map(f).collect();
        error(call("FORECAST.ETS", vec![n(f(target)), col(&values), col(&timeline)]), Num);
        error(call("FORECAST.ETS.SEASONALITY", vec![col(&values), col(&timeline)]), Num);
    }
    error(
        call(
            "FORECAST.ETS",
            vec![
                n(f(0x40e1_d5c0_0000_0000)),
                arr(vec![vec![f(0xc050_6cf4_47e3_c405), f(0xc0e1_3b1a_8631_986c), f(0x3f3e_247a_3399_1b53)]]),
                col(&[f(0x4094_d4ed_75aa_40e5), f(0x3f54_dd3e_185e_4f8f), f(0x40af_2f91_f069_563c)]),
            ],
        ),
        Num,
    );
    error(
        call(
            "FORECAST.ETS.SEASONALITY",
            vec![
                col(&[f(0xc076_1cd0_4575_e030), f(0xc074_6a32_909c_251e), f(0xc064_0ced_a52f_06f0)]),
                col(&[f(0xc050_644c_9573_7fd0), f(0x4057_b78a_1334_74b8), f(0x407b_8b44_f334_c396)]),
                n(1.0),
            ],
        ),
        Num,
    );
}

/// Touchstone Excel 16.0.20625.20174 (dc-gsqva) uses staged square roots
/// in the three T.TEST standard errors and in Z.TEST's sample count.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hypothesis_tests_store_square_roots_from_x87() {
    let decode = |values: [u64; 5]| values.map(f64::from_bits);
    for (kind, left, right, expected) in [
        (
            1.0,
            [0x3fff_8614_4481_9a88, 0x3ff8_8b4c_9161_a674, 0x3ffe_3956_e47a_b533, 0x3fe0_01a2_3c99_bff7, 0x3ff1_ff7d_6003_3a27],
            [0xbfc6_1712_91d0_6c9c, 0xbff9_8650_361d_8f90, 0xbfcc_6784_1c58_6149, 0xbfdf_899c_bfe2_1aac, 0xbfc3_7313_3695_b05e],
            0x3f7b_cf20_92ef_26ef,
        ),
        (
            2.0,
            [0x4001_35d9_549e_9655, 0x4006_a2ac_9533_43bc, 0x4008_04bd_5fd0_16e2, 0x4004_6b95_0281_82ba, 0x4009_afbc_343c_e30c],
            [0xbfd6_544c_1369_0902, 0xbfe6_70b0_a0f6_1cd2, 0xc000_fcd8_dd36_5823, 0x3fe8_468d_4f67_47c4, 0xbff0_e7d6_6658_fc0c],
            0x3f21_84a7_b2ba_988f,
        ),
        (
            3.0,
            [0x3ffb_13ad_890b_1e22, 0xc000_62b0_20d7_5c7e, 0x4012_5d1d_157a_8908, 0x3fda_86b1_5ff2_9329, 0xbff8_ec1e_68f9_85ad],
            [0xbfeb_9e21_8376_9b24, 0xbfc7_7d0f_04b8_fdfe, 0xc005_21a2_7119_c00f, 0x3fb1_a698_2921_4c90, 0xbfe1_3775_bf32_0d9f],
            0x3fd3_e341_8a89_7ea1,
        ),
    ] {
        exact(
            call("T.TEST", vec![col(&decode(left)), col(&decode(right)), n(2.0), n(kind)]),
            f64::from_bits(expected),
        );
    }
    let sample: Vec<_> = (1..=2435).map(f64::from).collect();
    exact(
        call("Z.TEST", vec![col(&sample), n(f64::from_bits(0x4093_0403_bedb_3d81)), n(f64::from_bits(0x404f_f743_3c2a_1936))]),
        f64::from_bits(0x3fcc_47b7_fdcd_8bb3),
    );
}

/// Excel 16.0.20625.20174 through Touchstone (jk1, dc-j9k.830): T.TEST stores each step of its
/// beta argument from the x87: t^2, df + t^2, z = df / (df + t^2) and the complement 1 - z. The
/// sweep's row (seed 16180743989583092602) was 10 ulp low with binary64 steps; its 1-3 ulp
/// neighbours answer the same bits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn t_test_stores_the_beta_argument_from_the_x87() {
    let y: Vec<f64> = [
        0xbf3a_8c38_044c_25f5_u64, 0xc052_b0f6_795b_fab6, 0xbf63_9854_e052_9aa1,
        0x3f20_c93d_1cff_a479, 0xc0ec_cc32_c5d0_396e, 0xc056_95a9_ab14_9258,
    ]
    .into_iter()
    .map(f64::from_bits)
    .collect();
    let x = col(&[1.0, 2.0, 3.0, 4.0]);
    let expected = f64::from_bits(0x3fdc_7eb5_0d1d_ac36);
    for name in ["T.TEST", "TTEST"] {
        exact(
            call(name, vec![x.clone(), arr(vec![y[..3].to_vec(), y[3..].to_vec()]), n(2.0), n(2.0)]),
            expected,
        );
    }
    for i in 0..6 {
        for k in [-3_i64, 1, 3] {
            let mut nudged = y.clone();
            nudged[i] = f64::from_bits((y[i].to_bits() as i64 + k) as u64);
            exact(call("T.TEST", vec![x.clone(), col(&nudged), n(2.0), n(2.0)]), expected);
        }
    }
}
