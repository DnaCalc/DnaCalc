#![allow(clippy::excessive_precision)]

//! F1 (dc-8dq): the math and trigonometry functions ported from OxFunc, called through
//! `calc_func::invoke` as the formula evaluator calls them. The expected values are Excel's
//! documented results and the seed rows of OxFunc's tests (OxFunc 6fca3518, functions/).

mod f1_support;

use calc_func::value::WorksheetErrorCode::{Div0, NA, Num, Value};
use f1_support::*;

const PI: f64 = std::f64::consts::PI;

/// Excel 16.0.20430, W111 numeric-text (dc-h1ssj). With space grouping,
/// the argument reads as 2000. EXP reports overflow after conversion.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_arguments_with_space_grouping() {
    for (name, bits) in [
        ("SIN", 0x3fed_c2e2_34ee_9247),
        ("COS", 0xbfd7_8475_0e7f_6c29),
        ("ATAN", 0x3ff9_1fef_0a8c_abe5),
        ("LN", 0x401e_6752_f96f_46de),
    ] {
        exact(call_with_group(name, "2 000", " "), f64::from_bits(bits));
    }
    error(call_with_group("EXP", "2 000", " "), Num);
}

/// The paired W111 comma forms fail during conversion, before arithmetic.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeric_arguments_with_space_grouping_reject_commas() {
    for name in ["SIN", "COS", "ATAN", "LN", "EXP"] {
        error(call_with_group(name, "2,000", " "), Value);
    }
}

/// W111 and Excel 20527 (dc-hoh2p). Whether the Application group mark
/// stands for an ordinary space or NBSP, these groups cannot be read.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn partial_nbsp_group_rejects_invalid_amounts() {
    for name in ["SIN", "COS", "ATAN", "LN", "EXP"] {
        error(call_with_group(name, "2,000", "\u{a0}"), Value);
    }
    for input in ["1,234.5", "12 34", "1  234"] {
        error(call_with_group("ABS", input, "\u{a0}"), Value);
    }
}

/// Excel 16.0.20430, W111 typed worksheet calls (dc-bnbht). Integer percentages
/// and parentheses.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn number_arguments_read_integer_amounts() {
    exact(host_call("SIN", vec![t("2%")], ","), f64::from_bits(0x3f94_7a87_cda5_5867));
    exact(host_call("ATAN", vec![t("(2)")], ","), f64::from_bits(0xbff1_b6e1_92eb_be44));
    error(host_call("LN", vec![t("(2)")], ","), Num);
    error(host_call("EXP", vec![t("2%%")], ","), Value);
    exact(
        host_call("BINOM.DIST", vec![n(1.0), n(2.0), t("50%"), b(false)], ","),
        f64::from_bits(0x3fdf_ffff_ffff_ffff),
    );
    exact(
        host_call("POISSON.DIST", vec![n(0.0), t("50%"), b(false)], ","),
        f64::from_bits(0x3fe3_68b2_fc6f_960a),
    );
}

/// Excel 16.0.20625.20206 (dc-dwoly). With comma grouping the space
/// starts the fraction.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mixed_fraction_arguments() {
    exact(call_with_group("ATAN", "1 100/2", ","), f64::from_bits(0x3ff8_d1ad_a656_6ed2));
    exact(host_call("SIN", vec![t("0 7/13")], ","), f64::from_bits(0x3fe0_68fc_bf5d_c3ea));
    exact(call_with_group("COS", "-2,017 3/11 %", ","), f64::from_bits(0x3fcf_5f81_35e1_93c1));
    error(call_with_group("LN", "(5 3/11)", ","), Num);
    error(call_with_group("TAN", "21 32768/29", ","), Value);
    error(call_with_group("IMREAL", "6,777 7/0", ","), Num);
}

/// W111 standalone hours and minutes have no calendar fields.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn number_arguments_read_standalone_times() {
    exact(host_call("COS", vec![t("1:00")], ","), f64::from_bits(0x3fef_f8e3_d1a4_667c));
    exact(host_call("LN", vec![t("24:00")], ","), 0.0);
}

/// W111 rejected whitespace gives the error of the enclosing function.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn number_arguments_reject_invalid_spacing() {
    error(host_call("ATAN", vec![t("\t1")], ","), Value);
    error(host_call("SIN", vec![t("2\u{a0}")], ","), Value);
    error(host_call("IMREAL", vec![t("1\r+2i")], ","), Num);
}

/// Without a locale profile the settings that decide such text are unknown, and the call is refused.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn number_arguments_without_a_profile_are_refused() {
    for input in ["2%", "(2)", "2,000", "2 000", "0 7/13", "1:00", "1/2"] {
        refused(call("SIN", vec![t(input)]));
    }
}

/// Excel 16.0.20625.20142 (fuzz sweep, seed 7264069796474122654, dc-j9k.834): SERIESSUM keeps a
/// fractional power below the normal range and stores the coefficient product, which is +0 when it
/// is below the normal range. At x = 2^-1022 the first term 1 * x^(1 + 2^-44) is 0, the later terms
/// 2 * x^(1 + 1e-7) and above are normal and kept.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn seriessum_flushes_the_coefficient_product_not_the_power() {
    let m = f64::from_bits(0x3e7a_d7f2_9abc_af48);
    let x = f64::from_bits(0x0010_0000_0000_0000);
    for (n_bits, second, expected) in [
        (0x3ff0_0000_0000_0000_u64, 2.0, 0x0043_ff46_5087_c990_u64),
        (0x3ff0_0000_0000_0100, 2.0, 0x0041_ff46_5084_ad30),
        (0x3ff0_0000_0000_0000, f64::from_bits(0x4000_0418_9374_bc6a), 0x0044_004c_70a3_ffaa),
    ] {
        exact(
            call("SERIESSUM", vec![n(x), n(f64::from_bits(n_bits)), n(m), arr(vec![vec![1.0, second], vec![3.0, 4.0]])]),
            f64::from_bits(expected),
        );
    }
}

/// Excel 16.0.20625 (lane fxd1, 2026-12-11; sweep rows of dc-usw5d): SERIESSUM's running sum is an
/// x87 addition stored to binary64.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn seriessum_adds_the_terms_on_the_x87() {
    let b = f64::from_bits;
    let coefficients = || arr(vec![vec![b(0xbfc5_1110_6e4a_d8cf), b(0x409b_3575_4fdc_4559), b(0xbffd_533c_8eae_ff7e)]]);
    for (x, expected) in [(0x4054_e129_d4c2_105f_u64, 0xbcff_164a_32e5_bccc_u64), (0x4054_e129_d4c2_1346, 0xbcff_164a_32e5_a226)] {
        exact(
            call("SERIESSUM", vec![n(b(x)), n(b(0xc025_c95c_ea4d_54d6)), n(b(0x3ffc_0b94_8ed9_8d28)), coefficients()]),
            b(expected),
        );
    }
}

/// Excel 16.0.20625.20174 through Touchstone (jk1, dc-j9k.826): for a negative argument ACOT adds
/// the stored reciprocal angle to binary64 pi on the x87 (64-bit significand) and stores the sum,
/// so a sum within the double-rounding window rounds twice. 60 constructed window inputs all
/// answer the twice-rounded sum (a binary64 addition gave none of them); 1,483 other negative
/// inputs answer it too. The first five rows are the fuzz sweep's (seed 7755891447475505445).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn acot_adds_pi_to_a_negative_angle_at_x87_precision() {
    for (input, expected) in [
        (0xc32f_ffff_ffff_fffc_u64, 0x4009_21fb_5444_2d18_u64),
        (0xc32f_ffff_ffff_fffd, 0x4009_21fb_5444_2d18),
        (0xc32f_ffff_fdff_fffc, 0x4009_21fb_5444_2d18),
        (0xc32f_ffff_ffff_fffa, 0x4009_21fb_5444_2d18),
        (0xc32f_fc8c_00a7_149b, 0x4009_21fb_5444_2d18),
        (0xc0e6_468f_2e46_ca5a, 0x4009_21ef_d637_501a),
        (0xc177_1b97_2d0d_9370, 0x4009_21fb_4eba_2016),
        (0xc17f_0cf6_ed2a_6982, 0x4009_21fb_5024_de2e),
        (0xc20d_9d65_84bf_2eb8, 0x4009_21fb_5442_03dc),
        (0xc0cb_6403_f300_4562, 0x4009_21d5_f1b6_a8b0),
        (0xc293_076e_cf0d_09dd, 0x4009_21fb_5444_2b6a),
        (0xc226_7093_a6da_bd28, 0x4009_21fb_5443_7690),
        (0xc2b9_70e1_e22c_48f6, 0x4009_21fb_5444_2cc8),
        (0xc21e_55b6_806f_2d2f, 0x4009_21fb_5443_1f0a),
        (0xc1c5_6aa1_d93c_0f5a, 0x4009_21fb_5414_5cd4),
        (0xc286_bd60_e3b6_58df, 0x4009_21fb_5444_2a48),
        (0xc0c4_ab85_4a4e_379b, 0x4009_21c9_c9ed_27b2),
        (0xc32f_fee4_a1d3_4446, 0x4009_21fb_5444_2d18),
        (0xc17a_dde2_8d0d_789b, 0x4009_21fb_4f80_86dc),
        (0xc220_e9b5_7829_bf11, 0x4009_21fb_5443_3aea),
        (0xc32f_ff97_be58_52af, 0x4009_21fb_5444_2d18),
        (0xc0ed_c35c_e517_c80d, 0x4009_21f2_ba59_0ad6),
        (0xc0e0_e61d_66fb_755b, 0x4009_21ec_2e24_1156),
        (0xc0b3_234f_fb42_33b3, 0x4009_2190_510c_acc2),
        (0xc22b_b84d_f043_25b3, 0x4009_21fb_5443_9954),
        (0xc0a8_a6cc_2195_5c29, 0x4009_2155_2c5d_c254),
        (0xc151_d70e_234e_e958, 0x4009_21fb_3791_1d8e),
        (0xc113_ad66_4242_e100, 0x4009_21f9_b3f3_2d8e),
        (0xc299_52b2_467b_37b2, 0x4009_21fb_5444_2bd4),
    ] {
        exact(call("ACOT", vec![n(f64::from_bits(input))]), f64::from_bits(expected));
    }
}

/// Excel 20430 integer-threshold bank: neighbors and signs around two binade boundaries.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn int_negative_fraction_adjustment_rounds_before_truncation() {
    for (input, expected) in [
        (0xc30f_ffff_ffff_fffe, 0xc310_0000_0000_0000),
        (0xc30f_ffff_ffff_ffff, 0xc310_0000_0000_0004),
        (0xc310_0000_0000_0000, 0xc310_0000_0000_0000),
        (0xc310_0000_0000_0001, 0xc310_0000_0000_0004),
        (0xc31f_ffff_ffff_fffe, 0xc320_0000_0000_0000),
        (0xc31f_ffff_ffff_ffff, 0xc320_0000_0000_0002),
        (0xc320_0000_0000_0000, 0xc320_0000_0000_0000),
        (0x430f_ffff_ffff_ffff, 0x430f_ffff_ffff_fff8),
    ] {
        exact(
            call("INT", vec![n(f64::from_bits(input))]),
            f64::from_bits(expected),
        );
    }
}

/// Excel 20430's W111 binomial inverse boundaries, also exercised through the compatibility alias.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_inverse_advances_on_measured_equal_boundaries() {
    for function in ["BINOM.INV", "CRITBINOM"] {
        for (trials, alpha, expected) in [(1.0, 0.5, 1.0), (2.0, 0.25, 1.0), (7.0, 0.5, 4.0)] {
            exact(call(function, vec![n(trials), n(0.5), n(alpha)]), expected);
        }
    }
    // The W111 control near probability one remains in the lower count.
    exact(
        call(
            "BINOM.INV",
            vec![
                n(2.0),
                n(f64::from_bits(0x3fef_ffff_ffff_ffff)),
                n(f64::from_bits(0x3cb0_0000_0000_0000)),
            ],
        ),
        1.0,
    );
}

/// Touchstone Excel 16.0.20625 rejects trial counts at and above the signed 32-bit sentinel.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_inverse_rejects_out_of_range_trials() {
    for function in ["BINOM.INV", "CRITBINOM"] {
        for trials in [2_147_483_647.0, 9_007_199_254_740_992.0, 1e100] {
            error(call(function, vec![n(trials), n(1e-9), n(0.5)]), Num);
        }
    }
}

/// Touchstone Excel 16.0.20625 controls at the largest admitted trial count.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_inverse_searches_large_admitted_trial_counts() {
    for function in ["BINOM.INV", "CRITBINOM"] {
        for (p, alpha, expected) in [
            (0.5, 0.5, 1_073_741_823.0),
            (0.25, 0.75, 536_884_446.0),
            (1e-9, 0.5, 2.0),
        ] {
            exact(
                call(function, vec![n(2_147_483_646.75), n(p), n(alpha)]),
                expected,
            );
        }
    }
}

/// Excel20527: the directed unit at10^126 rounds through PC64, then binary64.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn roundup_publishes_its_power_of_ten_unit_from_pc64() {
    for sign in [1.0, -1.0] {
        exact(
            call("ROUNDUP", vec![n(sign), n(-126.0)]),
            sign * f64::from_bits(0x5a17_a2ec_c414_a040),
        );
        exact(call("ROUNDUP", vec![n(sign), n(-125.0)]), sign * 1e125);
        exact(call("ROUNDUP", vec![n(sign), n(-127.0)]), sign * 1e127);
    }
}

/// Fresh Excel20527 controls distinguish normalized radix16 scaling from both
/// direct decimal conversion and an integer coefficient padded to15 digits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rounding_publishes_normalized_decimal_coefficients_in_radix16_steps() {
    for function in ["ROUND", "ROUNDUP", "ROUNDDOWN", "TRUNC"] {
        for (input, expected) in [
            (0x00cf_63b0_3545_19d2u64, 0x00cf_63b0_3545_19d1),
            (0x123f_0cf4_0240_a183, 0x123f_0cf4_0240_a182),
            (0x80cf_63b0_3545_19d2, 0x80cf_63b0_3545_19d1),
        ] {
            exact(
                call(function, vec![n(f64::from_bits(input)), n(32000.0)]),
                f64::from_bits(expected),
            );
        }
    }
}

/// Original Excel20430 observations oc1418, oc1065 and oc1762.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn asinh_stores_each_identity_operation_from_pc64() {
    for (input, expected) in [
        (0x3e73_4f4b_587c_834b, 0x3e73_4f4b_5859_1206),
        (0x3ed0_51e2_e324_9a58, 0x3ed0_51e2_e326_b736),
        (0xbeb0_32f7_6bce_6f24, 0xbeb0_32f7_6bdb_73b3),
    ] {
        exact(
            call("ASINH", vec![n(f64::from_bits(input))]),
            f64::from_bits(expected),
        );
    }
}

/// Every subnormal has x*x rounding to zero and 1+abs(x) rounding to one.
/// Both signs therefore reach LN(1), whose published result is positive zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn asinh_admits_subnormal_inputs_whose_identity_is_exact_zero() {
    for input in [
        0x0000_0000_0000_0001,
        0x8000_0000_0000_0001,
        0x000f_ffff_ffff_ffff,
        0x800f_ffff_ffff_ffff,
    ] {
        exact(call("ASINH", vec![n(f64::from_bits(input))]), 0.0);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn circular_functions() {
    close(call("SIN", vec![n(1.0)]), 0.8414709848078965, 1e-15);
    exact(call("COS", vec![n(0.0)]), 1.0);
    close(call("TAN", vec![n(PI / 4.0)]), 1.0, 1e-15);
    // Excel's circular functions give #NUM! from 2^27 on.
    error(call("SIN", vec![n(134_217_728.0)]), Num);
    error(call("COS", vec![n(-134_217_728.0)]), Num);
    close(
        call("SIN", vec![n(134_217_727.0)]),
        (134_217_727.0f64).sin(),
        1e-9,
    );
    close(call("COT", vec![n(1.0)]), 1.0 / 1.0f64.tan(), 1e-15);
    error(call("COT", vec![n(0.0)]), Div0);
    close(call("SEC", vec![n(1.0)]), 1.0 / 1.0f64.cos(), 1e-15);
    close(call("CSC", vec![n(1.0)]), 1.0 / 1.0f64.sin(), 1e-15);
    error(call("CSC", vec![n(0.0)]), Div0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn inverse_circular_functions() {
    close(call("ASIN", vec![n(0.5)]), PI / 6.0, 1e-15);
    error(call("ASIN", vec![n(2.0)]), Num);
    close(call("ACOS", vec![n(0.5)]), PI / 3.0, 1e-15);
    error(call("ACOS", vec![n(-1.5)]), Num);
    close(call("ATAN", vec![n(1.0)]), PI / 4.0, 1e-15);
    close(call("ATAN2", vec![n(1.0), n(1.0)]), PI / 4.0, 1e-15);
    close(call("ATAN2", vec![n(-1.0), n(0.0)]), PI, 1e-15);
    error(call("ATAN2", vec![n(0.0), n(0.0)]), Div0);
    close(call("ACOT", vec![n(1.0)]), PI / 4.0, 1e-15);
}

/// Excel 16.0.20625 stores the PC64 quotient before taking ATAN on ordinary ratios.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn atan2_double_rounds_the_quotient() {
    let rows = [
        (0x402f_ffff_ffff_ffff, 0x3fe0_0000_0000_0000, 0x3f9f_fd55_bba9_7625),
        (0x408d_16a0_3d81_71f2, 0x4068_c000_0000_0000, 0x3fca_d3d7_cbbc_e9e4),
    ];
    for (x, y, expected) in rows {
        let args = vec![n(f64::from_bits(x)), n(f64::from_bits(y))];
        assert_eq!(number(call("ATAN2", args)).to_bits(), expected, "{x:016x}, {y:016x}");
    }
}

/// Excel 16.0.20625 rounds the expm1 pair used in TANH's small-argument denominator.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tanh_stores_the_small_argument_expm1_pair() {
    for x in [0x3fde_30d1_6bec_9c04, 0x3fde_30d1_6bec_9c05] {
        let actual = number(call("TANH", vec![n(f64::from_bits(x))]));
        assert_eq!(actual.to_bits(), 0x3fdc_2256_3a74_dcf3, "{x:016x}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hyperbolic_functions() {
    close(call("SINH", vec![n(1.0)]), 1.1752011936438014, 1e-15);
    close(call("COSH", vec![n(1.0)]), 1.5430806348152437, 1e-15);
    close(call("TANH", vec![n(0.5)]), 0.46211715726000974, 1e-15);
    exact(call("TANH", vec![n(800.0)]), 1.0);
    error(call("COSH", vec![n(1000.0)]), Num);
    close(call("ASINH", vec![n(1.0)]), 0.881373587019543, 1e-15);
    close(call("ACOSH", vec![n(2.0)]), 1.3169578969248166, 1e-15);
    error(call("ACOSH", vec![n(0.5)]), Num);
    close(call("ATANH", vec![n(0.5)]), 0.5493061443340548, 1e-15);
    error(call("ATANH", vec![n(1.0)]), Num);
    close(call("ACOTH", vec![n(2.0)]), 0.5493061443340548, 1e-15);
    close(call("COTH", vec![n(1.0)]), 1.3130352854993312, 1e-15);
    exact(call("COTH", vec![n(800.0)]), 1.0);
    close(call("SECH", vec![n(1.0)]), 0.6480542736638855, 1e-15);
    close(call("CSCH", vec![n(1.0)]), 0.8509181282393216, 1e-15);
}

/// Excel 16.0.20625.20142 (na5 sweep1, dc-vs2xl.5): a computed subnormal reaches these kernels as
/// it is. ATANH returns it; COMBIN's and COMBINA's number fails for both signs against a count of
/// 2 or 3, and their count truncates a positive one to 0. (The build-20228 readings these rows
/// replace wrote the subnormal to a cell, which holds +0.)
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn measured_subnormal_admission_reaches_the_kernel() {
    for bits in [1, 0x8000_0000_0000_0001, 0x000f_ffff_ffff_ffff, 0x800f_ffff_ffff_ffff] {
        exact(call("ATANH", vec![n(f64::from_bits(bits))]), f64::from_bits(bits));
        error(call("COMBIN", vec![n(f64::from_bits(bits)), n(2.0)]), Num);
        error(call("COMBINA", vec![n(f64::from_bits(bits)), n(3.0)]), Num);
    }
    for bits in [1, 0x000f_ffff_ffff_ffff] {
        exact(call("COMBIN", vec![n(5.0), n(f64::from_bits(bits))]), 1.0);
        exact(call("COMBINA", vec![n(4.0), n(f64::from_bits(bits))]), 1.0);
    }
    error(call("ATANH", vec![t("not a number")]), Value);
    error(call("COMBIN", vec![n(-f64::MIN_POSITIVE), n(0.0)]), Num);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn angles_and_pi() {
    exact(call("PI", vec![]), PI);
    close(call("DEGREES", vec![n(PI)]), 180.0, 1e-15);
    close(call("RADIANS", vec![n(180.0)]), PI, 1e-15);
    error(call("DEGREES", vec![n(1e307)]), Num);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn exponentials_logarithms_and_roots() {
    close(call("EXP", vec![n(1.0)]), std::f64::consts::E, 1e-15);
    error(call("EXP", vec![n(1000.0)]), Num);
    close(call("LN", vec![n(10.0)]), std::f64::consts::LN_10, 1e-15);
    error(call("LN", vec![n(0.0)]), Num);
    exact(call("LOG", vec![n(100.0)]), 2.0);
    close(call("LOG", vec![n(8.0), n(2.0)]), 3.0, 1e-15);
    exact(call("LOG10", vec![n(1000.0)]), 3.0);
    error(call("LOG10", vec![n(0.0)]), Num);
    exact(call("SQRT", vec![n(16.0)]), 4.0);
    error(call("SQRT", vec![n(-1.0)]), Num);
    close(call("SQRTPI", vec![n(1.0)]), 1.772453850905516, 1e-15);
    error(call("SQRTPI", vec![n(-1.0)]), Num);
    exact(call("SQRTPI", vec![n(f64::from_bits(1))]), 0.0);
    exact(
        call("SQRTPI", vec![n(f64::from_bits(0x0008_0000_0000_0000))]),
        f64::from_bits(0x2004_0d93_1ff6_2705),
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-d7zbn. Both signs reject
/// 2^31 - 1 as a root degree and accept the preceding odd integer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn power_checks_the_stored_odd_root_degree() {
    let power = |x, y| call("POWER", vec![n(x), n(y)]);
    for sign in [-1.0, 1.0] {
        error(power(-2.0, sign / 2_147_483_647.0), Num);
    }
    exact(power(-2.0, 1.0 / 2_147_483_645.0), f64::from_bits(0xbff0_0000_0016_2e43));
    exact(power(-2.0, -1.0 / 2_147_483_645.0), f64::from_bits(0xbfef_ffff_ffd3_a37a));
    exact(power(-2.25, f64::from_bits(0xbe06_4fc8_d536_c8c7)), f64::from_bits(0xbfef_ffff_ffb7_a090));
    error(power(-2.25, f64::from_bits(0x3e10_b2a4_855e_9c81)), Num);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn power_shares_the_operator_rule() {
    exact(call("POWER", vec![n(3.0), n(2.0)]), 9.0);
    assert_excel_capture(
        call("POWER", vec![n(0.0), n(0.0)]),
        include_bytes!("captures/catalogue/sections/f1_power.capture.json"),
        "f1_power",
        2,
        4,
    );
    assert_excel_capture(
        call("POWER", vec![n(0.0), n(-1.0)]),
        include_bytes!("captures/catalogue/sections/f1_power.capture.json"),
        "f1_power",
        4,
        4,
    );
    error(call("POWER", vec![n(-8.0), n(0.5)]), Num);
    // The powers that need a power algorithm, `^` and POWER compute by OxFunc's power kernel.
    assert_excel_capture(
        call("POWER", vec![n(2.0), n(3.0)]),
        include_bytes!("captures/catalogue/sections/f1_power.capture.json"),
        "f1_power",
        7,
        4,
    );
    exact(
        call("POWER", vec![n(2.0), n(0.5)]),
        std::f64::consts::SQRT_2,
    );
    exact(call("POWER", vec![n(-8.0), n(3.0)]), -512.0);
    assert_excel_capture(
        call("POWER", vec![n(10.0), n(-2.0)]),
        include_bytes!("captures/catalogue/sections/f1_power.capture.json"),
        "f1_power",
        11,
        4,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn factorials_and_combinatorics() {
    assert_excel_capture(
        call("FACT", vec![n(5.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        81,
        1,
    );
    exact(call("FACT", vec![n(5.9)]), 120.0);
    error(call("FACT", vec![n(171.0)]), Num);
    error(call("FACT", vec![n(-1.0)]), Num);
    assert_excel_capture(
        call("FACTDOUBLE", vec![n(7.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        82,
        1,
    );
    exact(call("COMBIN", vec![n(10.0), n(3.0)]), 120.0);
    error(call("COMBIN", vec![n(3.0), n(10.0)]), Num);
    // Computed inputs at the least and greatest subnormal (dc-0nrwp).
    for magnitude in [f64::from_bits(1), f64::MIN_POSITIVE.next_down()] {
        error(call("COMBIN", vec![n(-magnitude), n(0.0)]), Num);
        error(call("COMBIN", vec![n(5.0), n(-magnitude)]), Num);
        exact(call("COMBIN", vec![n(5.0), n(magnitude)]), 1.0);
        error(call("COMBINA", vec![n(5.0), n(-magnitude)]), Num);
        exact(call("COMBINA", vec![n(0.0), n(-magnitude)]), 1.0);
    }
    assert_excel_capture(
        call("COMBINA", vec![n(4.0), n(3.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        45,
        1,
    );
    exact(call("PERMUT", vec![n(10.0), n(3.0)]), 720.0);
    assert_excel_capture(
        call("PERMUTATIONA", vec![n(3.0), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        180,
        1,
    );
    // Excel's own result, as OxFunc's machine witness rows pin it.
    exact(
        call("MULTINOMIAL", vec![n(2.0), n(3.0), n(4.0)]),
        1_259.999_999_999_999,
    );
    error(call("MULTINOMIAL", vec![n(-1.0)]), Num);
    for args in [
        vec![n(0.0), n(1e100)],
        vec![n(171.0)],
        vec![n(170.0), n(1.0)],
    ] {
        error(call("MULTINOMIAL", args), Num);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn multinomial_distinguishes_blank_cells_from_blank_ranges() {
    let mut sheet = Sheet::new();
    let blank = sheet.area(1, 1, 1, 1);
    let blank2 = sheet.area(1, 2, 1, 2);
    let range = sheet.area(1, 1, 2, 1);
    error(call_on(&mut sheet, "MULTINOMIAL", vec![blank.clone()]), Value);
    error(call_on(&mut sheet, "MULTINOMIAL", vec![blank.clone(), blank2]), Value);
    exact(call_on(&mut sheet, "MULTINOMIAL", vec![range.clone()]), 1.0);
    exact(call_on(&mut sheet, "MULTINOMIAL", vec![blank.clone(), range]), 1.0);
    exact(call_on(&mut sheet, "MULTINOMIAL", vec![blank.clone(), n(0.0)]), 1.0);
    error(call_on(&mut sheet, "MULTINOMIAL", vec![blank, e(Div0)]), Div0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gcd_and_lcm() {
    exact(call("GCD", vec![n(24.0), n(36.0)]), 12.0);
    exact(call("GCD", vec![n(5.0), n(2.0)]), 1.0);
    assert_excel_capture(
        call("LCM", vec![n(4.0), n(6.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        140,
        1,
    );
    exact(call("GCD", vec![arr(vec![vec![12.0, 18.0]]), n(30.0)]), 6.0);
    error(call("GCD", vec![n(-1.0)]), Num);
    assert_excel_capture(
        call("GCD", vec![b(true)]),
        include_bytes!("captures/jnt/sections/jnt_w111_rounding.capture.json"),
        "jnt_w111_rounding",
        5754,
        4,
    );
    error(call("GCD", vec![missing(), n(4.0)]), NA);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(8.0), n(12.0)]);
    let range = sheet.area(1, 1, 2, 1);
    exact(call_on(&mut sheet, "GCD", vec![range]), 4.0);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn numeral_systems() {
    assert_excel_capture(
        call("ROMAN", vec![n(499.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        197,
        1,
    );
    text(call("ROMAN", vec![n(499.0), n(1.0)]), "LDVLIV");
    text(call("ROMAN", vec![n(499.0), b(false)]), "ID");
    error(call("ROMAN", vec![n(4000.0)]), Value);
    exact(call("ARABIC", vec![t("MCMXII")]), 1912.0);
    exact(call("ARABIC", vec![t("")]), 0.0);
    error(call("ARABIC", vec![t("ABC")]), Value);
    assert_excel_capture(
        call("BASE", vec![n(7.0), n(2.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        13,
        1,
    );
    text(call("BASE", vec![n(15.0), n(16.0), n(4.0)]), "000F");
    error(call("BASE", vec![n(7.0), n(1.0)]), Num);
    assert_excel_capture(
        call("DECIMAL", vec![t("FF"), n(16.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        65,
        1,
    );
    exact(call("DECIMAL", vec![t("111"), n(2.0)]), 7.0);
    error(call("DECIMAL", vec![t("FF"), n(10.0)]), Num);
}

/// Excel 16.0.20625, dc-j9k.413: ARABIC validates the original length and trims worksheet whitespace.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn arabic_trims_boundary_whitespace_before_parsing() {
    for (input, expected) in [("  \n", 0.0), ("\r\n", 0.0), ("\tIV\r", 4.0), (" -iV \n", -4.0)] {
        exact(call("ARABIC", vec![t(input)]), expected);
    }
    error(call("ARABIC", vec![t(" - ")]), Num);
    for input in ["I\nV", "- IV", "\u{000c}IV", "\u{00a0}IV", "ı"] {
        error(call("ARABIC", vec![t(input)]), Value);
    }
    exact(call("ARABIC", vec![t(&"I".repeat(255))]), 255.0);
    error(call("ARABIC", vec![t(&format!("{}\n", "I".repeat(255)))]), Value);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn series_and_paired_sums() {
    exact(
        call(
            "SERIESSUM",
            vec![
                n(f64::from_bits(0x4084_daa4_0643_1804)),
                n(-0.5),
                n(10.0),
                n(f64::from_bits(0x3929_867d_9c7b_0918)),
            ],
        ),
        f64::from_bits(0x38df_9e86_63cc_7c72),
    );
    // Excel 20527: powers are staged before coefficient multiplication.
    exact(
        call("SERIESSUM", vec![n(-2.0), n(0.5), n(1.0), n(1.0)]),
        0.0,
    );
    exact(
        call("SERIESSUM", vec![n(1e-10), n(32.0), n(1.0), n(1e300)]),
        0.0,
    );
    exact(call("SERIESSUM", vec![n(2.0), n(1.0), n(1.0), t("1")]), 2.0);
    error(call("SERIESSUM", vec![n(0.0), n(0.0), n(1.0), n(0.0)]), Num);

    exact(
        call(
            "SERIESSUM",
            vec![n(2.0), n(0.0), n(1.0), arr(vec![vec![1.0, 2.0, 3.0]])],
        ),
        17.0,
    );
    let x = arr(vec![vec![2.0, 3.0]]);
    let y = arr(vec![vec![1.0, 2.0]]);
    exact(call("SUMX2MY2", vec![x.clone(), y.clone()]), 8.0);
    exact(call("SUMX2PY2", vec![x.clone(), y.clone()]), 18.0);
    exact(call("SUMXMY2", vec![x.clone(), y]), 2.0);
    error(call("SUMXMY2", vec![x, arr(vec![vec![1.0]])]), NA);
}

/// Touchstone Excel 16.0.20625 (dc-j9k.468): SERIESSUM stores each exponent after adding the step.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn seriessum_advances_the_stored_exponent() {
    let coefficients = [
        0xc08a_5314_daab_a989,
        0x4081_3cfc_7f8b_f780,
        0x407a_1365_7707_d9b8,
    ]
    .map(f64::from_bits);
    exact(
        call("SERIESSUM", vec![n(100_000.0), n(-30.0), n(0.005), col(&coefficients)]),
        f64::from_bits(0x2145_7c70_dd1c_9158),
    );

    let just_above_half_ulp = f64::from_bits(0x3ca0_0000_0000_0001);
    exact(
        call("SERIESSUM", vec![n(1e100), n(1.0), n(just_above_half_ulp), col(&[0.0, 1.0])]),
        1e100,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn minverse_accepts_tiny_nonzero_pivots() {
    let pivot = f64::from_bits(0x3d3c_25c2_6849_7680);
    let expected = f64::from_bits(0x42a2_309c_e540_0001);
    let diagonal = arr(vec![vec![pivot, 0.0], vec![0.0, 1.0]]);
    assert_eq!(
        array(call("MINVERSE", vec![diagonal])),
        (2, 2, vec![expected, 0.0, 0.0, 1.0]),
    );
    let swapped = arr(vec![vec![0.0, 1.0], vec![f64::MIN_POSITIVE, 0.0]]);
    assert_eq!(
        array(call("MINVERSE", vec![swapped])),
        (2, 2, vec![0.0, f64::from_bits(0x7fd0_0000_0000_0000), 1.0, 0.0]),
    );
    let near_dependent = arr(vec![vec![1.0, 1.0], vec![1.0, 1.0 + f64::EPSILON]]);
    let reciprocal = 4_503_599_627_370_496.0;
    assert_eq!(
        array(call("MINVERSE", vec![near_dependent])),
        (2, 2, vec![reciprocal + 1.0, -reciprocal, -reciprocal, reciprocal]),
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn minverse_pivot_must_remain_normal_after_elimination() {
    let smallest_normal = f64::MIN_POSITIVE;
    let twice_smallest_normal = 2.0 * smallest_normal;
    let matrix = |last| arr(vec![vec![1.0, 1.0], vec![smallest_normal, last]]);
    let normal_reciprocal = f64::from_bits(0x7fd0_0000_0000_0000);
    assert_eq!(
        array(call("MINVERSE", vec![matrix(twice_smallest_normal)])),
        (2, 2, vec![2.0, -normal_reciprocal, -1.0, normal_reciprocal]),
    );
    error(
        call("MINVERSE", vec![matrix(twice_smallest_normal.next_down())]),
        Num,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn matrix_keeps_elimination_difference_for_the_next_multiplier() {
    // Excel 16.0.20625.20206, dc-4k8rg. The first step leaves q/2 in column two.
    // After the row swap the multiplier is (q/2)/q, so the last solve divides -1/2 by q.
    let q = f64::MIN_POSITIVE;
    let input = arr(vec![
        vec![1.0, q, 0.0],
        vec![1.0, 1.5 * q, q],
        vec![0.0, q, 0.0],
    ]);
    let (rows, cols, cells) = array(call("MINVERSE", vec![input]));
    assert_eq!((rows, cols), (3, 3));
    assert_eq!(cells[8].to_bits(), (-0.5 / q).to_bits());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn matrix_keeps_the_sign_when_testing_entries_below_the_pivot() {
    // The first elimination leaves +2^-1074 and -2^-1074. Only the positive entry
    // has a zero high word. Dividing the negative one by q gives -2^-52.
    let q = f64::MIN_POSITIVE;
    let input = arr(vec![
        vec![1.0, q.next_up(), 0.0, 0.0],
        vec![1.0, q.next_up().next_up(), 1.0, 0.0],
        vec![1.0, q, 0.0, 1.0],
        vec![0.0, q, 0.0, 0.0],
    ]);
    let (rows, cols, cells) = array(call("MINVERSE", vec![input]));
    assert_eq!((rows, cols), (4, 4));
    assert_eq!(cells[11].to_bits(), 0);
    assert_eq!(cells[15].to_bits(), f64::EPSILON.to_bits());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn matrix_keeps_first_pivot_when_the_increase_has_a_zero_high_word() {
    // The second candidate q exceeds the first by just 2^-1074. Keeping the
    // subnormal pivot requires a division by it to eliminate the last row.
    let q = f64::MIN_POSITIVE;
    let input = arr(vec![
        vec![1.0, q, 0.0],
        vec![1.0, (2.0 * q).next_down(), 2.0],
        vec![0.0, q, 1.0],
    ]);
    error(call("MDETERM", vec![input]), Num);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn matrix_keeps_forward_substitution_difference() {
    // In the first column of the solve, -q + 1.5q survives until division by q.
    let q = f64::MIN_POSITIVE;
    let input = arr(vec![
        vec![1.0, 0.0, 0.0],
        vec![1.0, 1.0, 0.0],
        vec![q, 1.5 * q, q],
    ]);
    let (rows, cols, cells) = array(call("MINVERSE", vec![input]));
    assert_eq!((rows, cols), (3, 3));
    assert_eq!(cells[6].to_bits(), 0.5_f64.to_bits());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn matrix_keeps_back_substitution_difference() {
    // In the last column of the solve, (9q/8 - q)/q is 1/8.
    let q = f64::MIN_POSITIVE;
    let input = arr(vec![
        vec![q, 1.125 * q, q],
        vec![0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0],
    ]);
    let (rows, cols, cells) = array(call("MINVERSE", vec![input]));
    assert_eq!((rows, cols), (3, 3));
    assert_eq!(cells[2].to_bits(), 0.125_f64.to_bits());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn matrix_keeps_elimination_difference_in_pivot_product() {
    // The determinant multiplies the second pivot q/2 by the first pivot 2.
    let q = f64::MIN_POSITIVE;
    let input = arr(vec![vec![2.0, q], vec![2.0, 1.5 * q]]);
    exact(call("MDETERM", vec![input]), q);
}

/// MDETERM of one number past the double range, with the floating-point status clear, is that
/// number, given as a value or as a 1 by 1 array alike (Excel 16.0.20625, sweep280 stats r13 ov1,
/// A1 = ROUND(8E+307*2,-308): `=MDETERM(VSTACK(A1))`, `=MDETERM(VSTACK(+A1))` and `=MDETERM(B2)`
/// with B2 = =-A1 are 7ff1ccf385ebc8a0; r8 mem1: `=MDETERM(E1)` too). The #NUM! of
/// `=MDETERM(-E1)` and `=MDETERM(VSTACK(-A1))` is the status the negation raises.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mdeterm_of_one_number_past_the_double_range_is_that_number() {
    let past = || calc_func::value::CalcValue::excel_overflow_number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)).unwrap();
    for input in [past(), arr_values(vec![vec![past()]])] {
        let got = call("MDETERM", vec![input]).expect("a value");
        assert!(got.is_excel_overflow(), "{got:?}");
        assert_eq!(got.as_number().map(f64::to_bits), Some(0x7ff1_ccf3_85eb_c8a0));
    }
}

/// SERIESSUM reads x as a value, Excel's overflow number included, and stops at a running sum past
/// the double range (Excel 16.0.20625, cfr2 S11, B1 = ROUND(8E+307*2,-308), A5 = =NA():
/// `=SERIESSUM(B1,A5,1,1)` #N/A, `=SERIESSUM(B1,0,1,1)` 1, `=SERIESSUM(1,0,1,{9E+307,9E+307,"x"})`
/// #NUM!).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn seriessum_reads_the_overflow_number_and_stops_at_an_overflowed_sum() {
    let past = || calc_func::value::CalcValue::excel_overflow_number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)).unwrap();
    error(call("SERIESSUM", vec![past(), e(NA), n(1.0), n(1.0)]), NA);
    exact(call("SERIESSUM", vec![past(), n(0.0), n(1.0), n(1.0)]), 1.0);
    error(
        call("SERIESSUM", vec![n(1.0), n(0.0), n(1.0), arr_values(vec![vec![n(9e307), n(9e307), t("x")]])]),
        Num,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn matrix_functions() {
    for value in [1e-100, -1e-13, 0.0] {
        exact(call("MDETERM", vec![n(value)]), value);
    }
    exact(
        call(
            "MDETERM",
            vec![arr(vec![vec![1e-100, 0.0], vec![0.0, 2.0]])],
        ),
        2e-100,
    );

    close(
        call("MDETERM", vec![arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]])]),
        -2.0,
        1e-15,
    );
    let (rows, cols, cells) = array(call(
        "MINVERSE",
        vec![arr(vec![vec![4.0, 7.0], vec![2.0, 6.0]])],
    ));
    assert_eq!((rows, cols), (2, 2));
    for (got, want) in cells.iter().zip([0.6, -0.7, -0.2, 0.4]) {
        assert!((got - want).abs() < 1e-15, "{got} vs {want}");
    }
    error(
        call("MINVERSE", vec![arr(vec![vec![1.0, 2.0], vec![2.0, 4.0]])]),
        Num,
    );
    let (rows, cols, cells) = array(call(
        "MMULT",
        vec![
            arr(vec![vec![1.0, 2.0], vec![3.0, 4.0]]),
            arr(vec![vec![5.0], vec![6.0]]),
        ],
    ));
    assert_eq!((rows, cols, cells), (2, 1, vec![17.0, 39.0]));
    error(
        call(
            "MMULT",
            vec![arr(vec![vec![1.0, 2.0]]), arr(vec![vec![1.0, 2.0]])],
        ),
        Value,
    );
    let (rows, cols, cells) = array(call("MUNIT", vec![n(2.0)]));
    assert_eq!((rows, cols, cells), (2, 2, vec![1.0, 0.0, 0.0, 1.0]));
    error(call("MUNIT", vec![n(0.0)]), Value);
    // Excel 16.0.20625 (cfr2 S20): `=MUNIT(1-1E-10)` and `=MUNIT(-1)` #VALUE!, `=MUNIT(2-1E-10)` 1.
    error(call("MUNIT", vec![n(1.0 - 1e-10)]), Value);
    error(call("MUNIT", vec![n(-1.0)]), Value);
    let (rows, cols, cells) = array(call("MUNIT", vec![n(2.0 - 1e-10)]));
    assert_eq!((rows, cols, cells), (1, 1, vec![1.0]));
    // A size Excel cannot hold leaves its cell uncalculated (`=MUNIT(~1E+197)`, and
    // `=ROWS(MUNIT(VSTACK(E1,1)))` for a number past the double range): no value, so refused.
    refused(call("MUNIT", vec![n(1e300)]));
    let past = calc_func::value::CalcValue::excel_overflow_number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)).unwrap();
    refused(call("MUNIT", vec![past]));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn arguments_are_read_by_worksheet_coercion() {
    close(call("SIN", vec![t("1")]), 0.8414709848078965, 1e-15);
    exact(call("SQRT", vec![b(true)]), 1.0);
    error(call("SQRT", vec![t("abc")]), Value);
    error(call("LN", vec![e(Div0)]), Div0);
    // An array given to a function of single values lifts over it, which is not modelled.
    refused(call("SIN", vec![arr(vec![vec![1.0, 2.0]])]));
}

/// Excel 16.0.20527 fn1 ECMA.CEILING Value2 readings, including all sign/zero controls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fn1_ecma_ceiling_matches_the_recorded_controls() {
    for (value, significance, expected) in [
        (1.0, 1.0, 1.0),
        (-4.3, 2.0, -4.0),
        (-4.3, -2.0, -6.0),
        (4.3, 0.0, 0.0),
        (0.0, 2.0, 0.0),
    ] {
        exact(
            call("ECMA.CEILING", vec![n(value), n(significance)]),
            expected,
        );
    }
    error(call("ECMA.CEILING", vec![n(4.3), n(-2.0)]), Num);
}

/// Recorded Excel answers (build 20430, OxFunc-Evidence scalar bank) for the rounding family's
/// digit-count, fifteen-digit reading, ROUNDUP assembly and MROUND half rules. Each row is
/// `(function, number bits, digits bits, Excel's answer bits)`; `None` stands for #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rounding_family_matches_recorded_bank_rows() {
    #[rustfmt::skip]
    let rows: &[(&str, u64, u64, Option<u64>)] = &[
        // ROUND keeps digits + exponent + 1 significant digits in 32-bit arithmetic: a sum
        // that wraps below the 32-bit range keeps fifteen digits, one above it keeps none.
        ("ROUND", 0x9233_cf3f_bcba_bd40, 0xc1df_ffff_d60e_432a, Some(0x9233_cf3f_bcba_bd3c)),
        ("ROUND", 0xc2d9_945c_a262_0000, 0x41df_ffff_fcc0_0000, Some(0)),
        // A 16-digit tie read on the x87 unit at 64-bit precision: ROUND drops it.
        ("ROUND", 0xc316_a939_8069_56e4, 0x402c_0000_0000_0000, Some(0xc316_a939_8069_56d0)),
        // ROUNDDOWN keeps it.
        ("ROUNDDOWN", 0x42f0_168e_a699_71b8, 0, Some(0x42f0_168e_a699_71c0)),
        // The directed functions read num_digits as 16 bits of its magnitude below 2^32; a
        // magnitude with the 16-bit sign bit set, or 2^32 or more, counts as 100 places.
        ("ROUNDDOWN", 0x2b31_482f_e620_c5cf, 0x40e0_0000_0000_0000, Some(0x2b2b_ff2e_e48e_0530)),
        ("ROUNDDOWN", 0x2b9b_00ca_d793_3513, 0x40ef_ffe0_0000_0000, Some(0x2b9a_e737_0fa0_78fc)),
        ("ROUNDDOWN", 0xd4b2_d135_2447_6f3a, 0xc1df_ffff_c600_0000, Some(0xd4b2_49ad_2594_c37d)),
        // ROUNDUP adds no unit for such a positive count and has none to add for a negative one.
        ("ROUNDUP", 0x270b_bc24_37e4_5a41, 0x41df_ffff_afc0_0000, Some(0)),
        // -2147483748 is 100 below 2^31 in its low 16 bits: ROUNDUP to 1E+100.
        ("ROUNDUP", 0x166e_3d71_f622_be8f, 0xc1e0_0000_0c80_0000, Some(0x54b2_49ad_2594_c37d)),
        // ROUNDUP is the ROUNDDOWN result plus one unit, added in binary64.
        ("ROUNDUP", 0xbff2_0000_0000_0000, 0x4000_0000_0000_0000, Some(0xbff2_147a_e147_ae15)),
        ("ROUNDUP", 0x400c_47ae_147a_e148, 0x4000_0000_0000_0000, Some(0x400c_51eb_851e_b851)),
        // ROUNDUP: a positive reading under 2^-1026 above the truncation stays, a unit below the
        // normal range is not added, and otherwise the unit is added.
        ("ROUNDUP", 0x0031_fa98_2c40_c60e, 0x4073_3000_0000_0000, Some(0x0031_fa18_2c40_c60d)),
        ("ROUNDUP", 0x8035_fa18_2c40_c60e, 0x4073_4000_0000_0000, Some(0x8035_9283_684d_ba77)),
        ("ROUNDUP", 0x01a5_6e1f_c3c5_c026, 0x4073_3000_0000_0000, Some(0x01a5_6e1f_e6ed_23b2)),
        // MOD with a subnormal remainder of the other sign: added to the divisor below 2^-1026,
        // taken from it above, and #NUM! for a count of 2^26 or more or a divisor whose Veltkamp
        // low part is subnormal (the last row is Excel 16.0.20527).
        ("MOD", 0x0020_0000_0000_0001, 0x8020_0000_0000_0000, Some(0x8020_0000_0000_0001)),
        ("MOD", 0x0020_8000_0000_0000, 0x8020_0000_0000_0000, Some(0x801f_0000_0000_0000)),
        ("MOD", 0x01c0_0000_0000_0001, 0x8020_0000_0000_0000, None),
        ("MOD", 0x827a_28ed_c580_e50f, 0x027a_28ed_c580_e50e, Some(0x027a_28ed_c580_e50f)),
        // MROUND counts a quotient within 5E-15 below a half up.
        ("MROUND", 0x4037_7fff_ffff_ffff, 0x3ff0_0000_0000_0000, Some(0x4038_0000_0000_0000)),
        ("MROUND", 0xbfa9_9999_9999_9978, 0xbfb9_9999_9999_999a, Some(0xbfb9_9999_9999_999a)),
        ("MROUND", 0x2431_da05_80b5_7755, 0x20fc_dcb2_1a5b_96d6, Some(0x2431_da05_80b5_7756)),
    ];
    for &(function, number, digits, expected) in rows {
        let result = call(
            function,
            vec![n(f64::from_bits(number)), n(f64::from_bits(digits))],
        );
        match expected {
            Some(bits) => exact(result, f64::from_bits(bits)),
            None => error(result, Num),
        }
    }
    // MROUND(6.05,0.1) stays 6, the quotient 60.49999999999999 lying 7E-15 below the half.
    assert_excel_capture(
        call("MROUND", vec![n(6.05), n(0.1)]),
        include_bytes!("captures/catalogue/sections/dcj9k_math.capture.json"),
        "dcj9k_math",
        48,
        4,
    );
    assert_excel_capture(
        call("ROUND", vec![n(1.5), n(2_147_483_647.0)]),
        include_bytes!("captures/catalogue/sections/dch9u_functions.capture.json"),
        "dch9u_functions",
        79,
        4,
    );
    exact(call("ROUND", vec![n(1.5), n(2_147_483_646.0)]), 1.5);
    assert_excel_capture(
        call("TRUNC", vec![n(1.5), n(1e300)]),
        include_bytes!("captures/catalogue/sections/dch9u_functions.capture.json"),
        "dch9u_functions",
        82,
        4,
    );
    // Past DBL_MAX Excel keeps the significand and carries the exponent into the field's top
    // value: NaN bit patterns that the worksheet holds as numbers (Excel 16.0.20527, Value2).
    for (function, number, digits, bits) in [
        ("ROUND", f64::MAX, -308.0, 0x7ff1_ccf3_85eb_c8a0u64),
        ("ROUND", -f64::MAX, -308.0, 0xfff1_ccf3_85eb_c8a0),
        ("ROUND", f64::MAX, -307.0, 0x7ff0_0541_9221_015d),
        ("ROUND", f64::MAX, 0.0, 0x7ff0_0000_0000_000a),
        (
            "TRUNC",
            f64::from_bits(0x7fef_ffff_ffff_fffc),
            0.0,
            0x7ff0_0000_0000_000a,
        ),
    ] {
        exact(
            call(function, vec![n(number), n(digits)]),
            f64::from_bits(bits),
        );
    }
    error(call("ROUNDUP", vec![n(f64::MAX), n(-308.0)]), Num);
    assert_excel_capture(
        call("ROUNDUP", vec![n(1.5), n(1e300)]),
        include_bytes!("captures/catalogue/sections/dch9u_functions.capture.json"),
        "dch9u_functions",
        81,
        4,
    );
    error(call("ROUNDUP", vec![n(1.5), n(-1e300)]), Num);
}

/// dc-j9k.87 / dc-j9k.53 (Carbon cb16): unified 8087 FPTAN circular substrate for SIN and COS,
/// replaying Excel 16.0.20527.20196 rows captured on Windows x64, AMD Ryzen 7 4800H.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_87_cb16_unified_fptan_circular_substrate() {
    if !crate::x87_cpu::AMD_RYZEN_7_4800H.compares_on_active_backend() {
        return;
    }

    let unary_rows: &[(&str, u64, u64)] = &[
        // dc-j9k.53 five folded angles from ax1 run2-final-shared-leaf-backends.json
        // plus the two remaining full-bank SIN misses (ax1 + sx1).
        ("SIN", 0x3faa_14e4_96a7_f689, 0x3faa_1201_6ee0_4ef8),
        ("SIN", 0x3ff1_62fd_5784_1647, 0x3fec_5294_c765_1321),
        ("SIN", 0x3ff1_6ef7_e5a2_7363, 0x3fec_5db3_6ad4_dd88),
        ("SIN", 0x3ff3_92ac_71f2_c347, 0x3fee_1660_04fa_bb6e),
        ("SIN", 0x3ff6_b7c0_d24e_314c, 0x3fef_a2dd_682d_2345),
        ("SIN", 0x3fbd_41c1_3898_1b43, 0x3fbd_3176_2552_370a),
        ("SIN", 0x419a_77f4_5268_bd66, 0xbfc5_1722_5ca6_86a8),
        // Sole full-bank COS miss: COS(120031), q & 3 == 2.
        ("COS", 0x40fd_4df0_0000_0000, 0xbfef_8a9f_c355_34cd),
        // cb16 single-site discriminants (FPTAN vs FSIN/FCOS, sqrt-after-div, PC64 register chain).
        ("SIN", 0xbf71_deca_0271_8435, 0xbf71_dec6_4b4f_3b28),
        ("SIN", 0xc066_fed7_94bf_89cd, 0xbfef_7ab2_dddc_8361),
        ("SIN", 0xc015_9305_0458_72de, 0x3fe8_dbc4_9cd3_51fc),
        ("SIN", 0x3efe_9334_ba2e_6469, 0x3efe_9334_ba1b_c8a8),
        ("SIN", 0x3eb4_6fba_0f8f_af48, 0x3eb4_6fba_0f8f_a9b9),
        ("COS", 0xbfce_64ae_54ef_3c67, 0x3fef_1a25_2321_2fd2),
        ("COS", 0x40c2_8e38_77a2_bb0c, 0x3fee_e21c_0c58_f8b1),
        ("COS", 0x3ff2_9f9b_9d5a_9970, 0x3fd9_5324_a4d2_3916),
        // Seam and small-argument SIN controls.
        ("SIN", 0x3e5b_b67a_e858_4ca9, 0x3e5b_b67a_e858_4ca8),
        ("SIN", 0x3e5b_b67a_e858_4cab, 0x3e5b_b67a_e858_4caa),
        ("SIN", 0x3fe9_21fb_5444_2d15, 0x3fe6_a09e_667f_3bca),
        ("SIN", 0x3fe9_21fb_5444_2d1b, 0x3fe6_a09e_667f_3bce),
        ("SIN", 0x419f_ffff_fbff_fe00, 0xbfee_977a_a08c_ddea),
        // Holdout flips on SIN and COS.
        ("SIN", 0xc0dd_8b62_d67e_bcec, 0xbf7d_07e6_1c67_ad3b),
        ("COS", 0xc07b_a69f_2a7a_9549, 0xbfeb_44db_f5a9_d26f),
        // Downstream callers: CSC, SEC, reflected negative GAMMA (incl. 2-ULP jumps).
        ("CSC", 0xc0e6_d6be_5c18_51bd, 0xbff1_02d9_7e3f_a979),
        ("SEC", 0xbf0a_8428_7768_7595, 0x3ff0_0000_0057_e38f),
        ("GAMMA", 0xc033_9b9f_9ce3_3678, 0x3c54_8f99_9bf9_fcf8),
        ("GAMMA", 0xc048_2c64_db06_ec16, 0xb33e_85ee_67d6_9eb0),
        ("GAMMA", 0xc04e_b9d9_b1a5_ce6f, 0x2e7e_3191_a469_4d2c),
        ("GAMMA", 0xc058_4254_0408_002c, 0x20a9_6537_1264_8955),
        ("GAMMA", 0xc05b_2714_3653_5896, 0x9ba2_3aac_4d2a_cf55),
        ("GAMMA", 0xc05c_7ef6_55ba_2654, 0x199c_7e6e_784c_f8e6),
        ("GAMMA", 0xc03b_be4b_ff51_4192, 0x3a05_5ad6_6dcd_b279),
        ("GAMMA", 0xc05b_ee07_e248_f9fa, 0x1a54_9adb_119a_e212),
    ];
    for &(func, arg, expected) in unary_rows {
        let got = number(call(func, vec![n(f64::from_bits(arg))]));
        assert_eq!(
            got.to_bits(),
            expected,
            "{func}({arg:#018x}): got {:#018x}, expected {expected:#018x}",
            got.to_bits()
        );
    }

    // Downstream complex circular callers.
    #[rustfmt::skip]
    let complex_rows = [
        ("IMCOT", "120031-0.1i", "4.32013081085074+2.61581898713197i"),
        ("IMCOT", "17445.25-0.1i", "-1.36893603420608+9.84093514703274i"),
        ("IMSIN", "115110.25-0.1i", "0.75266066425061+0.0663773356796942i"),
        ("IMCOS", "37723.25-0.1i", "0.547578037830135-0.0839930800440596i"),
    ];
    for (func, arg, expected) in complex_rows {
        text(call(func, vec![t(arg)]), expected);
    }

    // Downstream BESSELJ / BESSELY pure trig-substrate flips.
    #[rustfmt::skip]
    let bessel_rows = [
        ("BESSELJ", 0x40a6_b6c5_914b_2a58u64, 0.0, 0xbf88_8973_07bb_fbc4u64),
        ("BESSELY", 0x40f4_e59f_3784_cab8u64, 0.0, 0xbf54_633f_05f3_7d2bu64),
    ];
    for (func, x_bits, order, expected) in bessel_rows {
        let got = number(call(func, vec![n(f64::from_bits(x_bits)), n(order)]));
        assert_eq!(
            got.to_bits(),
            expected,
            "{func}({x_bits:#018x}, {order}): got {:#018x}, expected {expected:#018x}",
            got.to_bits()
        );
    }
    println!(
        "Matched {} cb16 Excel rows",
        unary_rows.len() + complex_rows.len() + bessel_rows.len()
    );
}

/// dc-j9k.88 (Carbon cb17): ROUND shares Excel's Q0.64 two-branch 15-digit reader
/// (`number_text::decimal`) with post-carry `reading.magnitude()` wraparound, and
/// COMPLEX/IM* share `directed_fifteen_x87` (`Excel 16.0.20527.20196`, portable integer arithmetic).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_88_cb17_round_q64_and_complex_text() {
    #[rustfmt::skip]
    let round_rows: &[(u64, u64, u64)] = &[
        // P1: Branch 1 (1 <= |x| < 2^16) exact dyadic ties round down.
        (0x3ff4_47a0_0000_0000, 0x402c_0000_0000_0000, 0x3ff4_479f_ffff_ffe9),
        (0xc030_ed24_0000_0000, 0x402a_0000_0000_0000, 0xc030_ed23_ffff_fff2),
        // P1 / H1: Branch 1 Q16.64 pre-addition flips above exact midpoints.
        (0x3ffc_33d8_5249_3ddf, 0x402c_0000_0000_0000, 0x3ffc_33d8_5249_3df6),
        (0x3ff9_be20_2d72_9743, 0x402c_0000_0000_0000, 0x3ff9_be20_2d72_975a),
        (0xbffc_85c3_4a96_bf57, 0x402c_0000_0000_0000, 0xbffc_85c3_4a96_bf6e),
        // P2 / H2 / full-bank ROUND.tsv: Branch 2 sawtooth & low-nibble PC64 scale.
        (0x40f4_c22b_c1ba_cb95, 0x4024_0000_0000_0000, 0x40f4_c22b_c1ba_cb92),
        (0x0491_263c_6b33_45a8, 0x4072_c000_0000_0000, 0x0491_263c_6b33_4593),
        (0x083b_a339_4b26_4876, 0x4071_b000_0000_0000, 0x083b_a339_4b26_487d),
        (0x201d_d231_4018_4ffa, 0x4065_0000_0000_0000, 0x201d_d231_4018_4ff2),
        // P3: Branch 2 Farey ceil(frexp_k / 3.3219) discriminators.
        (0x0345_33c7_8670_3714, 0x4073_3000_0000_0000, 0x0345_33c7_8670_3718),
        (0x834c_f61d_efd9_43ed, 0x4073_3000_0000_0000, 0x834c_f61d_efd9_43f1),
        // P3: Branch 2 ev >= 0 sliver (10^-1 correction before truncating shift).
        (0x219f_fb9c_4acf_e7ee, 0x4064_0000_0000_0000, 0x219f_fb9c_4acf_e7c1),
        (0xa19f_fa8f_8f4f_0396, 0x4064_0000_0000_0000, 0xa19f_fa8f_8f4f_0369),
        // P4A / P4B: Post-carry reading.magnitude() 32-bit wraparound vs pre-carry.
        (0x40c3_87ff_ffff_ffff, 0x41df_ffff_fec0_0000, 0x0000_0000_0000_0000),
        (0xc12e_847f_ffff_fffe, 0x41df_ffff_fe40_0000, 0x0000_0000_0000_0000),
        (0x40f0_0000_0000_0671, 0x41df_ffff_fe80_0000, 0x40f0_0000_0000_0671),
        // Pinned ROUND-00970 preserved (truncating shift into Q0.64).
        (0x02d6_c926_0001_5d5b, 0x4073_5000_0000_0000, 0x02d6_c926_0001_5d55),
        // A computed least subnormal is kept at any num_digits (Excel 16.0.20625.20142, na5
        // rounding1: ROUND(x,0), (x,2), (x,-1), (x,310) and (x,-308)); the cb17 reading of 0 wrote
        // the subnormal to a cell, which holds +0.
        (0x0000_0000_0000_0001, 0x4074_4000_0000_0000, 0x0000_0000_0000_0001),
    ];
    for &(x_bits, digits_bits, expected) in round_rows {
        let got = number(call(
            "ROUND",
            vec![n(f64::from_bits(x_bits)), n(f64::from_bits(digits_bits))],
        ));
        assert_eq!(
            got.to_bits(),
            expected,
            "ROUND({x_bits:#018x}, {digits_bits:#018x}): got {:#018x}, expected {expected:#018x}",
            got.to_bits()
        );
    }

    // Holdout controls confirming COMPLEX and IM* retain directed_fifteen_x87 formatting.
    for &(re_bits, im_bits, expected) in &[
        (0x02b0_4039_5ff7_2d65u64, 0x0000_0000_0000_0000u64, "9.9394196903566E-296"),
        (0x5e32_1958_0b96_1a1b, 0x0000_0000_0000_0000, "5.65005261194644E+145"),
        (0x0000_0000_0000_0000, 0xa19f_ffdd_9f1d_a8e7, "-1.00102513759339E-146i"),
    ] {
        text(
            call("COMPLEX", vec![n(f64::from_bits(re_bits)), n(f64::from_bits(im_bits))]),
            expected,
        );
    }
    for &(func, a, b, expected) in &[
        ("IMDIV", "779496170723E-200+0i", "8381401", "9.3003087517588E-196"),
        ("IMPRODUCT", "217839000024E-212", "270856680823E-1", "5.90031485003021E-191"),
        ("IMSUM", "842235242468E-152", "519992646571E-160", "8.42235247667926E-141"),
        ("IMSUB", "939668388801E-182", "298196148651E-190", "9.39668385819039E-171"),
    ] {
        text(call(func, vec![t(a), t(b)]), expected);
    }
}

/// dc-ztvv.26.63 (cb28 S1e/S3b): ROUND's num_digits uses symmetric `date_integer_floor`
/// (`T22 = 2^-22 + 2^-33` on `|places|`, keeping sign), while ROUNDUP/ROUNDDOWN/TRUNC
/// keep plain truncation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_ztvv_26_63_round_places_uses_symmetric_date_integer_floor() {
    #[rustfmt::skip]
    let rows: &[(u64, u64, u64)] = &[
        // fuzz-ROUND-r01-000136: ROUND(283, -1 + 2^-52) -> 280
        (0x4071_b000_0000_0000, 0xbfefffff_fffffffe, 0x4071_8000_0000_0000),
        // 1-ULP lock at +(1 - T22) in vs out:
        (0x4071_b70a_3d70_a3d7, 0x3fefffff_7ff00000, 0x4071_b666_6666_6666),
        (0x4071_b70a_3d70_a3d7, 0x3fefffff_7fefffff, 0x4071_b000_0000_0000),
        // 1-ULP lock at -(1 - T22) in vs out:
        (0x4071_b000_0000_0000, 0xbfefffff_7ff00000, 0x4071_8000_0000_0000),
        (0x4071_b000_0000_0000, 0xbfefffff_7fefffff, 0x4071_b000_0000_0000),
        // -100 + T22 and i32::MAX - T22:
        (0x5500_2c5b_86d5_f67c, 0xc058_ffff_ff80_0000, 0x5500_0077_80e2_2b0d),
        (0x3ff2_0000_0000_0000, 0x41df_ffff_ffbf_ffff, 0x0000_0000_0000_0000),
        // -T23 snaps toward 0, not -1:
        (0x4071_b000_0000_0000, 0xbe80_0200_0000_0000, 0x4071_b000_0000_0000),
    ];
    for &(x_bits, places_bits, expected) in rows {
        let got = number(call(
            "ROUND",
            vec![n(f64::from_bits(x_bits)), n(f64::from_bits(places_bits))],
        ));
        assert_eq!(
            got.to_bits(),
            expected,
            "ROUND({x_bits:#018x}, {places_bits:#018x}): got {:#018x}, expected {expected:#018x}",
            got.to_bits()
        );
    }
    // Sibling controls: ROUNDUP, ROUNDDOWN, TRUNC do not snap num_digits by T22.
    let near_neg_one = f64::from_bits(0xbfefffff_fffffffe);
    for func in ["ROUNDUP", "ROUNDDOWN", "TRUNC"] {
        exact(call(func, vec![n(283.0), n(near_neg_one)]), 283.0);
    }
}

/// Excel 16.0 build 20625 (Touchstone, dc-j9k.360; the whole grid 1-3999 x forms 0-4 was asked): forms 2-4 write
/// 450-489 and 950-989 with L.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn roman_forms_2_to_4_use_l_for_450_and_950_bands() {
    for form in [2.0, 3.0, 4.0] {
        text(call("ROMAN", vec![n(3981.0), n(form)]), "MMMLMXXXI");
        text(call("ROMAN", vec![n(450.0), n(form)]), "LD");
        text(call("ROMAN", vec![n(488.0), n(form)]), "LDXXXVIII");
        text(call("ROMAN", vec![n(1489.0), n(form)]), "MLDXXXIX");
        text(call("ROMAN", vec![n(449.0), n(form)]), "CDIL");
        text(call("ROMAN", vec![n(949.0), n(form)]), "CMIL");
    }
    text(call("ROMAN", vec![n(3981.0), n(1.0)]), "MMMLMXXXI");
}

/// dc-4oy5: a sheet with the Lotus evaluation option (`sheetPr transitionEvaluation="1"`) reads
/// a text operand of infix `+` as 0, where the default mode gives #VALUE!. Excel 16.0.20527.20150
/// stored 5174218 for such a sum in the archived Dec Calcs workbook; default-mode Excel
/// 16.0.20625.20108 gives #VALUE! for the same formulas. Only `+` is modelled; the other
/// operators wait on the flag-on/off matrix (RUN-ON-WINDOWS).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lotus_evaluation_reads_text_as_zero_in_infix_plus() {
    use calc_func::value::CalcValue;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    let target = catalogue().resolve_surface(Notation::Infix, "+").unwrap();
    let mode = calc_func::value::NumericMode::Fast;
    let run = |lotus: bool, left: CalcValue, right: CalcValue| {
        let services = EvalServices::new(&mode);
        let mut services = if lotus { services.with_lotus_evaluation() } else { services };
        invoke(target, &mut Given(vec![left, right]), &mut services, &mut FunctionCallScratch::new())
    };
    exact(run(true, t("abc"), n(5.0)), 5.0);
    exact(run(true, n(5.0), t("abc")), 5.0);
    exact(run(true, t("abc"), t("")), 0.0);
    exact(run(true, n(2.0), n(3.0)), 5.0);
    assert_eq!(run(false, t("abc"), n(5.0)).unwrap(), CalcValue::error(Value));
    // An error operand is still an error.
    assert_eq!(run(true, CalcValue::error(Div0), n(5.0)).unwrap(), CalcValue::error(Div0));
}

/// dc-4oy5, ww35 (Excel 16.0.20625 en-ZA, `tev1-matrix-live.tsv`, `tev1b-matrix-live.tsv`, a sheet with
/// `TransitionExpEval`): a text operand of every arithmetic operator reads as 0, numeric text
/// included; a comparison of a number with text or a logical reads the text as 0 and the logical as
/// 1 or 0; `&` gives #VALUE! for an operand that is not text.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lotus_evaluation_reads_text_as_zero_in_every_operator() {
    use calc_func::value::CalcValue;
    use calc_func::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    let mode = calc_func::value::NumericMode::Fast;
    let run = |notation: Notation, name: &str, lotus: bool, args: Vec<CalcValue>| {
        let target = catalogue().resolve_surface(notation, name).unwrap();
        let services = EvalServices::new(&mode);
        let mut services = if lotus { services.with_lotus_evaluation() } else { services };
        invoke(target, &mut Given(args), &mut services, &mut FunctionCallScratch::new())
    };
    let infix = |name: &str, lotus: bool, a: CalcValue, b: CalcValue| run(Notation::Infix, name, lotus, vec![a, b]);
    let b = CalcValue::logical;
    // Arithmetic: `A1+5` 5, `A1-1` -1, `A1*2` 0, `A1/2` 0, `A1^2` 0, numeric text "5": `A2*2` 0, `A2-1` -1.
    for text in ["abc", "5", " 5 ", "1e2", "2020-01-01", ""] {
        exact(infix("-", true, t(text), n(1.0)), -1.0);
        exact(infix("*", true, t(text), n(2.0)), 0.0);
        exact(infix("/", true, t(text), n(2.0)), 0.0);
        exact(infix("^", true, t(text), n(2.0)), 0.0);
        exact(infix("*", true, n(2.0), t(text)), 0.0);
        exact(infix("-", true, n(1.0), t(text)), 1.0);
        exact(infix("+", true, t(text), t(text)), 0.0);
    }
    // Default mode is unchanged: numeric text is its number, other text is #VALUE!.
    exact(infix("*", false, t("5"), n(2.0)), 10.0);
    assert_eq!(infix("*", false, t("abc"), n(2.0)).unwrap(), CalcValue::error(Value));
    // `1/A1` #DIV/0!, `A1^0` #NUM! (0^0), `0/A1` #DIV/0!, an error operand on the right wins over text on the left.
    assert_eq!(infix("/", true, n(1.0), t("abc")).unwrap(), CalcValue::error(Div0));
    assert_eq!(infix("^", true, t("abc"), n(0.0)).unwrap(), CalcValue::error(Num));
    assert_eq!(infix("+", true, t("abc"), CalcValue::error(NA)).unwrap(), CalcValue::error(NA));
    // Unary minus and percent: `-A1` 0, `A1%` 0.
    let unary = |name: &str, lotus: bool, a: CalcValue| run(Notation::Prefix, name, lotus, vec![a]);
    let postfix = |lotus: bool, a: CalcValue| run(Notation::Postfix, "%", lotus, vec![a]);
    exact(unary("-", true, t("abc")), 0.0);
    exact(unary("-", true, t("5")), 0.0);
    exact(postfix(true, t("5")), 0.0);
    exact(postfix(false, t("5")), 0.05);
    // Comparisons.
    for text in ["abc", "5", "", " 5 ", "2020-01-01"] {
        assert_eq!(infix("=", true, t(text), n(0.0)).unwrap(), b(true), "{text}");
        assert_eq!(infix("<>", true, t(text), n(0.0)).unwrap(), b(false), "{text}");
        assert_eq!(infix(">", true, t(text), n(1.0)).unwrap(), b(false), "{text}");
        assert_eq!(infix("<=", true, t(text), n(0.0)).unwrap(), b(true), "{text}");
    }
    assert_eq!(infix("<", true, t("a"), n(5.0)).unwrap(), b(true));
    assert_eq!(infix("<", true, n(5.0), t("a")).unwrap(), b(false));
    assert_eq!(infix("=", true, b(true), n(1.0)).unwrap(), b(true));
    assert_eq!(infix("=", false, b(true), n(1.0)).unwrap(), b(false));
    assert_eq!(infix("<", true, t("abc"), t("abd")).unwrap(), b(true));
    assert_eq!(infix("=", true, t("abc"), t("ABC")).unwrap(), b(true));
    assert_eq!(infix("=", true, t("abc"), t("")).unwrap(), b(false));
    // Concatenation.
    let join = |lotus: bool, a: CalcValue, c: CalcValue| infix("&", lotus, a, c);
    assert_eq!(join(true, t("abc"), t("x")).unwrap(), t("abcx"));
    assert_eq!(join(true, t("abc"), t("")).unwrap(), t("abc"));
    for other in [n(7.0), b(true), CalcValue::empty()] {
        assert_eq!(join(true, other.clone(), t("x")).unwrap(), CalcValue::error(Value));
        assert_eq!(join(true, t("x"), other.clone()).unwrap(), CalcValue::error(Value));
    }
    assert_eq!(join(true, n(7.0), n(7.0)).unwrap(), CalcValue::error(Value));
    assert_eq!(join(true, CalcValue::error(NA), n(7.0)).unwrap(), CalcValue::error(NA));
    assert_eq!(join(false, n(7.0), t("x")).unwrap(), t("7x"));
}

/// dc-mci5i (ww35, Excel 16.0.20625 en-ZA, `cs1-imreal.tsv`): the extreme exponents of a complex
/// text. IMREAL, IMAGINARY and IMABS gave the same answer on every text probed: a mantissa of 0 with
/// the exponent 308 is 0, with 309 or 999 #NUM!, with -999 #NUM!; 1e308 and 1e309 are #NUM! (a text
/// that overflows or is subnormal-small is refused), 1e-309, -0e308 and 2.2250738585072014e-308 read as 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn imreal_family_extreme_exponent_texts_match_excel() {
    use calc_func::value::CalcValue;
    let zero = ["0e308+0i", "1e-309+0i", "-0e308+0i", "2.2250738585072014e-308+0i"];
    let num = [
        "0e309+0i", "1e999+0i", "0e-999+0i", "1e308+0i", "1e309+0i", "0e-310+0i", "1e-400+0i",
        "5e-324+0i", "0e999+1i", "0+0e309i", "1e308", "1e309", "1e-999",
    ];
    for function in ["IMREAL", "IMAGINARY", "IMABS"] {
        for text in zero {
            exact(call(function, vec![t(text)]), 0.0);
        }
        for text in num {
            assert_eq!(call(function, vec![t(text)]).unwrap(), CalcValue::error(Num), "{function}({text})");
        }
    }
}

/// Excel 16.0.20625 (Touchstone, fuzz dc-j9k.805): SUMXMY2 stores the difference, the square and the running sum
/// through the x87 double rounding. The first row is the sweep representative; the others are the 4 of 12,000
/// random rows that the plain binary64 form missed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sumxmy2_stores_each_step_dc_j9k_805() {
    let rows: Vec<(Vec<f64>, Vec<f64>, u64)> = vec![
        (
            vec![f64::from_bits(0xc052_a4cd_0182_1218), f64::from_bits(0xc07d_f3e5_91bf_6319), f64::from_bits(0x406f_9cb9_7c15_76e0)],
            vec![f64::from_bits(0xc031_265b_24d9_42c0), f64::from_bits(0xc057_fb19_2a0c_78e8), f64::from_bits(0xc07e_99d8_8e7c_8b70)],
            0x4125_68eb_1ac9_c1cc,
        ),
        (vec![f64::from_bits(0x3ff0698d4c19c687), f64::from_bits(0xbfcc5dbafd697f84), f64::from_bits(0x3ff45a78df1de7a5)], vec![f64::from_bits(0xbfc38264df1bb88b), f64::from_bits(0x3fc1c73fe2e222e8), f64::from_bits(0x4067471f77a0def8)], 0x40e0b4069dbc2546),
        (vec![f64::from_bits(0x3fc3ef9065caa8a4), f64::from_bits(0x40085981a2d4aec5), f64::from_bits(0xc08546de66febd9f)], vec![f64::from_bits(0x401230a7563ed07d), f64::from_bits(0xbfb8a9ae0c0b3175), f64::from_bits(0xc0036429d7112f15)], 0x411c183b1676baba),
        (vec![f64::from_bits(0xc0215359a30e4744), f64::from_bits(0xc06b7d28605be2b9), f64::from_bits(0xc081a03b0a47ad48), f64::from_bits(0xbf91430131b0c835), f64::from_bits(0x3fd48b69adb66ef4), f64::from_bits(0x401658ae487a3b52)], vec![f64::from_bits(0xbffc0dcd4ba97710), f64::from_bits(0xc06b2f8889b2e5d1), f64::from_bits(0xc02e5f391bd61298), f64::from_bits(0xc084974c35a4f565), f64::from_bits(0xc047eac2dad47538), f64::from_bits(0xbfdd2397b6828674)], 0x412683e932476356),
        (vec![f64::from_bits(0x4032a02a301a04d5), f64::from_bits(0x4040bd693356e253), f64::from_bits(0x4045452a5c5e2668), f64::from_bits(0x4000ee0bccaed34c), f64::from_bits(0xc0273279ca3d4bc5), f64::from_bits(0x4042e2ef6831b4dd)], vec![f64::from_bits(0x4013d3a98771049a), f64::from_bits(0x3fb45756de6c98f6), f64::from_bits(0xbff6b16ea3d55f04), f64::from_bits(0xbfd441a5c9a906ae), f64::from_bits(0xc0719b580c1c257d), f64::from_bits(0xc08c1b0683795a43)], 0x412d20a9168ce93d),
    ];
    for (x, y, excel) in rows {
        exact(call("SUMXMY2", vec![col(&x), col(&y)]), f64::from_bits(excel));
    }
}

/// Excel 16.0.20625 (Touchstone, fz9): SUMX2MY2 and SUMX2PY2 store each square, the sum or difference and the running
/// sum through the x87 double rounding; rows the plain binary64 form missed (7 of 6,000 and 3 of 6,000 random rows).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sumx2my2_and_sumx2py2_store_each_step_fz9() {
    let rows: Vec<(&str, Vec<f64>, Vec<f64>, u64)> = vec![
        ("SUMX2MY2", vec![f64::from_bits(0x3f8864cd8091cc19), f64::from_bits(0xbf938e27dea472dd), f64::from_bits(0x3fb86c336b8b10c4)], vec![f64::from_bits(0x40587ceea1cf3470), f64::from_bits(0xbfb148ea1f3d7a0d), f64::from_bits(0xbfec19f19cc340e2)], 0xc0c2bdafc38ca5c4),
        ("SUMX2MY2", vec![f64::from_bits(0x40547e76262db7c0), f64::from_bits(0xbfd8fc85f9bcdfd7), f64::from_bits(0x3fd2454d82b8e9ef)], vec![f64::from_bits(0xc00c2265053c7e49), f64::from_bits(0x3fcee1c71dac6003), f64::from_bits(0xbfa4f834f5f3e704)], 0x40ba33dd4a5c2160),
        ("SUMX2MY2", vec![f64::from_bits(0xc04b575d62890b01), f64::from_bits(0x3f9d9b65943eb085), f64::from_bits(0x406cd3b3cb380ed7)], vec![f64::from_bits(0xbfe01f653e5105d1), f64::from_bits(0xc06c6c117e4c3c3b), f64::from_bits(0xbf8b394e73d6e714)], 0x40b1792a386a1040),
        ("SUMX2MY2", vec![f64::from_bits(0x3fdca4cbadf7b9dd), f64::from_bits(0x3fea25af34777601), f64::from_bits(0x3fe8bd7bfcbc69f1)], vec![f64::from_bits(0xbfa13ec09d2b8388), f64::from_bits(0xc07c25a1cf4183d2), f64::from_bits(0x4002a0f90057484b)], 0xc108c22715b1dbf8),
        ("SUMX2PY2", vec![f64::from_bits(0x3ff430fdfd88120c), f64::from_bits(0xc037331e22208618), f64::from_bits(0x3f987c067c82a9d7)], vec![f64::from_bits(0x40375484a4f89ca7), f64::from_bits(0xc07b881eee8b765c), f64::from_bits(0xbf92ad1d5a34e5dc)], 0x4107d1d823d8689a),
        ("SUMX2PY2", vec![f64::from_bits(0xbfde600632b32951), f64::from_bits(0xc05b37eb3099ddd1), f64::from_bits(0xbfc75ce820143560)], vec![f64::from_bits(0x3f971b5db445b04e), f64::from_bits(0x40681080e040f640), f64::from_bits(0xbfbd8945930ecbea)], 0x40e7e28231047c01),
        ("SUMX2PY2", vec![f64::from_bits(0x3fa4b5e63f4e0cfe), f64::from_bits(0xbfeea5351ef8f25f), f64::from_bits(0x3fe5fe61b228b614)], vec![f64::from_bits(0x4044f0a2f07169bc), f64::from_bits(0xbf9e618f2075c69e), f64::from_bits(0xc072e4639d4fc3af)], 0x40f6bc516b004aa1),
    ];
    for (name, x, y, excel) in rows {
        exact(call(name, vec![col(&x), col(&y)]), f64::from_bits(excel));
    }
}
