#![allow(clippy::excessive_precision)]

//! F3 (dc-728): the financial functions ported from OxFunc, called through `calc_func::invoke`
//! as the formula evaluator calls them. Expected values are Microsoft's documented examples
//! (rounded as the documentation shows them, so compared within that rounding) or OxFunc's tests
//! (OxFunc 6fca3518, functions/).

mod f1_support;

use calc_func::locale::CalcEnvironment;
use calc_func::locale::DateSystem::{System1900, System1904};
use calc_func::value::WorksheetErrorCode::{Div0, NA, Num, Value};
use f1_support::*;

/// Excel 16.0.20625.20108 stores the half power from x87 precision before the reciprocal.
/// Live Excel (dc-j9k.270): EFFECT and NOMINAL reject a direct logical in either argument.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn effect_and_nominal_reject_direct_logicals() {
    for name in ["EFFECT", "NOMINAL"] {
        error(call(name, vec![n(0.1), b(true)]), Value);
        error(call(name, vec![n(0.1), b(false)]), Value);
        error(call(name, vec![b(true), n(4.0)]), Value);
        error(call(name, vec![n(0.1), t("")]), Value);
        assert!(call(name, vec![n(0.1), t("4")]).is_ok());
    }
    exact(call("EFFECT", vec![n(0.1), t("4")]), f64::from_bits(0x3fba937b4a2339b0));
    // The same probe batch: DOLLARDE and DOLLARFR reject the logical too; PMT, FV, PV, NPER take it as 1.
    error(call("DOLLARDE", vec![n(1.02), b(true)]), Value);
    error(call("DOLLARFR", vec![n(1.02), b(true)]), Value);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn half_powers_store_the_square_root_from_x87_precision() {
    let rows: &[(&str, &[u64], u64)] = &[
        (
            "POWER",
            &[
                0x3ff0_0000_0028_3c23,
                0x3fe0_0000_0000_0000,
            ],
            0x3ff0_0000_0014_1e12,
        ),
        (
            "POWER",
            &[
                0x3ff0_0000_0028_3c23,
                0xbfe0_0000_0000_0000,
            ],
            0x3fef_ffff_ffd7_c3dc,
        ),
        (
            "SQRT",
            &[
                0x3ff0_0000_0028_3c23,
            ],
            0x3ff0_0000_0014_1e12,
        ),
        (
            "SERIESSUM",
            &[0x3ff0_0000_0028_3c23, 0x3fe0_0000_0000_0000, 1.0f64.to_bits(), 1.0f64.to_bits()],
            0x3ff0_0000_0014_1e12,
        ),
        (
            "FV",
            &[
                0x3e04_1e11_8000_0000,
                0xbfe0_0000_0000_0000,
                0x3ff0_0000_0000_0000,
                0x0000_0000_0000_0000,
                0x3ff0_0000_0000_0000,
            ],
            0x3fe0_0000_65f5_9571,
        ),
        (
            "FV",
            &[
                0x3e04_1e11_8000_0000,
                0x3fe0_0000_0000_0000,
                0x3ff0_0000_0000_0000,
                0x0000_0000_0000_0000,
                0x0000_0000_0000_0000,
            ],
            0xbfe0_0000_65cd_594d,
        ),
        (
            "PV",
            &[
                0x3e04_1e11_8000_0000,
                0xbfe0_0000_0000_0000,
                0x0000_0000_0000_0000,
                0x3ff0_0000_0000_0000,
                0x0000_0000_0000_0000,
            ],
            0xbff0_0000_0014_1e12,
        ),
        (
            "DDB",
            &[
                0x3ff0_0000_0000_0000,
                0x0000_0000_0000_0000,
                0x4000_0000_0000_0000,
                0x3ff8_0000_0000_0000,
                0x3ce2_0000_0000_0000,
            ],
            0x3cd1_ffff_ffff_fffe,
        ),
        (
            "RATE",
            &[
                0xbfe0_0000_0000_0000,
                0xc001_2a4b_d446_d9c6,
                0xbfba_436d_5d1a_78f3,
                0xbfef_0c29_fcea_645e,
                0x0000_0000_0000_0000,
                0x0000_0000_0000_0000,
            ],
            0xbe70_bc3b_81fd_ca90,
        ),
        (
            "RATE",
            &[
                0xbfe0_0000_0000_0000,
                0xc001_2a4b_d446_d9c6,
                0xbfba_436d_5d1a_78f3,
                0xbfef_0c29_fcea_645e,
                0x3ff0_0000_0000_0000,
                0x0000_0000_0000_0000,
            ],
            0xbe93_bd46_70d4_19ba,
        ),
    ];
    for &(name, args, expected) in rows {
        let args = args.iter().map(|&bits| n(f64::from_bits(bits))).collect();
        exact(call(name, args), f64::from_bits(expected));
    }
    text(
        call(
            "IMPOWER",
            vec![n(f64::from_bits(0x3e5d_c950_36c2_8ad6)), n(-0.5)],
        ),
        "6004.00534941738",
    );
}

/// Independent Excel 20527 controls and a nearby excluded rounding case.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn first_adjacent_period_uses_measured_remaining_period_order() {
    let period = 1.0 + f64::EPSILON;
    for (name, rate, periods, present, future, expected) in [
        ("IPMT", 0.07349188203734602, 0.42078076213176907, -267.07394428462635,
         -613283.3677045319, 0x4033_a0b5_5358_5a23),
        ("PPMT", 0.2834171622235253, 0.42823331439155654, 72.7772428621929,
         804188.6824558727, 0xc13e_d773_52cd_4bca),
    ] {
        exact(
            call(name, vec![n(rate), n(period), n(periods), n(present), n(future)]),
            f64::from_bits(expected),
        );
    }
}

/// Resolved (dc-j9k.90 / cb19): switching alnrel to the shared x87 `excel_log1p_times(1.0, rate)`
/// clears this Excel 20527 control at 0 ULP under the standard `(nper + 1) - per` order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn first_adjacent_period_open_exception() {
    let period = 1.0 + f64::EPSILON;
    exact(
        call("IPMT", vec![n(0.24042490731562907), n(period), n(f64::from_bits(0x3fef_ffff_ffff_ffff)),
            n(-486.83764968944774), n(111969.28369137854)]),
        f64::from_bits(0x405d_4310_bdc2_1078),
    );
}

/// Excel 16.0.20625.20108 rejects subnormal annuity denominators (dc-j9k.129).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn payment_denominator_requires_normal_binary64() {
    let periods = f64::from_bits(0x8010_0000_0000_0003);
    error(call("PMT", vec![n(1.0), n(periods), n(2.0), n(-1.0), n(1.0)]), Num);
    let normal = f64::from_bits(0x0017_1547_652b_82fe);
    for (periods, expected) in [(normal.next_down(), None), (normal, Some(0xffc0_0000_0000_0000))] {
        let payment = call("PMT", vec![n(1.0), n(periods), n(2.0), n(-1.0), n(1.0)]);
        let principal = call("PPMT", vec![n(1.0), n(1.0), n(periods), n(2.0), n(-1.0), n(1.0)]);
        for result in [payment, principal] {
            match expected {
                Some(bits) => exact(result, f64::from_bits(bits)),
                None => error(result, Num),
            }
        }
    }
    exact(
        call("IPMT", vec![n(1.0), n(1.0), n(normal.next_down()), n(2.0), n(-1.0), n(1.0)]),
        0.0,
    );
}

/// Excel 16.0.20625.20108 keeps the rate's low bit through the annuity logarithm.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn payment_kernels_keep_the_low_bit_of_the_smallest_normal_rates() {
    let f = f64::from_bits;
    for (args, bits) in [
        (
            vec![f(0x8010_0000_0000_0001), 1.0, 11.25, 10.0, 10.0, -1.0],
            0xbffc_71c7_1c71_c71d,
        ),
        (
            vec![f(0x8010_0000_0000_0009), 1.0, 360.0, 10.0, 10.0, -1.0],
            0xbfac_71c7_1c71_c71c,
        ),
        (
            vec![f(0x0010_0000_0000_0003), f(0x3ff0_0000_0000_0004), 360.0, 1e-7],
            0xbdf3_16b7_e580_7ca6,
        ),
        (
            vec![f(0x0010_0000_0000_0001), 360.0, 375.0, 100.0],
            0xbfd1_1111_1111_1111,
        ),
    ] {
        let principal = args.iter().copied().map(n).collect();
        exact(call("PPMT", principal), f(bits));
        let payment = std::iter::once(args[0]).chain(args[2..].iter().copied()).map(n).collect();
        exact(call("PMT", payment), f(bits));
    }
}

/// Excel 16.0.20625, dc-j9k.222 and dc-e702z. The stored factor
/// 1 - rate/2 in the logarithm has different spacing on either side
/// of one. A period of 1/16 keeps the exponential correction linear.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn annuity_logarithm_at_the_two_to_minus_52_tie_matches_excel() {
    for (rate, expected) in [
        (0xbcaf_ffff_ffff_fffe, 0xc030_0000_0000_0000),
        (0x3cb7_ff00_0000_0000, 0xc030_0000_0000_0001),
        (0x3cb8_0100_0000_0001, 0xc030_0000_0000_0001),
    ] {
        let args = vec![n(f64::from_bits(rate)), n(0.0625), n(1.0), n(0.0), n(0.0)];
        exact(call("PMT", args), f64::from_bits(expected));
    }
    let rate = 0x3cb0000000000000_u64;
    let pmt: [(u64, u64, u64, u64, u64); 6] = [
        (0x4026800000000000, 0x4024000000000000, 0x4024000000000000, 0xbff0000000000000, 0xbffc71c71c71c71c),
        (0x403f000000000000, 0x406c4dc28f5c28f6, 0xc04748f5c28f5c29, 0, 0xc017352e9352e959),
        (0x402a000000000000, 0x4086e8f5c28f5c29, 0xc058ad70a3d70a3d, 0, 0xc048667f9b2ce60f),
        (0x4041000000000000, 0xc05223d70a3d70a4, 0x4034f0a3d70a3d71, 0, 0x3ff84ab1177de47b),
        (0x4037000000000000, 0x405b228f5c28f5c3, 0x4037547ae147ae14, 0, 0xc016ef14ecdb0c12),
        (0x4010000000000000, 0x407c86147ae147ae, 0xc05087ae147ae148, 0, 0xc0586428f5c28f61),
    ];
    for (nper, pv, fv, ty, bits) in pmt {
        let args = [rate, nper, pv, fv, ty].map(|b| n(f64::from_bits(b)));
        exact(call("PMT", args.to_vec()), f64::from_bits(bits));
    }
    let ppmt = |a: [u64; 6]| call("PPMT", a.map(|b| n(f64::from_bits(b))).to_vec());
    exact(ppmt([rate, 0x4000000000000000, 0x4014000000000000, 0x4059000000000000, 0, 0]), f64::from_bits(0xc033ffffffffffff));
    exact(
        ppmt([rate, 0x4008000000000000, 0x4028000000000000, 0xc06f500000000000, 0x4024000000000000, 0x3ff0000000000000]),
        f64::from_bits(0x40340aaaaaaaaaa5),
    );
    let ipmt = |a: [u64; 6]| call("IPMT", a.map(|b| n(f64::from_bits(b))).to_vec());
    exact(ipmt([rate, 0x4000000000000000, 0x4014000000000000, 0x4059000000000000, 0, 0]), f64::from_bits(0xbd14000000000001));
    exact(
        ipmt([rate, 0x4008000000000000, 0x4028000000000000, 0xc06f500000000000, 0x4024000000000000, 0x3ff0000000000000]),
        f64::from_bits(0x3d2a4d5555555555),
    );
}

/// Carbon cb19 (dc-j9k.90 / dc-j9k.12): Excel 16.0.20527.20196 bit-exact controls for the unified
/// PC=64 PMT quotient body, shared `excel_log1p_times(1.0, rate)` in `alnrel`, and PC=64 stored
/// exponent products across PMT, IPMT, PPMT, CUMPRINC and CUMIPMT.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cb19_pmt_and_amortization_pc64_unification_matches_excel() {
    let pmt_cases: [([u64; 5], u64, &str); 8] = [
        (
            [0x3fa9_9999_9999_999a, 0x3ff0_0000_0000_0000, 0x7fcf_ffff_ffff_ffff, 0xffcf_ffff_ffff_ffff, 0x3ff0_0000_0000_0000],
            0xff88_6186_1861_8617,
            "round3-pmt-balance-0529",
        ),
        (
            [0x3fce_19ee_4d31_3d1e, 0x4028_0000_0000_0000, 0x4171_6fcc_fa54_b766, 0xc171_6fcc_fa54_b766, 0x3ff0_0000_0000_0000],
            0xc14a_8efd_da32_2031,
            "cb19-probe1-0001-P1a",
        ),
        (
            [0x40ac_606c_17a9_30f4, 0x4000_0000_0000_0000, 0x7fcd_a8d4_6e5c_7797, 0xffcd_a8d4_6e5c_7797, 0x3ff0_0000_0000_0000],
            0xffcd_a6bd_6e9b_e85d,
            "cb19-probe1-0013-P1b",
        ),
        (
            [0x3fc1_d162_db62_a013, 0xc04a_57b6_e8e0_da25, 0x415f_86fa_946f_f104, 0xc0c1_8adf_8c41_8956, 0x0000_0000_0000_0000],
            0xc049_a3f0_bcf6_0aca,
            "cb19-probe1-0021-P2a",
        ),
        (
            [0x3fc0_fc35_4914_f867, 0xc029_22c1_f98c_ec14, 0x40d2_6a9b_05f2_679d, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000],
            0x4082_3aac_f12b_e2e5,
            "cb19-probe1-0029-P2b",
        ),
        (
            [0x3fdb_06e8_efcc_9a3d, 0xc05a_26dd_70f1_7112, 0xff01_b438_bf6d_40c6, 0xff62_d938_4bc5_33a2, 0x3ff0_0000_0000_0000],
            0xff46_62a8_e3ba_d70c,
            "cb19-probe1-0037-P2c",
        ),
        (
            [0x3fc3_3b6a_faad_dbc3, 0x4022_06b0_0db5_a8c8, 0x40f1_b6af_d7ff_b1e3, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000],
            0xc0c9_d2d2_c216_7469,
            "cb19-probe1-0173-P9",
        ),
        (
            [0x3fc8_35d2_e3e2_2ff8, 0xc04e_a8b7_6eea_f598, 0x40f8_07ea_0f15_5e50, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
            0x3fdd_08bc_992a_449c,
            "cb19-holdout-0073-H2c",
        ),
    ];
    for (args, expected, label) in pmt_cases {
        let got = number(call("PMT", args.into_iter().map(|b| n(f64::from_bits(b))).collect()));
        assert_eq!(got.to_bits(), expected, "{label}: got {:#018x}", got.to_bits());
    }

    let six_arg_cases: [(&str, [u64; 6], u64, &str); 8] = [
        (
            "IPMT",
            [0xbfd4_8a2f_a414_95f4, 0x3ff1_2cfb_aa08_24b3, 0x3fce_cecd_8578_7d32, 0x3f60_9fcf_e3f9_5359, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
            0x3f3d_3a28_835f_6639,
            "fx2-IPMT-819",
        ),
        (
            "IPMT",
            [0xbfd7_303d_660e_b18c, 0x3ff0_0000_0000_0000, 0x3fca_40b5_e134_3b6e, 0x3f52_b4dd_f2ab_2ea3, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
            0x3f3b_1c65_6f8e_7687,
            "fx2-IPMT-1670",
        ),
        (
            "IPMT",
            [0xbfd7_84fc_f9e6_1850, 0x3ff0_0000_0000_0001, 0x3fed_b3af_2e8a_ad3e, 0xbff1_a557_a15e_5ccd, 0x4032_57af_7241_2b6a, 0x0000_0000_0000_0000],
            0xbfd9_f059_0aaa_04d2,
            "fx2-IPMT-2389",
        ),
        (
            "PPMT",
            [0x3fbe_8362_4deb_28b0, 0x3ff0_0000_0000_0000, 0x3ff1_2eec_dc5e_ef7e, 0xc042_e6db_fc4b_0502, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
            0x4041_868d_7af5_6c0b,
            "fx2-PPMT-200",
        ),
        (
            "PPMT",
            [0x3f46_8372_3fe5_3b1d, 0x3ff0_0000_0000_0000, 0x3fee_9c83_1141_89a8, 0xc037_e594_57c4_39fc, 0x4112_3c22_1ca7_a09d, 0x3ff0_0000_0000_0000],
            0xc113_0c39_d2ba_9205,
            "fx2-PPMT-1628",
        ),
        (
            "PPMT",
            [0xbfd7_3760_80e6_c044, 0x3ff0_0000_0000_0000, 0x3fef_ffff_ffff_fffd, 0xbfa6_9126_51dc_d8b9, 0x3fb0_7089_a7cf_945e, 0x0000_0000_0000_0000],
            0xbf94_9fd9_fb84_a007,
            "fx2-PPMT-2154",
        ),
        (
            "CUMPRINC",
            [0x3f6e_1e62_ac2e_55f3, 0x40f0_0000_0000_0000, 0x40f0_d930_a8b9_b912, 0x40d1_cdc0_0000_0000, 0x40e8_d500_0000_0000, 0x0000_0000_0000_0000],
            0xbc14_6a20_070e_ecbb,
            "cb19-holdout-0203-H5b",
        ),
        (
            "CUMIPMT",
            [0x3fb1_0b4a_e5de_1d32, 0x404a_335f_ceaa_fde2, 0x40fd_560a_d612_8e0d, 0x3ff0_0000_0000_0000, 0x4044_0000_0000_0000, 0x3ff0_0000_0000_0000],
            0xc10f_1656_ede7_0a3f,
            "cb19-holdout-0233-H6b",
        ),
    ];
    for (func, args, expected, label) in six_arg_cases {
        let got = number(call(func, args.into_iter().map(|b| n(f64::from_bits(b))).collect()));
        assert_eq!(got.to_bits(), expected, "{label}: got {:#018x}", got.to_bits());
    }
}

/// Independent Excel 20527 controls for the higher-rate rounding path.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn first_period_high_rate_uses_measured_remaining_period_order() {
    for (name, rate, period, periods, present, future, expected) in [
        ("IPMT", 20.667670306314918, 1.0, 0.2309337036328044,
         5.4743802064554355e-14, -2.789098667876938e-14, 0xbd73_e77e_5958_4c6a),
        ("PPMT", 20.667670306314918, 1.0, 0.2309337036328044,
         5.4743802064554355e-14, -2.789098667876938e-14, 0xbd62_df93_534d_932e),
        // The adjacent period remains on the existing higher-rate path.
        ("PPMT", 9.218582952505772, 1.0 + f64::EPSILON, 0.20786811040803055,
         3.623793570842447e-10, 2.386200570637282e-10, 0xbe43_27a6_b199_de09),
    ] {
        exact(
            call(name, vec![n(rate), n(period), n(periods), n(present), n(future)]),
            f64::from_bits(expected),
        );
    }
}

/// Excel 20527 retains the last finite secant iterate for these zero-asymptote flows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_retains_last_finite_iterate_at_zero_asymptote() {
    for (periods, payment, present, timing, guess, expected) in [
        (-0.0022043890175674884, 0.0015043104591751252, 5727.329610917412, 0.0, -0.8, 0x7fa0_68d9_2cd3_b055),
        (-2.4724402809083876e-7, 0.0, 270.5910202921852, 0.0, -0.8, 0x7eda_12a6_1332_6307),
        (-2.5459113504099206e-10, -0.00083190911266143, 1102.2588901554846, 0.0, 0.1, 0x7e53_1217_95a2_eb93),
        (-4.378825333158844e-6, 0.0, -1886.372687193211, 1.0, -0.5, 0x7f63_2ac8_de98_8729),
    ] {
        exact(call("RATE", vec![n(periods), n(payment), n(present), n(0.0), n(timing), n(guess)]), f64::from_bits(expected));
    }
    error(call("RATE", vec![n(-9.269189098231718e-6), n(0.0), n(-46.717097843305744), n(-0.00013582248485746642), n(0.0), n(10.0)]), Num);
}

/// dc-resyx, Excel 16.0.20625 (Touchstone, lane fxc1, 2026-12-11): from these guesses the secant
/// search grows the rate about 35-fold a step; where its 200th step's quotient overflows with a
/// finite numerator Excel publishes the rate the search reached (sf2-RATE-03275, guesses 0.5 to 3),
/// while the same overflow one step earlier (guesses 50, 100) and an overflowing numerator (guess
/// 5) stay #NUM!. 17 guesses asked, 17 matched.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_publishes_the_rate_where_its_last_step_overflows() {
    let bits = |h: u64| f64::from_bits(h);
    let args = |guess: f64| {
        vec![
            n(bits(0xbf80_7544_3601_5ff8)),
            n(bits(0x405f_8861_b82d_b2a4)),
            n(bits(0x3fed_bc81_c513_aef4)),
            n(bits(0x405f_8861_bbe6_deec)),
            n(1.0),
            n(guess),
        ]
    };
    for (guess, expected) in [
        (bits(0x3ff3_9ec3_78ce_f7ab), Some(0x7fbe_5b12_809c_1b76_u64)),
        (0.5, Some(0x7fb6_e86d_41fb_48f9)),
        (3.0, Some(0x7fc7_c414_4c55_8948)),
        (0.0, Some(0x7fb1_7a56_132e_f29b)),
        (-0.5, Some(0x7fa7_0589_3df5_e6c0)),
        (5.0, None),
        (50.0, None),
        (100.0, None),
    ] {
        let result = call("RATE", args(guess));
        match expected {
            Some(expected) => exact(result, bits(expected)),
            None => error(result, Num),
        }
    }
}

/// dc-iuwct.11, Excel 16.0.20527 (Touchstone, 2026-11-20). These flows exercise
/// the balance at +infinity when the secant quotient overflows. With huge negative
/// periods and guess zero, the rates coincide at 0.001 and the previous rate moves to 0.002.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_overflow_limit_and_flat_secant_restart() {
    let (periods, present, guess) = (-1.4867918317684912e-6, 756.0998653987143, -0.7653117015609525);
    for (payment, future, expected) in [
        (1e-7, 0.0, Some(0x7f97_46e1_da88_a3bb_u64)),
        (-1e-7, 0.0, Some(0x7f97_46e1_e07e_45e9)),
        (1e-6, 0.0, None),
        (2.0, 2.0, Some(0x7f97_5393_aa53_dde3)),
        (2.0, 1.0, None),
    ] {
        let result = call("RATE", vec![n(periods), n(payment), n(present), n(future), n(1.0), n(guess)]);
        match expected {
            Some(bits) => exact(result, f64::from_bits(bits)),
            None => error(result, Num),
        }
    }
    for (periods, payment, present, future, timing, expected) in [
        (-1e20, 1.0, 0.0, 1500.0, 1.0, Some(0x3f45_dc22_d6d3_3262_u64)),
        (-1e20, 1.0, 0.0, 1500.0, 0.0, None),
        (-1e30, 2.0, 0.0, 500.0, 0.0, Some(0x3f70_624d_d2ef_c49d)),
        (-1e25, 1.0, 7.0, 100.0, 1.0, Some(0x3f84_afd6_a026_3516)),
        (-4.055907082257342e68, 1.0, 0.0, 365.0, 1.0, Some(0x3f66_8168_1681_15c4)),
    ] {
        let result = call("RATE", vec![n(periods), n(payment), n(present), n(future), n(timing), n(0.0)]);
        match expected {
            Some(bits) => exact(result, f64::from_bits(bits)),
            None => error(result, Num),
        }
    }
}

/// Excel 16.0.20625.20108, cb22 P1_001 and P1_019. The first call distinguishes
/// an upward nudge at equal rates from reusing the negative initial offset.
/// The second still has a flat balance after the nudge, with a residual below 1e-4.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_rejects_a_flat_balance_after_one_nudge() {
    for args in [
        [85.25, -0.0002, 1e230, -0.8, 1.0, -0.997],
        [-2000.0, 0.0, -1e304, -3e-5, 0.0, 0.423026],
    ] {
        error(call("RATE", args.into_iter().map(n).collect()), Num);
    }
}

/// dc-iuwct.33, Excel 16.0.20527 (Touchstone, 2026-11-20): the periods still to run are
/// (nper + 1) - per. Where nper + 1 rounds (nper = 1 - 2^-53, 0.9999999) the interest of
/// IPMT(0.1446..., 1, nper, 0.6997..., 987.7...) moves by 2,369 ulp; elsewhere it does not.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ipmt_counts_remaining_periods_from_nper_plus_one() {
    let (rate, present, future) = (
        f64::from_bits(0x3fc2_81ac_e8e2_d1a8),
        f64::from_bits(0x3fe6_6423_5668_5c48),
        f64::from_bits(0x408e_e5ed_b54b_4ae2),
    );
    for (periods, expected) in [
        (f64::from_bits(0x3fef_ffff_ffff_ffff), 0xbfb9_e621_1883_6748_u64),
        (1.0, 0xbfb9_e621_1883_5e07),
        (f64::from_bits(0x3fef_ffff_ffff_fffe), 0xbfb9_e621_1883_5e07),
        (0.9999, 0xbfb9_e621_1883_5e07),
        (0.9999999, 0xbfb9_e621_1883_6748),
        (0.5, 0xbfb9_e621_1883_5e07),
    ] {
        exact(call("IPMT", vec![n(rate), n(1.0), n(periods), n(present), n(future)]), f64::from_bits(expected));
    }
}

/// Excel 20527 validates the odd-bond coupon frequency before the optional basis.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_bond_frequency_precedes_basis() {
    for (name, mut args, frequency) in [
        ("ODDFPRICE", vec![n(40000.0), n(40500.0), n(39900.0), n(40050.0), n(0.05), n(0.04), n(100.0), n(2.0), e(NA)], 7),
        ("ODDFYIELD", vec![n(40000.0), n(40500.0), n(39900.0), n(40050.0), n(0.05), n(99.0), n(100.0), n(2.0), e(NA)], 7),
        ("ODDLPRICE", vec![n(40000.0), n(40500.0), n(39900.0), n(0.05), n(0.04), n(100.0), n(2.0), e(NA)], 6),
        ("ODDLYIELD", vec![n(40000.0), n(40500.0), n(39900.0), n(0.05), n(99.0), n(100.0), n(2.0), e(NA)], 6),
    ] {
        for value in [0.0, 0.999999, 3.0, 3.99, 5.0, 42.0] {
            args[frequency] = n(value);
            error(dated(name, args.clone()), Num);
        }
        for value in [1.0, 1.99, 2.0, 2.99, 4.0, 4.99] {
            args[frequency] = n(value);
            error(dated(name, args.clone()), NA);
        }
        args[frequency] = n(3.0);
        args[frequency - 1] = e(NA);
        error(dated(name, args), NA);
    }
}

/// Excel 20527 rejects a logical principal before evaluating the schedule.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fvschedule_rejects_logical_principal() {
    for principal in [false, true] {
        error(call("FVSCHEDULE", vec![b(principal), n(0.1)]), Value);
        error(call("FVSCHEDULE", vec![b(principal), e(NA)]), Value);
    }
}

/// Excel 16.0.20625.20108 (dc-j9k.640): each growth factor is the x87 sum `1 + rate` stored to binary64,
/// and the running product is stored after every step as `RN53(RN64(product * factor))`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fvschedule_uses_x87_factor_and_product_steps() {
    let schedule = |bits: &[u64]| arr(vec![bits.iter().map(|b| f64::from_bits(*b)).collect()]);
    // Live Excel answers: the factor 1 + (2^-53 + 2^-64) is a double-rounding tie that stays 1.
    exact(call("FVSCHEDULE", vec![n(1.0), schedule(&[0x3ca0_0200_0000_0000, 0])]), 1.0);
    exact(call("FVSCHEDULE", vec![n(1.0), schedule(&[0xbc90_0200_0000_0000, 0])]), 1.0);
    exact(
        call("FVSCHEDULE", vec![n(1.0), schedule(&[0x3ca0_2000_0000_0000, 0])]),
        f64::from_bits(0x3ff0_0000_0000_0001),
    );
    // The fuzz representative (dc-j9k.640).
    exact(
        call(
            "FVSCHEDULE",
            vec![
                n(f64::from_bits(0x8080_0000_0000_0000)),
                schedule(&[
                    0xc340_0000_0000_0000,
                    0x41c0_0000_0000_0000,
                    0x3cd2_03af_9ee7_5616,
                    0x4024_0000_0000_0000,
                    0x3f84_7ae1_47ae_147b,
                ]),
            ],
        ),
        f64::from_bits(0x05d6_3851_ec36_e14f),
    );
    // The other four cluster rows (sweep 00002966, live Excel answers): one schedule rate or the principal varied.
    for (principal, rate4, expected) in [
        (0x8080_0000_0000_0000u64, 0x4024_0000_0000_1000u64, 0x05d6_3851_ec36_f178u64),
        (0x8080_0000_0000_0000, 0x4024_0000_0000_0285, 0x05d6_3851_ec36_e3da),
        (0x8090_0000_0000_0000, 0x4024_0000_0000_0000, 0x05e6_3851_ec36_e14f),
        (0x8080_0000_0000_0000, 0x4024_0000_0000_02b7, 0x05d6_3851_ec36_e40d),
    ] {
        exact(
            call(
                "FVSCHEDULE",
                vec![
                    n(f64::from_bits(principal)),
                    schedule(&[0xc340_0000_0000_0000, 0x41c0_0000_0000_0000, 0x3cd2_03af_9ee7_5616, rate4, 0x3f84_7ae1_47ae_147b]),
                ],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Excel 20527 coerces a one-cell text reference but rejects text in array schedules.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fvschedule_single_cell_text_schedule() {
    let expected = f64::from_bits(0x4001_9999_9999_999a);
    exact(call("FVSCHEDULE", vec![n(2.0), t("0.1")]), expected);
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![t("0.1"), t("bad"), b(true)]);
    let one = sheet.area(1, 1, 1, 1);
    let bad = sheet.area(2, 1, 2, 1);
    let logical = sheet.area(3, 1, 3, 1);
    let many = sheet.area(1, 1, 2, 1);
    exact(call_on(&mut sheet, "FVSCHEDULE", vec![n(2.0), one]), expected);
    error(call_on(&mut sheet, "FVSCHEDULE", vec![n(2.0), bad]), Value);
    error(call_on(&mut sheet, "FVSCHEDULE", vec![n(2.0), logical]), Value);
    error(call_on(&mut sheet, "FVSCHEDULE", vec![n(2.0), many]), Value);
    error(call("FVSCHEDULE", vec![n(2.0), arr_values(vec![vec![t("0.1")]])]), Value);
}

/// `spelling` in a 1900-system workbook.
fn dated(
    spelling: &str,
    args: Vec<calc_func::value::CalcValue>,
) -> Result<calc_func::value::CalcValue, calc_func::FunctionFault> {
    call_in(
        &CalcEnvironment::dates(System1900),
        None,
        None,
        spelling,
        args,
    )
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-j9k.665): ACCRINT answers when the first interest date is so
/// early (serials 1 to about 182) that the coupon date one period before it falls before 1900;
/// serial 0 stays #NUM!. 10 of 34 probed rows were #NUM! here before; the answers below are Excel's.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_first_interest_before_the_one_period_epoch_dc_j9k_665() {
    let acc = |first: f64, freq: f64, basis: f64| {
        let v = [48920.0, first, 50856.0, 1.07, 152.0, freq, basis].map(n).to_vec();
        let mut v = v;
        v.push(calc_func::value::CalcValue::logical(true));
        dated("ACCRINT", v)
    };
    let common = f64::from_bits(0x408a_f72a_1907_f6e6);
    exact(acc(1.0, 2.0, 4.0), common);
    exact(acc(2.0, 2.0, 4.0), common);
    exact(acc(60.0, 2.0, 4.0), common);
    exact(acc(100.0, 2.0, 4.0), common);
    exact(acc(59.0, 2.0, 4.0), f64::from_bits(0x408a_fa74_2bc3_234b));
    exact(acc(2.0, 2.0, 0.0), common);
    exact(acc(2.0, 2.0, 2.0), common);
    exact(acc(2.0, 2.0, 3.0), f64::from_bits(0x408a_f1b7_e630_88e8));
    exact(acc(2.0, 1.0, 4.0), common);
    exact(acc(2.0, 4.0, 4.0), common);
    error(acc(0.0, 2.0, 4.0), Num);
    // The issue stub takes its own period's length: the 30/360 February-August grid has periods of 178
    // and 182 days (Aug 31 2030 as the first interest date: 10 + 81/178 + 29/180 periods, not 10 + 81/180 + 29/180).
    let modern = |first: f64, basis: f64| {
        let mut v = [48920.0, first, 50856.0, 1.07, 152.0, 2.0, basis].map(n).to_vec();
        v.push(calc_func::value::CalcValue::logical(true));
        dated("ACCRINT", v)
    };
    for first in [47726.0, 47907.0, 48273.0, 47542.0, 46812.0] {
        exact(modern(first, 4.0), f64::from_bits(0x408a_fa74_2bc3_234b));
    }
    exact(modern(47725.0, 0.0), f64::from_bits(0x408a_ecb8_0cc8_7a9d));
    // act/act on a pre-1900 coupon date is #NUM! (act/360 and the 30/360 bases answer).
    error(acc(2.0, 2.0, 1.0), Num);
    // The sweep representative.
    let rep = [
        0x40e7_e300_0000_0000_u64,
        0x4000_0000_0000_0000,
        0x40e8_d500_0000_0008,
        0x405a_bfff_ffff_fffc,
        0x4063_0100_0000_0000,
        0x4000_0000_0000_0000,
        0x4010_0000_0000_0080,
        0x4067_c000_0000_0004,
    ];
    exact(dated("ACCRINT", rep.iter().map(|b| n(f64::from_bits(*b))).collect()), f64::from_bits(0x40f5_1234_bc71_c719));
}

/// Excel 16.0.20625 (Touchstone, fc8, dc-s1dq8): with the settlement past the first interest date, the coupon grid
/// restarts at the first interest date itself. Dates step back from it to the issue's period; once the walk
/// reaches it, the periods after it start from it, not from the clipped copy of it the back-chain produced
/// (a first interest date on day 29-31 and a grid crossing February). The first row is the smallest case (389/180 periods); the rest are 9 of the 18 grid rows that differed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_grid_restarts_at_the_first_interest_date_dc_s1dq8() {
    let rows: [([u64; 8], u64); 10] = [
        ([0x40e7_5cc0_0000_0000, 0x40e7_7b20_0000_0000, 0x40e7_8e40_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4000_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4015_9c71_c71c_71c8),
        ([0x40e7_8b40_0000_0000, 0x40e7_9d80_0000_0000, 0x40e7_a360_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x4000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4005_4424_4244_2442),
        ([0x40e7_b1e0_0000_0000, 0x40e7_d6a0_0000_0000, 0x40e7_dfa0_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4013_f1c7_1c71_c71c),
        ([0x40e7_34e0_0000_0000, 0x40e7_4200_0000_0000, 0x40e7_6140_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x4000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4013_7b5c_c0ed_7304),
        ([0x40e7_8780_0000_0000, 0x40e7_9d80_0000_0000, 0x40e7_a720_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x400b_8e38_e38e_38e4),
        ([0x40e7_1c00_0000_0000, 0x40e7_4d80_0000_0000, 0x40e7_6300_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x401f_0703_81c0_e070),
        ([0x40e7_5cc0_0000_0000, 0x40e7_6fc0_0000_0000, 0x40e7_96c0_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4019_5922_9d4b_38e0),
        ([0x40e7_20a0_0000_0000, 0x40e7_4da0_0000_0000, 0x40e7_62e0_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x401c_e38e_38e3_8e3a),
        ([0x40e7_2c40_0000_0000, 0x40e7_4220_0000_0000, 0x40e7_6220_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4017_8571_6237_87a4),
        ([0x40e7_58e0_0000_0000, 0x40e7_7b40_0000_0000, 0x40e7_a440_0000_0000, 0x3fa9_9999_9999_999a, 0x4059_0000_0000_0000, 0x4010_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4020_8000_0000_0000),
    ];
    for (args, excel) in rows {
        exact(dated("ACCRINT", args.iter().map(|b| n(f64::from_bits(*b))).collect()), f64::from_bits(excel));
    }
}

/// Excel 16.0.20625 returns zero for a subnormal per-period rate or coupon,
/// and for an accrued amount outside the normal range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_stores_the_period_rate_coupon_and_accrual() {
    let min = f64::MIN_POSITIVE;
    for (settlement, rate, par, frequency) in [
        (48650.0, 0.5, min, 1.0),
        (48650.0, min, 1000.0, 2.0),
        (45001.0, 1.0, min, 1.0),
        (45366.0, 1.0, f64::MAX, 1.0),
        (45365.0, f64::from_bits(1), f64::MAX, 1.0),
    ] {
        for method in [false, true] {
            let mut args = [45000.0, 45000.0, settlement, rate, par, frequency, 3.0].map(n).to_vec();
            args.push(b(method));
            exact(dated("ACCRINT", args), 0.0);
        }
    }

    // The coupon is par times the period rate: with par the largest number, rate 2 and frequency
    // 4 it is half of it, though par * rate is past it (Excel 16.0.20625, sweep280 money r12 ACCR,
    // B1 = 2^1023*(2-2^-52): `=ACCRINT(45000,45000,45001,2,B1,4,3)` is 9.850373341711319E+305;
    // this row was 0 here before, from no recorded Excel cell).
    exact(dated("ACCRINT", [45000.0, 45000.0, 45001.0, 2.0, f64::MAX, 4.0, 3.0].map(n).to_vec()),
        f64::from_bits(0x7f76_719f_3601_6719));

    // At this boundary rate / 4 rounds up to the smallest normal number.
    let mut args = [781739.0, 1652431.0, 1568168.0, (4.0 * min).next_down(),
        f64::from_bits(0x412b_435e_a649_85e2), 4.0, 4.0].map(n).to_vec();
    args.push(b(false));
    exact(dated("ACCRINT", args), f64::from_bits(0x81e8_878a_1b2c_aadb));
}

/// Excel 16.0.20625 (Touchstone, fz10, dc-ztvv.26.133): the stub before a first interest date on day 28-31 follows the
/// back-chain from that date until settlement passes the first clipped date of the forward grid, in every year (the
/// rule was limited to first <= 365). Rows from a 6,300-row day 28-31 grid over 1900..2100: 135 differed, 75 after;
/// one row each from 1901, 1930, 2030 and 2100. Rate 0.08, par 1000, frequency 2, bases 3/4/3/3.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_stub_follows_the_back_chain_in_every_year_dc_ztvv_26_133() {
    let rows: [([u64; 7], u64); 4] = [
        ([0x4080c80000000000, 0x4082f80000000000, 0x4084880000000000, 0x3fb47ae147ae147b, 0x408f400000000000, 0x4000000000000000, 0x4008000000000000], 0x403a4d269349a4d2),
        ([0x40c5c90000000000, 0x40c5df8000000000, 0x40c5f88000000000, 0x3fb47ae147ae147b, 0x408f400000000000, 0x4000000000000000, 0x4010000000000000], 0x40349cd65ad56972),
        ([0x40e73ae000000000, 0x40e74da000000000, 0x40e74dc000000000, 0x3fb47ae147ae147b, 0x408f400000000000, 0x4000000000000000, 0x4008000000000000], 0x40408c46231188c4),
        ([0x40f1de7000000000, 0x40f1e4b000000000, 0x40f1e4c000000000, 0x3fb47ae147ae147b, 0x408f400000000000, 0x4000000000000000, 0x4008000000000000], 0x4036231188c46230),
    ];
    for (args, excel) in rows {
        exact(dated("ACCRINT", args.iter().map(|b| n(f64::from_bits(*b))).collect()), f64::from_bits(excel));
    }
}

/// Excel 16.0.20625 (Touchstone, fz10, dc-blvln): for actual/365 and first
/// interest on serial 60, the clipped 1901-02-28 coupon anchors earlier
/// periods once settlement passes it. The reanchored first stub is a day shorter.
/// Rate 0.08, par 1000, basis 3.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_first_60_one_day_short_past_the_clipped_date_dc_blvln() {
    let rows: [([u64; 7], u64); 4] = [
        ([0x404e000000000000, 0x404e000000000000, 0x407c200000000000, 0x3fb47ae147ae147b, 0x408f400000000000, 0x4000000000000000, 0x4008000000000000], 0x405549a4d269349b),
        ([0x404e000000000000, 0x404e000000000000, 0x407c200000000000, 0x3fb47ae147ae147b, 0x408f400000000000, 0x4010000000000000, 0x4008000000000000], 0x40553f1f8fc7e3f2),
        ([0x4056c00000000000, 0x404e000000000000, 0x4125d6c800000000, 0x3fb47ae147ae147b, 0x408f400000000000, 0x4000000000000000, 0x4008000000000000], 0x4103219eaf57abd6),
        ([0x404f000000000000, 0x404e000000000000, 0x4125d6c800000000, 0x3fb47ae147ae147b, 0x408f400000000000, 0x4010000000000000, 0x4008000000000000], 0x410321d0381c0e07),
    ];
    for (args, excel) in rows {
        exact(dated("ACCRINT", args.iter().map(|b| n(f64::from_bits(*b))).collect()), f64::from_bits(excel));
    }
}

/// Excel 16.0.20625 (Touchstone, fc11, dc-j9k.717): a first interest date of serial 60 (the 1900-02-29 that
/// never existed) is a month-end February to the 30/360 period length (Feb 29 to May 29 is 89 days, so the
/// period holding the issue date is 88/89 of a period) while the accrual days from it count its 29th
/// (Feb 29 to Mar 1 is 2 days). Rows: issue 61 or 60, first 60, rate 1e-7, par 1000, quarterly, basis 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_first_interest_on_serial_60_dc_j9k_717() {
    let rows: [(u64, u64, u64); 5] = [
        (0x404e_8000_0000_0000, 0x4063_0000_0000_0000, 0x3efa_809d_2e82_2455),
        (0x404e_8000_0000_0000, 0x4069_0000_0000_0000, 0x3f04_1898_1060_a0dd),
        (0x404e_0000_0000_0000, 0x4062_e000_0000_0000, 0x3efa_ccda_e2bf_dbb7),
        (0x404e_0000_0000_0000, 0x4059_0000_0000_0000, 0x3ee7_4d3b_7ba7_5827),
        (0x404e_8000_0000_0000, 0x407a_9000_0000_0000, 0x3f1a_1164_ed33_5d09),
    ];
    for (issue, settlement, excel) in &rows {
        let args = [*issue, 0x404e_0000_0000_0000, *settlement, 0x3e7a_d7f2_9abc_af48, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0, 0x3ff0_0000_0000_0000];
        exact(dated("ACCRINT", args.iter().map(|b| n(f64::from_bits(*b))).collect()), f64::from_bits(*excel));
    }
}

/// Excel 16.0.20625 (Touchstone, fc6, dc-j9k.694-697): ACCRINT is #NUM! when the coupon grid, stepped from the
/// first interest date to the period holding the issue date, leaves the date range (below serial 0, or past
/// 9999-12-31); a grid date exactly at the edge (Jan 15 1900 = 15) still answers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_coupon_grid_leaving_the_date_range_is_num_dc_j9k_694() {
    let b = f64::from_bits;
    let acc = |issue: f64, first: f64, settle: f64, freq: f64, basis: f64, calc: Option<bool>| {
        let mut v = vec![n(issue), n(first), n(settle), n(0.1), n(1000.0), n(freq), n(basis)];
        if let Some(c) = calc {
            v.push(calc_func::value::CalcValue::logical(c));
        }
        dated("ACCRINT", v)
    };
    // The first interest date 2000-01-15 on a quarterly grid reaches 1900-01-15 (serial 15), then 1899-10-15.
    for basis in [0.0, 1.0, 2.0] {
        error(acc(14.0, 36540.0, 59.0, 4.0, basis, None), Num);
        error(acc(14.0, 36540.0, 45000.0, 4.0, basis, None), Num);
        error(acc(1.0, 36540.0, 45000.0, 4.0, basis, None), Num);
    }
    error(acc(14.0, 36540.0, 59.0, 4.0, 0.0, Some(false)), Num);
    error(acc(14.0, 36540.0, 45000.0, 4.0, 0.0, Some(false)), Num);
    exact(acc(15.0, 36540.0, 59.0, 4.0, 0.0, None), b(0x4027_e38e_38e3_8d40));
    exact(acc(15.0, 36540.0, 59.0, 4.0, 1.0, None), b(0x4055_abd3_7a6f_4dd4));
    exact(acc(15.0, 36540.0, 45000.0, 4.0, 0.0, None), b(0x40c8_0e55_5555_5555));
    exact(acc(15.0, 36540.0, 45000.0, 4.0, 0.0, Some(false)), b(0x40a2_4b55_5555_5556));
    exact(acc(15.0, 36540.0, 59.0, 4.0, 0.0, Some(false)), b(0xc0c3_7587_1c71_c71d));
    // The upper end: the period holding the settlement date ends past 9999-12-31.
    error(acc(45351.0, 43009.0, 2958400.0, 4.0, 2.0, Some(true)), Num);
    error(acc(45351.0, 43009.0, 2958465.0, 4.0, 2.0, Some(true)), Num);
    exact(acc(45351.0, 43009.0, 2958300.0, 4.0, 2.0, Some(true)), b(0x4128_56c5_c71c_71c7));
    exact(acc(45351.0, 43009.0, 2958300.0, 4.0, 0.0, Some(true)), b(0x4128_56c5_38e3_8e39));
    // The four sweep representatives.
    let rep = |bits: &[u64], logical: Option<bool>| {
        let mut v: Vec<_> = bits.iter().map(|x| n(b(*x))).collect();
        if let Some(c) = logical {
            v.push(calc_func::value::CalcValue::logical(c));
        }
        dated("ACCRINT", v)
    };
    error(rep(&[0x40e6_24e0_0000_0000, 0x40e5_0020_0000_0004, 0x4146_9240_8000_0000, 0x3fb9_9999_9999_999a, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4000_0000_0000_0000], Some(true)), Num);
    error(rep(&[0x3ff0_0000_0000_0000, 0x4145_ef73_0000_0000, 0x404d_8000_0000_0000, 0x3fe1_5b56_b61c_bcb0, 0x3fe0_0000_0000_0000, 0x4010_0000_0000_0000], None), Num);
    error(rep(&[0x404e_8000_0000_0000, 0x4144_2751_8000_0000, 0x40fe_30a0_0000_0000, 0x3fdb_51da_68ba_2296, 0x408f_4000_0000_0000, 0x3ff0_0000_0000_0000, 0x4010_0000_0000_0000], None), Num);
    error(rep(&[0, 0x4116_fcc6_0f91_fbf0, 0x40e6_24e0_0000_0000, 0x3ff0_0000_0000_0000, 0x412d_a5d1_2e9e_3b68, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0xbfe0_0000_0000_0000], None), Num);
}

/// Excel 16.0.20625 (sweep seed 4292392374852218594, dc-j9k.808, .809): issue 59 and first interest 60 are one
/// 30/360 day (no stub, no step back out of the date range), and an issue stub's period length is the 30/360 span
/// of the period counted back from its end (Aug 28 1900 to Feb 28 1901 is 182, not 181).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_serial_59_60_and_issue_stub_period_dc_j9k_808() {
    let b = f64::from_bits;
    let acc = |issue: f64, par: u64, freq: f64| {
        let v = vec![n(issue), n(60.0), n(715620.0), n(b(0x3fec_2f8d_87d6_5c3c)), n(b(par)), n(freq)];
        dated("ACCRINT", v)
    };
    exact(acc(59.0, 0x40b9_5630_dc3d_074b, 2.0), b(0x4165_592c_b9c0_77d8));
    exact(acc(59.0, 0x4129_5630_dc3d_074b, 2.0), b(0x41d5_592c_b9c0_77d8));
    exact(acc(59.0, 0x4129_5630_dc3d_074b, 1.0), b(0x41d5_592c_b9c0_77d8));
    exact(acc(424.0, 0x4129_5630_dc3d_074b, 2.0), b(0x41d5_5664_8dd2_e9be));
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-j9k.663): NPER with a rate so small that 1 + rate is 1 is
/// #DIV/0! (the logarithm of the base is 0) before the ratio's sign is looked at; 6 of 40 probed rows
/// were #NUM! here (a non-positive ratio at rates of 1e-17 and 1e-168).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn nper_rate_that_leaves_one_unchanged_is_div0_before_the_ratio_check() {
    let b = f64::from_bits;
    // The sweep representative.
    error(call("NPER", vec![n(b(0x9d20_0000_0000_0000)), n(b(0x3d71_9799_812d_ea11)), n(b(0x7e37_e43c_8800_759d)), n(b(0xbddb_7cdf_d9d7_bdbb))]), Div0);
    for rate in [1e-168, -1e-168, 1e-17, -1e-17] {
        for (pmt, pv, fv) in [(1e-12, 1e300, -1e-10), (-1e-12, 1e300, -1e-10), (1e-12, -1e300, -1e-10), (100.0, 1000.0, 0.0)] {
            error(call("NPER", vec![n(rate), n(pmt), n(pv), n(fv)]), Div0);
        }
    }
    // A rate that moves 1 still reports a non-positive ratio as #NUM!.
    error(call("NPER", vec![n(0.1), n(-100.0), n(1000.0), n(0.0)]), Num);
}

/// Excel 16.0.20527.20150 (Touchstone, AMD Ryzen 7 4800H, lane wj1, dc-rdyv3): FV, PV and NPER read
/// these positive rates below 2^-1026 as zero. The rates were computed in the formula
/// (`POWER(2,-1022)*(1+m*2^-52)-POWER(2,-1022)`), since a cell write stores a subnormal as 0. A
/// normal rate whose `1 + rate` rounds to 1 still takes the general route (NPER's #DIV/0!, above).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_pv_nper_read_positive_rates_below_the_high_word_boundary_as_zero() {
    let b = f64::from_bits;
    let (r1, r2) = (b(0x0000_1268_8b70_e62b), b(0x0000_008d_6057_ddf2)); // 1e-310, 3e-312
    for name in ["FV", "PV"] {
        exact(call(name, vec![n(r1), n(10.0), n(-100.0), n(1000.0)]), 0.0);
        exact(call(name, vec![n(r2), n(1e15), n(1.0), n(0.0)]), -1e15);
    }
    exact(call("NPER", vec![n(r1), n(-100.0), n(1000.0)]), 10.0);
    exact(call("NPER", vec![n(r2), n(-1.0), n(1e6)]), 1e6);
}

/// dc-4zpv9, Touchstone Excel 16.0.20625.20206. A computed rate or secant guess
/// can be nonzero to the logical test and still be zero at division.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_distinguish_the_zero_test_from_the_divisor() {
    let fv = |r| call("FV", vec![n(r), n(2.0), n(-1.0), n(1.0), n(0.0)]);
    let rate = |g| call("RATE", vec![n(10.0), n(-100.0), n(1000.0), n(0.0), n(0.0), n(g)]);
    let edge = f64::MIN_POSITIVE / 16.0;
    let tiny = f64::from_bits(1);
    for x in [tiny, edge - tiny] {
        exact(fv(x), 1.0);
        exact(rate(x), 0.0);
    }
    for x in [-tiny, -edge, edge, f64::MIN_POSITIVE - tiny] {
        error(fv(x), Div0);
        error(rate(x), Div0);
    }
    exact(fv(f64::MIN_POSITIVE), -1.0);
    exact(rate(f64::MIN_POSITIVE), f64::from_bits(0xbe15_a616_4493_ac83));
}

/// Excel 16.0.20625 (Touchstone, fc5, dc-j9k.681): AMORDEGRC with the purchase on the first period's end
/// date has no stub period, so the schedule is one period shorter: the halving of the last two periods
/// starts one period earlier and the last charge is 0. 26 of 180 probed rows differed before.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amordegrc_equal_dates_shorten_the_schedule_by_one_period() {
    let amor = |cost: f64, date: f64, salvage: f64, period: f64, rate: f64| {
        dated("AMORDEGRC", [cost, date, date, salvage, period, rate].map(n).to_vec())
    };
    // The sweep representative and its neighbours: life 5, coefficient 1.5.
    for (period, want) in [(0.0, 4e9), (1.0, 2.4e9), (2.0, 1.8e9), (3.0, 1.8e9), (4.0, 0.0), (5.0, 0.0)] {
        exact(amor(1e10, 60.0, 1.0, period, 0.2), want);
        exact(amor(1e10, 100.0, 1.0, period, 0.2), want);
    }
    // Life 4: the second period is already the first half.
    for (period, want) in [(0.0, 375000.0), (1.0, 312500.0), (2.0, 312500.0), (3.0, 0.0)] {
        exact(amor(1e6, 60.0, 1000.0, period, 0.25), want);
    }
    // A stub (dates apart) keeps the longer schedule.
    exact(dated("AMORDEGRC", [1e6, 61.0, 100.0, 1000.0, 2.0, 0.2].map(n).to_vec()), f64::from_bits(0x410c_0f58_0000_0000));
    exact(dated("AMORDEGRC", [1e10, 61.0, 100.0, 1.0, 3.0, 0.2].map(n).to_vec()), f64::from_bits(0x41d9_b089_c000_0000));
}

/// Excel 20527 shares AMOR's argument admission, but fractional periods have
/// yielded different words for repeated identical AMORDEGRC calls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amordegrc_orders_errors_and_refuses_unrecorded_fractional_state() {
    let args = || vec![n(1000.0), n(43831.0), n(44013.0), n(100.0), n(1.0), n(0.1), n(0.0)];
    let mut bad_date = args();
    bad_date[1] = n(-1.0);
    bad_date[6] = e(Div0);
    error(dated("AMORDEGRC", bad_date), Num);
    let mut logical_date = args();
    logical_date[1] = b(true);
    error(dated("AMORDEGRC", logical_date), Value);
    let mut fractional = args();
    fractional[4] = n(0.1);
    match dated("AMORDEGRC", fractional.clone()) {
        Err(calc_func::FunctionFault::NotHeld { owner, .. }) => assert_eq!(owner, "dc-ymjf.2.42"),
        other => panic!("expected the fractional-period refusal, got {other:?}"),
    }
    fractional[5] = n(0.5);
    error(dated("AMORDEGRC", fractional), Num);
    let mut zero = args();
    zero[4] = n(0.0);
    exact(dated("AMORDEGRC", zero), 125.0);
    for (period, expected) in [(0.0, 900.0), (1.0, 25.0), (2.0, 0.0)] {
        exact(
            dated(
                "AMORDEGRC",
                vec![n(1000.0), n(0.0), n(3650.0), n(100.0), n(period), n(0.1), n(1.0)],
            ),
            expected,
        );
    }
    exact(
        dated(
            "AMORDEGRC",
            vec![n(1234.5), n(0.0), n(3650.0), n(0.25), n(0.0), n(0.1), n(1.0)],
        ),
        1234.0,
    );
    // Independent Excel controls cover fractional costs and salvage, both
    // serial-zero and ordinary dates, and all four supported bases.
    for (cost, purchase, first, salvage, basis, expected) in [
        (0x40bc_9afd_b6f0_da72, 0.0, 3650.0, 0x40ab_29dc_473a_d3c6, 0.0, 3846.0),
        (0x40ba_a097_42d5_eacb, 40000.0, 43650.0, 0x40ab_54af_10fe_51da, 1.0, 3318.0),
        (0x40a4_d534_1074_af26, 0.0, 3650.0, 0x4082_f43e_54ca_5868, 3.0, 2060.0),
        (0x40b5_4aec_dbc3_cc3c, 40000.0, 43650.0, 0x40a0_9307_917f_d4b7, 4.0, 3329.0),
    ] {
        exact(
            dated(
                "AMORDEGRC",
                vec![n(f64::from_bits(cost)), n(purchase), n(first), n(f64::from_bits(salvage)), n(0.0), n(0.1), n(basis)],
            ),
            expected,
        );
    }
}

/// Excel 20527 falls back to a capped annual charge when the first-period
/// depreciation overflows. Adjacent rates straddle a coefficient boundary.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amordegrc_first_period_overflow_uses_the_annual_charge() {
    for (cost, salvage, rate, basis, expected) in [
        (1e307, 5e306, 0.1, 0.0, 2.5e306),
        (1e307, 5e306, 0.49, 0.0, 5e306),
        (1.25e307, 0.0, 0.25_f64.next_down().next_down(), 0.0, 6.25e306),
        (1.25e307, 0.0, 0.25_f64.next_down(), 0.0, 4.6875e306),
        (1.25e307, 0.0, 0.25, 3.0, 4.6875e306),
    ] {
        exact(
            dated(
                "AMORDEGRC",
                [cost, 1.0, 2958465.0, salvage, 0.0, rate, basis]
                    .into_iter()
                    .map(n)
                    .collect(),
            ),
            expected,
        );
    }
}

/// Excel 16.0.20527 and 16.0.20625 publish the rounded annual schedule after
/// a prorated charge overflows. Finite capped charges also use decimal rounding.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amordegrc_extreme_cost_charges_dc_4pc7y() {
    let rows = [
        // The first annual charge leaves a balance even though the prorated charge overflowed.
        ([1e307, 1.0, 2958465.0, 5e306, 1.0, 0.01, 0.0], 0x7f56_3713_3eaf_795b),
        ([f64::from_bits(0x7fe9_8fa3_de73_05a9), 132421.0, 2211206.0, 0.0, 1.0, 0.5_f64.next_down().next_down().next_down().next_down(), 3.0], 0x7fc3_2bba_e6d6_4440),
        ([f64::from_bits(0x7fb2_b1c4_4718_0166), 1.0, 11704.0, f64::from_bits(0x7faf_947b_6c6e_66c6), 0.0, f64::from_bits(0x3fc9_2899_a3cb_4d12), 3.0], 0x7f87_3c34_8706_700e),
        // A capped finite charge is rounded through the decimal reading before whole units.
        ([f64::from_bits(0x42f9_cf2a_e0b9_043c), 42726.0, 46072.0, f64::from_bits(0x4225_2497_73b0_8d18), 0.0, f64::from_bits(0x3fc6_cae9_aa37_cc5b), 3.0], 0x42f9_ce81_bbfd_66b0),
        // This overflow fallback distinguishes the stored reciprocal from the earlier model.
        ([f64::from_bits(0x7feb_cb33_4023_cfed), 123412.0, 2845023.0, 0.0, 80.0, f64::from_bits(0x3f88_acb9_0f6b_f3a9), 0.0], 0x7f62_8e33_9e91_657c),
        // The second period rounds its decimal reading, including under a half-unit boundary.
        ([f64::from_bits(0x4348_73cb_caf5_bc73), 40000.0, 44000.0, 0.0, 2.0, 0.01, 3.0], 0x42eb_b1dc_b771_3800),
        // The later product has the x87 double-rounding result before ROUND sees it.
        ([f64::from_bits(0x43b0_e77e_b09d_592f), 40000.0, 40139.0, 0.0, 1.0, f64::from_bits(0x3fcc_5993_54f8_99f6), 3.0], 0x4398_e644_a2cd_e819),
    ];
    for (args, expected) in rows {
        exact(dated("AMORDEGRC", args.into_iter().map(n).collect()), f64::from_bits(expected));
    }
}

/// Excel 16.0.20625 (lane fxo2, 2026-12-12): an asset whose cost equals its salvage charges 0 in
/// every period on both schedules; a book value that only reaches the salvage still charges.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amordegrc_cost_at_salvage_charges_nothing_dc_4pc7y() {
    for (args, expected) in [
        (vec![1000.0, 40000.0, 40365.0, 1000.0, 1.0, 0.2, 3.0], 0.0),
        (vec![1000.0, 40000.0, 40000.0, 1000.0, 1.0, 0.1, 3.0], 0.0),
        (vec![10.0, 1.0, 1.0, 10.0, 1.0, 0.2], 0.0),
        (vec![1000.0, 40000.0, 40365.0, 600.0, 1.0, 0.2, 3.0], 240.0),
    ] {
        exact(dated("AMORDEGRC", args.into_iter().map(n).collect()), expected);
    }
}

/// Excel 16.0.20625 (lane fxo2, 2026-12-12): ODDFPRICE and ODDFYIELD form the growth factor
/// 1 + yld/frequency on the x87. Here 1 + 8.9e-6 lies within 2^-64 of a binary64 midpoint, so the
/// factor is one binary64 step below the correctly rounded sum (760 ULP in the price).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_first_bonds_form_the_growth_factor_on_the_x87_dc_rndzd() {
    let bits = |b: u64| n(f64::from_bits(b));
    exact(
        dated(
            "ODDFPRICE",
            vec![n(1063734.0), n(1319579.0), n(1060833.0), n(1173482.0), n(1.6993555133553708), n(8.896628661436713e-06), n(100.0), n(1.0), n(0.0)],
        ),
        f64::from_bits(0x40fc_fa54_8932_95ad),
    );
    exact(
        dated(
            "ODDFYIELD",
            [0x4130_3b36_0000_0000, 0x4134_229b_0000_0000, 0x4130_2fe1_0000_0000, 0x4131_e7ea_0000_0000, 0x3ffb_308f_6822_37be, 0x40fc_fa6a_8ab1_2a1f, 0x4059_0000_0000_0000, 0x3ff0_0000_0000_0000, 0]
                .into_iter()
                .map(bits)
                .collect(),
        ),
        f64::from_bits(0x3ee2_9981_5e51_b6df),
    );
}

/// Excel 20527's finite high-rate charge and its equal-date and unequal-date schedules.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amordegrc_high_rate_schedule() {
    let amort = |args: [f64; 7]| dated("AMORDEGRC", args.into_iter().map(n).collect());
    for (first, charges) in [
        (40000.0, [60000.0, 24000.0, 9600.0, 3840.0]),
        (40365.0, [60000.0, 20000.0, 20000.0, 0.0]),
    ] {
        for (period, expected) in charges.into_iter().enumerate() {
            exact(amort([100000.0, 40000.0, first, 0.0, period as f64, 0.4, 3.0]), expected);
        }
    }
    exact(amort([100000.0, 40000.0, 40000.0, 100000.0, 1.0, 0.49, 3.0]), 0.0);
    exact(
        amort([3493318265540402.5, 56744.0, 57621.0, 870902108818567.8, 1.0, 0.3734001522762987, 3.0]),
        435451054409286.0,
    );
    exact(
        amort([1894639042260419.8, 28600.0, 28600.0, 293766214503728.6, 2.0, 0.3758576726665039, 3.0]),
        203254115488653.0,
    );
    exact(
        amort([3154856221485094.0, 45261.0, 45261.0, 2839370599336584.5, 0.0, 0.492650281092632, 3.0]),
        315485622148509.0,
    );
    let limit = 0.5_f64.to_bits();
    error(amort([100000.0, 40000.0, 40000.0, 0.0, 2.0, f64::from_bits(limit - 1), 3.0]), Num);
    exact(amort([100000.0, 40000.0, 40000.0, 0.0, 2.0, f64::from_bits(limit - 2), 3.0]), 4688.0);
}

/// Excel 20527 validates YIELD's basis before the date and scalar slots.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yield_validates_basis_before_other_arguments() {
    let args = || vec![n(45000.0), n(46000.0), n(0.05), n(100.0), n(100.0), n(2.0), n(0.0)];
    let mut basis_error = args();
    basis_error[0] = n(-1.0);
    basis_error[6] = e(NA);
    error(dated("YIELD", basis_error), NA);
    let mut invalid_basis = args();
    invalid_basis[0] = t("bad");
    invalid_basis[6] = n(5.0);
    error(dated("YIELD", invalid_basis), Num);
    let mut logical_basis = args();
    logical_basis[0] = n(-1.0);
    logical_basis[6] = b(true);
    error(dated("YIELD", logical_basis), Value);
    let mut invalid_date = args();
    invalid_date[0] = n(-1.0);
    error(dated("YIELD", invalid_date), Num);
}

/// Excel20527: AMORLINC distinguishes zero from every positive fractional period.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amorlinc_fractional_periods_and_admission_order() {
    for period in [1e-100, 1e-13, 0.1, 0.999] {
        exact(
            dated(
                "AMORLINC",
                vec![
                    n(100.0),
                    n(45000.0),
                    n(45180.0),
                    n(0.0),
                    n(period),
                    n(100.0),
                ],
            ),
            10000.0,
        );
        exact(
            dated(
                "AMORLINC",
                vec![
                    n(100.0),
                    n(45000.0),
                    n(45180.0),
                    n(100.0),
                    n(period),
                    n(100.0),
                ],
            ),
            0.0,
        );
    }
    exact(
        dated(
            "AMORLINC",
            vec![n(100.0), n(45000.0), n(45180.0), n(0.0), n(0.0), n(100.0)],
        ),
        100.0,
    );
    exact(
        dated(
            "AMORLINC",
            vec![n(100.0), n(0.75), n(0.5), n(0.0), n(100.0), n(0.1)],
        ),
        0.0,
    );
    error(
        dated(
            "AMORLINC",
            vec![
                n(100.0),
                n(-1.0),
                n(45180.0),
                n(0.0),
                n(0.0),
                n(0.1),
                calc_func::value::CalcValue::error(Div0),
            ],
        ),
        Num,
    );
    error(
        dated(
            "AMORLINC",
            vec![
                n(100.0),
                n(45000.0),
                n(45180.0),
                n(0.0),
                n(0.0),
                n(0.1),
                n(-0.5),
            ],
        ),
        Num,
    );
}

/// Excel20527: basis precedes date admission; serial zero is a valid settlement.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yielddisc_uses_security_day_counts_and_stored_operations() {
    exact(
        dated(
            "YIELDDISC",
            vec![n(0.0), n(365.0), n(95.0), n(100.0), n(0.0)],
        ),
        f64::from_bits(0x3faa_f286_bca1_af28),
    );
    exact(
        dated(
            "YIELDDISC",
            vec![
                n(10.0),
                n(7364.0),
                n(f64::from_bits(0x4014_0000_0000_0001)),
                n(0.5),
                n(1.0),
            ],
        ),
        f64::from_bits(0xbfa6_e2bf_b2fa_6b98),
    );
    error(
        dated(
            "YIELDDISC",
            vec![
                n(-1.0),
                n(365.0),
                n(95.0),
                n(100.0),
                calc_func::value::CalcValue::logical(true),
            ],
        ),
        Value,
    );
    error(
        dated(
            "YIELDDISC",
            vec![
                calc_func::value::CalcValue::error(Div0),
                n(365.0),
                n(95.0),
                n(100.0),
                n(-0.5),
            ],
        ),
        Num,
    );
}

/// Original corpus and independent adjacent-period/exponent controls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn period_parts_check_the_stored_zero_based_index() {
    for (per, periods) in [(378.0_f64.next_up(), 378.0), (378.0, 378.0_f64.next_down())] {
        exact(
            call(
                "IPMT",
                vec![
                    n(0.0878),
                    n(per),
                    n(periods),
                    n(-55838.87),
                    n(-4590.2),
                    n(0.0),
                ],
            ),
            f64::from_bits(0x4039_3817_fff2_4681),
        );
    }
    exact(
        call(
            "IPMT",
            vec![n(0.125), n(2.125), n(2.0), n(1000.0), n(0.0), n(0.0)],
        ),
        f64::from_bits(0xc04d_2984_199b_6e05),
    );
    exact(
        call(
            "IPMT",
            vec![n(0.125), n(1.0), n(2.0_f64.powi(-60)), n(1000.0)],
        ),
        0.0,
    );
    error(
        call(
            "IPMT",
            vec![
                n(0.125),
                n(18014398509481984.0),
                n(18014398509481984.0),
                n(1000.0),
            ],
        ),
        Num,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn positive_period_parts_use_the_shared_pmt_logarithm_above_half() {
    exact(
        call(
            "IPMT",
            vec![n(1.0), n(378.0), n(378.0), n(-55838.87), n(-4590.2), n(0.0)],
        ),
        f64::from_bits(0x40d9_0615_70a3_d70a),
    );
}

/// Excel20527 paired parts keep the total-balance quotient before adding fv.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn period_parts_keep_the_discounted_total_balance() {
    for (name, timing, expected) in [
        ("IPMT", 0.0, 0xbfda_596f_c0e4_bab3),
        ("IPMT", 1.0, 0xbfd3_29c5_a38f_136c),
        ("PPMT", 0.0, 0xbf61_112c_3776_74d1),
    ] {
        exact(
            call(
                name,
                vec![n(0.375), n(2.5), n(17.0), n(1.1), n(-0.33), n(timing)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Independent Excel20527 scalar readings: invalid numeric dates are NUM.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yield_rejects_invalid_numeric_dates_as_num() {
    for slot in 0..2 {
        for date in [-1.0, 0.0, 0.5, 2958466.0] {
            let mut args = [39493.0, 42689.0, 0.0575, 95.04287, 100.0, 2.0, 0.0];
            args[slot] = date;
            error(dated("YIELD", args.into_iter().map(n).collect()), Num);
        }
    }
}

/// Excel 16.0.20625 checks each duration date before reading later arguments.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn duration_checks_numeric_dates_before_later_arguments() {
    for function in ["DURATION", "MDURATION"] {
        for slot in 0..2 {
            for (serial, with_invalid_basis) in [
                (-1.0, Num), (-0.5, Num), (0.0, Value), (0.5, Value), (2_958_466.0, Num),
            ] {
                let mut args = vec![n(45_000.0), n(46_000.0), n(0.04), n(0.05), n(2.0)];
                args[slot] = n(serial);
                error(dated(function, args.clone()), Num);
                args.push(t("x"));
                error(dated(function, args), with_invalid_basis);
            }
        }
    }
}

/// Typed Excel 16.0.20625 controls for the shared bond duration arguments.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn duration_rejects_logical_arguments_and_checks_frequency_before_basis() {
    for function in ["DURATION", "MDURATION"] {
        let ordinary = vec![n(45_000.0), n(46_000.0), n(0.04), n(0.05), n(2.0), n(0.0)];
        for slot in 0..ordinary.len() {
            let mut args = ordinary.clone();
            args[slot] = b(true);
            error(dated(function, args), Value);
        }
        let mut args = ordinary;
        args[4] = n(0.9);
        args[5] = t("x");
        error(dated(function, args), Num);
    }
}

/// Excel 16.0.20625 reports out-of-range PRICE dates as #NUM! with or without a basis.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn price_checks_date_domain_and_rejects_logical_frequency() {
    for slot in 0..2 {
        for serial in [-1.0, -0.5, 0.0, 0.5, 2_958_466.0] {
            let mut args = vec![n(45_000.0), n(46_000.0), n(0.04), n(0.05), n(100.0), n(2.0)];
            args[slot] = n(serial);
            error(dated("PRICE", args.clone()), Num);
            args.push(n(0.0));
            error(dated("PRICE", args), Num);
        }
    }
    error(
        dated("PRICE", vec![n(-1.0), n(46_000.0), n(0.04), n(0.05), n(100.0), n(2.0), t("x")]),
        Value,
    );
    error(
        dated("PRICE", vec![t("x"), n(46_000.0), n(0.04), n(0.05), n(100.0), n(2.0), n(-1.0)]),
        Num,
    );
    error(
        dated("PRICE", vec![n(46_000.0), n(45_000.0), n(-0.1), n(0.05), n(100.0), b(false)]),
        Value,
    );
}

/// Original corpus date-zero and adjacent-date failures, confirmed on Excel20527.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn oddfyield_rejects_zero_dates_and_an_unaligned_first_coupon() {
    let base = [
        39763.0, 44256.0, 39736.0, 39873.0, 0.0575, 84.5, 100.0, 2.0, 0.0,
    ];
    for slot in 0..4 {
        let mut args = base;
        args[slot] = 0.0;
        error(dated("ODDFYIELD", args.into_iter().map(n).collect()), Num);
    }
    for (slot, date) in [
        (1, 44255.0),
        (1, 44257.0),
        (3, 39872.0),
        (3, 39874.0),
        (1, 39873.0),
    ] {
        let mut args = base;
        args[slot] = date;
        error(dated("ODDFYIELD", args.into_iter().map(n).collect()), Num);
    }
}

/// Excel20527 paired ranges: beginning-period one contributes zero interest.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumipmt_omits_the_first_beginning_payment_from_its_finish() {
    for (present_value, end, expected) in [
        (0x3e0f_3fff_ffff_ffffu64, 2.0, 0xbd6b_5494_92e4_5a80),
        (0x3e0f_3fff_ffff_ffff, 3.0, 0xbd79_6249_6ee8_e400),
        (0x3e0f_4000_0000_0000, 2.0, 0xbd6b_5494_92e4_5a80),
    ] {
        exact(
            call(
                "CUMIPMT",
                vec![
                    n(1.0 / 1024.0),
                    n(8.0),
                    n(f64::from_bits(present_value)),
                    n(1.0),
                    n(end),
                    n(1.0),
                ],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Excel20527 accepts exactly zero and one for the cumulative payment type.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumulative_payment_type_requires_exact_zero_or_one() {
    for function in ["CUMPRINC", "CUMIPMT"] {
        for timing in [
            -1e-13,
            1e-13,
            1.0_f64.next_down(),
            1.0_f64.next_up(),
            1.0 + 1e-13,
        ] {
            error(
                call(
                    function,
                    vec![n(0.01), n(12.0), n(100.0), n(2.0), n(4.0), n(timing)],
                ),
                Num,
            );
        }
        for timing in [0.0, 1.0] {
            assert!(
                number(call(
                    function,
                    vec![n(0.01), n(12.0), n(100.0), n(2.0), n(4.0), n(timing)]
                ))
                .is_finite()
            );
        }
    }
}

/// R15 tiny-rate ranges and fresh Excel20527 principal-product controls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumulative_spans_keep_their_pv_and_timing_stores() {
    for (timing, principal) in [(0.0, 0xbff6a0ea0ea0ea0d), (1.0, 0xbfe9dc79354a300f)] {
        exact(
            call("CUMPRINC", vec![n(0.75), n(1000.0), n(3.3), n(1000.0), n(1000.0), n(timing)]),
            f64::from_bits(principal),
        );
    }
    let rate = f64::from_bits(0x3e40b25c74007082);
    let present = f64::from_bits(0x3fefcf6de32210e3);
    for (start, end, timing, principal, interest) in [
        (1.0, 180.0, 0.0, 0xbfdfcf6c6daf27cf, 0xbeb189afcb440000),
        (1.0, 180.0, 1.0, 0xbfdfcf6c71d5692d, 0xbeb1687dbfa00000),
        (181.0, 360.0, 0.0, 0xbfdfcf6f5894f9f2, 0xbe9778620ae00000),
        (181.0, 360.0, 1.0, 0xbfdfcf6f546eb898, 0xbe97786207d00000),
    ] {
        let args = vec![n(rate), n(360.0), n(present), n(start), n(end), n(timing)];
        exact(call("CUMPRINC", args.clone()), f64::from_bits(principal));
        exact(call("CUMIPMT", args), f64::from_bits(interest));
    }
}

/// Fresh Excel20527 fractional bounds and an underflowed principal publication.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumulative_spans_keep_whole_period_bounds_and_zero_publication() {
    for (bits, principal, interest) in [
        (
            [0x40011166c0ed24c4, 0x4054400000000000, 0x409251066ba533cc,
             0x3ff4000000000000, 0x4033000000000000, 0x0000000000000000],
            0xba305f1ae28d6593, 0xc0e5fb42dbe96fa2,
        ),
        (
            [0x40011166c0ed24c4, 0x4054400000000000, 0x409251066ba533cc,
             0x3ff4000000000000, 0x4033000000000000, 0x3ff0000000000000],
            0xba14e61159989828, 0xc0cc0f5cec09e46b,
        ),
        (
            [0x3fff845d0872b13d, 0x408bf00000000000, 0x40dc5c1febdbadc9,
             0x4062a00000000000, 0x4066400000000000, 0x0000000000000000],
            0x0000000000000000, 0xc13a2fa48d2cfa6a,
        ),
    ] {
        let args: Vec<_> = bits.into_iter().map(|b| n(f64::from_bits(b))).collect();
        exact(call("CUMPRINC", args.clone()), f64::from_bits(principal));
        exact(call("CUMIPMT", args), f64::from_bits(interest));
    }
}

/// Excel20527 paired end/beginning calls, including a fractional period.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beginning_interest_uses_the_stored_period_component() {
    for (args, interest) in [
        ([0.125, 2.0, 12.0, 1.0, 0.0, 1.0], 0xbfbb_4d17_6eb7_88eb),
        ([0.375, 2.5, 17.0, 1.1, 0.0, 1.0], 0xbfd3_25bb_416d_4ef3),
    ] {
        exact(
            call("IPMT", args.into_iter().map(n).collect()),
            f64::from_bits(interest),
        );
    }
}

/// Fresh Excel20527 pairs distinguish the principal component's timing finish.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beginning_principal_uses_the_stored_period_component() {
    for (args, principal) in [
        ([0.007, 2.5, 5.0, 1.25, 0.0, 1.0], 0xbfcf_aa56_09e2_3691),
        ([0.007, 4.0, 5.0, 1.25, 0.0, 1.0], 0xbfcf_ff99_f535_783c),
        ([0.007, 5.0, 5.0, 1.25, 0.875, 1.0], 0xbfdb_6399_e952_c5ad),
        ([0.03125, 4.0, 5.0, 1.25, 0.875, 1.0], 0xbfdb_2c9c_6def_43b1),
        ([0.1875, 2.5, 5.0, 1.25, 0.875, 1.0], 0xbfd4_6954_933a_ea24),
    ] {
        exact(
            call("PPMT", args.into_iter().map(n).collect()),
            f64::from_bits(principal),
        );
    }
}

/// Original Excel20430 Value2 readings, cache/oracle-20430/COUPDAYS.jsonl.
/// All expectations below are retained observations; the full bank supplies
/// coverage of the other calendar intervals and domain cases.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_actual_actual_uses_its_recorded_calendar_interval() {
    for (settlement, maturity, frequency, days) in [
        (35748.0, 35976.0, 2.0, 183.0), // oc2841: June maturity.
        (36452.0, 36891.0, 4.0, 91.0),  // oc2523: December maturity.
        (36812.0, 47907.0, 4.0, 92.0),  // oc1269: February maturity.
        (37015.0, 38137.0, 4.0, 89.0),  // oc2222: short February.
        (38044.0, 38411.0, 2.0, 184.0), // oc1015: leap February.
        (34911.0, 35216.0, 2.0, 183.0), // original preserved month-end control.
    ] {
        exact(
            dated(
                "COUPDAYS",
                vec![n(settlement), n(maturity), n(frequency), n(1.0)],
            ),
            days,
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_value_of_money() {
    close(
        call("PMT", vec![n(0.08 / 12.0), n(10.0), n(10000.0)]),
        -1037.032089,
        1e-9,
    );
    close(
        call(
            "PMT",
            vec![n(0.06 / 12.0), n(18.0 * 12.0), n(0.0), n(50000.0)],
        ),
        -129.0811609,
        1e-9,
    );
    close(
        call(
            "PV",
            vec![n(0.08 / 12.0), n(240.0), n(500.0), n(0.0), n(0.0)],
        ),
        -59777.14585,
        1e-9,
    );
    close(
        call(
            "FV",
            vec![n(0.06 / 12.0), n(10.0), n(-200.0), n(-500.0), n(1.0)],
        ),
        2581.403374,
        1e-9,
    );
    close(
        call("FV", vec![n(0.12 / 12.0), n(12.0), n(-1000.0)]),
        12682.50301,
        1e-9,
    );
    close(
        call(
            "NPER",
            vec![n(0.12 / 12.0), n(-100.0), n(-1000.0), n(10000.0), n(1.0)],
        ),
        59.6738657,
        1e-8,
    );
    close(
        call("RATE", vec![n(48.0), n(-200.0), n(8000.0)]),
        0.00770147,
        1e-5,
    );
    close(
        call("IPMT", vec![n(0.1 / 12.0), n(1.0), n(36.0), n(8000.0)]),
        -66.66666667,
        1e-9,
    );
    close(
        call("PPMT", vec![n(0.1 / 12.0), n(1.0), n(24.0), n(2000.0)]),
        -75.62318601,
        1e-9,
    );
    close(
        call("ISPMT", vec![n(0.1 / 12.0), n(1.0), n(36.0), n(8000000.0)]),
        -64814.8148,
        1e-9,
    );
    close(
        call("PDURATION", vec![n(0.025), n(2000.0), n(2200.0)]),
        3.859866163,
        1e-9,
    );
    close(
        call("RRI", vec![n(96.0), n(10000.0), n(11000.0)]),
        0.0009933,
        1e-4,
    );
    close(call("NOMINAL", vec![n(0.053543), n(4.0)]), 0.05250032, 1e-7);
    close(call("EFFECT", vec![n(0.0525), n(4.0)]), 0.053542667, 1e-8);
    // The payment type is any nonzero number; an omitted fv is 0.
    close(
        call("PMT", vec![n(0.01), n(12.0), n(1000.0), missing(), n(1.0)]),
        -87.96909770,
        1e-9,
    );
    assert_excel_capture(
        call("NOMINAL", vec![n(0.0), n(4.0)]),
        include_bytes!("captures/catalogue/sections/f3_financial.capture.json"),
        "f3_financial",
        13,
        4,
    );
    error(call("PDURATION", vec![n(0.0), n(1.0), n(2.0)]), Num);
    assert_excel_capture(
        call("PMT", vec![n(0.1), n(0.0), n(1000.0)]),
        include_bytes!("captures/catalogue/sections/f3_financial.capture.json"),
        "f3_financial",
        2,
        4,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pduration_rounded_growth_base_controls_division_by_zero() {
    // Excel 16.0.20625 Value2, dc-j9k.396: the addition first rounds
    // at extended precision, then stores a binary64 growth base.
    for rate in [0x3c60000000000000, 0x3ca0020000000000] {
        let rate = n(f64::from_bits(rate));
        for future_value in [0.125, 5.0] {
            error(
                call("PDURATION", vec![rate.clone(), n(5.0), n(future_value)]),
                Div0,
            );
        }
    }
    exact(
        call(
            "PDURATION",
            vec![n(f64::from_bits(0x3ca0020000000001)), n(5.0), n(0.125)],
        ),
        f64::from_bits(0xc34d82d33b32720d),
    );
}

/// Original R31 scalar Excel16.0.20527 replies and exact operand readbacks:
/// DnaCalc-Research/evidence/round31, annuity reciprocal-domain studies.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn annuity_beginning_reciprocal_pole_keeps_first_interest_zero() {
    let rate = f64::from_bits(0xbfefffffffffffff);
    for (periods, present, future) in [(1.0, 3.7, -3.7), (17.0, 3.7, 0.0), (2.0, 0.0, 3.7)] {
        error(
            call(
                "PMT",
                vec![n(rate), n(periods), n(present), n(future), n(1.0)],
            ),
            Num,
        );
    }
    for rate in [rate, -1.0, -1.25, -2.0] {
        exact(
            call(
                "IPMT",
                vec![n(rate), n(1.0), n(17.0), n(3.7), n(0.9), n(1.0)],
            ),
            0.0,
        );
    }
    error(
        call(
            "PPMT",
            vec![n(rate), n(1.0), n(17.0), n(3.7), n(0.9), n(1.0)],
        ),
        Num,
    );
    error(
        call(
            "IPMT",
            vec![n(rate), n(2.0), n(17.0), n(3.7), n(0.9), n(1.0)],
        ),
        Num,
    );
    // R34 fresh Value2 readings correct the old unmeasured nper=0.5
    // range assumption: zero-based period0 is admitted, before the pole.
    exact(
        call(
            "IPMT",
            vec![n(rate), n(1.0), n(0.5), n(3.7), n(0.9), n(1.0)],
        ),
        0.0,
    );
    error(
        call(
            "IPMT",
            vec![n(rate), n(1.0), n(0.0), n(3.7), n(0.9), n(1.0)],
        ),
        Num,
    );
    error(
        call(
            "IPMT",
            vec![n(rate), n(0.5), n(17.0), n(3.7), n(0.9), n(1.0)],
        ),
        Num,
    );
    // Original R31 overflow readings; the second rate has no timing-coefficient pole.
    for rate in [rate, f64::from_bits(0xbfeffffffffffffe)] {
        error(
            call("PMT", vec![n(rate), n(97.0), n(3.7), n(0.9), n(0.0)]),
            Num,
        );
        error(
            call("PMT", vec![n(rate), n(97.0), n(3.7), n(0.9), n(1.0)]),
            Num,
        );
        exact(
            call(
                "IPMT",
                vec![n(rate), n(1.0), n(97.0), n(3.7), n(0.9), n(1.0)],
            ),
            0.0,
        );
        error(
            call(
                "IPMT",
                vec![n(rate), n(2.0), n(97.0), n(3.7), n(0.9), n(1.0)],
            ),
            Num,
        );
        error(
            call(
                "PPMT",
                vec![n(rate), n(1.0), n(97.0), n(3.7), n(0.9), n(1.0)],
            ),
            Num,
        );
    }
}

/// Original R29 Excel20527 final-product discriminants, independently replayed
/// with the R31 negative-rate denominator constraints. Expectations are unchanged.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn negative_pmt_final_product_stores_from_pc64() {
    let rate = f64::from_bits(0xbf647ae147ae147b);
    for (present, expected) in [
        (0x4057f34535865460, 0xc057e3f13230dfb0),
        (0x3f97ea772967735f, 0xbf97db28c8a91cb0),
    ] {
        exact(
            call(
                "PMT",
                vec![n(rate), n(1.0), n(f64::from_bits(present)), n(0.0), n(0.0)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Original negative-rate PMT calls retained from R29, including nonzero fv.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn negative_pmt_uses_the_stored_future_balance_fold() {
    let rate = f64::from_bits(0xbf647ae147ae147b);
    for (periods, present, future, expected) in [
        (1.0, 1.0, 0.7, 0xbffb28f5c28f5c2a),
        (1.0, 1000.0, -700.0, 0xc072980000000000),
        (12.0, 0.0, 1.1, 0xbfb7ca846ef1e0f1),
    ] {
        exact(
            call(
                "PMT",
                vec![n(rate), n(periods), n(present), n(future), n(0.0)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Original R31 Excel20527 beginning-payment product ties and a negative-period control.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn negative_pmt_due_uses_the_stored_reciprocal_coefficient() {
    let rate = f64::from_bits(0xbf647ae147ae147b);
    for (periods, present, expected) in [
        (1.0, 0x4067fcf842776dad, 0xc067fcf842776dae),
        (1.0, 0x407a8c08866060be, 0xc07a8c08866060be),
        (-12.0, 0x40fe848000000000, 0x40c4ad91fae1ab02),
    ] {
        exact(
            call(
                "PMT",
                vec![
                    n(rate),
                    n(periods),
                    n(f64::from_bits(present)),
                    n(0.0),
                    n(1.0),
                ],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-d7zbn. The second rate in the
/// secant search is -1.0005, so the growth base crosses zero. The two
/// reciprocal ties change the odd-root decision in opposite directions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_store_the_odd_root_degree() {
    let fv = |t| call("FV", vec![n(-3.25), n(t), n(-0.75), n(1.0), n(0.0)]);
    let rate = |t| call("RATE", vec![n(t), n(0.0), n(1e-8), n(-9.99999e-9), n(0.0), n(-0.9995)]);
    let admit = f64::from_bits(0xbe06_4fc8_d536_c8c7);
    let reject = f64::from_bits(0x3e10_b2a4_855e_9c81);
    exact(fv(admit), f64::from_bits(0x3ff7_6276_2735_eca8));
    exact(rate(admit), f64::from_bits(0xbfef_fbe7_6d15_619c));
    error(fv(reject), Num);
    error(rate(reject), Num);
    error(rate(-1.0 / 2_147_483_647.0), Num);
}

/// R31 Excel20527 isolated present-value product tie; independently pinned public growth.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_stores_present_value_product_from_pc64() {
    exact(
        call(
            "FV",
            vec![
                n(f64::from_bits(0x3f647ae147ae147b)),
                n(1.0),
                n(0.0),
                n(f64::from_bits(0x4010819e79e17e8b)),
                n(0.0),
            ],
        ),
        f64::from_bits(0xc0108c2edf4e37d2),
    );
}

/// R31 Excel20527 isolated payment product tie; independently pinned public annuity term.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_stores_payment_product_from_pc64() {
    exact(
        call(
            "FV",
            vec![
                n(f64::from_bits(0x3f647ae147ae147b)),
                n(1.0),
                n(f64::from_bits(0x3fa06aabd519a85c)),
                n(0.0),
                n(0.0),
            ],
        ),
        f64::from_bits(0xbfa06aabd519a7fa),
    );
}

/// R31 Excel20527 final-addition tie with two independently measured nonzero products.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_stores_final_sum_from_pc64() {
    exact(
        call(
            "FV",
            vec![
                n(f64::from_bits(0x3f647ae147ae147b)),
                n(1.0),
                n(f64::from_bits(0x3ca0000000000020)),
                n(1.1),
                n(0.0),
            ],
        ),
        f64::from_bits(0xbff1a4dd2f1a9fc0),
    );
}

/// R31 paired unit end/beginning FV calls distinguish the timing order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_uses_divide_before_timing() {
    exact(
        call("FV", vec![n(0.03), n(2.0), n(-1.0), n(0.0), n(1.0)]),
        f64::from_bits(0x4000ba29c779a6b2),
    );
}

/// R31 original unit end-term division tie, selected before its Excel answer.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_uses_stored_end_term_quotient() {
    exact(
        call(
            "FV",
            vec![
                n(f64::from_bits(0x3eb008961cf6a1dd)),
                n(1.0),
                n(-1.0),
                n(0.0),
                n(0.0),
            ],
        ),
        f64::from_bits(0x3feffffffff2c360),
    );
}

/// R31 original timing-product tie, with its end term independently observed.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_uses_stored_beginning_term_product() {
    exact(
        call(
            "FV",
            vec![
                n(f64::from_bits(0x3eb64f406c5800f3)),
                n(1.0),
                n(-1.0),
                n(0.0),
                n(1.0),
            ],
        ),
        f64::from_bits(0x3ff0000164f9c2e2),
    );
}

/// Excel20527 live unit and cancellation controls around the R15 rate's
/// addition tie. Both the growth base and the beginning-payment factor store
/// 1+rate from PC64; the latter is independently exposed by the unit payments.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beginning_payment_factor_stores_one_plus_rate_from_pc64() {
    for (rate, periods, payment, present, expected) in [
        (0x3e40b25c74007080, 1.0, -1.0, 0.0, 0x3feffffffc81350f),
        (0x3e40b25c74007080, 17.0, -1.0, 0.0, 0x403100000df461b8),
        (0x3e40b25c74007080, 360.0, -1.0, 0.0, 0x407680020a043c91),
        (0x3e40b25c74007082, 1.0, -1.0, 0.0, 0x3feffffffc81350b),
        (0x3e40b25c74007082, 17.0, -1.0, 0.0, 0x403100000df461b6),
        (0x3e40b25c74007082, 360.0, -1.0, 0.0, 0x407680020a043c8e),
        (
            0x3e40b25c74007082,
            360.0,
            f64::from_bits(0xbf669ee41f420675),
            f64::from_bits(0x3fefcf6de32210e3),
            0xbe55e7267e000000,
        ),
        (0x3e40b25c74007084, 360.0, -1.0, 0.0, 0x407680020a043c8b),
    ] {
        exact(
            call(
                "FV",
                vec![n(f64::from_bits(rate)), n(periods), n(payment), n(present), n(1.0)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// The same measured timing factor feeds RATE's secant objective. End-payment
/// controls and a distant guess retain their independently recorded answers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_uses_the_stored_beginning_payment_factor() {
    let rate = f64::from_bits(0x3e40b25c74007082);
    let present = f64::from_bits(0x3fefcf6de32210e3);
    for (payment, timing, guess, expected) in [
        (0xbf669ee422356844, 0.0, rate, 0x3e40aaaa1045654e),
        (0xbf669ee422356844, 0.0, 0.1, 0x3e408a8c09f4795f),
        (0xbf669ee41f420675, 1.0, rate, 0x3e40e5b6c222d6b9),
        (0xbf669ee41f420675, 1.0, 0.1, 0x3e40bb0c97e1246d),
    ] {
        exact(
            call(
                "RATE",
                vec![n(360.0), n(f64::from_bits(payment)), n(present), n(0.0), n(timing), n(guess)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// R31 original small-rate controls retain Excel's measured cancellation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_distinguishes_exact_zero_from_small_rates() {
    exact(
        call(
            "FV",
            vec![
                n(f64::from_bits(0x3ca0000000000000)),
                n(1.0),
                n(-1.0),
                n(0.0),
                n(0.0),
            ],
        ),
        0.0,
    );
    exact(
        call(
            "FV",
            vec![
                n(f64::from_bits(0x3d70000000000000)),
                n(1.0),
                n(-1.0),
                n(0.0),
                n(1.0),
            ],
        ),
        f64::from_bits(0x3ff0000000001000),
    );
}

/// R31 unit-growth base tie and the unchanged R15 original multi-period growth.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_stores_the_growth_base_before_power() {
    for (rate, periods, expected) in [
        (0xbeb6f548e794006e, 1.0, 0x3feffffd2156e30e),
        (
            0x3e40b25c74007082,
            f64::from_bits(0x4076700000000000),
            0x3ff00002ed44382c,
        ),
    ] {
        exact(
            call(
                "FV",
                vec![n(f64::from_bits(rate)), n(periods), n(0.0), n(-1.0), n(0.0)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Excel 20527 reads matrices row by row, including cells reached through a range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn irr_reads_rectangular_cashflows_in_row_major_order() {
    let numbers = arr(vec![vec![-16.0, 8.0, 16.0], vec![32.0, 32.0, 64.0]]);
    exact(call("IRR", vec![numbers, n(1.0)]), 1.0);
    let mixed = arr_values(vec![
        vec![n(-16.0), t("skip"), n(8.0), b(true)],
        vec![n(16.0), n(32.0), n(32.0), n(64.0)],
    ]);
    exact(call("IRR", vec![mixed, n(1.0)]), 1.0);
    let with_error = arr_values(vec![
        vec![n(-16.0), e(NA), n(8.0)],
        vec![n(16.0), n(32.0), n(64.0)],
    ]);
    error(call("IRR", vec![with_error, n(1.0)]), Value);

    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![n(-16.0), n(16.0)]);
    sheet.column(2, 2, vec![n(32.0)]);
    sheet.column(1, 3, vec![n(8.0), n(32.0)]);
    sheet.column(2, 4, vec![n(64.0)]);
    let range = sheet.area(1, 1, 2, 4);
    exact(call_on(&mut sheet, "IRR", vec![range, n(1.0)]), 1.0);
    sheet.column(1, 2, vec![e(NA)]);
    let range = sheet.area(1, 1, 2, 4);
    error(call_on(&mut sheet, "IRR", vec![range, n(1.0)]), Value);
}

/// Excel 16.0 build 20228, answers-irr-exact-graph-discovery-20260809.json,
/// d16-root / d16-far_p010 and d11-root. These run through the application call path.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn irr_near_zero_plateau_terminates_and_nonconvergence_is_num() {
    let flows = col(&[-1000.0, 999.999999, 1.1e-5]);
    for guess in [f64::from_bits(0x3e45798eddbe9730), 0.1] {
        exact(
            call("IRR", vec![flows.clone(), n(guess)]),
            f64::from_bits(0x3e45798ee0000000),
        );
    }
    error(
        call(
            "IRR",
            vec![
                col(&[
                    f64::from_bits(0xdf138d352e5096af),
                    f64::from_bits(0x5eef485516e7577f),
                    f64::from_bits(0x5ef7763fd12d819f),
                    f64::from_bits(0x5f0b5f4a740a6c8f),
                ]),
                n(f64::from_bits(0x3fb4413a15562ce0)),
            ],
        ),
        Num,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cash_flows() {
    let mut sheet = Sheet::new();
    sheet.column(
        1,
        1,
        vec![
            n(-10000.0),
            n(3000.0),
            n(4200.0),
            n(6800.0),
            t("x"),
            b(true),
        ],
    );
    let range = sheet.area(1, 1, 6, 1);
    close(
        call(
            "NPV",
            vec![n(0.1), n(-10000.0), n(3000.0), n(4200.0), n(6800.0)],
        ),
        1188.443412,
        1e-9,
    );
    // A reference's text and logicals are skipped; direct arguments are coerced.
    close(
        call_on(&mut sheet, "NPV", vec![n(0.1), range]),
        1188.443412,
        1e-9,
    );
    close(
        call(
            "MIRR",
            vec![
                col(&[-120000.0, 39000.0, 30000.0, 21000.0, 37000.0, 46000.0]),
                n(0.1),
                n(0.12),
            ],
        ),
        0.126094,
        1e-5,
    );
    close(
        call("FVSCHEDULE", vec![n(1.0), arr(vec![vec![0.09, 0.11, 0.1]])]),
        1.33089,
        1e-12,
    );
    close(
        call(
            "IRR",
            vec![col(&[
                -70000.0, 12000.0, 15000.0, 18000.0, 21000.0, 26000.0,
            ])],
        ),
        0.086630948,
        1e-7,
    );
    close(
        call("IRR", vec![col(&[-70000.0, 12000.0, 15000.0]), n(-0.1)]),
        -0.443506941,
        1e-7,
    );
    error(call("IRR", vec![col(&[1.0, 2.0])]), Num);
    let values = col(&[-10000.0, 2750.0, 4250.0, 3250.0, 2750.0]);
    let dates = col(&[39448.0, 39508.0, 39751.0, 39859.0, 39904.0]);
    close(
        call("XNPV", vec![n(0.09), values.clone(), dates.clone()]),
        2086.647602,
        1e-9,
    );
    close(
        call("XIRR", vec![values.clone(), dates.clone()]),
        0.373362535,
        1e-7,
    );
    error(
        call("XNPV", vec![n(0.09), values, col(&[39448.0, 39508.0])]),
        Num,
    );
    close(
        call(
            "CUMIPMT",
            vec![
                n(0.09 / 12.0),
                n(360.0),
                n(125000.0),
                n(13.0),
                n(24.0),
                n(0.0),
            ],
        ),
        -11135.23213,
        1e-9,
    );
    close(
        call(
            "CUMPRINC",
            vec![
                n(0.09 / 12.0),
                n(360.0),
                n(125000.0),
                n(13.0),
                n(24.0),
                n(0.0),
            ],
        ),
        -934.1071234,
        1e-9,
    );
    error(
        call(
            "CUMIPMT",
            vec![
                n(0.09 / 12.0),
                n(360.0),
                n(125000.0),
                n(13.0),
                n(24.0),
                n(2.0),
            ],
        ),
        Num,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn depreciation() {
    assert_excel_capture(
        call("SLN", vec![n(30000.0), n(7500.0), n(10.0)]),
        include_bytes!("captures/catalogue/sections/prefix_metadata.capture.json"),
        "prefix_metadata",
        388,
        1,
    );
    error(call("SLN", vec![n(30000.0), n(7500.0), n(0.0)]), Div0);
    close(
        call("SYD", vec![n(30000.0), n(7500.0), n(10.0), n(1.0)]),
        4090.909091,
        1e-9,
    );
    close(
        call(
            "DB",
            vec![n(1000000.0), n(100000.0), n(6.0), n(1.0), n(7.0)],
        ),
        186083.3333,
        1e-9,
    );
    close(
        call(
            "DB",
            vec![n(1000000.0), n(100000.0), n(6.0), n(7.0), n(7.0)],
        ),
        15845.10,
        1e-6,
    );
    close(
        call("DDB", vec![n(2400.0), n(300.0), n(3650.0), n(1.0)]),
        1.315068493,
        1e-9,
    );
    close(
        call("DDB", vec![n(2400.0), n(300.0), n(10.0), n(2.0)]),
        384.0,
        1e-12,
    );
    close(
        call("VDB", vec![n(2400.0), n(300.0), n(3650.0), n(0.0), n(1.0)]),
        1.315068493,
        1e-9,
    );
    close(
        call(
            "VDB",
            vec![n(2400.0), n(300.0), n(120.0), n(6.0), n(18.0), n(1.5)],
        ),
        311.81,
        1e-4,
    );
    close(
        call("VDB", vec![n(2400.0), n(300.0), n(120.0), n(6.0), n(18.0)]),
        396.31,
        1e-5,
    );
}

/// Excel 16.0.20625.20206, dc-y4ahp. These differences lie just past a
/// binary64 midpoint. The x87 rounds to the midpoint, then the store rounds
/// to even. Both long intervals switch to straight-line depreciation at once.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vdb_stores_the_available_amount_and_interval_before_scaling() {
    let salvage = f64::from_bits(0x3c90_0080_0000_0000);
    let life = f64::from_bits(0x7e70_0000_0000_0000);
    exact(
        call("VDB", vec![n(1.0), n(salvage), n(life), n(0.0), n(1e300), n(0.25)]),
        f64::from_bits(0x3fb7_e43c_8800_759c),
    );
    let start = f64::from_bits(0x7b10_0040_0000_0000);
    exact(call("VDB", vec![n(life), n(0.0), n(life), n(start), n(life), n(0.25)]), life);
    exact(call("VDB", vec![n(4.0), n(salvage), n(2.0), n(1.0), n(2.0), n(1.5)]), 1.0);
    exact(call("VDB", vec![n(salvage), n(1.0), n(4.0), n(0.0), n(1.0), n(6.0)]), -1.0);
}

/// The same rounding applies to the fractional life and the absolute cursor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vdb_stores_the_period_cursor_and_remaining_life() {
    let start = f64::from_bits(0x3ca0_0080_0000_0000);
    exact(
        call("VDB", vec![n(1.0), n(0.0), n(1.5), n(start), n(0.5), n(1.0)]),
        f64::from_bits(0x3fd5_5555_5555_5554),
    );
    exact(
        call("VDB", vec![n(1.0), n(0.0), n(10.0), n(start), n(1.125), n(2.0)]),
        f64::from_bits(0x3fcc_28f5_c28f_5c2a),
    );
}

/// No-switch VDB shares DDB's salvage clipping and stores the unused tail
/// before subtracting it from one (Excel 16.0.20625.20206).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vdb_no_switch_stores_the_clip_and_unused_tail() {
    let tiny = f64::from_bits(0x3c90_0080_0000_0000);
    exact(call("DDB", vec![n(1.0), n(tiny), n(4.0), n(1.0), n(6.0)]), 1.0);
    exact(call("VDB", vec![n(1.0), n(tiny), n(4.0), n(0.0), n(1.0), n(6.0), b(true)]), 1.0);
    exact(call("VDB", vec![n(1.0), n(0.0), n(4.0), n(0.0), n(tiny), n(2.0), b(true)]), 0.0);
}

/// Excel 20625 stores each requested-period VDB book update with the same x87
/// subtraction used to advance to the start of the interval.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vdb_stores_requested_book_updates() {
    let inputs = [
        0x41c4_5912_098b_2e92,
        0x41a6_f655_ca7b_eb19,
        0x40c2_05ae_165d_240f,
        0x40a1_b3a2_5301_477c,
        0x40bf_dc11_ef1c_a3e0,
    ]
    .map(f64::from_bits);
    exact(call("VDB", inputs.into_iter().map(n).collect()), f64::from_bits(0x41aa_d7b3_9dea_adb3));
    let [cost, salvage, life, start, _] = inputs;
    exact(
        call("VDB", vec![n(cost), n(salvage), n(life), n(start), n(start + 3571.5)]),
        f64::from_bits(0x41aa_d730_911b_90b4),
    );
}

/// Excel 16.0.20625.20142, dc-j9k.818: the switched interval at the end of life
/// distinguishes a zero rate from declining balance when salvage covers the cost.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vdb_empty_final_interval_at_or_below_salvage() {
    let vdb = |cost, salvage, life, factor| {
        call("VDB", vec![n(cost), n(salvage), n(life), n(life), n(life), n(factor)])
    };
    exact(call("VDB", vec![n(2.0), n(10.0), n(1.0), n(1.0), n(1.0)]), 0.0);
    exact(vdb(0.0, 0.5, 1.0, 0.5), 0.0);
    exact(vdb(2.0, 10.0, 2.0, 1.0), 0.0);
    error(vdb(0.0, 0.5, 1.0, 0.0), Div0);
    error(vdb(2.0, 2.0, 1.0, 0.0), Div0);
    error(vdb(0.5, 0.0, 2.0, 2.0), Div0);
    error(vdb(2.0, 10.0, 1.5, f64::from_bits(0x0017_ffff_ffff_ffff)), Div0);
    exact(vdb(2.0, 10.0, 1.5, f64::from_bits(0x0018_0000_0000_0000)), 0.0);
}

/// Excel 16.0.20625 still evaluates the first year of a no-switch interval
/// with equal endpoints. A fractional endpoint can round the two parts differently.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vdb_no_switch_evaluates_equal_endpoints_dc_qig4i() {
    for (cost, salvage, factor, expected) in [
        (0x412a_5756_9a1f_03aa, 0x4125_ee87_4c57_4a94, 0x0010_0000_0000_0000, 0x8000_0000_0010_0000),
        (0x4103_a3b1_37cb_b7e3, 0x40ff_6c4e_bfac_596c, 0x4011_e817_d8b6_76bb, 0xbd80_0000_0000_0000),
    ] {
        let mut args = [f64::from_bits(cost), f64::from_bits(salvage), 0.2, 0.2, 0.2, f64::from_bits(factor)]
            .map(n).to_vec();
        args.push(b(true));
        exact(call("VDB", args), f64::from_bits(expected));
    }
    error(call("VDB", vec![n(1.7e308), n(1e308), n(1.0), n(0.0), n(0.0), n(9.0), b(true)]), Num);
}


#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amortisation_needs_the_date_system() {
    let args = || {
        vec![
            n(2400.0),
            n(39679.0),
            n(39813.0),
            n(300.0),
            n(1.0),
            n(0.15),
            n(1.0),
        ]
    };
    exact(dated("AMORDEGRC", args()), 776.0);
    exact(dated("AMORLINC", args()), 360.0);
    // Without a workbook date system the call is refused, not given a 1900-system answer.
    refused(call("AMORLINC", args()));
    // The same dates in a 1904 workbook are 1462 lower.
    let shifted = vec![
        n(2400.0),
        n(39679.0 - 1462.0),
        n(39813.0 - 1462.0),
        n(300.0),
        n(1.0),
        n(0.15),
        n(1.0),
    ];
    exact(
        call_in(
            &CalcEnvironment::dates(System1904),
            None,
            None,
            "AMORLINC",
            shifted,
        ),
        360.0,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dollar_fractions() {
    close(call("DOLLARDE", vec![n(1.02), n(16.0)]), 1.125, 1e-15);
    close(call("DOLLARDE", vec![n(1.1), n(32.0)]), 1.3125, 1e-15);
    close(call("DOLLARFR", vec![n(1.125), n(16.0)]), 1.02, 1e-15);
    close(call("DOLLARFR", vec![n(1.125), n(32.0)]), 1.04, 1e-15);
    // OxFunc: DOLLARDE(3.69, 10) keeps the fraction, as the denominator is a power of ten.
    close(call("DOLLARDE", vec![n(3.69), n(10.0)]), 3.69, 1e-15);
    assert_excel_capture(
        call("DOLLARDE", vec![n(1.02), n(0.0)]),
        include_bytes!("captures/catalogue/sections/f3_financial.capture.json"),
        "f3_financial",
        11,
        4,
    );
    assert_excel_capture(
        call("DOLLARDE", vec![n(1.02), n(-1.0)]),
        include_bytes!("captures/jnt/sections/jnt_text_formats.capture.json"),
        "jnt_text_formats",
        70,
        4,
    );
    assert_excel_capture(
        call("DOLLARDE", vec![b(true), n(16.0)]),
        include_bytes!("captures/catalogue/sections/f3_financial.capture.json"),
        "f3_financial",
        12,
        4,
    );
    error(call("DOLLARFR", vec![n(1.0), missing()]), NA);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn bonds_and_coupons() {
    close(
        dated(
            "PRICE",
            vec![
                n(39493.0),
                n(43054.0),
                n(0.0575),
                n(0.065),
                n(100.0),
                n(2.0),
                n(0.0),
            ],
        ),
        94.63436,
        1e-6,
    );
    close(
        dated(
            "YIELD",
            vec![
                n(39493.0),
                n(42689.0),
                n(0.0575),
                n(95.04287),
                n(100.0),
                n(2.0),
                n(0.0),
            ],
        ),
        0.065,
        1e-6,
    );
    let coupon = |name: &str| dated(name, vec![n(40568.0), n(40862.0), n(2.0), n(1.0)]);
    exact(coupon("COUPDAYBS"), 71.0);
    exact(coupon("COUPDAYS"), 181.0);
    exact(coupon("COUPDAYSNC"), 110.0);
    exact(coupon("COUPNCD"), 40678.0);
    exact(coupon("COUPNUM"), 2.0);
    exact(coupon("COUPPCD"), 40497.0);
    // In a 1904 workbook the dates, and the returned date, are 1462 lower.
    exact(
        call_in(
            &CalcEnvironment::dates(System1904),
            None,
            None,
            "COUPNCD",
            vec![n(40568.0 - 1462.0), n(40862.0 - 1462.0), n(2.0), n(1.0)],
        ),
        40678.0 - 1462.0,
    );
    refused(call(
        "COUPNUM",
        vec![n(40568.0), n(40862.0), n(2.0), n(1.0)],
    ));
    error(
        dated("COUPNUM", vec![n(40568.0), n(40862.0), n(3.0), n(1.0)]),
        Num,
    );
    error(
        dated("COUPNUM", vec![n(40862.0), n(40568.0), n(2.0), n(1.0)]),
        Num,
    );
    close(
        dated(
            "ACCRINT",
            vec![
                n(39508.0),
                n(39691.0),
                n(39569.0),
                n(0.1),
                n(1000.0),
                n(2.0),
                n(0.0),
            ],
        ),
        16.66666667,
        1e-9,
    );
    close(
        dated(
            "ACCRINTM",
            vec![n(39539.0), n(39614.0), n(0.1), n(1000.0), n(3.0)],
        ),
        20.54794521,
        1e-9,
    );
    close(
        dated(
            "PRICEMAT",
            vec![
                n(39493.0),
                n(39551.0),
                n(39397.0),
                n(0.061),
                n(0.061),
                n(0.0),
            ],
        ),
        99.98449888,
        1e-9,
    );
    close(
        dated(
            "YIELDMAT",
            vec![
                n(39522.0),
                n(39755.0),
                n(39394.0),
                n(0.0625),
                n(100.0123),
                n(0.0),
            ],
        ),
        0.060954,
        1e-5,
    );
    close(
        dated(
            "YIELDDISC",
            vec![n(39494.0), n(39508.0), n(99.795), n(100.0), n(2.0)],
        ),
        0.052823,
        1e-5,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn discounted_securities_and_bills() {
    close(
        dated(
            "PRICEDISC",
            vec![n(39494.0), n(39508.0), n(0.0525), n(100.0), n(2.0)],
        ),
        99.79583333,
        1e-9,
    );
    close(
        dated(
            "INTRATE",
            vec![n(39493.0), n(39583.0), n(1000000.0), n(1014420.0), n(2.0)],
        ),
        0.05768,
        1e-4,
    );
    close(
        dated(
            "RECEIVED",
            vec![n(39493.0), n(39583.0), n(1000000.0), n(0.0575), n(2.0)],
        ),
        1014584.654,
        1e-9,
    );
    close(
        dated(
            "DISC",
            vec![n(43282.0), n(54058.0), n(97.975), n(100.0), n(1.0)],
        ),
        0.000686,
        1e-2,
    );
    close(
        dated("TBILLPRICE", vec![n(39538.0), n(39600.0), n(0.09)]),
        98.45,
        1e-9,
    );
    close(
        dated("TBILLYIELD", vec![n(39538.0), n(39600.0), n(98.45)]),
        0.091417,
        1e-4,
    );
    close(
        dated("TBILLEQ", vec![n(39538.0), n(39600.0), n(0.0914)]),
        0.094151,
        1e-5,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_period_bonds() {
    close(
        dated(
            "ODDFPRICE",
            vec![
                n(39763.0),
                n(44256.0),
                n(39736.0),
                n(39873.0),
                n(0.0785),
                n(0.0625),
                n(100.0),
                n(2.0),
                n(1.0),
            ],
        ),
        113.597717,
        1e-8,
    );
    close(
        dated(
            "ODDFYIELD",
            vec![
                n(39763.0),
                n(44256.0),
                n(39736.0),
                n(39873.0),
                n(0.0575),
                n(84.5),
                n(100.0),
                n(2.0),
                n(0.0),
            ],
        ),
        0.0772,
        1e-3,
    );
    close(
        dated(
            "ODDLPRICE",
            vec![
                n(39485.0),
                n(39614.0),
                n(39370.0),
                n(0.0375),
                n(0.0405),
                n(100.0),
                n(2.0),
                n(0.0),
            ],
        ),
        99.87829,
        1e-7,
    );
    close(
        dated(
            "ODDLYIELD",
            vec![
                n(39558.0),
                n(39614.0),
                n(39440.0),
                n(0.0375),
                n(99.875),
                n(100.0),
                n(2.0),
                n(0.0),
            ],
        ),
        0.045192,
        1e-4,
    );
}

/// Recorded IRR discovery row d12-far_n025: a nonzero tiny derivative still polishes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn irr_polishes_cashflows_with_a_small_nonzero_derivative() {
    let flows = col(&[
        f64::from_bits(0xa0ca_2fe7_6a3f_9475),
        f64::from_bits(0x20aa_2fe7_6a3f_9475),
        f64::from_bits(0x20b1_0589_9ea9_53b2),
        f64::from_bits(0x20c1_ad22_9aea_ea9c),
    ]);
    exact(
        call("IRR", vec![flows, n(-0.25)]),
        f64::from_bits(0x3fb9_f899_7cbe_f010),
    );
}

/// Recorded interest-only balances avoid cancellation and do not depend on the period count.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pmt_equal_opposite_balances_are_interest_only() {
    // Excel build 20131, oc28619 and oc28633: the same balance at one and four periods.
    for periods in [1.0, 4.0] {
        exact(
            call(
                "PMT",
                vec![
                    n(f64::from_bits(0xbeb9_9d33_5565_e403)),
                    n(periods),
                    n(1.0),
                    n(-1.0),
                    n(0.0),
                ],
            ),
            f64::from_bits(0x3eb9_9d33_5565_e403),
        );
    }
    // oc14794 covers the discount arm; oc107780 distinguishes timing order.
    exact(
        call(
            "PMT",
            vec![
                n(f64::from_bits(0x3eb2_eee1_6da1_925e)),
                n(1.0),
                n(1.0),
                n(-1.0),
                n(0.0),
            ],
        ),
        f64::from_bits(0xbeb2_eee1_6da1_925e),
    );
    exact(
        call("PMT", vec![n(0.05), n(12.0), n(1.0), n(-1.0), n(1.0)]),
        f64::from_bits(0xbfa8_6186_1861_8618),
    );
    // R31 paired public calls: negative-rate cancellation keeps the measured
    // reciprocal coefficient rather than dividing the interest-only product.
    for periods in [1.0, -0.5] {
        exact(
            call(
                "PMT",
                vec![
                    n(f64::from_bits(0xbf7eb851eb851eb8)),
                    n(periods),
                    n(1.0),
                    n(-1.0),
                    n(1.0),
                ],
            ),
            f64::from_bits(0x3f7ef3bf843101ef),
        );
    }
}

/// Mathematical overflow controls, not additional Excel readings.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pmt_interest_only_keeps_a_finite_factored_payment() {
    let rate = f64::from_bits(0x7fe8_0458_d015_75b0);
    for periods in [1.0, 4.0] {
        // For beginning payments, MAX*rate/(1+rate) rounds to MAX: its
        // exact difference from MAX is less than two, far below half an ULP.
        exact(
            call(
                "PMT",
                vec![n(rate), n(periods), n(f64::MAX), n(-f64::MAX), n(1.0)],
            ),
            -f64::MAX,
        );
        // End payments have no timing divisor; this product really overflows.
        error(
            call(
                "PMT",
                vec![n(rate), n(periods), n(f64::MAX), n(-f64::MAX), n(0.0)],
            ),
            Num,
        );
    }
}

/// R29 Excel 16.0.20527 Value2 readings: a nonzero future balance and two
/// separately selected addition ties. Raw replies remain in the research
/// scalar-service lineage; the expected numbers are original observations.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pmt_nonzero_future_uses_the_stored_balance_quotient() {
    for (rate, pv, fv, expected) in [
        (
            0x3f64_7ae1_47ae_147b,
            0x3ff0_0000_0000_0000,
            0x3fe6_6666_6666_6666,
            0xbfc2_3491_be02_5d6a,
        ),
        (
            0x3fb9_9999_9999_999a,
            0x3f50_0000_0000_0000,
            0x3c00_0080_0000_0000,
            0xbf22_c923_eb4d_dc05,
        ),
        (
            0x3f64_7ae1_47ae_147b,
            0x3f4f_ffff_ffff_ffe0,
            0x3c50_0080_0000_0000,
            0xbf15_ae7c_7a58_50fe,
        ),
    ] {
        let got = number(call(
            "PMT",
            vec![
                n(f64::from_bits(rate)),
                n(12.0),
                n(f64::from_bits(pv)),
                n(f64::from_bits(fv)),
                n(0.0),
            ],
        ));
        assert_eq!(
            got.to_bits(),
            expected,
            "PMT rate={rate:016x} pv={pv:016x} fv={fv:016x}"
        );
    }
}

/// Original Excel 16.0.20527 type-one calls distinguish three reciprocal coefficient stores.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pmt_due_uses_the_stored_reciprocal_coefficient() {
    for (rate, expected) in [
        (0x3fd0_4b9d_e9ed_85c3, 0xbf9b_ce04_d2cc_9080),
        (0x3fb1_cbab_c116_1a68, 0xbf8e_0eda_e3fe_71d7),
        (0x3f48_2a5f_1634_106f, 0xbf85_6b81_0bc5_0955),
    ] {
        let got = number(call(
            "PMT",
            vec![n(f64::from_bits(rate)), n(12.0), n(0.125), n(0.0), n(1.0)],
        ));
        assert_eq!(got.to_bits(), expected, "PMT due rate={rate:016x}");
    }
}

/// Original Excel 16.0.20527 payments at the smallest normal and largest finite positive rates.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pmt_due_keeps_recorded_extreme_rate_payments() {
    for rate in [0x0010_0000_0000_0000, 0x7fef_ffff_ffff_ffff] {
        exact(
            call(
                "PMT",
                vec![n(f64::from_bits(rate)), n(1.0), n(1.0), n(0.0), n(1.0)],
            ),
            -1.0,
        );
    }
}

/// Recorded PMT stores in the exponential correction and timing division.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pmt_uses_recorded_exponential_and_timing_stores() {
    // Excel build 20131 PMT bank, oc72460 and oc36619: the growth arm's
    // first quotient is stored from PC64, with and without a future value.
    exact(
        call(
            "PMT",
            vec![n(f64::from_bits(0xbf4a_dfce_e2c3_cdfe)), n(96.0), n(97.0)],
        ),
        f64::from_bits(0xbfef_105d_90b7_fd3b),
    );
    exact(
        call(
            "PMT",
            vec![
                n(f64::from_bits(0xbf71_2e25_12f6_bd04)),
                n(360.0),
                n(1.0),
                n(1.0),
            ],
        ),
        f64::from_bits(0xbf7a_e23b_ddd2_dba3),
    );
    // oc1134: the discount arm stores the final PC64 product.
    exact(
        call(
            "PMT",
            vec![n(f64::from_bits(0x3eb6_b288_9103_0aed)), n(256.0), n(1.0)],
        ),
        f64::from_bits(0xbf70_00b6_4c87_af22),
    );
    // oc30542: negative growth uses the stored balance fold and reciprocal
    // timing coefficient. A stored product after division by (1+r) loses this bit.
    exact(
        call(
            "PMT",
            vec![
                n(f64::from_bits(0xbee8_ffdb_60af_1ab5)),
                n(192.0),
                n(1.0),
                n(-1000.0),
                n(1.0),
            ],
        ),
        f64::from_bits(0x4014_d624_c57a_7851),
    );
    exact(
        call(
            "PMT",
            vec![
                n(f64::from_bits(0x3e70000000000000)),
                n(f64::from_bits(0x4018000000000000)),
                n(f64::from_bits(0x3ff0000000000000)),
                n(f64::from_bits(0x0000000000000000)),
                n(f64::from_bits(0x0000000000000000)),
            ],
        ),
        f64::from_bits(0xbfc55555a000003d),
    );
    exact(
        call(
            "PMT",
            vec![
                n(f64::from_bits(0x3e70000000000000)),
                n(f64::from_bits(0x4018000000000000)),
                n(f64::from_bits(0x3ff0000000000001)),
                n(f64::from_bits(0x0000000000000000)),
                n(f64::from_bits(0x0000000000000000)),
            ],
        ),
        f64::from_bits(0xbfc55555a000003f),
    );
}

/// dc-j9k.12: Excel build 20131 PMT bank rows (fv 0, type 0) that need both the atanh-series
/// logarithm and the PC64-stored quotient of the discount arm. Each was one or two ulp off with
/// the correctly rounded log1p and the binary64 quotient.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pmt_uses_the_series_logarithm_and_the_stored_quotient() {
    let rows: [(u64, f64, f64, u64, &str); 7] = [
        (
            0x3ef1_f6d5_43a8_f0b6,
            12.0,
            7.0,
            0xbfe2_ab32_e63e_ff56,
            "oc44774",
        ),
        (
            0x3f70_2c2b_d194_957f,
            360.0,
            1.25,
            0xbf7a_abe5_e5af_6809,
            "oc54767",
        ),
        (
            0x3f9f_91a6_aa34_2d41,
            48.0,
            1.125,
            0xbfa7_2596_f5bd_c140,
            "oc59376",
        ),
        (
            0x3fc0_0000_0000_00ca,
            1.0,
            f64::from_bits(0x3ff0_0000_0000_0075),
            0xbff2_0000_0000_009d,
            "oc228468",
        ),
        (
            0xbed5_7366_5223_e778,
            2.0,
            1.0,
            0xbfdf_ffef_e974_2878,
            "oc8774",
        ),
        (
            0xbf50_1bd2_b1bd_4e4a,
            48.0,
            1.0,
            0xbf94_d2ca_f0b8_30ad,
            "oc11960",
        ),
        (
            0xbf51_1cc7_2ccd_c37f,
            1.0,
            13.0,
            0xc029_f90c_4f15_cc68,
            "oc72819",
        ),
    ];
    for (rate, periods, pv, expected, id) in rows {
        let got = number(call(
            "PMT",
            vec![n(f64::from_bits(rate)), n(periods), n(pv)],
        ));
        assert_eq!(got.to_bits(), expected, "{id}: got {got:e}");
    }
}

/// dc-j9k.12: catalogue oracle readings of IPMT and PPMT at the end of a period (sheet
/// dcj9k_annuity). Interest is -RN(RN(RN(q * em_m) - RN(fv * u)) * rate) and principal
/// RN(RN(RN(q - fv) * u) * rate), on PMT's stored quotient q, with no subtraction from the payment.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ipmt_and_ppmt_use_the_quotient_of_pmt() {
    let rate = 0.05 / 12.0;
    for (period, ppmt, ipmt) in [
        (2.0, 0xc06e_29f5_6213_fb6e_u64, 0xc08a_02a8_05a6_ed99_u64),
        (3.0, 0xc06e_4a22_238d_aa59, 0xc089_fa9c_d548_81de),
        (7.0, 0xc06e_cc2d_cb06_2ed4, 0xc089_da19_eb6a_60c0),
        (12.0, 0xc06f_71ce_9e3c_a456, 0xc089_b0b1_b69c_c35f),
    ] {
        exact(
            call("PPMT", vec![n(rate), n(period), n(360.0), n(200000.0)]),
            f64::from_bits(ppmt),
        );
        exact(
            call("IPMT", vec![n(rate), n(period), n(360.0), n(200000.0)]),
            f64::from_bits(ipmt),
        );
    }
}

/// Recorded d00-m46 distinguishes q-space publication; irr-B-g0.0 needs
/// the equal-residual Newton step when the initial secant points coincide.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn irr_two_cashflows_publish_the_q_fixpoint() {
    exact(
        call(
            "IRR",
            vec![
                col(&[
                    f64::from_bits(0xc08f_2800_0000_0000),
                    f64::from_bits(0x4091_3c00_0000_0000),
                ]),
                n(f64::from_bits(0x3fba_f7b8_1ab4_40bd)),
            ],
        ),
        f64::from_bits(0x3fbb_37b8_1ab4_40c0),
    );
    exact(
        call("IRR", vec![col(&[-1000.0, 1210.0]), n(0.0)]),
        f64::from_bits(0x3fca_e147_ae14_7ae0),
    );
}

/// Existing build20228 Value2 bank readings, on-coupon short and long par bonds.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yield_at_par_on_a_coupon_date_returns_the_recorded_coupon_rate() {
    for maturity in [44562.0, 46753.0] {
        exact(
            dated(
                "YIELD",
                vec![
                    n(44013.0),
                    n(maturity),
                    n(0.05),
                    n(100.0),
                    n(100.0),
                    n(2.0),
                    n(0.0),
                ],
            ),
            0.05,
        );
    }
}

/// Excel 20527 iterates through negative discount bases on integer coupon dates.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yield_with_large_zero_coupon_prices_can_find_the_negative_base_root() {
    let call_yield = |maturity, price, redemption| {
        dated(
            "YIELD",
            vec![n(44927.0), n(maturity), n(0.0), n(price), n(redemption), n(1.0), n(0.0)],
        )
    };
    for price in [2.0_f64.powi(40), 2.0_f64.powi(100)] {
        exact(
            call_yield(47119.0, price, price / 64.0),
            f64::from_bits(0xbff7_ffff_ffff_fffc),
        );
    }
    error(call_yield(47119.0, 1.0, 1.0 / 64.0), Num);
    error(call_yield(47484.0, 2.0_f64.powi(40), 2.0_f64.powi(33)), Num);
}

/// Excel 20527 can retain a huge negative iterate when the cash values are tiny.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yield_with_tiny_zero_coupon_prices_retains_the_last_finite_iterate() {
    let call_yield = |price: f64| {
        dated(
            "YIELD",
            vec![n(44927.0), n(48214.0), n(0.0), n(price), n(price / 512.0), n(1.0), n(0.0)],
        )
    };
    exact(call_yield(2.0_f64.powi(-100)), f64::from_bits(0xc5d7_d221_f179_7e10));
    error(call_yield(2.0_f64.powi(-40)), Num);
}

/// Excel 20527 preserves the seed quotient's rounding through a near-zero root.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yield_with_near_zero_root_preserves_the_stored_seed_quotient() {
    exact(
        dated(
            "YIELD",
            vec![
                n(44958.0), n(47028.0), n(0.08), n(f64::from_bits(0x4062_5b60_b60b_60b6)),
                n(101.5), n(4.0), n(0.0),
            ],
        ),
        f64::from_bits(0x3ca5_81ef_23a0_0000),
    );
}

/// R33 original Excel20527 scalar readings, including normalized-price and
/// PC64 division ties. Public coupon/date controls are retained in Research.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn single_period_yield_normalizes_prices_and_stores_the_documented_formula() {
    for (settlement, maturity, rate, price, frequency, basis, expected) in [
        (43831.0, 44197.0, 0.0, 95.0, 1.0, 0.0, 0x3faaf286bca1af30),
        (44013.0, 44197.0, 0.05, 100.0, 2.0, 2.0, 0x3fa9999999999980),
        (44013.0, 44197.0, 0.05, 100.0, 2.0, 3.0, 0x3fa9999999999980),
        (44014.0, 44197.0, 0.05, 105.0, 1.0, 0.0, 0xbfa813b10f4d56fe),
        (
            44043.0,
            44197.0,
            0.04125,
            95.0,
            1.0,
            0.0,
            0x3fc50c9d68d060ce,
        ),
        (
            45807.0,
            45808.0,
            f64::from_bits(0x3fa9999999999999),
            64.0,
            1.0,
            0.0,
            0x0000000000000000,
        ),
    ] {
        exact(
            dated(
                "YIELD",
                vec![
                    n(settlement),
                    n(maturity),
                    n(rate),
                    n(price),
                    n(100.0),
                    n(frequency),
                    n(basis),
                ],
            ),
            f64::from_bits(expected),
        );
    }
}

/// R33 original two-coupon scalar controls: the coupon contributions and
/// their weighted sum are exact dyadics; only the redemption divisions differ.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn bond_redemption_divisions_store_from_pc64() {
    let coupon = f64::from_bits(0x3f90b64f83e1c620);
    let yield_ = f64::from_bits(0x3fe9d05230000000);
    exact(
        dated(
            "DURATION",
            vec![n(43831.0), n(44562.0), n(coupon), n(yield_), n(1.0), n(0.0)],
        ),
        f64::from_bits(0x3fff8c8410a1aec1),
    );
    exact(
        dated(
            "PRICE",
            vec![
                n(43831.0),
                n(44562.0),
                n(coupon),
                n(yield_),
                n(100.0),
                n(1.0),
                n(0.0),
            ],
        ),
        f64::from_bits(0x40400515edc6dc14),
    );
}

/// Touchstone Excel 20625 (dc-bz31s) stores the coupon, day fractions, and
/// discounted amount when PRICE discounts a single coupon.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn price_single_coupon_stages() {
    for (args, expected) in [
        (
            [
                0x40e5_c960_0000_8000, 0x40e5_cfc8_0000_0000, 0x4069_3fff_ffff_fffe,
                0x4078_ffff_ffff_ffff, 0x4067_dfff_ffff_ffff, 0x4010_0000_0000_0000,
                0x3fff_ffff_fe00_0000,
            ],
            0xc0a0_62e5_db7f_c0db,
        ),
        (
            [
                0x40e6_5320_0000_0000, 0x40e6_5d40_0000_0000, 0x4013_8a8c_0ada_3509,
                0x4057_dba0_7fa5_6ad4, 0x400d_6f49_2f33_3df3, 0x4010_0000_0000_0000,
                0x3ff0_0000_0000_0000,
            ],
            0xc015_c1a2_8c8e_2c90,
        ),
        (
            [
                0x40e3_a100_0000_0000, 0x40e3_a920_0000_0000, 0x3fd4_acb4_c112_c345,
                0x3fe3_7844_3c0a_f4cb, 0x3f36_afa2_6fc7_d0b2, 0x4000_0000_0000_0000,
                0x3ff0_0000_0000_0000,
            ],
            0x4010_d704_19d7_4b04,
        ),
    ] {
        exact(
            dated("PRICE", args.into_iter().map(|bits| n(f64::from_bits(bits))).collect()),
            f64::from_bits(expected),
        );
    }
}

/// Touchstone Excel 16.0.20625.20174, seed 612001279420261252 and the
/// minimum-normal redemption holdout.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn price_flushes_subnormal_discount_and_accrual_stages() {
    for (args, expected) in [
        (
            [
                1_873_054.0, 2_179_549.0, 1e-300, f64::from_bits(0x3fd3_5ecb_e452_8e9a),
                f64::from_bits(0x0010_0000_0000_0006), 4.0,
            ],
            0x022b_a402_596c_d090,
        ),
        (
            [
                1_873_419.0, 2_179_549.0, f64::from_bits(0x0010_5725_3eaa_eca6),
                f64::from_bits(0x3f63_5ecb_e452_8e9a), f64::from_bits(0x0010_0000_0000_0008), 4.0,
            ],
            0x0102_2fa4_1386_bfce,
        ),
        ([44_000.0, 44_100.0, f64::MIN_POSITIVE, 0.5, f64::MIN_POSITIVE, 4.0], 0x0067_5d7d_db7b_02a9),
        ([44_000.0, 44_021.0, 0.0, 0.5, f64::MIN_POSITIVE, 4.0], 0),
    ] {
        exact(dated("PRICE", args.into_iter().map(n).collect()), f64::from_bits(expected));
    }
}

/// R33 zero-coupon division tie. Public DURATION is exactly3 here; the final
/// MDURATION division distinguishes strict arithmetic from a PC64 store.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn modified_duration_division_stores_from_pc64() {
    let yield_ = f64::from_bits(0x3fefffffffffffe3);
    exact(
        dated(
            "DURATION",
            vec![n(43831.0), n(44927.0), n(0.0), n(yield_), n(1.0), n(0.0)],
        ),
        3.0,
    );
    exact(
        dated(
            "MDURATION",
            vec![n(43831.0), n(44927.0), n(0.0), n(yield_), n(1.0), n(0.0)],
        ),
        f64::from_bits(0x3ff800000000000a),
    );
}

/// R33 original POWER/PRICE/DURATION readings at an integer-product tie.
/// The measured duration differs from the exact three-year time by one ULP.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn bond_integer_powers_keep_their_product_stores() {
    let yield_ = f64::from_bits(0x3fc000000000000c);
    exact(
        dated(
            "DURATION",
            vec![n(43831.0), n(44927.0), n(0.0), n(yield_), n(1.0), n(0.0)],
        ),
        f64::from_bits(0x4008000000000001),
    );
    exact(
        dated(
            "PRICE",
            vec![
                n(43831.0),
                n(44927.0),
                n(0.0),
                n(yield_),
                n(100.0),
                n(1.0),
                n(0.0),
            ],
        ),
        f64::from_bits(0x40518eecaf953ed6),
    );
}

/// Original Excel 16.0 build20430 bank observations, cache/oracle-20430:
/// DISC oc705/oc1458, INTRATE oc2326, RECEIVED oc86, PRICEDISC oc1791,
/// TBILLYIELD oc413. Every case runs through the registered application call.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn discount_security_original_answers_require_stored_pc64() {
    let cases: &[(&str, &[u64], u64)] = &[
        (
            "DISC",
            &[
                0x40accc0000000000,
                0x40b6d40000000000,
                0x4056b95878fc6925,
                0x405019c697cb3658,
                0x4008000000000000,
            ],
            0xbfb1cfdf4d841c52,
        ),
        (
            "DISC",
            &[
                0x40e262e000000000,
                0x40e2aea000000000,
                0x4057b81582ea72c4,
                0x4059af174414e760,
                0x4008000000000000,
            ],
            0x3fa79784b622b014,
        ),
        (
            "INTRATE",
            &[
                0x40ec968000000000,
                0x40ec9ce000000000,
                0x411a27d089707de5,
                0x401b39132211b6ad,
                0x0000000000000000,
            ],
            0xc01cccaed31c9766,
        ),
        (
            "RECEIVED",
            &[
                0x40ec908000000000,
                0x40ecb3e000000000,
                0x40ad7988b0181b24,
                0x3fbd2c3772f48611,
                0x3ff0000000000000,
            ],
            0x40b02952172609ca,
        ),
        (
            "PRICEDISC",
            &[
                0x40cca68000000000,
                0x40cda00000000000,
                0x3fbd16f0e5dc2acd,
                0x4049d0482e969156,
                0x4010000000000000,
            ],
            0x4045cbf4a29698fc,
        ),
        (
            "TBILLYIELD",
            &[0x40e74aa000000000, 0x40e74ac000000000, 0x40023cff95ff2def],
            0x40ce237bcaff517a,
        ),
    ];
    let mut differences = Vec::new();
    for &(name, args, expected) in cases {
        let args = args.iter().map(|&bits| n(f64::from_bits(bits))).collect();
        let actual = dated(name, args).unwrap().as_number().unwrap().to_bits();
        if actual != expected {
            differences.push(format!("{name}: {actual:016x} != {expected:016x}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Original build20430 records: PRICEMAT oc2282/oc1339/oc1742/oc1455/oc1499
/// from cache/oracle-20430, and w1115-TBILLEQ-01109 from runs/w111-5-20260924.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn maturity_price_and_bill_original_answers() {
    let cases: &[(&str, &[u64], u64)] = &[
        (
            "PRICEMAT",
            &[
                0x40e2db8000000000,
                0x40e4f12000000000,
                0x40e2a30000000000,
                0x3fbf2eef494503b5,
                0x3f93d9838d1165c1,
                0x4000000000000000,
            ],
            0x40687ccaf6a4a5ee,
        ),
        (
            "PRICEMAT",
            &[
                0x40e3f89fff2e48e9,
                0x40e58fdfff2e48e9,
                0x40e310bfff2e48e9,
                0x3fc1349b529650f9,
                0x3f3baa9a2ba23465,
                0x4010000000000000,
            ],
            0x406b58d018843042,
        ),
        (
            "PRICEMAT",
            &[
                0x40e6a24000000000,
                0x40e8f32000000000,
                0x40e697e000000000,
                0x3fc1c403a967f647,
                0x3fccacdfff7b28dc,
                0x4010000000000000,
            ],
            0x405155629dcfd3b4,
        ),
        (
            "PRICEMAT",
            &[
                0x40e6a50000000000,
                0x40e98c2000000000,
                0x40e6528000000000,
                0x3fa67db79160c3a0,
                0x3fa0b91ffdb34689,
                0x0000000000000000,
            ],
            0x405b4e18ab31a7da,
        ),
        (
            "PRICEMAT",
            &[
                0x40e7cbf000000000,
                0x40e8e65000000000,
                0x40e789b000000000,
                0x3fa347205b0ec91d,
                0x3fbb5226bfe03e68,
                0x4010000000000000,
            ],
            0x405205eabf3c4f1b,
        ),
        (
            "TBILLEQ",
            &[0x40e3d72800000000, 0x40e3f08800000000, 0x3fcb208e2511f676],
            0x3fcedc78c550cec1,
        ),
    ];
    let mut differences = Vec::new();
    for &(name, args, expected) in cases {
        let args = args.iter().map(|&bits| n(f64::from_bits(bits))).collect();
        let actual = dated(name, args).unwrap().as_number().unwrap().to_bits();
        if actual != expected {
            differences.push(format!("{name}: {actual:016x} != {expected:016x}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Excel20527 R37: isolated coupon weighting, quotient and running-sum words.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn duration_discounts_coupons_before_weighting_and_stores_its_sums() {
    exact(
        dated(
            "DURATION",
            vec![
                n(43831.0),
                n(50771.0),
                n(f64::from_bits(0x3fb0000000000000)),
                n(f64::from_bits(0x3fe0000000000000)),
                n(1.0),
                n(0.0),
            ],
        ),
        f64::from_bits(0x40086461a4cb1b02),
    );
    for (maturity, rate_bits, yield_bits, frequency, expected) in [
        (
            55154.0,
            0x3fab1327a6ec088d_u64,
            0x3ff8000000000000_u64,
            1.0,
            0x3ffaaaaaaac40db1_u64,
        ),
        (
            49491.0,
            0x3ff17d9e3585b48e_u64,
            0x4008000000000000_u64,
            2.0,
            0x3feaaaaaaaac3c42_u64,
        ),
        (
            46753.0,
            0x4130191949ca1fd6_u64,
            0x3f91000000000000_u64,
            1.0,
            0x4011a78257323c3a_u64,
        ),
        (
            46204.0,
            0x3fa782e6a3654c22_u64,
            0x4008000000000000_u64,
            2.0,
            0x3feabea724a300e6_u64,
        ),
    ] {
        exact(
            dated(
                "DURATION",
                vec![
                    n(43831.0),
                    n(maturity),
                    n(f64::from_bits(rate_bits)),
                    n(f64::from_bits(yield_bits)),
                    n(frequency),
                    n(0.0),
                ],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Excel 20527 and 20625 (dc-4zpv9). The tests agree for normal timing values.
/// Only the payment functions treat every nonzero subnormal as beginning of period.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn time_value_type_distinguishes_logical_and_exact_zero() {
    for (function, args, end_bits, beginning_bits) in [
        ("FV", &[0.05, 24.0, -100.0, 1000.0][..], 0x4093_2466_57a5_1720, 0x4096_9e70_939b_ffd8),
        ("PV", &[0.05, 24.0, -100.0, 1000.0][..], 0x4090_b72f_612e_3b75, 0x4091_cb28_6cf4_0a3e),
        ("PMT", &[0.05, 24.0, 1000.0, 0.0][..], 0xc052_1e23_3ce9_1cf5, 0xc051_4146_21a1_0f63),
        ("NPER", &[0.05, -100.0, 1000.0, 0.0][..], 0x402c_69d4_7652_4165, 0x402a_81a7_1649_e022),
        ("RATE", &[24.0, -100.0, 1000.0, 0.0][..], 0x3fb6_1651_6d36_b1b3, 0x3fb9_25fa_879b_299b),
        ("IPMT", &[0.05, 3.0, 24.0, 1000.0, 0.0][..], 0xc047_d92e_8945_f8c9, 0xc046_b675_768b_c85d),
        ("PPMT", &[0.05, 3.0, 24.0, 1000.0, 0.0][..], 0xc038_c62f_e118_8243, 0xc037_982d_996c_acd1),
    ] {
        let base: Vec<_> = args.iter().copied().map(n).collect();
        exact(call(function, base.clone()), f64::from_bits(end_bits));
        let edge = f64::MIN_POSITIVE / 16.0;
        let tiny = f64::from_bits(1);
        let logical = matches!(function, "FV" | "PV" | "RATE" | "NPER");
        for timing in [
            0.0, -0.0, 1e-100, -1e-100, 0.5, -0.5, 0.999, -0.999, 1.0, 2.0, -1.0,
            tiny, -tiny, edge - tiny, edge, edge + tiny, -edge, f64::MIN_POSITIVE - tiny,
        ] {
            let mut values = base.clone();
            values.push(n(timing));
            let end = timing == 0.0 || (logical && timing > 0.0 && timing < edge);
            exact(
                call(function, values),
                f64::from_bits(if end { end_bits } else { beginning_bits }),
            );
        }
    }
}

/// Fresh Excel controls distinguish ISPMT's stored products and period-count domain.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ispmt_keeps_the_scaled_period_difference() {
    for (args, bits) in [
        ([0.1, 1.0, -10.0, 100.0], 0xc026_0000_0000_0000),
        ([0.1, 11.0, 10.0, 100.0], 0x3ff0_0000_0000_0000),
        ([0.1, -1.0, 10.0, 100.0], 0xc026_0000_0000_0000),
        ([0.1, 1.0, 1.0, 100.0], 0x0000_0000_0000_0000),
        ([0.1, 1.0, 1.0_f64.next_down(), -20.0], 0xbcb0_0000_0000_0000),
        ([0.1, 0.0, 1e-100, 100.0], 0xc024_0000_0000_0001),
        ([1e100, 1.0, 1e-100, 1e100], 0x7e37_e43c_8800_759b),
    ] {
        exact(call("ISPMT", args.into_iter().map(n).collect()), f64::from_bits(bits));
    }
    for args in [[0.1, 1.0, 0.0, 100.0], [0.0, 1.0, 0.0, 100.0], [0.1, 0.0, 0.0, 0.0]] {
        error(call("ISPMT", args.into_iter().map(n).collect()), Div0);
    }
}


/// Fresh exact-root neighbors distinguish RATE's final boundary from its initial domain.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_validates_the_result_after_the_search() {
    let accepted = f64::from_bits(0xbfefffffca501aca);
    let rejected = f64::from_bits(0xbfefffffca501acb);
    exact(
        call("RATE", vec![n(1.0), n(0.0), n(1.0), n(-(1.0 + accepted)), n(0.0), n(accepted)]),
        accepted,
    );
    error(
        call("RATE", vec![n(1.0), n(0.0), n(1.0), n(-(1.0 + rejected)), n(0.0), n(rejected)]),
        Num,
    );
    // A starting guess below that result boundary can still find an ordinary root.
    exact(
        call("RATE", vec![n(1.0), n(0.0), n(1.0), n(-2.0), n(0.0), n(-1.0 + 2.0_f64.powi(-40))]),
        1.0,
    );
    for guess in [-1.0, -2.0] {
        error(
            call("RATE", vec![n(1.0), n(0.0), n(0.0), n(0.0), n(0.0), n(guess)]),
            Value,
        );
    }
}

/// A zero initial balance is insufficient without a nonzero secant denominator.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_takes_a_secant_step_from_zero_balance() {
    for periods in [0.0, 1.0, 10.0, -1.0, 1e-100] {
        error(call("RATE", vec![n(periods), n(0.0), n(0.0)]), Num);
    }
    for periods in [1.0, 2.0, 10.0] {
        for guess in [0.0, 1e-100, -1e-100] {
            exact(
                call("RATE", vec![n(periods), n(0.0), n(1.0), n(-1.0), n(0.0), n(guess)]),
                0.0,
            );
        }
    }
    // Excel's retained bank2-more-RATE-0021: preserve the growth stage's DIV0.
    error(
        call("RATE", vec![
            n(f64::from_bits(0xc0b6bb0000000000)),
            n(f64::from_bits(0x3fbaf724b9fd5728)),
            n(-0.5), n(10.0),
        ]),
        Div0,
    );
}

/// Excel20527: component underflow is stored before the sum, including ties
/// that round back up to the minimum normal word.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_flushes_each_stored_cashflow_component() {
    for (present, payment, expected) in [
        (3e-308, -3e-308, 0x0000_0000_0000_0000),
        (4.4e-308, -4.4e-308, 0x0000_0000_0000_0000),
        (
            f64::from_bits(0x001f_ffff_ffff_fffe),
            -f64::from_bits(0x001f_ffff_ffff_ffff),
            0x8010_0000_0000_0000,
        ),
        (
            f64::from_bits(0x001f_ffff_ffff_ffff),
            -f64::from_bits(0x001f_ffff_ffff_ffff),
            0x8020_0000_0000_0000,
        ),
        (
            f64::from_bits(0x0020_0000_0000_0002),
            -f64::from_bits(0x0020_0000_0000_0002),
            0x8020_0000_0000_0002,
        ),
    ] {
        exact(
            call("FV", vec![n(1.0), n(-1.0), n(payment), n(present)]),
            f64::from_bits(expected),
        );
    }
    for present in [-1e-100, 1e-100] {
        exact(call("FV", vec![n(1.0), n(-700.0), n(0.0), n(present)]), 0.0);
    }
}

/// Fresh cash-scaled controls distinguish RATE's product stores and divisor
/// normalization from its exact-zero slope check.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_stores_underflow_before_the_secant_division() {
    for (periods, payment, present, expected) in [
        (-4881.0, 0.0, 1e-100, 0x3fb9_dba6_4653_255d),
        (2.0, -1e-302, 1e-300, 0xbfec_a2bf_abbb_e69b),
        (10.0, -1e-307, 1e-305, 0xbfcc_8818_5ca9_b800),
    ] {
        exact(
            call("RATE", vec![n(periods), n(payment), n(present)]),
            f64::from_bits(expected),
        );
    }
    error(call("RATE", vec![n(2.0), n(-1e-307), n(1e-305)]), Div0);
    // Integer powers can cross a negative base during this search. Rejecting
    // every intermediate base below zero would return NUM prematurely.
    error(call("RATE", vec![n(2.0), n(1e-305), n(1e-305)]), Div0);
    error(
        call("RATE", vec![n(1.0), n(-1e-304), n(1e-304), n(0.0), n(1.0), n(0.0)]),
        Num,
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-461hu. At the higher principal
/// the product with the stored squared base is just below the midpoint
/// between the largest subnormal and the smallest normal. It reaches
/// the midpoint in x87 precision and stores as the smallest normal.
/// The previous principal gives zero after the subnormal flush.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_round_the_principal_product_before_flushing() {
    let guess = f64::from_bits(0xbfe4_988c_3497_cbc3);
    let principal = f64::from_bits(0x003f_7ea2_e48f_9db1);
    let fv = |pv| call("FV", vec![n(guess), n(2.0), n(0.0), n(pv), n(0.0)]);
    exact(fv(principal.next_down()), 0.0);
    exact(fv(principal), -f64::MIN_POSITIVE);

    // At a zero target, the sign of the balance selects the second guess.
    // At exact cancellation the next balance change is a subnormal divisor.
    let rate = |pv, target| {
        call(
            "RATE",
            vec![n(2.0), n(0.0), n(pv), n(target), n(0.0), n(guess)],
        )
    };
    exact(
        rate(principal.next_down(), 0.0),
        f64::from_bits(0xbfe4_905b_0dae_52ee),
    );
    exact(rate(principal, 0.0), f64::from_bits(0xbfe4_a0bd_5b81_4498));
    error(rate(principal, -f64::MIN_POSITIVE), Div0);
}

/// Touchstone Excel 16.0.20625.20206, dc-tbzeb. This fractional power
/// gives the same subnormal as the beta inverse proposal. The product
/// with the larger principal rounds up to the smallest normal through
/// x87, changing the direction of RATE's first step.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_keep_subnormal_growth_until_the_principal_product() {
    let periods = f64::from_bits(0x408f_f3bd_9889_5194);
    let principal = f64::from_bits(0x3ff6_1fe2_65d3_4b96);
    exact(
        call("POWER", vec![n(0.5), n(periods)]),
        f64::from_bits(0x000b_9223_bad8_b858),
    );
    for (pv, balance, rate) in [
        (principal.next_down(), 0.0, 0xbfdf_ef9d_b22d_0e56),
        (principal, -f64::MIN_POSITIVE, 0xbfe0_0831_26e9_78d5),
    ] {
        exact(
            call("FV", vec![n(-0.5), n(periods), n(0.0), n(pv), n(0.0)]),
            balance,
        );
        exact(
            call(
                "RATE",
                vec![n(periods), n(0.0), n(pv), n(0.0), n(0.0), n(-0.5)],
            ),
            f64::from_bits(rate),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-3155a. As at the beta series
/// boundary, the principal times the growth base stores as 0.7 after
/// x87 rounding. With direct binary64 multiplication the residual
/// after scaling both cash flows by 2^200 would make RATE return #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_cancel_the_stored_principal_at_seven_tenths() {
    let principal = f64::from_bits(0x3fa4_9623_a331_c605);
    let guess = f64::from_bits(0x4031_68d3_e408_c817) - 1.0;
    let fv = |rate| call("FV", vec![n(rate), n(1.0), n(-0.7), n(principal), n(0.0)]);
    exact(fv(guess.next_down()), f64::EPSILON / 2.0);
    exact(fv(guess), 0.0);
    exact(fv(guess.next_up()), -f64::EPSILON);

    let scale = 2.0_f64.powi(200);
    let args = vec![
        n(1.0),
        n(-0.7 * scale),
        n(principal * scale),
        n(0.0),
        n(0.0),
        n(guess),
    ];
    exact(call("RATE", args), guess);
}

/// Touchstone Excel 16.0.20625.20206, dc-27lhn. For one period the
/// stored growth minus one is 1 or -1/4. Dividing by the guess gives
/// a number just above 1 + 2^-53. It rounds to that midpoint at x87
/// precision and stores as one, so the payment cancels the principal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_round_the_one_period_annuity_to_one() {
    for (guess, payment) in [(1.0_f64.next_down(), -2.0), ((-0.25_f64).next_up(), -0.75)] {
        exact(call("FV", vec![n(guess), n(1.0), n(payment), n(1.0), n(0.0)]), 0.0);
        exact(
            call("RATE", vec![n(1.0), n(payment), n(1.0), n(0.0), n(0.0), n(guess)]),
            guess,
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-i7w4z. Multiplying the annuity
/// by the timing factor in x87 precision lets the two balances cancel.
/// Direct binary64 products leave FV at 1/32 and 1/2, respectively,
/// and change both RATE answers to #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_cancel_the_stored_beginning_payment_product() {
    let payment = -((1_u64 << 50) as f64);
    for (guess, principal) in [
        (0xbfea_28f6_c3c5_b3df, 0x4339_eaf9_4012_9798),
        (0x3f76_b69e_10c4_f400, 0x431f_e969_72c1_1ec7),
    ] {
        let guess = f64::from_bits(guess);
        let principal = f64::from_bits(principal);
        exact(call("FV", vec![n(guess), n(2.0), n(payment), n(principal), n(1.0)]), 0.0);
        exact(
            call("RATE", vec![n(2.0), n(payment), n(principal), n(0.0), n(1.0), n(guess)]),
            guess,
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-0rn01. With a single period
/// and no payments, FV exposes the stored growth base. Adding one to
/// either guess rounds to a midpoint in x87 precision, then to even.
/// RATE uses the same base in its balance at the initial guess.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_store_the_growth_base_on_both_sides_of_one() {
    for (guess, target, root) in [
        (0xbf20_0000_0000_0801, 0x3fef_ff00_0000_0000, 0xbf20_0000_0000_0800),
        (0x3f20_0000_0000_1001, 0x3ff0_0080_0000_0000, 0x3f20_0000_0000_1000),
    ] {
        let guess = f64::from_bits(guess);
        let target = f64::from_bits(target);
        exact(call("FV", vec![n(guess), n(1.0), n(0.0), n(-1.0), n(0.0)]), target);
        exact(
            call("RATE", vec![n(1.0), n(0.0), n(-1.0), n(target), n(0.0), n(guess)]),
            f64::from_bits(root),
        );
    }

    // With the payment alone, dividing the stored base minus one by
    // the guess leaves a factor just below one. Rounding the base
    // directly would give #NUM! in the search for this target.
    let guess = f64::from_bits(0xbf20_0000_0000_0801);
    let target = f64::from_bits(0x3fef_ffff_ffff_effe);
    exact(call("FV", vec![n(guess), n(1.0), n(-1.0), n(0.0), n(0.0)]), target);
    exact(
        call("RATE", vec![n(1.0), n(-1.0), n(0.0), n(target), n(0.0), n(guess)]),
        f64::from_bits(0xbf20_1b40_fa13_12be),
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-by5d5. At -1 period
/// the first two FV values have opposite signs and equal magnitudes.
/// With a finite difference the next rate is -1 and its reciprocal
/// power fails. At magnitude 2^1023 the stored difference overflows.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_stores_the_difference_of_finite_balances_across_minus_one() {
    let guess = -0.9995;
    let pv = f64::from_bits(0x7f30_624d_d2f1_a800);
    let limit = f64::from_bits(0x7fe0_0000_0000_0000);
    for (principal, magnitude, expected) in [(pv.next_down(), limit.next_down().next_down(), Div0), (pv, limit, Num)] {
        let fv = |r| call("FV", vec![n(r), n(-1.0), n(0.0), n(principal), n(0.0)]);
        exact(fv(guess), -magnitude);
        exact(fv(-1.0005), magnitude);
        error(call("RATE", vec![n(-1.0), n(0.0), n(principal), n(0.0), n(0.0), n(guess)]), expected);
    }
}

/// Excel 16.0.20625.20206, dc-geao9. The half-period growth is 1/64.
/// One word above the cancelling FV leaves a positive subnormal balance.
/// RATE then steps down by 0.001, crossing -1 and losing the real square root.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_uses_the_sign_of_the_initial_subnormal_balance() {
    let guess = -1.0 + 1.0 / 4096.0;
    let pv = f64::MIN_POSITIVE * 16_777_216.0;
    let target = -pv / 64.0;
    exact(call("FV", vec![n(guess), n(0.5), n(0.0), n(pv), n(0.0)]), target);
    let rate = |fv| call("RATE", vec![n(0.5), n(0.0), n(pv), n(fv), n(0.0), n(guess)]);
    exact(rate(target.next_down()), guess);
    exact(rate(target), guess);
    error(rate(target.next_up()), Num);
}

/// Touchstone Excel 16.0.20625.20206, dc-s1j8w. The second guess
/// is zero. At the middle target the secant quotient rounds through
/// an x87 midpoint to exactly 1e-7, and the new balance is smaller.
/// One word higher in the target requires another step.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_accepts_a_step_at_the_convergence_limit() {
    let pv = f64::from_bits(0x3fea_9df3_e4bd_8836);
    let target = f64::from_bits(0x3e76_53f5_33bc_779a);
    let rate = |fv| {
        call(
            "RATE",
            vec![n(1.0), n(-pv), n(pv), n(fv), n(0.0), n(-0.001)],
        )
    };
    exact(
        rate(target.next_down()),
        f64::from_bits(0xbe7a_d7f2_9abc_af46),
    );
    exact(rate(target), -1e-7);
    exact(
        rate(target.next_up()),
        f64::from_bits(0xbe7a_fc4f_5a7e_e52f),
    );
}

/// dc-s1j8w. At zero the payment cancels the principal. The next
/// rate is nonzero but adding it to 1 still gives 1, so the annuity
/// vanishes. The target is too small to change the remaining balance.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_accepts_a_balance_at_the_convergence_limit() {
    let limit = 1e-7_f64;
    let target = f64::from_bits(0xbafa_d7f2_9abc_af48);
    let first = f64::from_bits(0x3c6f_ffff_ffff_e16b);
    let rate = |pv: f64| {
        call(
            "RATE",
            vec![n(1.0), n(-pv), n(pv), n(target), n(0.0), n(-0.001)],
        )
    };
    exact(rate(limit.next_down()), first);
    exact(rate(limit), first);
    exact(rate(limit.next_up()), f64::from_bits(0xbe9e_407d_11b8_965c));
}

/// Touchstone Excel 16.0.20625.20206, dc-s1j8w. With 2^-46 periods,
/// growth rounds to one at the guess and both nonzero trial rates.
/// At the middle target both limits hold with equality. The next
/// more negative target needs a second step with the same balance.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_accepts_both_limits_together() {
    let periods = f64::from_bits(0x3d10_0000_0000_0000);
    let pv = f64::from_bits(0x3e7a_d8a2_8b3c_c47f);
    let target = f64::from_bits(0xbda5_fe10_02a6_ed27);
    let rate = |fv| {
        call(
            "RATE",
            vec![n(periods), n(-pv / periods), n(pv), n(fv), n(0.0), n(0.001)],
        )
    };
    exact(rate(target.next_up()), 1e-7_f64.next_down());
    exact(rate(target), 1e-7);
    exact(
        rate(target.next_down()),
        f64::from_bits(0x3da5_fd7f_e179_6000),
    );
}

/// Excel 16.0.20625.20206, dc-gn5ds. The first move from -0.001 reaches zero,
/// where the payment cancels the principal. The next numerator is normal
/// but the stored quotient has the magnitude of the largest subnormal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_flushes_the_secant_quotient_before_subtraction() {
    let pv = f64::from_bits(0x7c7a_d358_6d93_98a6);
    let fv = f64::from_bits(0x3c9a_d358_6d93_b2ff);
    for residual in [fv, -fv] {
        exact(call("RATE", vec![n(1.0), n(-pv), n(pv), n(residual), n(0.0), n(-0.001)]), 0.0);
    }
}

/// Excel 16.0.20625.20206, dc-gn5ds. Two normal steps cancel. Both signs
/// give the positive remainder below 2^-1026 and a division error at it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_keeps_the_remainder_of_the_secant_subtraction() {
    let pv = f64::from_bits(0x747b_03f4_3cc4_6a48);
    for sign in [1.0, -1.0] {
        let rate = |bits| {
            let fv = sign * f64::from_bits(bits);
            call("RATE", vec![n(1.0), n(-pv), n(pv), n(fv), n(0.0), n(0.001)])
        };
        exact(rate(0x34a2_33d1_cfc8_e773), f64::from_bits(1));
        exact(rate(0x3796_ff37_3667_762b), f64::from_bits(0x0000_8000_0000_0000));
        error(rate(0x37a8_3cb3_2294_2829), Div0);
    }

    // At the looser final tolerance, a one-bit remainder has accumulated
    // 66 times over 200 steps. Reversing the residual cancels it in pairs.
    let pv = f64::from_bits(0x7e78_63f3_d071_2c16);
    let fv = f64::from_bits(0x3e98_5db5_5cc4_3ce0);
    let rate = |v| call("RATE", vec![n(2.0), n(-pv / 2.0), n(pv), n(v), n(1.0), n(-0.001)]);
    exact(rate(-fv), f64::from_bits(66));
    exact(rate(fv), 0.0);
}

/// Excel 16.0.20625.20142, dc-j9k.97: the stored cancellation from two
/// normal cashflow products crosses the FV and RATE boundary at 2^-1026.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_and_fv_keep_the_subnormal_cashflow_cancellation() {
    let below = f64::from_bits(0x0280_8132_426b_2afb);
    let at = f64::from_bits(0x0280_8132_426b_2afc);
    for sign in [1.0, -1.0] {
        let rate = |cash: f64| {
            call("RATE", vec![n(1.0), n(-cash), n(cash), n(0.0), n(1.0), n(0.0)])
        };
        let fv = |cash: f64| call("FV", vec![n(0.001), n(1.0), n(-cash), n(cash), n(1.0)]);
        error(rate(sign * below), Num);
        error(rate(sign * at), Div0);
        exact(fv(sign * below), f64::from_bits(0x0000_ff80_0000_0000));
        exact(fv(sign * at), -sign * f64::from_bits(0x0001_0000_0000_0000));
    }
}

/// Excel 16.0.20527.20150, RATE underflow v3 holdout rows 5, 36, 55 and 80.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_mixed_underflow_returns_num() {
    for bits in [
        [0xbff0_0000_0000_0000, 0x804a_f724_4261_2914, 0x8066_789e_3750_f791,
         0x0066_789e_3750_f791, 0x0000_0000_0000_0000, 0x3fe0_0000_0000_0000],
        [0x4010_0000_0000_0000, 0x804a_f724_4261_2914, 0x0066_789e_3750_f791,
         0x0066_789e_3750_f791, 0x3ff0_0000_0000_0000, 0xbfc9_9999_9999_999a],
        [0xc000_0000_0000_0000, 0x8064_395b_31c8_decf, 0x8080_da76_a97c_b9ad,
         0x0080_da76_a97c_b9ad, 0x0000_0000_0000_0000, 0x3fe0_0000_0000_0000],
        [0x3ff0_0000_0000_0000, 0x0031_fa18_2c40_c60e, 0x8066_789e_3750_f791,
         0x8066_789e_3750_f791, 0x0000_0000_0000_0000, 0x3fe0_0000_0000_0000],
    ] {
        error(call("RATE", bits.into_iter().map(|bits| n(f64::from_bits(bits))).collect()), Num);
    }
}

/// Excel 16.0.20625.20108 distinguishes the negative slope cutoff from the
/// positive side and reuses the nudge during the search.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_nudges_at_a_tiny_negative_balance_change() {
    let zero = 0.0_f64.to_bits();
    let one = 1.0_f64.to_bits();
    let negative_guess = (-0.9_f64).to_bits();
    for (bits, expected) in [
        ([one, zero, 0x006f_3fff_ffff_ff78, zero, zero, negative_guess], Num),
        ([one, zero, 0x006f_3fff_ffff_ffb4, zero, zero, negative_guess], Div0),
        (
            [one, zero, 0x006f_3800_0000_0000, 0x81a5_6e1f_c2f8_f359, zero, 0.5_f64.to_bits()],
            Div0,
        ),
    ] {
        error(call("RATE", bits.into_iter().map(|bits| n(f64::from_bits(bits))).collect()), expected);
    }
    exact(
        call("RATE", vec![
            n(2.0),
            n(f64::from_bits(0x81a5_dbd8_b783_0cb2)),
            n(f64::from_bits(0x01a5_6e1f_c2f8_f359)),
            n(f64::from_bits(0x01ab_70a8_7ea1_3466)),
            n(0.0),
            n(-0.5),
        ]),
        f64::from_bits(0xbfdf_2e86_7bed_23ab),
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-it1ff. After 200 steps
/// the rate change is between 1e-7 and 1e-4. Consecutive principals
/// place the balance on either side of the inclusive final limit.
/// FV measures that balance at the same rate with the opposite sign.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_accepts_balance_equality_after_the_last_step() {
    let principal = f64::from_bits(0x4b5f_d772_80bc_a967);
    let guess = f64::from_bits(0x3fe2_a2da_fb50_6308);
    let last = f64::from_bits(0xbfef_fe56_a982_734e);
    let limit = 1e-4_f64;
    let fv = |pv| call("FV", vec![n(last), n(16.0), n(0.0), n(pv), n(0.0)]);
    let rate = |pv| {
        call(
            "RATE",
            vec![n(16.0), n(0.0), n(pv), n(0.0), n(0.0), n(guess)],
        )
    };
    exact(fv(principal.next_down()), -limit.next_down());
    exact(fv(principal), -limit);
    exact(fv(principal.next_up()), -limit.next_up());
    exact(rate(principal.next_down()), last);
    exact(rate(principal), last);
    error(rate(principal.next_up()), Num);
}

/// Touchstone Excel 16.0.20625.20206, dc-mgiyp. At zero rate
/// 1 + payment rounds to a midpoint in x87, then stores as one.
/// One word higher in payment leaves a positive balance and sends
/// the second guess down to -0.001. The next two secants give
/// -2^-52 and a rate four words below -2^-53.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_uses_the_rounded_fv_sum_before_adding_the_target() {
    let payment = f64::from_bits(0x3ca0_0200_0000_0000);
    let fv = |p| call("FV", vec![n(0.0), n(1.0), n(p), n(1.0), n(0.0)]);
    let rate = |p| call("RATE", vec![n(1.0), n(p), n(1.0), n(-1.0), n(0.0), n(0.0)]);
    exact(fv(payment), -1.0);
    exact(fv(payment.next_up()), -1.0 - f64::EPSILON);
    exact(rate(payment), 0.0);
    exact(
        rate(payment.next_up()),
        f64::from_bits(0xbca0_0000_0000_0004),
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-6odvs. With a growth base
/// one word above 0.9 the two powers straddle 2^-54 + 2^-65. For the
/// longer term, growth minus one rounds to -1 through x87. Rounding
/// directly to binary64 would give the shorter term's balance.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_rate_round_the_difference_from_one_before_dividing() {
    let guess = 0.9_f64.next_up() - 1.0;
    let periods = f64::from_bits(0x4076_3405_4d7f_1119);
    let target = f64::from_bits(0xc024_0000_0000_0008);
    let fv = |k| call("FV", vec![n(guess), n(k), n(1.0), n(0.0), n(0.0)]);
    let rate = |balance| {
        call(
            "RATE",
            vec![n(periods), n(1.0), n(0.0), n(balance), n(0.0), n(guess)],
        )
    };
    exact(fv(periods.next_down()), target.next_up());
    exact(fv(periods), target);
    exact(rate(target), guess);
    exact(rate(target.next_up()), guess.next_down());
}

/// Touchstone Excel 16.0.20625.20206, dc-6odvs. Discounting and
/// compounding the final receipt lowers it by one ulp in the second
/// case. Its stored square root then reaches 2^-54 + 2^-65 exactly,
/// so the final x87 subtraction rounds to -1.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_rounds_the_stored_root_minus_one() {
    let receipt = f64::from_bits(0x3930_0400_4000_0002);
    let mirr = |rate| {
        call(
            "MIRR",
            vec![arr(vec![vec![-1.0, 0.0, receipt]]), n(0.0), n(rate)],
        )
    };
    exact(mirr(0.9_f64.next_up() - 1.0), (-1.0_f64).next_up());
    exact(mirr(f64::from_bits(0xbfb0_f62a_f3af_be68)), -1.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-hix30. FV and RATE use the
/// decimal power 10^39. Repeated squaring moves the balance one ulp.
/// MIRR advances its power by ten at each flow. Replacing that running
/// power by either decimal 10^41 or repeated squaring gives zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_rate_and_mirr_distinguish_decimal_and_running_powers_of_ten() {
    let principal = f64::from_bits(0x3b55_c72f_b155_2d76);
    let target = f64::from_bits(0xc36f_ffff_ffff_ffec);
    let rate = |fv| {
        call(
            "RATE",
            vec![n(39.0), n(0.0), n(principal), n(fv), n(0.0), n(9.0)],
        )
    };
    exact(
        call("FV", vec![n(9.0), n(39.0), n(0.0), n(principal), n(0.0)]),
        target,
    );
    exact(rate(target), 9.0);
    error(rate(target.next_down()), Num);

    // Scale the same principal down by 2^56 to put the 40th root next to one.
    let mut flows = vec![0.0; 41];
    flows[0] = -1.0;
    flows[1] = f64::from_bits(0x37d5_c72f_b155_2d76);
    exact(
        call("MIRR", vec![arr(vec![flows]), n(0.0), n(9.0)]),
        -f64::EPSILON / 2.0,
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-ium9h. LN(q) times the
/// stored seventh rounds to a midpoint in x87 precision and then down.
/// Direct binary64 multiplication and dividing LN(q) by seven both
/// give a root one ulp higher, which changes the RATE balance.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_rate_and_mirr_store_the_exponent_of_a_seventh_root() {
    let q = f64::from_bits(0x4028_59b3_a8b8_2586);
    let guess = q - 1.0;
    let root = f64::from_bits(0x3ff6_ddaa_8ef0_b656);
    let period = 1.0 / 7.0;
    let rate = |target| {
        call(
            "RATE",
            vec![n(period), n(0.0), n(1.0), n(target), n(0.0), n(guess)],
        )
    };
    exact(
        call("FV", vec![n(guess), n(period), n(0.0), n(1.0), n(0.0)]),
        -root,
    );
    exact(rate(-root), guess);
    exact(rate(-root.next_up()), f64::from_bits(0x4026_59b3_a8b8_258d));
    let flows = arr(vec![vec![-1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, q]]);
    exact(call("MIRR", vec![flows, n(0.0), n(0.0)]), root - 1.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-9et3a. Both square roots
/// reach binary64 midpoints in x87 precision. FV and RATE take the
/// reciprocal of the stored root of q. MIRR takes the root of the
/// stored reciprocal, one ulp lower here.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_rate_and_mirr_distinguish_the_order_of_root_and_reciprocal() {
    let q = f64::from_bits(0x3ff8_335c_0aae_d790);
    let guess = q - 1.0;
    let discount = f64::from_bits(0x3fea_04f5_1c22_6f9b);
    let rate = |target| {
        call(
            "RATE",
            vec![n(-0.5), n(0.0), n(1.0), n(target), n(0.0), n(guess)],
        )
    };
    exact(
        call("FV", vec![n(guess), n(-0.5), n(0.0), n(1.0), n(0.0)]),
        -discount,
    );
    exact(rate(-discount), guess);
    exact(
        rate(-discount.next_down()),
        f64::from_bits(0x3fe0_66b8_155d_af24),
    );
    let flows = arr(vec![vec![-q, 0.0, 1.0]]);
    exact(
        call("MIRR", vec![flows, n(0.0), n(0.0)]),
        f64::from_bits(0xbfc7_ec2b_8f76_4198),
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-g4ant. For period -1, FV and
/// RATE multiply by the stored reciprocal of q. With reinvestment base
/// -q the two receipts cancel down to a subnormal sum. Compounding it
/// gives -principal, which MIRR divides by -q. The two rounding orders
/// land on opposite sides of the smallest normal in both directions.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_divides_the_compounded_sum_while_fv_and_rate_use_the_reciprocal() {
    let unit = f64::MIN_POSITIVE;
    for (base, receipt, expected_fv, expected_rate, expected_mirr) in [
        (
            0x3fff_fdcb_6bf9_8046,
            0x0014_008d_339a_4d01,
            -unit,
            Some(0x3ff0_01e3_ff6e_3cb0),
            -1.0,
        ),
        (0x3fff_fe2f_fc7d_e030, 0x0014_0074_0abc_6cb7, 0.0, None, 0.0),
    ] {
        let q = f64::from_bits(base);
        let principal = (q * unit).next_down();
        let guess = q - 1.0;
        exact(
            call("FV", vec![n(guess), n(-1.0), n(0.0), n(principal), n(0.0)]),
            expected_fv,
        );
        let rate = call(
            "RATE",
            vec![n(-1.0), n(0.0), n(principal), n(-unit), n(0.0), n(guess)],
        );
        match expected_rate {
            Some(word) => exact(rate, f64::from_bits(word)),
            None => error(rate, Num),
        }
        let flows = arr(vec![vec![f64::from_bits(receipt), q * unit, -unit]]);
        exact(
            call("MIRR", vec![flows, n(0.0), n(-1.0 - q)]),
            expected_mirr,
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-gashj. The principal times
/// the growth factor rounds to the midpoint below the smallest normal
/// in x87 precision and then to the smallest normal on storage. A
/// single rounding would give a subnormal that flushes to zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_rate_and_mirr_round_to_the_smallest_normal_before_flushing() {
    let principal = f64::from_bits(0x0019_7bd3_4869_c2ec);
    let unit = f64::MIN_POSITIVE;
    let guess = f64::from_bits(0xbfd7_d143_c5df_5f22);
    let fv = |pv| call("FV", vec![n(guess), n(1.0), n(-unit), n(pv), n(0.0)]);
    exact(fv(principal.next_down()), unit);
    exact(fv(principal), 0.0);

    let rate = |pv| {
        call(
            "RATE",
            vec![n(1.0), n(-unit), n(pv), n(unit), n(0.0), n(guess)],
        )
    };
    error(rate(principal.next_down()), Div0);
    exact(rate(principal), f64::from_bits(0xbfd7_e1a6_13b2_50cc));

    // The second running power is the same growth factor as in FV.
    let reinvest = f64::from_bits(0xbfca_9392_a01d_27b4);
    let mirr = |v| call("MIRR", vec![arr(vec![vec![v, -unit]]), n(0.0), n(reinvest)]);
    exact(mirr(principal.next_down()), -1.0);
    exact(mirr(principal), f64::from_bits(0x3fd0_c52b_dfc6_24d8));
}

/// Touchstone Excel 16.0.20625.20206, dc-1zy5e. The exact product
/// of principal and 1 + rate lies just below the overflow midpoint.
/// It rounds to that midpoint in x87 precision, then overflows on
/// storage. RATE reaches this rate on its second balance.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fv_and_rate_store_the_grown_principal_before_cancellation() {
    let principal = f64::from_bits(0x7fe3_f115_4a3e_3de5);
    let payment = -f64::MAX.next_down();
    let rate = f64::from_bits(0x3fe3_597f_a98e_2be2);
    let guess = f64::from_bits(0x3fe3_514e_82a4_b30d);
    let balance = |r, pv| call("FV", vec![n(r), n(1.0), n(payment), n(pv), n(0.0)]);
    exact(
        balance(guess, principal),
        f64::from_bits(0x7f44_6b9a_ebc4_d000),
    );
    exact(balance(rate, principal.next_down()), 0.0);
    error(balance(rate, principal), Num);
    let solve = |pv| {
        call(
            "RATE",
            vec![n(1.0), n(payment), n(pv), n(0.0), n(0.0), n(guess)],
        )
    };
    exact(solve(principal.next_down()), rate);
    error(solve(principal), Num);
}

/// Touchstone Excel 16.0.20625.20206, dc-1zy5e. The third running
/// power gives the same overflow midpoint as the FV case above.
/// With a finance base of -1 the two equal outlays cancel, so the
/// zero divisor takes precedence over the compounding overflow.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_checks_cancelling_outlays_before_compounding() {
    let receipt = f64::from_bits(0x7fe3_f115_4a3e_3de5);
    let outlay = f64::from_bits(0x7feb_5540_bcb8_a1fa);
    let reinvest = f64::from_bits(0x3fc5_dafa_48d3_fa48);
    let mirr = |v, first: f64| {
        call(
            "MIRR",
            vec![arr(vec![vec![v, -first, -outlay]]), n(-2.0), n(reinvest)],
        )
    };
    exact(mirr(receipt.next_down(), 1.0), 0.0);
    error(mirr(receipt, 1.0), Num);
    error(mirr(receipt, outlay), Div0);
    error(mirr(receipt, outlay.next_down()), Num);
}

/// Touchstone Excel 16.0.20625.20206, dc-bnykr. Squaring the stored
/// square of 1 + guess gives 0x401b2126ba0509de. Multiplying by the
/// base four times gives the next word. FV and RATE use the former,
/// while MIRR advances its running power once per flow.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_fv_and_mirr_form_the_fourth_power_in_different_orders() {
    let guess = f64::from_bits(0x3fe3_a41e_99a5_3162);
    let payment = f64::from_bits(0xbfe7_09ad_e0be_b3c5);
    let unit = 4.0 * f64::EPSILON;
    let fv = |v| call("FV", vec![n(guess), n(4.0), n(v), n(1.0), n(0.0)]);
    exact(fv(payment.next_down()), unit);
    exact(fv(payment), 0.0);
    exact(fv(payment.next_up()), -unit);

    let rate = |target| {
        call(
            "RATE",
            vec![n(4.0), n(payment), n(1.0), n(target), n(0.0), n(guess)],
        )
    };
    exact(rate(0.0), guess);
    exact(rate(-unit), guess.next_up());

    let outlay = f64::from_bits(0x4010_cfa4_b14f_4718);
    let mirr = |v: f64| {
        call(
            "MIRR",
            vec![arr(vec![vec![1.0, -v, 0.0, 0.0]]), n(0.0), n(guess)],
        )
    };
    exact(mirr(outlay), 0.0);
    exact(mirr(outlay.next_up()), -f64::EPSILON / 2.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-6vaet. For -1 period the
/// growth factor is the reciprocal of 1 + rate. Rounding it through
/// x87 gives the even word below the midpoint. Direct division gives
/// the next word, reversing the sign of FV and making both RATEs fail.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_and_fv_keep_the_rounded_reciprocal_for_minus_one_period() {
    let guess = f64::from_bits(0x3fe9_edd9_4949_cb54);
    let residual = f64::EPSILON / 2.0;
    let rate = |target| {
        call(
            "RATE",
            vec![n(-1.0), n(1.0), n(1.0), n(target), n(0.0), n(guess)],
        )
    };
    exact(
        call("FV", vec![n(guess), n(-1.0), n(1.0), n(1.0), n(0.0)]),
        residual,
    );
    exact(rate(residual), guess);
    exact(rate(-residual), f64::from_bits(0x3fe9_f60a_7033_4429));
}

/// Excel20527 adjacent words isolate RATE's three post-budget checks (fix1 batch4 service packets).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_checks_the_last_step_balance_and_rate_after_its_budget() {
    for (function, args, expected) in [
        (
            "RATE",
            [
                0x4039000000000000,
                0x0000000000000000,
                0x3ff0000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x3f83b91149d231bf,
            ],
            Some(0xbfefe374d571412f),
        ),
        (
            "RATE",
            [
                0x4039000000000000,
                0x0000000000000000,
                0x3ff0000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x3f83b91149d231c0,
            ],
            None,
        ),
        (
            "RATE",
            [
                0x402e000000000000,
                0x0000000000000000,
                0x3ff0000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x3fdcb0a4cba50c3a,
            ],
            None,
        ),
        (
            "RATE",
            [
                0x402e000000000000,
                0x0000000000000000,
                0x3ff0000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x3fdcb0a4cba50c3b,
            ],
            Some(0xbfefff2e48e8a71d),
        ),
        (
            "RATE",
            [
                0x4034000000000000,
                0x0000000000000000,
                0x4bc679555558061b,
                0x0000000000000000,
                0x0000000000000000,
                0x3fb999999999999a,
            ],
            Some(0xbfeff8bbf9f0e361),
        ),
        (
            "RATE",
            [
                0x4034000000000000,
                0x0000000000000000,
                0x4bc679555558061c,
                0x0000000000000000,
                0x0000000000000000,
                0x3fb999999999999a,
            ],
            None,
        ),
    ] {
        let value = call(
            function,
            args.into_iter().map(|v| n(f64::from_bits(v))).collect(),
        );
        match expected {
            Some(bits) => exact(value, f64::from_bits(bits)),
            None => error(value, Num),
        }
    }
}

/// dc-j9k.788 (fuzz sweep, Excel 16.0.20625.20142): PPMT(0.2958, ~3149, ~5979, 1.1e8), a principal near
/// 1e-290 after exp(-(remaining * log1p(rate))) of about -732. The sweep's 32 rows read Excel's bits.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ppmt_deep_tail_principal_matches_excel_fuzz_rows() {
    for (rate, per, nper, pv, expected) in [
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f93, 0x41c4b6348305a974, 0x8281dbcc44b5134c),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6fbcb5d624f93, 0x41c4b6348305a974, 0x81c2568df5139d39),
        (0x3fd2edd54ead18fa, 0x40a89b441db29500, 0x40b6dbcb5d624f93, 0x41c4b6348305a974, 0x8281dbcc44210272),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b7164ff55b9d2c, 0x41c4b6348305a974, 0x81237bea79efe7a4),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f93, 0x41c4b6348307a974, 0x8281dbcc44b6ccc4),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d850, 0x40b6dbcb5d624f93, 0x41c4b6348305a974, 0x8281dbcc44bcbd82),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb9eeb86df, 0x41c4b6348305a974, 0x8281da9d0f420dfd),
        (0x3fd2edd54ead18fa, 0x40a89b441db62ffe, 0x40b6dbcb5d624f93, 0x41c4b6348305a974, 0x8281dbcc4c7871da),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f93, 0x41c4b6348305ad72, 0x8281dbcc44b516bd),
        (0x3fd2edd54ead18fa, 0x40a89b401db2d500, 0x40b6dbcb5d624f93, 0x41c4b6348305a974, 0x8281d28d8a00367a),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f93, 0x41c4b634830461c6, 0x8281dbcc44b3f8c2),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6a146c56901fa, 0x41c4b6348305a974, 0x83e05e65087c1bfd),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f83, 0x41c4b6348305a974, 0x8281dbcc44b55cf6),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d501, 0x40b6dbcb5d624f93, 0x41c4b6348305a974, 0x8281dbcc44b51587),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f91, 0x41c4b6348305a974, 0x8281dbcc44b51c39),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f93, 0x4234b6348305a974, 0x82f1dbcc44b5134c),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d4fc, 0x40b6dbcb5d624f93, 0x41c4b6348305a974, 0x8281dbcc44b50a5e),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbc8ce06269d, 0x41c4b6348305a974, 0x8281e7a8ae5b9cce),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d60a214, 0x41c4b6348305a974, 0x8281dbcc4c7871da),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f93, 0x41c4b6348305a964, 0x8281dbcc44b5133e),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6fbcb5d624f93, 0x41d4b6348305a974, 0x81d2568df5139d39),
        (0x3fd2edd54ead18fa, 0x40a85c45feae3c78, 0x40b6dbcb5d624f93, 0x41c4b6348305a974, 0x81c4e4f9d10eb909),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f93, 0x41c4b6348305ad29, 0x8281dbcc44b5167e),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f83, 0x41c4b6348305ad27, 0x8281dbcc44b56027),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d850, 0x40b6dbcb5d624f93, 0x41c4b6348305a970, 0x8281dbcc44bcbd7f),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b7164ff55b9d2c, 0x41c4b0e725b5042a, 0x812376ed91e112ad),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d327, 0x40b6dbcb5d624f93, 0x41c4b6348307a974, 0x8281dbcc44b286ed),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6dbcb5d624f93, 0x41b4b6348305a974, 0x8271dbcc44b5134c),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6a146c56901fc, 0x41c4b6348305a974, 0x83e05e65087c13cd),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d510, 0x40b6dbcb5d60a214, 0x41c4b6348305a974, 0x8281dbcc4c789591),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d501, 0x40b6dbcb5d624f93, 0x41c4b6348305a964, 0x8281dbcc44b51579),
        (0x3fd2edd54ead18fa, 0x40a89b441db2d500, 0x40b6a14683dfcaae, 0x41c4b6348305a974, 0x83e05f7b04c8a6e1),
    ] {
        exact(
            call("PPMT", vec![n(f64::from_bits(rate)), n(f64::from_bits(per)), n(f64::from_bits(nper)), n(f64::from_bits(pv))]),
            f64::from_bits(expected),
        );
    }
}

/// Negative-rate period parts retain the quotient before adding FV and flush its underflow store.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn negative_rate_period_parts_keep_the_stored_balance_quotient() {
    for (function, args, expected) in [
        (
            "IPMT",
            [
                0xbfeb1d5e5e8b2839,
                0x40202b35ea975343,
                0x4073d3bd7da241a5,
                0x4057cf6a39beb909,
                0xbf3cc1b4eec831f0,
                0x0000000000000000,
            ],
            0x3f408b66ca318e97,
        ),
        (
            "IPMT",
            [
                0xbfe1284a329fce52,
                0x4019d7d8cb2d671c,
                0x4089e1407b0d06c1,
                0x3f804a2515a1bfd1,
                0x0000000000000000,
                0x3ff0000000000000,
            ],
            0x3f2228c2d534f7b9,
        ),
        (
            "IPMT",
            [
                0xbfdb9a5c2e235584,
                0x401187128878f6b6,
                0x408c9df68c3713c1,
                0x3eb8b4b0da6447b9,
                0xbf9650eebcafbf4a,
                0x0000000000000000,
            ],
            0x3f8065543c21f940,
        ),
        (
            "IPMT",
            [
                0xbfebdc88a9a0c9eb,
                0x401086d4a6bcb273,
                0x407594ca94033f84,
                0x3f827de6d9af7684,
                0x0000000000000000,
                0x3ff0000000000000,
            ],
            0x0000000000000000,
        ),
        (
            "IPMT",
            [
                0xbfe4e2f458601a84,
                0x3ff0000000000001,
                0x3fe350c5b71f5068,
                0x407a1c9b362060d8,
                0x0000000000000000,
                0x0000000000000000,
            ],
            0x40710b126c3f142f,
        ),
        (
            "PPMT",
            [
                0xbf577b7a6fed34bc,
                0x3ff0000000000001,
                0x40427fffffffffff,
                0x3ff0000000000000,
                0xc000000000000000,
                0x3fefffffffffffff,
            ],
            0x3f9c6fd93735876d,
        ),
    ] {
        exact(
            call(
                function,
                args.into_iter().map(|v| n(f64::from_bits(v))).collect(),
            ),
            f64::from_bits(expected),
        );
    }
}
/// Excel20527: PV retains its existing growth stages at every nonzero rate.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pv_uses_the_growth_base_for_tiny_nonzero_rates() {
    for (rate, timing, expected) in [
        (2.0_f64.powi(-53), 0.0, 0xc0c3880000000000),
        (-2.0_f64.powi(-54), 1.0, 0xc0c3880000000000),
        (2.0_f64.powi(-52), 0.0, 0x41155cbffffffe1f),
        (1e-15, 0.0, 0x4117c8c127cc3353),
        (1e-13, 0.0, 0x411558410a348500),
        (-1e-13, 0.0, 0x41155e7fc2d8c43c),
        (1e-13, 1.0, 0x411558410a348769),
    ] {
        exact(
            call(
                "PV",
                vec![n(rate), n(360.0), n(-1000.0), n(10000.0), n(timing)],
            ),
            f64::from_bits(expected),
        );
    }
    exact(
        call("PV", vec![n(0.0), n(360.0), n(-1000.0), n(10000.0)]),
        350000.0,
    );
}

/// Excel 20625 accepts the last in-calendar coupon and rejects a maturity
/// whose surrounding coupon schedule needs a date in year 10000.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_last_bonds_require_an_in_calendar_ending_coupon() {
    for (function, on_coupon, semiannual) in [
        ("ODDLPRICE", 0x4057_8a7a_d0f2_7140, 0x4057_8873_31d6_fb02),
        ("ODDLYIELD", 0x4040_63b8_7492_20bd, 0x4040_4bd1_6574_224f),
    ] {
        let at = |maturity, frequency| {
            dated(
                function,
                vec![n(2958115.0), n(maturity), n(2957916.0), n(0.125), n(0.25), n(100.0), n(frequency)],
            )
        };
        exact(at(2958281.0, 1.0), f64::from_bits(on_coupon));
        error(at(2958282.0, 1.0), Num);
        exact(at(2958282.0, 2.0), f64::from_bits(semiannual));
    }
}

/// Excel 20625 counts the ending coupon before carrying the day through accrual periods.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_last_bonds_carry_accrual_day_independently_of_coupon_count() {
    for (settlement, maturity, interest, frequency, basis, yld, price) in [
        (
            44331.0, 44471.0, 44227.0, 4.0, 0.0,
            0x3fbe_dfd6_d58c_3899, 0x4059_321a_428a_552d,
        ),
        (
            46706.0, 46752.0, 46568.0, 2.0, 1.0,
            0x3fbf_3d21_68e1_f3ca, 0x4059_11ed_c649_ba87,
        ),
        (
            2958419.0, 2958465.0, 2958281.0, 4.0, 1.0,
            0x3fbf_3dc6_8581_c8b0, 0x4059_1208_5fea_614c,
        ),
    ] {
        for (function, argument, expected) in
            [("ODDLYIELD", 100.0, yld), ("ODDLPRICE", 0.1, price)]
        {
            exact(
                dated(
                    function,
                    vec![
                        n(settlement), n(maturity), n(interest), n(0.125),
                        n(argument), n(100.0), n(frequency), n(basis),
                    ],
                ),
                f64::from_bits(expected),
            );
        }
    }
}

/// Excel 20625 keeps the clamped day of an annual coupon after February.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_last_annual_coupons_keep_a_clamped_february_day() {
    for (function, value, expected) in [
        ("ODDLPRICE", 0.25, 0x4057_4311_dffb_06af),
        ("ODDLYIELD", 100.0, 0x3fbc_6d5b_f60e_e9a1),
    ] {
        exact(
            dated(
                function,
                vec![n(43891.0), n(44074.0), n(43524.0), n(0.125), n(value), n(100.0), n(1.0), n(2.0)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Cell and direct logical controls agree. Out-of-calendar numeric dates
/// precede later errors; zero dates defer to later scalar readers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_bonds_validate_dates_and_required_scalar_kinds_in_order() {
    let reference_error = calc_func::value::WorksheetErrorCode::Ref;
    for (function, args, date_count) in [
        (
            "ODDFPRICE",
            vec![
                n(39763.0),
                n(44256.0),
                n(39736.0),
                n(39873.0),
                n(0.0785),
                n(0.0625),
                n(100.0),
                n(2.0),
                n(1.0),
            ],
            4,
        ),
        (
            "ODDLPRICE",
            vec![
                n(39485.0),
                n(39614.0),
                n(39370.0),
                n(0.0375),
                n(0.0405),
                n(100.0),
                n(2.0),
                n(0.0),
            ],
            3,
        ),
        (
            "ODDLYIELD",
            vec![
                n(39485.0),
                n(39614.0),
                n(39370.0),
                n(0.0375),
                n(99.87828601472134),
                n(100.0),
                n(2.0),
                n(0.0),
            ],
            3,
        ),
    ] {
        for index in 0..args.len() {
            let mut logical = args.clone();
            logical[index] = b(true);
            error(dated(function, logical), Value);
        }
        let frequency_index = args.len() - 2;
        for index in 0..date_count {
            let mut outside = args.clone();
            outside[index] = n(-1.0);
            outside[frequency_index] = e(reference_error);
            error(dated(function, outside), Num);
            let mut deferred = args.clone();
            deferred[index] = n(0.0);
            deferred[frequency_index] = e(reference_error);
            error(dated(function, deferred), reference_error);
            let mut zero = args.clone();
            zero[index] = n(0.0);
            error(dated(function, zero), Num);
        }
    }
}

/// Adjacent guesses distinguish the stored unit increment from a magnitude cap.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn irr_checks_the_initial_growth_increment_before_cashflow_signs() {
    for (bits, expected) in [
        (0x433fffffffffffff, Num),
        (0x4340000000000000, Value),
        (0x4340000000000001, Num),
        (0x4340000000000002, Value),
        ((-1.0_f64).to_bits(), Value),
        ((-1.0_f64).to_bits() - 1, Num),
    ] {
        error(call("IRR", vec![n(1.0), n(f64::from_bits(bits))]), expected);
    }
    error(call("IRR", vec![n(1.0), t("0")]), Num);
    error(call("IRR", vec![n(1.0), b(false)]), Num);
}

/// XIRR reads the guess, then scalar coercions and paired-vector cardinality,
/// before date domains or cashflow signs.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xirr_checks_singleton_shape_after_guess_and_scalar_coercion() {
    for args in [
        vec![n(-100.0), n(45000.0)],
        vec![n(0.0), n(-1.0)],
        vec![col(&[-100.0]), col(&[45000.0])],
        vec![t("-100"), t("45000"), t(".1")],
        vec![
            calc_func::value::CalcValue::empty(),
            calc_func::value::CalcValue::empty(),
        ],
    ] {
        error(call("XIRR", args), NA);
    }
    error(call("XIRR", vec![n(-100.0), n(-1.0), t("abc")]), Value);
    error(call("XIRR", vec![n(-100.0), n(-1.0), b(false)]), Value);
    error(call("XIRR", vec![n(-100.0), n(-1.0), n(-1.0)]), Num);
    error(call("XIRR", vec![n(-100.0), col(&[45000.0, 45365.0])]), Num);
}
/// Native Excel20527: quotient FTZ and divisor DAZ differ from accumulator
/// stores. All source cells are normal; Value2 readback retains every word.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn npv_discount_stores_preserve_the_running_sum() {
    let minimum = f64::MIN_POSITIVE;
    exact(
        call(
            "NPV",
            vec![
                n(1.0),
                col(&[0.0, minimum, 2.0 * minimum, 4.0 * minimum, 8.0 * minimum]),
            ],
        ),
        0.0,
    );
    let next = f64::from_bits(minimum.to_bits() + 1);
    exact(
        call("NPV", vec![n(0.0), col(&[next, -minimum, minimum])]),
        next,
    );
    error(
        call(
            "NPV",
            vec![n(f64::from_bits(0xbfeffffffff00000)), col(&[0.0; 32])],
        ),
        Div0,
    );
}

/// Live Excel 16.0.20625.20108 distinguishes quotient overflow from an unusable divisor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn npv_and_mirr_report_overflow_of_a_finite_discount_term() {
    error(call("NPV", vec![n(-0.5), n(0.0), n(f64::MAX)]), Num);
    error(call("NPV", vec![n(-1.5), col(&[0.0, -f64::MAX])]), Num);
    error(call("MIRR", vec![col(&[1.0, -f64::MAX]), n(-0.5), n(0.0)]), Num);

    // The second flow overflows in both calls. At period 26 the denominator
    // is subnormal and Excel reports the unusable divisor.
    let rate = 2.0_f64.powi(-40) - 1.0;
    let mut flows = vec![0.0; 26];
    flows[1] = f64::MAX;
    error(call("NPV", vec![n(rate), col(&flows)]), Num);
    flows.push(0.0);
    error(call("NPV", vec![n(rate), col(&flows)]), Div0);
}

/// Native service packets batch6-public-regression-controls.json: finance
/// poles, signed root domains, intermediate stores and error precedence.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_discount_and_root_stages_follow_native_controls() {
    let mirr =
        |flows: &[f64], finance, reinvest| call("MIRR", vec![col(flows), n(finance), n(reinvest)]);
    exact(mirr(&[-1.0, 0.0, 4.0], -1.0, 0.0), 1.0);
    exact(
        mirr(&[-1.0, 0.0, f64::from_bits(0x3fefffffffffffff)], 0.0, 0.0),
        0.0,
    );
    exact(
        mirr(
            &[-1.0, 0.0, 0.0, f64::from_bits(0x4dbfaa911f213a68)],
            0.0,
            0.0,
        ),
        f64::from_bits(0x44894f501aa20f92),
    );
    exact(mirr(&[1.0, 0.0, 0.0, -1.0], -2.0, 0.0), -2.0);
    error(mirr(&[1.0, -1.0, 0.0], -2.0, 0.0), Num);

    let minimum = f64::MIN_POSITIVE;
    let mut ratio = vec![0.0; 64];
    ratio[0] = -2.0;
    ratio[63] = minimum;
    exact(mirr(&ratio, 0.0, 0.0), -1.0);

    let mut terms = vec![0.0; 101];
    terms[1] = -minimum;
    terms[2] = -2.0 * minimum;
    terms[100] = 1.0;
    error(mirr(&terms, 1.0, 0.0), Div0);

    let next = f64::from_bits(minimum.to_bits() + 1);
    exact(
        mirr(&[-next, -minimum, -minimum, minimum], -2.0, 0.0),
        f64::from_bits(0xbca0000000000000),
    );
    error(mirr(&[-1.0, 0.0, 0.0, 2.0], 1e80, 0.0), Num);
    error(mirr(&[-1.0, 0.0, 0.0, 0.0, 2.0], 1e100, 1e100), Div0);
}

/// Touchstone Excel 16.0.20625.20206, dc-by5d5. Dividing the
/// smallest negative subnormal by 2^-52 gives a normal outlay.
/// Doubling the divisor flushes the discounted term. Negating
/// the divisor makes the ratio under the square root negative.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_discounts_the_subnormal_outlay_before_flushing() {
    let flows = arr(vec![vec![1.25 * f64::MIN_POSITIVE, -f64::from_bits(1), 0.0]]);
    let mirr = |rate| call("MIRR", vec![flows.clone(), n(rate), n(0.0)]);
    exact(mirr(-1.0 + f64::EPSILON), f64::from_bits(0x3fbe_3779_b97f_4a80));
    error(mirr(-1.0 + 2.0 * f64::EPSILON), Div0);
    error(mirr(-1.0 - f64::EPSILON), Num);
}

/// Excel 16.0.20625.20206, dc-geao9. The finance base -1 makes the
/// ratio negative. Its magnitude rounds first to the midpoint in x87,
/// then to the smallest normal, so the square root fails. One word
/// below, the stored ratio flushes to zero before the sign check.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_rounds_the_ratio_before_testing_the_root_sign() {
    let outlay = -2.0_f64.next_down();
    let receipt = f64::from_bits(0x001f_ffff_ffff_fffe);
    let mirr = |x| call("MIRR", vec![arr(vec![vec![x, outlay, 0.0]]), n(-2.0), n(0.0)]);
    exact(mirr(receipt.next_down()), -1.0);
    error(mirr(receipt), Num);

    // With the outlay first and zero rates the same ratio is positive.
    // Its nineteenth root is large enough to move the answer off -1.
    let mut flows = vec![0.0; 20];
    flows[0] = outlay;
    flows[1] = receipt;
    exact(
        call("MIRR", vec![arr(vec![flows]), n(0.0), n(0.0)]),
        (-1.0_f64).next_up(),
    );
}

/// Touchstone Excel 16.0.20625.20206, dc-it1ff. The last receipt
/// is discounted by the stored square of the reinvestment base.
/// Multiplying that square by the base through x87 gives the terminal
/// power. Rounding the product only once exchanges the two answers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_rounds_the_third_reinvestment_product_through_x87() {
    let flows = arr(vec![vec![-1.0, 0.0, 1.0]]);
    let mirr = |rate| call("MIRR", vec![flows.clone(), n(0.0), n(f64::from_bits(rate))]);
    exact(mirr(0x3fd5_3a48_4b17_4d28), -f64::EPSILON / 2.0);
    exact(mirr(0xbfda_3afe_fe8a_b3c8), 0.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-mgiyp. At zero rates
/// the stored sum of the first two amounts is one or its successor.
/// Swapping the signs puts that sum in the denominator. In either
/// stream the smaller ratio has a square root one word below one.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_rounds_both_streams_before_the_square_root() {
    let tiny = f64::from_bits(0x3ca0_0200_0000_0000);
    let mirr = |flows| call("MIRR", vec![arr(vec![flows]), n(0.0), n(0.0)]);
    let outlay = -1.0 - f64::EPSILON;
    exact(mirr(vec![1.0, tiny, outlay]), -f64::EPSILON / 2.0);
    exact(mirr(vec![1.0, tiny.next_up(), outlay]), 0.0);
    exact(mirr(vec![-1.0, -tiny, 1.0]), 0.0);
    exact(mirr(vec![-1.0, -tiny.next_up(), 1.0]), -f64::EPSILON / 2.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-6vaet. The discounted unit
/// outlay rounds to the smaller receipt through x87. A single rounding
/// would cancel the larger receipt instead.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_rounds_the_discounted_unit_outlay_before_division() {
    let rate = f64::from_bits(0x3fe9_edd9_4949_cb54);
    let receipt = f64::from_bits(0x3fe1_ad41_9168_a95a);
    let mirr = |v| call("MIRR", vec![arr(vec![vec![v, -1.0]]), n(rate), n(0.0)]);
    exact(mirr(receipt), 0.0);
    exact(mirr(receipt.next_up()), f64::EPSILON);
}

/// Touchstone Excel 16.0.20625.20108, dc-ypa4. With zero rates the
/// discounted ratio is the last cashflow exactly. These roots round to a
/// binary64 midpoint in x87 precision before the binary64 store.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_degree_two_stores_the_x87_square_root() {
    for (ratio, expected) in [
        (0x3ff0_0000_0000_0003, 0x3cc0_0000_0000_0000),
        (0x3ff0_0000_0000_0007, 0x3cd0_0000_0000_0000),
        (0x3fef_ffff_ffff_fff3, 0xbcc8_0000_0000_0000),
        (0x3ff0_0000_0000_001f, 0x3cf0_0000_0000_0000),
    ] {
        let flows = [-1.0, 0.0, f64::from_bits(ratio)];
        exact(
            call("MIRR", vec![col(&flows), n(0.0), n(0.0)]),
            f64::from_bits(expected),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-461hu. The same product as
/// in FV occurs when compounding the initial receipt by the terminal
/// power. Only the larger receipt survives to be divided by the base.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_rounds_the_compounded_receipt_before_flushing() {
    let rate = f64::from_bits(0xbfe4_988c_3497_cbc3);
    let receipt = f64::from_bits(0x003f_7ea2_e48f_9db1);
    for (amount, expected) in [
        (receipt.next_down(), -1.0),
        (receipt, f64::from_bits(0x3ffc_e566_48b1_68ca)),
    ] {
        let flows = arr(vec![vec![amount, -f64::MIN_POSITIVE]]);
        exact(call("MIRR", vec![flows, n(0.0), n(rate)]), expected);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-tbzeb. Both exact discounted
/// receipts fall below the midpoint just under the smallest normal.
/// Only the first reaches the midpoint at x87 precision. Its binary64
/// store rounds up to the even word and the receipt survives.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_rounds_the_discounted_receipt_before_flushing() {
    let first = f64::from_bits(0x000f_ff00_0fff_0010);
    let unit = f64::MIN_POSITIVE;
    for (receipt, rate, expected) in [
        (
            first,
            0xbf2f_fe00_1ffd_f000,
            f64::from_bits(0x3fda_7cd1_cce0_2134),
        ),
        (first.next_down(), 0xbf2f_fe00_1ffe_1000, -1.0),
    ] {
        let flows = arr(vec![vec![unit, receipt, -unit]]);
        exact(
            call("MIRR", vec![flows, n(0.0), n(f64::from_bits(rate))]),
            expected,
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-3155a. The squared reinvestment
/// base is the second beta shape in the seven-tenths test. Compounding the
/// first receipt gives exactly the stored 0.7. After division by the base
/// the receipt equals the outlay. One word up gives a nonzero return.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_compounds_the_receipt_before_cancellation() {
    let receipt = f64::from_bits(0x3fa4_9623_a331_c605);
    let outlay = f64::from_bits(0xbfc5_795e_f020_9ee1);
    let rate = f64::from_bits(0x4009_6136_8660_012e);
    for (amount, expected) in [(receipt, 0.0), (receipt.next_up(), f64::EPSILON)] {
        let flows = arr(vec![vec![amount, outlay]]);
        exact(call("MIRR", vec![flows, n(0.0), n(rate)]), expected);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-27lhn. A receipt one ulp
/// above the outlay d gives a ratio of 1 + 2^-52 / d. At the first
/// d above 4096/2049 this rounds to 1 + 2^-53 in x87 precision,
/// then to one in binary64. The previous d gives a nonzero return.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_stores_the_one_period_ratio_before_subtracting_one() {
    let d = f64::from_bits(0x3fff_fc00_7ff0_0200);
    for (outlay, expected) in [(d.next_down(), f64::EPSILON), (d, 0.0)] {
        let flows = vec![-outlay, outlay.next_up()];
        exact(call("MIRR", vec![arr(vec![flows]), n(0.0), n(0.0)]), expected);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-i7w4z. A discount base of -1
/// alternates the signs. At 2^-54 + 2^-65 the first subtraction rounds
/// to a midpoint in x87 precision, then to -1. Adding 1 leaves zero.
/// One input word higher it leaves 2^-53. Reversing the flows' signs
/// puts that cancellation in the denominator.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_stores_each_discounted_sum_before_cancellation() {
    let tiny = f64::from_bits(0x3c90_0200_0000_0000);
    let gap = f64::EPSILON / 2.0;
    let receipts = |x| call("MIRR", vec![col(&[x, 1.0, 1.0, -gap]), n(0.0), n(-2.0)]);
    let outlays = |x: f64| call("MIRR", vec![col(&[-x, -1.0, -1.0, gap]), n(-2.0), n(0.0)]);
    exact(receipts(tiny), -1.0);
    exact(receipts(tiny.next_up()), -2.0);
    error(outlays(tiny), Div0);
    exact(outlays(tiny.next_up()), 0.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-0rn01. Discounting the outlay
/// by 1 or -1 sets the sign of the cube root. Subtracting one rounds to
/// a midpoint in x87 precision, with a different spacing on each side of -1.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_subtracts_one_from_the_signed_cube_root_in_x87_precision() {
    for (receipt, finance, expected) in [
        (0x3d27_93ab_7230_8453, 0.0, 0xbfef_ffb7_2be2_7fc0),
        (0x3d30_64fa_38cd_14ba, -2.0, 0xbff0_0028_a566_c0ce),
    ] {
        let flows = [f64::from_bits(receipt), -1.0, 0.0, 0.0];
        exact(call("MIRR", vec![col(&flows), n(finance), n(0.0)]), f64::from_bits(expected));
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-d3bsm. With both rates zero,
/// the second flow gives the ratio and the trailing zeros set the root degree.
/// Rounding 1/periods through x87 puts the stored exponent one binary64
/// step above direct division at 2731 periods and one below at 4623.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_stores_the_x87_reciprocal_of_the_period_count() {
    for (periods, exponent, expected) in [
        (2731, 34, 0x3f81_bfe3_d25b_cb00),
        (2731, -147, 0xbfa2_c025_98a6_caf0),
        (4623, 189, 0x3f9d_6eca_b84b_7340),
        (4623, -183, 0xbf9b_b6ee_12f6_e380),
    ] {
        let mut flows = vec![0.0; periods + 1];
        flows[0] = -1.0;
        flows[1] = 2.0_f64.powi(exponent);
        exact(
            call("MIRR", vec![arr(vec![flows]), n(0.0), n(0.0)]),
            f64::from_bits(expected),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-uod2w. With a base of ±2^-52
/// the twentieth divisor is normal (2^-988), but the terminal power is
/// subnormal (2^-1040). One more flow reads that power as a divisor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_flushes_the_terminal_power_before_compounding() {
    let mut flows = [0.0; 21];
    flows[0] = 1_048_576.0;
    flows[1] = -1.0;
    let eval = |count, base| {
        call("MIRR", vec![arr(vec![flows[..count].to_vec()]), n(0.0), n(base - 1.0)])
    };
    for base in [f64::EPSILON, -f64::EPSILON] {
        exact(eval(20, base), -1.0);
        error(eval(21, base), Div0);
    }
    // At ±2^-51 even the terminal power is normal.
    exact(eval(20, 2.0 * f64::EPSILON), f64::from_bits(0xbfef_ffff_ffff_fff8));
    exact(eval(20, -2.0 * f64::EPSILON), f64::from_bits(0xbff0_0000_0000_0004));

    // An odd-indexed positive flow gives a negative ratio for an even
    // root. Flushing the power precedes that domain check.
    flows[..3].copy_from_slice(&[0.0, 1.0, -1.0]);
    let signed = |base| call("MIRR", vec![arr(vec![flows.to_vec()]), n(0.0), n(base - 1.0)]);
    error(signed(-16.0 * f64::EPSILON), Num);
    exact(signed(-8.0 * f64::EPSILON), -1.0);
}

/// Excel 20625 returns #NUM! for overflow in either function with a finite divisor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_positive_term_overflow_keeps_divisor_errors_distinct() {
    let below = f64::from_bits((-1.0_f64).to_bits() + 1);
    let above = f64::from_bits((-1.0_f64).to_bits() - 1);
    for rate in [below, above] {
        let mut flows = vec![0.0; 16];
        flows[0] = -1.0;
        flows[15] = 2.0_f64.powi(250);
        error(call("MIRR", vec![col(&flows), n(0.0), n(rate)]), Num);
        error(call("NPV", vec![n(rate), col(&flows)]), Num);

        flows.resize(21, 0.0);
        flows[15] = 0.0;
        flows[20] = 1.0;
        error(call("MIRR", vec![col(&flows), n(0.0), n(rate)]), Div0);
    }
}

/// Excel 20527 distinguishes final normalization overflow from term overflow.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_zero_finance_divisor_precedes_final_positive_overflow() {
    let below = (-1.0_f64).next_down();
    let mut flows = vec![0.0; 16];
    flows[1] = -1.0;
    flows[15] = 1.5 * 2.0_f64.powi(243);
    error(call("MIRR", vec![col(&flows), n(-1.0), n(below)]), Div0);
    // Overflow in a positive term itself still precedes the finance divisor.
    flows[15] = 2.0 * 2.0_f64.powi(243);
    error(call("MIRR", vec![col(&flows), n(-1.0), n(below)]), Num);

    // Two finite positive terms can overflow their running sum before the
    // final normalization; Excel reports NUM for this ordering.
    flows.fill(0.0);
    flows[0] = 2.0_f64.powi(1023);
    flows[6] = -1.0;
    flows[14] = 2.0_f64.powi(295);
    error(call("MIRR", vec![col(&flows), n(-1.0), n(below)]), Num);
}

/// dc-j9k.499 (Excel 16.0.20625 through Touchstone, lane fxc1, 2026-12-12): MIRR runs one pass over
/// the flows with both streams' powers, an error does not stop it and the last one stands - rows of
/// fuzz seeds 20261216, 20261231 and 20261232 where the earlier ordering of the two streams gave
/// the other error (70,493 + 22,220 rows of the four seeds now bit-exact).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_takes_the_last_error_of_one_pass_over_both_streams() {
    let bits = |h: &[u64]| h.iter().map(|b| f64::from_bits(*b)).collect::<Vec<_>>();
    for (flows, finance, reinvest, expected) in [
        (
            &[0xffefffffffffffff_u64, 0x0010000000000000, 0x4076800000000000, 0xbcd203af9ee75616,
              0x4024000000000000, 0xfe37e43c8800759c, 0x2b2bff2ee48e0530][..],
            0x3ff8000000000000_u64, 0x6e10000000000000_u64, Div0,
        ),
        (
            &[0x8031fa182c40c60d, 0x3ff0000000000000, 0xbd719799812dea11, 0x3cd203af9ee75616,
              0x7fefffffffffffff, 0x7fefffffffffffff, 0x41c0000000000000][..],
            0x7e37e43c8800759e, 0xbe7ad7f29abcaf48, Num,
        ),
        (
            &[0x54b249ad2594c37d, 0xbddb7cdfd9d7bdbb, 0x3fe0000000000000, 0xbff0000000000000,
              0x4330000000000000, 0x7fefffffffffffff, 0x3ddb7cdfd9d7bdbb][..],
            0x7fefffffffffffff, 0xbfb9999999999998, Num,
        ),
        (
            &[0xffefffffffffffff, 0x3f1a36e2eb1c432d, 0xffefffffffffffff, 0x3f847ae147ae147b,
              0x0031fa182c40c60d, 0x4024000000000000, 0x4260000000000000][..],
            0xbd719799812dea11, 0x6f90000000000000, Div0,
        ),
        (
            &[0x8010000000000000, 0x8031fa182c40c60d, 0x3fb999999999999a, 0xffefffffffffffff][..],
            0xbf747ae147ae147b, 0x7da0000000000000, Num,
        ),
        (
            &[0xc076800000000000, 0x7fefffffffffffff, 0xfe37e43c8800759c, 0x2b2bff2ee48e0530,
              0xbf1a36e2eb1c432d, 0x0031fa182c40c60d, 0x3fb999999999999a][..],
            0x5c30000000000000, 0xbf50624dd2f1a9fc, Div0,
        ),
    ] {
        let args = vec![col(&bits(flows)), n(f64::from_bits(finance)), n(f64::from_bits(reinvest))];
        error(call("MIRR", args), expected);
    }
}

/// Excel 16.0.20625.20108 resolves competing discount errors by cashflow position.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_zero_finance_divisor_competes_with_positive_discount_overflow() {
    let reinvest = (-1.0_f64).next_down();
    let mirr = |flows: &[f64]| call("MIRR", vec![col(flows), n(-1.0), n(reinvest)]);
    let mut flows = vec![0.0; 16];
    flows[1] = -1.0;
    flows[4] = 2.0_f64.powi(1024 - 52 * 4);
    flows[5] = -1.0;
    error(mirr(&flows), Div0);

    // A later overflowing term supersedes the zero finance divisor.
    flows[6] = 2.0_f64.powi(1024 - 52 * 6);
    error(mirr(&flows), Num);
    flows[7] = -1.0;
    error(mirr(&flows), Div0);

    // The first overflow from adding finite terms supplies its position.
    flows.fill(0.0);
    flows[0] = 2.0_f64.powi(1023);
    flows[4] = 2.0_f64.powi(1023 - 52 * 4);
    flows[5] = -1.0;
    flows[6] = 2.0_f64.powi(1023 - 52 * 6);
    error(mirr(&flows), Div0);

    flows[6] = 2.0_f64.powi(1024 - 52 * 6);
    error(mirr(&flows), Num);
    flows[7] = -1.0;
    error(mirr(&flows), Div0);
}

/// Excel 20527 retains a finite compounded MIRR after normalization overflow.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_compounds_positive_cashflows_before_publishing_overflow() {
    let mut flows = vec![0.0; 16];
    flows[14] = -2.0_f64.powi(132);
    flows[15] = 2.0_f64.powi(203);
    exact(
        call("MIRR", vec![col(&flows), n((-1.0_f64).next_down()), n((-1.0_f64).next_up())]),
        f64::from_bits(0xbfeffffffffffdb4),
    );
    flows[14] = -2.0_f64.powi(300);
    error(call("MIRR", vec![col(&flows), n((-1.0_f64).next_down()), n((-1.0_f64).next_up())]), Num);
}

/// dc-gh2kb, Touchstone Excel 16.0.20625.20206. The two small discounted terms each
/// round away in the forward sum. Adding them together first moves the root up one
/// ULP. Only the initial flow is negative, so its discount is independent of rate.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_keeps_forward_rounding_when_normalization_would_overflow() {
    let mut flows = [0.0; 16];
    flows[0] = -2.0_f64.powi(200);
    flows[1] = f64::from_bits(0x7ad0_0000_0000_0007);
    flows[2] = 0.375 * 2.0_f64.powi(837);
    flows[3] = 0.375 * 2.0_f64.powi(784);
    for finance in [(-1.0_f64).next_down(), (-1.0_f64).next_down().next_down(), 0.0] {
        exact(call("MIRR", vec![col(&flows), n(finance), n((-1.0_f64).next_up())]), 0.0);
    }
}

/// Excel 16.0.20625 (Touchstone, lt2, dc-6hlvj; 39 probes and the lane intake's 5 sweep rows): when
/// the reinvestment power is still finite at the last flow and only the final compounding (power n)
/// overflows, MIRR is #NUM! before the finance divisor is looked at; when the power had already
/// overflowed inside the positive stream, a zero or overflowed finance divisor answers #DIV/0!
/// (the fuzz row of dc-j9k.727).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_final_growth_overflow_precedes_the_finance_divisor() {
    let mirr = |flows: &[f64], finance: f64, reinvest: f64| call("MIRR", vec![col(flows), n(finance), n(reinvest)]);
    // Four flows: (1e100)^3 is finite, (1e100)^4 overflows.
    for finance in [-1.0, -1e200, 1e200, 1e160] {
        for reinvest in [1e100, 1e80, -1e100] {
            error(mirr(&[-100.0, 50.0, -30.0, 200.0], finance, reinvest), Num);
            error(mirr(&[100.0, -50.0, 30.0, -200.0], finance, reinvest), Num);
        }
    }
    // Five flows: (1e70)^4 is finite and (1e70)^5 overflows; (1e100)^4 already overflows.
    let five = [-457.6, 0.0226, 113.35, 7.86e7, -0.00302];
    for finance in [-1.0, 1e100, 1e200] {
        error(mirr(&five, finance, 1e70), Num);
        error(mirr(&five, finance, 1e100), Div0);
    }
    let four = [-457.6, 0.02, 7.84e7, -0.003];
    error(mirr(&four, f64::from_bits(0x6174_8f29_3bc6_7af5), f64::from_bits(0x51d7_e2a8_47b7_31ac)), Num);
    let sweep = [
        f64::from_bits(0xc17d_6b16_db95_fd9c),
        f64::from_bits(0x3e39_8f50_3a0d_9121),
        f64::from_bits(0xc0ea_5889_bb04_33d8),
        f64::from_bits(0x416b_b510_cf26_2d1c),
    ];
    error(mirr(&sweep, f64::from_bits(0xf121_6ecf_5a66_f03a), f64::from_bits(0x5139_172e_c7cf_1225)), Num);
}

/// Excel 16.0.20625 (Touchstone, lt2, dc-6hlvj; 48 probes and the lane intake's 4 sweep rows): the
/// expansion toward -1 (b = (b - 1) / 2) ends once 1 + b is at most 2^-26 = sqrt(DBL_EPSILON) and
/// returns b when the net value there is within the bisection's tolerance, 2e-8 |first flow|. With
/// every date equal the net value is the constant flow sum: -4e-7 returns b, -50 stays #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xirr_expansion_toward_minus_one_ends_at_sqrt_epsilon() {
    let xirr = |flows: &[f64], guess: f64| {
        dated("XIRR", vec![col(flows), col(&vec![44000.0; flows.len()]), n(guess)])
    };
    let near = [-100.0000004, 100.0];
    for (guess, expected) in [
        (-0.5, 0xbfef_ffff_f800_0000_u64),
        (-0.25, 0xbfef_ffff_fa00_0000),
        (0.1, 0xbfef_ffff_f8cc_cccd),
        (-0.9, 0xbfef_ffff_f999_999a),
        (-0.99, 0xbfef_ffff_fae1_47ae),
        (0.0, 0xbfef_ffff_f800_053e),
    ] {
        exact(xirr(&near, guess), f64::from_bits(expected));
    }
    error(xirr(&[-100.0, 50.0], -0.5), Num);
    error(xirr(&[-100.0, 200.0, -50.0], 0.1), Num);
}

/// Excel 16.0.20625 (Touchstone, lt2, dc-6hlvj; 42 probes and the lane intake's sweep row): VDB with
/// start = end at an exhausted book (cost 0, life 1) divides 0 / 0 exactly when the stored declining
/// amount book x rate flushes below DBL_MIN, not only when the rate itself does: salvage 0.5 with a
/// factor below 2 DBL_MIN, salvage 0.25 below 4 DBL_MIN, never for salvage 1 or 2.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn vdb_exhausted_book_divides_when_the_declining_amount_flushes() {
    let tiny = f64::MIN_POSITIVE;
    let vdb = |salvage: f64, factor: f64| call("VDB", vec![n(0.0), n(salvage), n(1.0), n(1.0), n(1.0), n(factor)]);
    for (salvage, below, at) in [(0.5, 1.5 * tiny, 2.0 * tiny), (0.25, 2.0 * tiny, 4.0 * tiny)] {
        error(vdb(salvage, tiny), Div0);
        error(vdb(salvage, below), Div0);
        exact(vdb(salvage, at), 0.0);
        exact(vdb(salvage, 1e-300), 0.0);
    }
    error(vdb(0.5, f64::from_bits(0x0010_0000_0000_00b5)), Div0);
    for salvage in [1.0, 2.0] {
        exact(vdb(salvage, tiny), 0.0);
    }
    // Other windows answer normally at a factor of DBL_MIN.
    exact(call("VDB", vec![n(0.0), n(0.5), n(1.0), n(0.0), n(1.0), n(tiny)]), -0.5);
    exact(call("VDB", vec![n(0.0), n(0.5), n(2.0), n(1.0), n(2.0), n(tiny)]), 0.0);
}

/// Native Excel20527 distinguishes held nonnumeric cells from literal values.
/// An empty collected stream still validates the discount base and cell errors.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn npv_empty_collections_keep_base_validation_and_literal_coercion() {
    let mut sheet = Sheet::new();
    sheet.column(
        1,
        1,
        vec![t("123"), b(true), calc_func::value::CalcValue::empty()],
    );
    let all = sheet.area(1, 1, 3, 1);
    for rate in [0.0, 0.1, -2.0, 1e300] {
        exact(call_on(&mut sheet, "NPV", vec![n(rate), all.clone()]), 0.0);
        for row in 1..=3 {
            let cell = sheet.area(row, 1, row, 1);
            exact(call_on(&mut sheet, "NPV", vec![n(rate), cell]), 0.0);
        }
    }
    error(call_on(&mut sheet, "NPV", vec![n(-1.0), all.clone()]), Div0);
    sheet.column(2, 1, vec![e(NA)]);
    error(call_on(&mut sheet, "NPV", vec![n(-1.0), all]), NA);
    exact(
        call("NPV", vec![n(0.1), t("123")]),
        f64::from_bits(0x405bf45d1745d174),
    );
    exact(
        call("NPV", vec![n(0.1), b(true)]),
        f64::from_bits(0x3fed1745d1745d17),
    );
}

/// Carbon cb28 (dc-ztvv.26.44, Excel 16.0.20625.20108): XIRR and XNPV flatten 2-D
/// ranges/arrays in row-major order (returning #NUM! on length mismatch instead of
/// #REF!) and enforce cell-coercion asymmetry (XIRR: blank->0, text/bool->#VALUE!;
/// XNPV: blank/text/bool->#NUM!; errors propagate in both).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xirr_and_xnpv_flatten_2d_row_major_and_apply_cell_coercion_rules() {
    use calc_func::value::{CalcArray, CalcValue};
    let arr = |rows: Vec<Vec<CalcValue>>| CalcValue::array(CalcArray::from_rows(rows).unwrap());
    let f = f64::from_bits;

    // dc-ztvv.26.44 minimal representative (fuzz-XIRR-r01-000233): 1x1 vs 2x2 -> #NUM!, not #REF!.
    error(
        call(
            "XIRR",
            vec![
                arr(vec![vec![n(f(0xbf1991d0ddab802b))]]),
                arr(vec![
                    vec![n(f(0x3f714b79130eb6fe)), n(f(0xc027b902e836e6fd))],
                    vec![n(f(0xc0825a2c4c4e22b9)), n(f(0x3fcbc210193ace6c))],
                ]),
            ],
        ),
        Num,
    );

    // 2D row-major flattening for XIRR (S1a-03, S1a-08, S1a-10, S1a-13, S1a-16, S3a-2d-3x2-2x3):
    let v2x2 = arr(vec![vec![n(-100.0), n(30.0)], vec![n(40.0), n(51.0)]]);
    let d2x2 = arr(vec![
        vec![n(45000.0), n(45100.0)],
        vec![n(45200.0), n(45365.0)],
    ]);
    let d4x1 = col(&[45000.0, 45100.0, 45200.0, 45365.0]);
    let v1x4 = arr(vec![vec![n(-100.0), n(30.0), n(40.0), n(51.0)]]);
    exact(call("XIRR", vec![v2x2.clone(), d2x2.clone()]), f(0x3fd585bb06666666));
    exact(call("XIRR", vec![v2x2.clone(), d4x1.clone()]), f(0x3fd585bb06666666));
    exact(call("XIRR", vec![v1x4, d2x2.clone()]), f(0x3fd585bb06666666));
    error(
        call(
            "XIRR",
            vec![
                v2x2.clone(),
                arr(vec![
                    vec![n(45000.0), n(45050.0), n(45100.0)],
                    vec![n(45150.0), n(45200.0), n(45365.0)],
                ]),
            ],
        ),
        Num,
    );
    error(call("XIRR", vec![arr(vec![vec![n(-100.0)]]), d2x2.clone()]), Num);
    exact(
        call(
            "XIRR",
            vec![
                arr(vec![
                    vec![n(-500.0), n(100.0)],
                    vec![n(120.0), n(130.0)],
                    vec![n(140.0), n(150.0)],
                ]),
                arr(vec![
                    vec![n(45000.0), n(45060.0), n(45120.0)],
                    vec![n(45180.0), n(45240.0), n(45365.0)],
                ]),
            ],
        ),
        f(0x3fe23d3d36666667),
    );

    // 2D row-major flattening for XNPV (S1a-06, S1a-11, S1a-12, S1a-14, S3a-2d-3x2-2x3):
    exact(call("XNPV", vec![n(0.1), v2x2.clone(), d2x2]), f(0x402b1c2c48998718));
    exact(call("XNPV", vec![n(0.1), v2x2.clone(), d4x1]), f(0x402b1c2c48998718));
    exact(
        call(
            "XNPV",
            vec![
                n(0.1),
                arr(vec![vec![n(-100.0), n(10.0)], vec![n(110.0), n(5.0)]]),
                col(&[45000.0, 45050.0, 45300.0, 45365.0]),
            ],
        ),
        f(0x403020a5ee5459f8),
    );
    error(
        call(
            "XNPV",
            vec![
                n(0.1),
                v2x2,
                arr(vec![
                    vec![n(45000.0), n(45060.0), n(45120.0)],
                    vec![n(45180.0), n(45240.0), n(45365.0)],
                ]),
            ],
        ),
        Num,
    );
    exact(
        call(
            "XNPV",
            vec![
                n(0.08),
                arr(vec![
                    vec![n(-500.0), n(100.0)],
                    vec![n(120.0), n(130.0)],
                    vec![n(140.0), n(150.0)],
                ]),
                arr(vec![
                    vec![n(45000.0), n(45060.0), n(45120.0)],
                    vec![n(45180.0), n(45240.0), n(45365.0)],
                ]),
            ],
        ),
        f(0x405c388ed6ef5ed0),
    );

    // Cell-coercion asymmetry (S1a-18..27, S2a-xnpv-*):
    let dates3 = col(&[45000.0, 45180.0, 45365.0]);
    let blank_val = arr(vec![vec![n(-100.0)], vec![CalcValue::empty()], vec![n(121.0)]]);
    let text_val = arr(vec![vec![n(-100.0)], vec![t("skip")], vec![n(121.0)]]);
    let bool_val = arr(vec![vec![n(-100.0)], vec![b(true)], vec![n(121.0)]]);
    let err_val = arr(vec![vec![n(-100.0)], vec![e(NA)], vec![n(121.0)]]);
    let blank_date = arr(vec![vec![n(45000.0)], vec![CalcValue::empty()], vec![n(45365.0)]]);

    // XIRR: blank coerces to 0.0; text/bool -> #VALUE!; error propagates.
    exact(call("XIRR", vec![blank_val.clone(), dates3.clone()]), f(0x3fcae147a666666b));
    error(call("XIRR", vec![col(&[-100.0, 121.0, 121.0]), blank_date.clone()]), Num);
    error(call("XIRR", vec![text_val.clone(), dates3.clone()]), Value);
    error(call("XIRR", vec![bool_val.clone(), dates3.clone()]), Value);
    error(call("XIRR", vec![err_val.clone(), dates3.clone()]), NA);

    // XNPV: blank, text, and logical cells all yield #NUM! (even when paired); error propagates.
    error(call("XNPV", vec![n(0.1), blank_val.clone(), dates3.clone()]), Num);
    error(call("XNPV", vec![n(0.1), blank_val, blank_date.clone()]), Num);
    error(call("XNPV", vec![n(0.1), text_val, dates3.clone()]), Num);
    error(call("XNPV", vec![n(0.1), bool_val, dates3.clone()]), Num);
    error(call("XNPV", vec![n(0.1), err_val, dates3]), NA);
}

/// Excel 16.0.20625.20108 rate coercion with paired cash flows and dates (dc-j9k.134).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xnpv_reads_blank_and_numeric_text_rates_and_rejects_logicals() {
    let values = col(&[1.0, 2.0]);
    let dates = col(&[1.0, 2.0]);
    let rate_call = |rate| call("XNPV", vec![rate, values.clone(), dates.clone()]);
    error(rate_call(calc_func::value::CalcValue::empty()), Num);
    error(rate_call(b(true)), Value);
    error(rate_call(b(false)), Value);
    error(rate_call(t("bad")), Value);
    error(rate_call(e(NA)), NA);
    exact(rate_call(t("0.1")), f64::from_bits(0x4007feee3a451786));
}

/// Carbon cb28 (dc-ztvv.26.45, Excel 16.0.20625.20108): XIRR arity-3 2D mismatch
/// (#NUM!, not #REF!) and XNPV date bounds (`date < 1.0` -> #NUM!, `2958466..=i32::MAX`
/// -> #NUM!, `>= 2^31` passes x86 `cvttsd2si` check while `years` uses `f64`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xnpv_date_bounds_split_and_i32_wraparound_and_xirr_arity3_2d() {
    use calc_func::value::{CalcArray, CalcValue};
    let arr = |rows: Vec<Vec<CalcValue>>| CalcValue::array(CalcArray::from_rows(rows).unwrap());
    let f = f64::from_bits;

    // dc-ztvv.26.45 minimal representative (fuzz-XIRR-r01-000245, arity=3):
    error(
        call(
            "XIRR",
            vec![
                arr(vec![vec![n(f(0x4039f226d39580b3)), n(f(0xc06a1e204405320c))]]),
                arr(vec![
                    vec![n(f(0xbf9134b947ad068c)), n(f(0xc02f8bd50e3136ed))],
                    vec![n(f(0xc0b6c82716c44a1d)), n(f(0xbf025a63cbdcea02))],
                ]),
                n(f(0xbff0000000000000)),
            ],
        ),
        Num,
    );
    // Same shape with a valid positive guess still returns #NUM! (not #REF!):
    error(
        call(
            "XIRR",
            vec![
                arr(vec![vec![n(-100.0), n(121.0)]]),
                arr(vec![
                    vec![n(45000.0), n(45100.0)],
                    vec![n(45200.0), n(45365.0)],
                ]),
                n(0.1),
            ],
        ),
        Num,
    );

    // XNPV rejects negative floats and [0, 1) before truncation:
    for bad_d0 in [
        -0.5,
        -1e-15,
        -f64::MIN_POSITIVE,
        0.0,
        f64::MIN_POSITIVE,
        0.5,
        0.75,
        f(0x3fefffffe0000000), // 1 - 2^-24
        f(0x3fefffff80000000), // 1 - 2^-22
        f(0x3feffffe00000000), // 1 - 2^-20
    ] {
        error(
            call(
                "XNPV",
                vec![n(0.1), col(&[-100.0, 121.0]), col(&[bad_d0, 366.0])],
            ),
            Num,
        );
    }

    // XNPV upper bound 2,958,465 (9999-12-31) accepted; 2,958,466..=i32::MAX rejected:
    let tiny_rate = f(0x3e45798ee2308c3a); // 1e-8
    exact(
        call(
            "XNPV",
            vec![n(tiny_rate), col(&[-100.0, 121.0]), col(&[45000.0, 2_958_465.0])],
        ),
        f(0x4034fd870e7a9eb4),
    );
    exact(
        call(
            "XNPV",
            vec![n(tiny_rate), col(&[-100.0, 121.0]), col(&[45000.0, 2_958_465.9])],
        ),
        f(0x4034fd870e7a9eb4),
    );
    for hi_bad in [2_958_466.0, 10_000_000.0, 536_870_912.0, 2_147_483_647.0] {
        error(
            call(
                "XNPV",
                vec![n(tiny_rate), col(&[-100.0, 121.0]), col(&[45000.0, hi_bad])],
            ),
            Num,
        );
    }

    // XNPV x86 cvttsd2si 32-bit wraparound for date >= 2^31 (0 ULP exact to Excel):
    exact(
        call(
            "XNPV",
            vec![
                n(tiny_rate),
                col(&[-100.0, 121.0]),
                col(&[45000.0, 2_147_483_648.0]),
            ],
        ),
        f(0x402c2c44ea0a6410),
    );
    exact(
        call(
            "XNPV",
            vec![
                n(tiny_rate),
                col(&[-100.0, 121.0]),
                col(&[45000.0, 2_147_483_649.0]),
            ],
        ),
        f(0x402c2c44e9ef8ab0),
    );
    // Excel 16.0.20625.20108 permits wraparound only after the anchor.
    for anchor in [2_147_483_648.0, 4_294_967_296.0, 1e20] {
        error(
            call(
                "XNPV",
                vec![n(tiny_rate), col(&[-100.0, 121.0]), col(&[anchor, anchor + 365.0])],
            ),
            Num,
        );
        error(call("XNPV", vec![n(tiny_rate), col(&[121.0]), col(&[anchor])]), Num);
    }
    // Power overflow on huge wrapped dates returns #NUM!:
    error(
        call(
            "XNPV",
            vec![
                n(tiny_rate),
                col(&[-100.0, 121.0]),
                col(&[45000.0, 9_007_199_254_740_991.0]),
            ],
        ),
        Num,
    );
    error(
        call(
            "XNPV",
            vec![
                n(0.1),
                col(&[-100.0, 121.0]),
                col(&[45000.0, 4_294_967_296.0 + 45365.0]),
            ],
        ),
        Num,
    );
}

/// Carbon cb28 (dc-ztvv.26.46, Excel 16.0.20625.20108): XIRR checks `date < 0.0`
/// before truncation (rejecting `(-1, 0)` with #NUM!), accepts `[0, 1)` as serial 0,
/// and rejects any date >= 2,958,466 (including >= 2^31, without XNPV's i32 wraparound).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xirr_rejects_negative_and_out_of_range_dates_before_truncation() {
    let f = f64::from_bits;

    // dc-ztvv.26.46 minimal representative (fuzz-XIRR-r02-000324, arity=2):
    error(
        call(
            "XIRR",
            vec![
                col(&[
                    f(0xbf4caf87241508d2),
                    f(0x401a39b5f5fbdc08),
                    f(0xc072204eee3d1791),
                ]),
                col(&[
                    f(0xbfb2a0033717d61e),
                    f(0x3faf44ccf768ccfd),
                    f(0x406df48011bc7694),
                ]),
            ],
        ),
        Num,
    );

    // Negative sub-unit floats rejected before truncation (S1b, S3a):
    for bad_d0 in [-0.5, -1e-15, -f64::MIN_POSITIVE, -1e-8] {
        error(
            call("XIRR", vec![col(&[-100.0, 121.0]), col(&[bad_d0, 365.0])]),
            Num,
        );
    }

    // [0, 1) accepted as serial 0 in XIRR (distinct from XNPV):
    for ok_d0 in [0.0, f64::MIN_POSITIVE, 0.5, 0.999_999] {
        let got = number(call(
            "XIRR",
            vec![col(&[-100.0, 121.0]), col(&[ok_d0, 365.0])],
        ));
        assert!((got - 0.21).abs() < 1e-6, "d0={ok_d0}: got={got}");
    }

    // Upper bound 2,958,465.9 accepted; >= 2,958,466 (including >= 2^31) -> #NUM!:
    let ok_hi = number(call(
        "XIRR",
        vec![col(&[-100.0, 121.0]), col(&[45000.0, 2_958_465.9]), n(1e-8)],
    ));
    assert!(ok_hi > 0.0 && ok_hi.is_finite(), "ok_hi={ok_hi}");
    for hi_bad in [
        2_958_466.0,
        10_000_000.0,
        536_870_912.0,
        2_147_483_647.0,
        2_147_483_648.0,
        9_007_199_254_740_991.0,
    ] {
        error(
            call(
                "XIRR",
                vec![col(&[-100.0, 121.0]), col(&[45000.0, hi_bad]), n(1e-8)],
            ),
            Num,
        );
    }
}

/// Carbon cb28 (dc-ztvv.26.47, Excel 16.0.20625.20108): unified XIRR bracket +
/// dyadic bisection solver with shared 100-evaluation budget (`exp_cnt + bis_cnt <= 98`),
/// `guess == 0 -> 1e-5`, `values[0] * f(0) >= 0` quirk, x87+`power_kernel` evaluation,
/// and no `len == 2` closed-form or Newton/secant fallback.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xirr_unified_bracket_and_dyadic_bisection_solver_matches_cb28_witnesses() {
    let f = f64::from_bits;

    // dc-ztvv.26.47 minimal representative (fuzz-XIRR-r02-000288, arity=3):
    error(
        call(
            "XIRR",
            vec![
                col(&[
                    f(0xbfcd81c62a3c37ab),
                    f(0x40842b4e8f3a0907),
                    f(0xbfc50a8bf2f2512f),
                ]),
                col(&[
                    f(0xbf59f7f95b24591d),
                    f(0x40419b5c2a217800),
                    f(0x407631ea2d41aff1),
                ]),
                n(f(0xbfefffffca501acb)),
            ],
        ),
        Num,
    );

    // guess == 0 -> 1e-5 and negative-guess no-fallback (S1c):
    let p1_v = col(&[-100.0, 30.0, 40.0, 51.0]);
    let p1_d = col(&[45000.0, 45100.0, 45200.0, 45365.0]);
    exact(call("XIRR", vec![p1_v.clone(), p1_d.clone(), n(0.0)]), f(0x3fd585bb0b391926));
    exact(call("XIRR", vec![p1_v.clone(), p1_d.clone(), n(1e-22)]), f(0x3fd585bb07eab042));
    error(call("XIRR", vec![p1_v.clone(), p1_d.clone(), n(1e-23)]), Num);
    error(call("XIRR", vec![p1_v.clone(), p1_d.clone(), n(-0.1)]), Num);
    error(call("XIRR", vec![p1_v, p1_d, n(-0.5)]), Num);

    // Shared 100-evaluation budget locks: g=0.1 k=67 ok vs k=68 #NUM!, g=1.0 k=72 ok vs k=73 #NUM!.
    let yr_d = col(&[45000.0, 45365.0]);
    exact(
        call("XIRR", vec![col(&[-1.0, 2.0_f64.powi(67)]), yr_d.clone(), n(0.1)]),
        f(0x441ffffffccccccd),
    );
    error(
        call("XIRR", vec![col(&[-1.0, 2.0_f64.powi(68)]), yr_d.clone(), n(0.1)]),
        Num,
    );
    exact(
        call("XIRR", vec![col(&[-1.0, 2.0_f64.powi(72)]), yr_d.clone(), n(1.0)]),
        f(0x446ffffffc000000),
    );
    error(
        call("XIRR", vec![col(&[-1.0, 2.0_f64.powi(73)]), yr_d.clone(), n(1.0)]),
        Num,
    );

    // Negative roots dyadic midpoints (S1c-n1/n2/n3, S2a-negtol-m085/m090):
    let n1_v = col(&[-100.0, 60.0]);
    exact(call("XIRR", vec![n1_v.clone(), yr_d.clone()]), f(0xbfd999999c000001));
    exact(call("XIRR", vec![n1_v.clone(), yr_d.clone(), n(0.5)]), f(0xbfd9999998000000));
    exact(call("XIRR", vec![n1_v.clone(), yr_d.clone(), n(0.0)]), f(0xbfd999999283f3e2));
    exact(call("XIRR", vec![n1_v.clone(), yr_d.clone(), n(-0.01)]), f(0xbfd999999e28f5c2));
    exact(call("XIRR", vec![n1_v, yr_d.clone(), n(-0.9)]), f(0xbfd999999599999a));

    let n2_v = col(&[-100.0, 20.0, 40.0]);
    let n2_d = col(&[45000.0, 45180.0, 45365.0]);
    exact(call("XIRR", vec![n2_v.clone(), n2_d.clone()]), f(0xbfdcf8173a666668));
    exact(call("XIRR", vec![n2_v.clone(), n2_d.clone(), n(0.0)]), f(0xbfdcf8173d448bec));
    exact(call("XIRR", vec![n2_v.clone(), n2_d.clone(), n(-0.5)]), f(0xbfdcf81738000000));
    exact(call("XIRR", vec![n2_v, n2_d, n(-0.9)]), f(0xbfdcf81734000001));

    let n3_v = col(&[206_101_714.849_377, -156_650_972.542_65]);
    let n3_d = col(&[36585.0, 36616.0]);
    exact(call("XIRR", vec![n3_v.clone(), n3_d.clone(), n(-0.1)]), f(0xbfeebc063acccccc));
    exact(call("XIRR", vec![n3_v.clone(), n3_d.clone(), n(-0.5)]), f(0xbfeebc063c000000));
    exact(call("XIRR", vec![n3_v, n3_d, n(0.1)]), f(0xbfeebc063acccccc));

    exact(call("XIRR", vec![col(&[-100.0, 25.0]), yr_d.clone(), n(-0.1)]), f(0xbfe7ffffff000000));
    exact(call("XIRR", vec![col(&[-100.0, 20.0]), yr_d.clone(), n(-0.1)]), f(0xbfe999999a99999a));
    exact(call("XIRR", vec![col(&[-100.0, 15.0]), yr_d.clone(), n(-0.1)]), f(0xbfeb333334666666));
    exact(call("XIRR", vec![col(&[-100.0, 10.0]), yr_d.clone(), n(-0.1)]), f(0xbfeccccccc666666));
    exact(call("XIRR", vec![col(&[-100.0, 5.0]), yr_d.clone(), n(-0.1)]), f(0xbfee666666333333));

    // values[0] * f(0) >= 0 quirk (0.1 * 2^-25 = 0x3e2999999999999a, 0.5 * 2^-27 = 0x3e30000000000000):
    exact(
        call("XIRR", vec![col(&[0.0, -100.0, 121.0]), col(&[45000.0, 45100.0, 45365.0])]),
        f(0x3e2999999999999a),
    );
    exact(
        call("XIRR", vec![col(&[-100.0, 100.0]), yr_d.clone(), n(0.1)]),
        f(0x3e2999999999999a),
    );
    exact(
        call("XIRR", vec![col(&[-100.0, 100.0]), yr_d, n(0.5)]),
        f(0x3e30000000000000),
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[f(0xbf4caf87241508d2), f(0x401a39b5f5fbdc08), f(0xc072204eee3d1791)]),
                col(&[1000.0, 1001.0, 1240.0]),
            ],
        ),
        f(0x3e2999999999999a),
    );

    // Unsorted later dates accepted; power overflow returns #NUM!:
    exact(
        call("XIRR", vec![col(&[-100.0, 70.0, 60.0]), col(&[45000.0, 45365.0, 45180.0])]),
        f(0x3fda98a5acccccce),
    );
    error(
        call(
            "XIRR",
            vec![
                col(&[-100.0, 150.0, 10.0]),
                col(&[45000.0, 45365.0, 2_958_465.0]),
            ],
        ),
        Num,
    );

    // nl29 live-Excel pins: exact |f(0) - v0| < |v0| flip boundary, |fm| <= 2e-8 * |v0|
    // negative-root residual check, and fb * v0 sign expansion (including dates[i] < dates[0]):
    exact(
        call(
            "XIRR",
            vec![
                col(&[-50.0, 100.0, -200.0, 50.0]),
                col(&[45000.0, 45100.0, 45200.0, 45365.0]),
            ],
        ),
        f(0x3e2999999999999a),
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[-50.001, 100.0, -200.0, 50.0]),
                col(&[45000.0, 45100.0, 45200.0, 45365.0]),
            ],
        ),
        f(0xbfeda8c4f3b9999a),
    );
    error(
        call(
            "XIRR",
            vec![
                col(&[-51.0, 100.0, -200.0, 50.0]),
                col(&[45000.0, 45100.0, 45200.0, 45365.0]),
                n(10.0),
            ],
        ),
        Num,
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[-51.0, 100.0, -200.0, 50.0]),
                col(&[45000.0, 46000.0, 47000.0, 48000.0]),
            ],
        ),
        f(0xbfd78b169ba00002),
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[-1000.0, 900.0, 5.0]),
                col(&[45000.0, 45000.0, 45365.0]),
                n(-0.1),
            ],
        ),
        f(0xbfee666664666666),
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[-10000.0, 9900.0, 5.0]),
                col(&[45000.0, 45000.0, 45365.0]),
                n(-0.1),
            ],
        ),
        f(0xbfee666660cccccc),
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[-100.0, 20.0, 40.0]),
                col(&[45000.0, 44900.0, 45365.0]),
            ],
        ),
        f(0xbfe0b33a8e000000),
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[-100.0, 20.0, 120.0]),
                col(&[45000.0, 44900.0, 45365.0]),
            ],
        ),
        f(0x3fe19468e3333335),
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[-100.0, 110.0, 1.0]),
                col(&[45365.0, 45000.0, 46000.0]),
                n(-0.5),
            ],
        ),
        f(0xbfed9e509c000000),
    );
    exact(
        call(
            "XIRR",
            vec![
                col(&[-100.0, 50.0, 50.0]),
                col(&[44314.0, 44013.0, 45000.0]),
            ],
        ),
        f(0x3e2999999999999a),
    );
    error(
        call(
            "XIRR",
            vec![
                col(&[-100.0, 50.0, 50.0]),
                col(&[44314.0, 44013.0, 44500.0]),
            ],
        ),
        Num,
    );
    error(
        call(
            "XIRR",
            vec![col(&[-100.0, 100.0]), col(&[44378.0, 35821.0])],
        ),
        Num,
    );
}

/// Excel 20430 (dc-j9k.369-.390, Touchstone relay 2026-11-25): the COUP functions and PRICEMAT,
/// YIELDMAT and ACCRINTM reject a logical in any numeric slot as #VALUE! as it is read, and test
/// an out-of-range date, frequency and basis as #NUM! in argument order. Each row is a fuzz
/// patient-zero input and the answer Excel gave.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn securities_error_order_matches_excel_fuzz_rows() {
    {
        let r = dated("COUPDAYS", vec![n(f64::from_bits(0x9403bc9438f8db47u64)), n(f64::from_bits(0x4095fa942b0ec881u64)), n(f64::from_bits(0x4000000000000000u64)), n(f64::from_bits(0x4008000000000000u64))]);
        error(r, Num);
    }
    {
        let r = dated("COUPDAYSNC", vec![n(f64::from_bits(0x40dcf94000000000u64)), b(false), n(f64::from_bits(0x4010000000000000u64)), n(f64::from_bits(0x4000000000000000u64))]);
        error(r, Value);
    }
    {
        let r = dated("COUPDAYSNC", vec![n(f64::from_bits(0x40e8598000000000u64)), n(f64::from_bits(0x40eb48e000000000u64)), n(f64::from_bits(0x3ff0000000000000u64)), b(true)]);
        error(r, Value);
    }
    {
        let r = dated("COUPNCD", vec![n(f64::from_bits(0x40c0400008000000u64)), n(f64::from_bits(0x40ea8a6000000400u64)), n(f64::from_bits(0x4000000000000000u64)), n(f64::from_bits(0xbef0000000000000u64))]);
        error(r, Num);
    }
    {
        let r = dated("COUPNCD", vec![b(true), n(f64::from_bits(0x40d1520000000000u64)), n(f64::from_bits(0x4010000000000000u64))]);
        error(r, Value);
    }
    {
        let r = dated("COUPPCD", vec![n(f64::from_bits(0x40c14c0000000000u64)), n(f64::from_bits(0x40e83a0000000000u64)), n(f64::from_bits(0x4008000000000000u64)), t("")]);
        error(r, Num);
    }
    {
        let r = dated("COUPPCD", vec![n(f64::from_bits(0xad172e79636d18c8u64)), n(f64::from_bits(0x40b0168d9e26c3b7u64)), n(f64::from_bits(0x4000000000000000u64))]);
        error(r, Num);
    }
    {
        let r = dated("COUPPCD", vec![n(f64::from_bits(0x40dcaf4000000000u64)), n(f64::from_bits(0x40e5fee000000000u64)), b(false)]);
        error(r, Value);
    }
    {
        let r = dated("COUPPCD", vec![b(true), n(f64::from_bits(0x40d0098000000000u64)), n(f64::from_bits(0x4010000000000000u64)), n(f64::from_bits(0x4008000000000000u64))]);
        error(r, Value);
    }
    {
        let r = dated("PRICEMAT", vec![n(f64::from_bits(0xc202a05f20000000u64)), n(f64::from_bits(0xbfd0000000000000u64)), n(f64::from_bits(0xc076800000000000u64)), n(f64::from_bits(0x4260000000000000u64)), n(f64::from_bits(0xc08f400000000002u64))]);
        error(r, Num);
    }
    {
        let r = dated("PRICEMAT", vec![n(f64::from_bits(0x4146924280000000u64)), n(f64::from_bits(0x4146924300000000u64)), n(f64::from_bits(0x3fe0000000000000u64)), n(f64::from_bits(0x3fee3a085e5e446eu64)), n(f64::from_bits(0x3ff0000000000001u64)), n(f64::from_bits(0x4010000000000000u64))]);
        error(r, Num);
    }
    {
        let r = dated("PRICEMAT", vec![n(f64::from_bits(0x40db4d0000000000u64)), n(f64::from_bits(0x40d2120000000000u64)), n(f64::from_bits(0x40e322a000000000u64)), b(false), n(f64::from_bits(0x3fe412f65e7b87c6u64))]);
        error(r, Value);
    }
    {
        let r = dated("PRICEMAT", vec![n(f64::from_bits(0x40b4660000000000u64)), b(true), n(f64::from_bits(0x40d6ecc000000000u64)), n(f64::from_bits(0x3fe9daea71a1de78u64)), n(f64::from_bits(0x3fc719d67c88fd08u64)), n(f64::from_bits(0x4012000000000000u64))]);
        error(r, Value);
    }
    {
        let r = dated("YIELDMAT", vec![n(f64::from_bits(0x4076800000000000u64)), n(f64::from_bits(0xb1f0000000000000u64)), n(f64::from_bits(0x404e000000000000u64)), n(f64::from_bits(0x3fc0000000000000u64)), n(f64::from_bits(0x3fe0000000000000u64))]);
        error(r, Num);
    }
    {
        let r = dated("YIELDMAT", vec![n(f64::from_bits(0x410b921000000000u64)), n(f64::from_bits(0x4008000000000000u64)), n(f64::from_bits(0xc020000000000000u64)), n(f64::from_bits(0x3fefd8e78b92e912u64)), n(f64::from_bits(0x4024000000000000u64)), n(f64::from_bits(0x4008000000000000u64))]);
        error(r, Num);
    }
    {
        let r = dated("YIELDMAT", vec![t("0.1"), n(f64::from_bits(0x40d83c0000000000u64)), n(f64::from_bits(0x40e3ce2000000000u64)), n(f64::from_bits(0xbfcced98101e52feu64)), n(f64::from_bits(0x40adc3b609df1e1cu64))]);
        error(r, Num);
    }
    {
        let r = dated("YIELDMAT", vec![n(f64::from_bits(0x40e3008000000000u64)), n(f64::from_bits(0x40deb70000000000u64)), n(f64::from_bits(0x40b4a10000000000u64)), b(false), n(f64::from_bits(0xc0c302085bbe677au64)), n(f64::from_bits(0x3feccccccccccccdu64))]);
        error(r, Value);
    }
    {
        let r = dated("YIELDMAT", vec![n(f64::from_bits(0x40df458000000000u64)), n(f64::from_bits(0x40d3294000000000u64)), n(f64::from_bits(0x40c97a8000000000u64)), b(false), n(f64::from_bits(0x40bd071aca8ec8dcu64))]);
        error(r, Value);
    }
    {
        let r = dated("ACCRINTM", vec![n(f64::from_bits(0x40e624e000000000u64)), n(f64::from_bits(0xc008000000000000u64)), n(f64::from_bits(0x3ff0000000000000u64)), n(f64::from_bits(0x40c3880000000000u64))]);
        error(r, Num);
    }
    {
        let r = dated("ACCRINTM", vec![n(f64::from_bits(0x3610000000000000u64)), n(f64::from_bits(0xd3a0000000000000u64)), n(f64::from_bits(0xbfc0000000000000u64)), n(f64::from_bits(0x4024000000000000u64)), n(f64::from_bits(0xbff0000000000000u64))]);
        error(r, Num);
    }
    {
        let r = dated("ACCRINTM", vec![n(f64::from_bits(0x0000000000000000u64)), n(f64::from_bits(0x3fe0000000000000u64)), n(f64::from_bits(0x3fe5f34920475073u64)), n(f64::from_bits(0x412e848000000001u64))]);
        exact(r, 0.0);
    }
    {
        let r = dated("ACCRINTM", vec![n(f64::from_bits(0x40e2fec000000000u64)), b(true), n(f64::from_bits(0x3fe3ce67dd82e54cu64)), n(f64::from_bits(0x40bef10573dc4c38u64))]);
        error(r, Value);
    }
    // A negative basis is #NUM! before an error value in a required slot is propagated
    // (live fuzz rows fuzz-PRICEMAT-fc02-000733, fuzz-YIELDMAT-fc02-000777).
    error(
        dated("PRICEMAT", vec![n(30000.0), n(12000.0), e(calc_func::value::WorksheetErrorCode::Null), n(-1.0), n(0.5), n(5.0)]),
        Num,
    );
    error(
        dated("YIELDMAT", vec![n(21000.0), n(11000.0), n(30000.0), n(0.5), e(calc_func::value::WorksheetErrorCode::Name), n(-1.0)]),
        Num,
    );
    // Excel reads serial 0 as a date; the relationship checks fail it afterwards.
    exact(dated("ACCRINTM", vec![n(0.0), n(40000.0), n(0.05), n(1000.0)]), 5475.833333333333);
    exact(dated("ACCRINTM", vec![n(0.0), n(0.0), n(0.05), n(1000.0)]), 0.0);
    error(dated("PRICEMAT", vec![n(0.0), n(40000.0), n(30000.0), n(0.05), n(0.06)]), Num);
    error(dated("YIELDMAT", vec![n(40000.0), n(0.0), n(30000.0), n(0.05), n(100.0)]), Num);
}

/// Excel 16.0.20625.20142 (Touchstone, dc-j9k.819). The two rows expose the
/// rounding of the principal-rate product and of the final accrued interest.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrintm_double_rounds_both_products() {
    for (rate, par, basis, expected) in [
        (0x3fff_c8cf_9958_3b5d, 0x410c_c980_b85b_52c8, 0.0, 0x41d0_67ef_be90_cbbb),
        (0x3fef_af29_d5f0_29be, 0x4114_3876_faed_07ce, 1.0, 0x41c6_f99e_735e_8ea6),
    ] {
        exact(
            dated("ACCRINTM", vec![
                n(427_992.0),
                n(1_286_376.0),
                n(f64::from_bits(rate)),
                n(f64::from_bits(par)),
                n(basis),
            ]),
            f64::from_bits(expected),
        );
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-it1ff. Walking back from
/// August 31, 9999 fixes the day at 28. February 28 is a month end
/// in 9995 but not in 9996. Only the first schedule shifts the start
/// of the following period to August 31 or November 30.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_clamped_february_before_a_leap_year() {
    let days = |settlement, frequency| {
        dated(
            "COUPDAYS",
            vec![n(settlement), n(2_958_343.0), n(frequency), n(1.0)],
        )
    };
    // August 30 and 31 of 9994, then August 31 of 9995.
    exact(days(2_956_516.0, 2.0), 184.0);
    exact(days(2_956_517.0, 2.0), 181.0);
    exact(days(2_956_882.0, 2.0), 184.0);
    // November 29 and 30 of 9994, then November 30 of 9995.
    exact(days(2_956_607.0, 4.0), 91.0);
    exact(days(2_956_608.0, 4.0), 90.0);
    exact(days(2_956_973.0, 4.0), 92.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-mgiyp. The November
/// coupon clamps the day to 30. On May 30 the period ends on the
/// adjusted May 31 and starts at the previous November end. Only
/// in 1900 is that start clipped to serial zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_clips_the_period_ending_on_may_31_at_the_origin() {
    let days = |s| dated("COUPDAYS", vec![n(s), n(2_958_251.0), n(2.0), n(1.0)]);
    // May 29, 30 and 31 in 1900 and 9998, with maturity in May 9999.
    exact(days(150.0), 181.0);
    exact(days(151.0), 152.0);
    exact(days(152.0), 183.0);
    exact(days(2_957_884.0), 181.0);
    exact(days(2_957_885.0), 182.0);
    exact(days(2_957_886.0), 183.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-6odvs. September 30 steps
/// back to March 30 but the adjusted coupon is March 31. Only a
/// settlement on March 30 selects the period between the two adjusted
/// month ends. In 1900 its lower end is clipped to serial zero.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_march_settlement_before_september_month_end() {
    for (march30, september30, adjusted) in
        [(90.0_f64, 274.75, 91.0), (2_958_189.0, 2_958_373.75, 182.0)]
    {
        let days = |s| dated("COUPDAYS", vec![n(s), n(september30), n(2.75), n(1.375)]);
        exact(days(march30.next_down()), 181.0);
        exact(days((march30 + 1.0).next_down()), adjusted);
        exact(days((march30 + 2.0).next_down()), 183.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-hix30. From August 31 of
/// the following year a quarterly step through February clamps May
/// to the 28th. A same-year maturity keeps May 31. The first period
/// includes the extra serial day in 1900.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_may_settlement_before_and_after_a_february_clamp() {
    for (may28, august31, same_year, next_year) in [
        (149.0_f64, 244.0, 93.0, 90.0),
        (2_957_883.0, 2_957_978.0, 92.0, 89.0),
    ] {
        let days = |s, m| dated("COUPDAYS", vec![n(s), n(m + 0.625), n(4.625), n(1.125)]);
        let before = may28.next_down();
        let on = (may28 + 1.0).next_down();
        exact(days(before, august31), same_year);
        exact(days(on, august31), same_year);
        exact(days(before, august31 + 365.0), next_year);
        exact(days(on, august31 + 365.0), 92.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-ium9h. At January 30,
/// moving maturity from July 29 to 30 puts the quarterly walk on
/// April 30 and moves the adjusted coupon to January 31. A half-year
/// step only moves it to month end at July 31.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_january_settlement_across_july_maturities() {
    let days = |s, m, f| dated("COUPDAYS", vec![n(s), n(m), n(f), n(1.0)]);
    // The period ending January 31, 1900 starts at serial zero.
    exact(days(30.0, 211.0, 4.0), 91.0);
    exact(days(30.0, 212.0, 4.0), 31.0);
    let january = 2_958_130.0;
    for (july, quarterly, semiannual) in [
        (2_958_310.0, 90.0, 181.0),
        (2_958_311.0, 92.0, 181.0),
        (2_958_312.0, 92.0, 184.0),
    ] {
        exact(days(january, july, 4.0), quarterly);
        exact(days(january, july, 2.0), semiannual);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-9et3a. Walking back from
/// May 31 through February sets the November day to 29 in the leap
/// case and 28 otherwise. The adjusted coupon falls on November 30.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_november_settlement_depends_on_the_following_february() {
    // November 28 to 30 before May maturities in 9996 and 9999.
    for (nov, may, first, last) in [
        (2_956_971.0, 2_957_156.0, 92.0, 91.0),
        (2_958_067.0, 2_958_251.0, 91.0, 90.0),
    ] {
        let days = |s| dated("COUPDAYS", vec![n(s), n(may), n(4.0), n(1.0)]);
        exact(days(nov), first);
        exact(days(nov + 1.0), 91.0);
        exact(days(nov + 2.0), last);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-g4ant. A June 30 maturity
/// in 9999 puts the adjusted semiannual coupon at serial zero. The
/// sign check precedes truncation, even for the least subnormal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_checks_the_settlement_sign_before_the_coupon_at_zero() {
    let days = |s| dated("COUPDAYS", vec![n(s), n(2_958_281.0), n(2.0), n(1.0)]);
    let tiny = f64::from_bits(1);
    error(days(-tiny), Num);
    exact(days(tiny), 184.0);
    exact(days(1.0_f64.next_down()), 184.0);
    exact(days(1.0), 181.0);
}

/// Touchstone Excel 16.0.20625.20206, dc-gashj. At September 30
/// the next coupon is March 31 for the nearer maturity. A further
/// year crosses another September, reducing that March day to 30.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_september_settlement_depends_on_the_intervening_september() {
    for (sept, march) in [(274.0_f64, 456.0_f64), (2_957_643.0, 2_957_825.0)] {
        let days = |s, m: f64| dated("COUPDAYS", vec![n(s), n(m.next_up()), n(2.0), n(1.0)]);
        exact(days(sept.next_down(), march), 183.0);
        exact(days(sept.next_down(), march + 365.0), 183.0);
        exact(days(sept, march), 182.0);
        exact(days(sept, march + 365.0), 181.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-1zy5e. On a June 30
/// maturity the semiannual period before June 30 starts December 31.
/// The following one ends December 30. The first interval in 1900
/// starts at serial zero and therefore skips the fictitious leap day.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_truncates_the_settlement_and_frequency_at_june_end() {
    for (june, maturity) in [(182.0_f64, 547.0), (2_957_916.0, 2_958_281.0)] {
        let days = |s, f| dated("COUPDAYS", vec![n(s), n(maturity), n(f), n(1.0)]);
        exact(days(june.next_down(), 2.0_f64.next_down()), 365.0);
        exact(days(june.next_down(), 2.0), 181.0);
        exact(days(june, 2.0), 183.0);
        error(days(june, 4.0_f64.next_down()), Num);
        exact(days(june, 4.0), 92.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-bnykr. From December 31,
/// quarterly coupons pass June 30. On March 29 the period starts
/// December 30. On March 30 the adjustment to March 31 makes it
/// start December 31. Only the latter counts serial 60 in 1900.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_counts_the_extra_day_at_the_adjusted_march_boundary() {
    for (march_29, december_31, expected) in [(89.0, 366.0, 91.0), (2_958_188.0, 2_958_465.0, 90.0)]
    {
        let days = |s| dated("COUPDAYS", vec![n(s), n(december_31), n(4.0), n(1.0)]);
        exact(days(march_29), 90.0);
        exact(days(march_29 + 1.0), expected);
        exact(days(march_29 + 2.0), 91.0);
    }
}

/// Touchstone Excel 16.0.20625.20206, dc-6vaet. From January 31,
/// 9999 the quarterly walk crosses April 30 and reaches July 30,
/// 9997. Starting a year earlier reaches July 31. The half-year
/// walk visits only January and July and keeps day 31 throughout.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_keeps_the_april_clamp_on_the_way_back_to_july() {
    let days = |s, m, f| dated("COUPDAYS", vec![n(s), n(m), n(f), n(1.0)]);
    let july_29 = 2_957_580.0;
    let jan_9998 = 2_957_766.0;
    let jan_9999 = 2_958_131.0;
    exact(days(july_29, jan_9998, 4.0), 92.0);
    exact(days(july_29, jan_9999, 4.0), 91.0);
    exact(days(july_29 + 1.0, jan_9999, 4.0), 92.0);
    exact(days(july_29 + 1.0, jan_9999, 2.0), 181.0);
    exact(days(july_29 + 2.0, jan_9999, 2.0), 184.0);
}

/// dc-cjm5e, Excel 16.0.20625.20142, fab4 and pxl23. Serial 59 is
/// February 28. The next coupon can be serial 60 even though the
/// length of the period is the same as for March 1 (serial 61).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_quarterly_schedule_at_february_1900() {
    for (maturity, actual_days, actual_remaining, us_remaining) in [
        (59.0, 92.0, 58.0, 59.0),
        (60.0, 90.0, 59.0, 58.0),
        (61.0, 90.0, 60.0, 60.0),
    ] {
        for (basis, days, remaining) in [
            (1.0, actual_days, actual_remaining),
            (0.0, 90.0, us_remaining),
        ] {
            let coupon = |name| dated(name, vec![n(1.0), n(maturity), n(4.0), n(basis)]);
            exact(coupon("COUPDAYS"), days);
            exact(coupon("COUPDAYSNC"), remaining);
            exact(coupon("COUPDAYBS"), 1.0);
            exact(coupon("COUPPCD"), 0.0);
            error(coupon("COUPNUM"), Num);
        }
        exact(
            dated("COUPNCD", vec![n(1.0), n(maturity), n(4.0), n(1.0)]),
            maturity,
        );
    }

    // A schedule starting from February 28 of 1901 reaches serial 59.
    let coupon = |name| dated(name, vec![n(1.0), n(425.0), n(4.0), n(1.0)]);
    exact(coupon("COUPNCD"), 59.0);
    exact(coupon("COUPDAYS"), 92.0);
    exact(coupon("COUPDAYSNC"), 58.0);
    exact(coupon("COUPPCD"), 0.0);
    error(coupon("COUPNUM"), Num);
}

/// dc-cjm5e, Excel 16.0.20625.20142, fab4. The previous coupon
/// reads as zero, but the period still includes the days from
/// August 1899 to the February 1900 coupon.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_semiannual_period_starting_in_august_1899() {
    for (maturity, next) in [
        (424.0, 58.0),
        (425.0, 59.0),
        (790.0, 59.0),
        (1519.0, 58.0),
        (1520.0, 59.0),
    ] {
        let coupon = |name| dated(name, vec![n(30.0), n(maturity), n(2.0), n(1.0)]);
        exact(coupon("COUPNCD"), next);
        exact(coupon("COUPDAYS"), 184.0);
        exact(coupon("COUPPCD"), 0.0);
        error(coupon("COUPNUM"), Num);
    }
}

/// Excel 20430 (dc-j9k.369, relay 2026-11-25, 225-row grid): COUPDAYS with Actual/Actual counts a
/// period that starts before 1900-01-01 on the true calendar and otherwise the serial difference,
/// and reads serial 60 as 1900-03-01.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn coupdays_actual_across_1900_leap_day_matches_excel() {
    for (settlement, maturity, frequency, days) in [
        (1.0, 14589.0, 1.0, 365.0),
        (1.0, 101.0, 2.0, 182.0),
        (364.0, 384.0, 1.0, 366.0),
        (200.0, 201.0, 2.0, 182.0),
        (59.0, 60.0, 1.0, 365.0),
        (59.0, 60.0, 2.0, 181.0),
        (59.0, 60.0, 4.0, 90.0),
        (100.0, 101.0, 4.0, 91.0),
    ] {
        exact(dated("COUPDAYS", vec![n(settlement), n(maturity), n(frequency), n(1.0)]), days);
    }
}

/// Excel 20430 (dc-j9k.391, relay 2026-11-25): the bill functions need the date one year after
/// settlement to exist, so any settlement in the year 9999 (serial 2958101 on) is #NUM!, whatever
/// the maturity; 2958100 still calculates.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn bills_settled_in_year_9999_are_num_like_excel() {
    for name in ["TBILLYIELD", "TBILLPRICE", "TBILLEQ"] {
        let third = if name == "TBILLYIELD" { 95.0 } else { 0.05 };
        for settlement in [2958101.0, 2958102.0, 2958300.0, 2958464.0] {
            error(dated(name, vec![n(settlement), n(settlement + 1.0), n(third)]), Num);
        }
        assert!(dated(name, vec![n(2958100.0), n(2958101.0), n(third)]).is_ok());
    }
    exact(dated("TBILLYIELD", vec![n(2958100.0), n(2958101.0), n(95.0)]), f64::from_bits(0x4032f286bca1af28));
}

/// Excel 20430 (dc-j9k.395, relay 2026-11-25): RRI whose exponent times ln(base) leaves the binary64
/// range is #NUM!, not the -1 the power underflows to.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rri_exponent_overflow_is_num_like_excel() {
    error(
        call("RRI", vec![n(f64::from_bits(0x0010000000000000)), n(f64::from_bits(0x41999b08a01c4900)), n(0.5)]),
        Num,
    );
}

/// Excel 20430 (dc-j9k.391 follow-up, relay 2026-11-25, fuzz seed 21): TBILLYIELD whose result
/// overflows binary64 is 0, not #NUM!; the largest finite results are still returned.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn tbillyield_overflow_is_zero_like_excel() {
    let bits = |h: u64| n(f64::from_bits(h));
    for exponent in [1u64, 5, 8] {
        exact(dated("TBILLYIELD", vec![n(1.0), n(62.0), bits(exponent << 52)]), 0.0);
    }
    exact(dated("TBILLYIELD", vec![n(1.0), n(62.0), bits(9 << 52)]), 1.0360680208607097e308);
    exact(dated("TBILLYIELD", vec![n(1.0), n(62.0), bits(0x010 << 52)]), 8.094281412974295e305);
}

/// Excel 20430 (dc-j9k.391 siblings, relay 2026-11-25, fuzz seed 21): a bill price of exactly 0 is
/// returned (TBILLPRICE) and a zero TBILLEQ denominator answers 0; the first negative is #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn zero_bill_price_and_zero_tbilleq_denominator_match_excel() {
    exact(dated("TBILLPRICE", vec![n(40000.0), n(40100.0), n(3.6)]), 0.0);
    exact(dated("TBILLPRICE", vec![n(0.0), n(360.0), n(1.0)]), 0.0);
    error(dated("TBILLPRICE", vec![n(40000.0), n(40100.0), n(3.6000001)]), Num);
    exact(dated("TBILLEQ", vec![n(40000.0), n(40100.0), n(3.6)]), 0.0);
    exact(dated("TBILLEQ", vec![n(60.0), n(61.0), n(360.0)]), 0.0);
    error(dated("TBILLEQ", vec![n(40000.0), n(40100.0), n(3.7)]), Num);
}


/// dc-j9k.479-.482 (Excel 20625): DISC, INTRATE, RECEIVED and PRICEDISC read the basis first,
/// then the dates (serial zero is valid, a negative one is #NUM!), then the logical scalars.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn security_family_date_zero_and_admission_order() {
    let t = || calc_func::value::CalcValue::logical(true);
    exact(
        dated("RECEIVED", vec![n(0.0), n(2.0), n(1000.0), n(1.0), n(3.0)]),
        f64::from_bits(0x408f_6c13_bf1e_5338),
    );
    exact(
        dated("RECEIVED", vec![n(0.0), n(2.0), n(1000.0), n(1.0)]),
        f64::from_bits(0x408f_6cb1_573d_7f49),
    );
    exact(
        dated("INTRATE", vec![n(0.0), n(2.0), n(1000.0), n(1.0), n(3.0)]),
        f64::from_bits(0xc066_ca28_f5c2_8f5c),
    );
    for (basis, bits) in [(0.0, 0x408f_4472_6904_b229u64), (1.0, 0x408f_4462_ce98_b3a6), (2.0, 0x408f_4472_6904_b229), (4.0, 0x408f_4472_6904_b229)] {
        exact(
            dated("RECEIVED", vec![n(0.0), n(2.0), n(1000.0), n(0.1), n(basis)]),
            f64::from_bits(bits),
        );
    }
    for name in ["RECEIVED", "INTRATE", "DISC", "PRICEDISC"] {
        // negative date beats a logical scalar and a bad basis
        error(dated(name, vec![n(-1.0), n(44100.0), t(), n(0.05), n(0.0)]), Num);
        error(dated(name, vec![n(-1.0), n(44100.0), n(100.0), n(0.05), n(7.0)]), Num);
        // a logical scalar is #VALUE!, after the basis range and the dates
        error(dated(name, vec![n(44000.0), n(44001.0), t(), n(0.9)]), Value);
        error(dated(name, vec![n(44000.0), n(44001.0), n(5.0), t()]), Value);
        error(dated(name, vec![n(44000.0), n(44100.0), t(), n(0.05), n(7.0)]), Num);
        // a logical basis is #VALUE!, ahead of an inadmissible scalar
        error(dated(name, vec![n(44000.0), n(44100.0), n(0.0), n(0.05), t()]), Value);
        error(dated(name, vec![n(44000.0), n(44100.0), t(), n(0.0)]), Value);
    }
}

/// dc-j9k.489 (Excel 20625): the US 30/360 day count of the security family takes 28 February
/// 1900 as the last day of February (the nonexistent 29th is an ordinary day).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn security_family_us_30_360_treats_feb_1900_as_28_days() {
    for (s, e, bits) in [
        (59.0, 60.0, 0xc00c_cccc_cccc_cccdu64),
        (59.0, 61.0, 0x400c_cccc_cccc_cccd),
        (60.0, 61.0, 0x3ffc_cccc_cccc_cccd),
        (60.0, 62.0, 0x3ff3_3333_3333_3333),
        (59.0, 63.0, 0x3ff3_3333_3333_3333),
        (60.0, 91.0, 0x3fbc_cccc_cccc_cccd),
        (59.0, 91.0, 0x3fbd_baa1_dbaa_1dbb),
        (36585.0, 36616.0, 0x3fbd_baa1_dbaa_1dbb),
        (36950.0, 36981.0, 0x3fbd_baa1_dbaa_1dbb),
        (36584.0, 36616.0, 0x3fbb_ed61_bed6_1bed),
    ] {
        exact(
            dated("INTRATE", vec![n(s), n(e), n(100.0), n(101.0), n(0.0)]),
            f64::from_bits(bits),
        );
    }
    exact(
        dated("INTRATE", vec![n(59.0), n(61.0), n(0.1), n(10.0)]),
        35640.0,
    );
}

/// dc-j9k.491-.496 (Excel 20625): ACCRINT takes issue 0, issue on or after the first interest
/// date, rejects a zero rate, and orders its errors by argument: dates, then the numbers' types
/// and the frequency range, then the basis type, then the rate, par and basis ranges.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_admission_order_and_issue_after_first_interest() {
    let t = || calc_func::value::CalcValue::logical(true);
    let acc = |a: [f64; 7], calc: bool| {
        let mut v: Vec<_> = a.iter().map(|x| n(*x)).collect();
        v.push(calc_func::value::CalcValue::logical(calc));
        dated("ACCRINT", v)
    };
    exact(acc([43000.0, 43000.0, 43200.0, 0.05, 1000.0, 2.0, 0.0], true), f64::from_bits(0x403b_8000_0000_0001));
    exact(acc([43150.0, 43100.0, 43200.0, 0.05, 1000.0, 2.0, 0.0], true), f64::from_bits(0x401c_5555_5555_5555));
    // act/act: the stub of issue after first interest takes the canonical period, a stub that is
    // not the last term takes its own period's actual length
    exact(acc([42682.0, 42582.0, 42689.0, 0.05, 1000.0, 1.0, 1.0], true), f64::from_bits(0x3fee_99e1_395a_edd1));
    exact(acc([42401.0, 42201.0, 42408.0, 0.0675, 100.0, 1.0, 1.0], true), f64::from_bits(0x3fc0_91e2_8adf_091e));
    exact(acc([35173.0, 35168.0, 35180.0, 0.0675, 100.0, 1.0, 1.0], true), f64::from_bits(0x3fc0_864b_8a7d_e6d2));
    exact(acc([39802.0, 39801.0, 40002.0, 0.05, 1000.0, 2.0, 1.0], true), f64::from_bits(0x403b_7550_e7f1_1e8b));
    exact(acc([42915.0, 42715.0, 43315.0, 0.0675, 1000.0, 1.0, 1.0], true), f64::from_bits(0x4052_76a5_af2b_84f9));
    // a zero rate, issue 0 against settlement 0, a negative date, are #NUM!
    error(acc([43000.0, 43100.0, 43200.0, 0.0, 1000.0, 2.0, 0.0], true), Num);
    error(acc([0.0, 1.0, 0.5, 0.05, 0.125, 1.0, 0.0], true), Num);
    error(acc([-1.0, 43100.0, 43200.0, 0.05, 1000.0, 2.0, 0.0], true), Num);
    let base = || vec![n(43000.0), n(43100.0), n(43200.0), n(0.05), n(1000.0), n(2.0), n(0.0)];
    let with = |index: usize, value: calc_func::value::CalcValue| {
        let mut v = base();
        v[index] = value;
        v
    };
    // a logical date is #VALUE!, even after a negative later date; a negative date beats a logical later number
    let mut v = with(0, t());
    v[1] = n(-1.0);
    error(dated("ACCRINT", v), Value);
    let mut v = with(0, n(-1.0));
    v[5] = t();
    error(dated("ACCRINT", v), Num);
    // rate/par ranges follow the logical par/frequency/basis; frequency range precedes a logical basis
    let mut v = with(3, n(-0.5));
    v[4] = t();
    error(dated("ACCRINT", v), Value);
    let mut v = with(3, n(-0.5));
    v[6] = t();
    error(dated("ACCRINT", v), Value);
    let mut v = with(5, n(3.0));
    v[6] = t();
    error(dated("ACCRINT", v), Num);
    error(dated("ACCRINT", with(3, t())), Value);
    error(dated("ACCRINT", with(6, t())), Value);
}

/// dc-j9k.499-.501 (Excel 20625): MIRR does not read the sign conditions ahead of the discounting.
/// A stream without a positive flow is -1, one without a negative flow is #DIV/0!, and a rate
/// whose discount or compounding overflows is #NUM! whichever the signs.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_sign_conditions_follow_the_discounting() {
    let flows = |values: &[f64]| col(values);
    let mirr = |values: &[f64], finance: f64, reinvest: f64| call("MIRR", vec![flows(values), n(finance), n(reinvest)]);
    // no positive flow: -1 (the fuzz representative of dc-j9k.501 and neighbours)
    exact(
        mirr(&[f64::from_bits(0xc013_052f_9e31_c516), f64::from_bits(0xc06e_19cb_58a4_2613)], f64::from_bits(0x4010_e7cd_2b55_f967), f64::from_bits(0x4014_9bb3_9554_5aa9)),
        -1.0,
    );
    exact(mirr(&[-0.5, -100.0], 0.1, 0.1), -1.0);
    exact(mirr(&[-1.0, -2.0, -3.0], 0.1, 1e100), -1.0);
    // no negative flow: #DIV/0!
    error(mirr(&[0.5, 100.0], 0.1, 0.1), Div0);
    // an overflowing discount or compounding is #NUM! first (dc-j9k.499)
    error(mirr(&[-0.5, -100.0], -1e241, -5e-8), Num);
    error(mirr(&[0.5, 100.0], 1e241, 0.1), Num);
    error(mirr(&[0.5, 100.0], 0.1, -1e241), Num);
    error(mirr(&[-1.0, -2.0, -3.0], 0.1, -1e241), Num);
    error(mirr(&[-0.5, -100.0], 0.1, -1e241), Num);
}

/// Excel 16.0.20625 returns #NUM! when the principal span overflows, including
/// when the payment is finite and the span or end period is large (dc-o944c).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumulative_excel_rejects_an_overflowing_span() {
    for name in ["CUMPRINC", "CUMIPMT"] {
        for (rate, pv, start, end) in [
            (0.032, f64::MAX, 1.0, 20_000.0),
            (0.032, f64::MAX, 1e16 - 5_000.0, 1e16),
            (2.0, f64::MAX.next_down(), 11_999.0, 12_000.0),
        ] {
            error(call(name, [rate, end, pv, start, end, 0.0].map(n).to_vec()), Num);
        }
    }
}

/// Excel 16.0.20625 flushes a subnormal beginning payment before adding it
/// to the later principal. The later principal itself can remain normal (dc-2bc6w).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumulative_excel_flushes_a_subnormal_beginning_payment() {
    let rows = [
        (0x01a5_6e1f_c2f8_f359, 0x8031_fa18_293c_ab9a),
        (0x39b4_484b_feeb_c2a0, 0x8031_fa18_293c_ab98),
    ];
    for (rate, expected) in rows {
        let args = [f64::from_bits(rate), 1e15, 1e-300, 1.0, 1e8, 1.0].map(n).to_vec();
        exact(call("CUMPRINC", args.clone()), f64::from_bits(expected));
        exact(call("CUMIPMT", args), -f64::from_bits(expected));
    }
}

/// Excel flushes a stored subnormal principal before subtracting it from the
/// payments. The subtraction itself preserves a subnormal result of either sign.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumulative_excel_preserves_subnormal_interest_from_subtraction() {
    let rows = [
        (0x41df_ffff_ffc0_0000, 0x4024_6666_6666_6666, 0.0, 0),
        (0x4076_8000_0000_0003, 0x4076_8000_0000_0000, 1.0, 0x8000_0000_0200_0000),
        (0x4076_8000_0000_0006, 0x4076_8000_0000_0000, 1.0, 0x0000_0000_0200_0000),
    ];
    for (periods, end, timing, expected) in rows {
        let args = [1e-300, f64::from_bits(periods), 1e-300, 1.0, f64::from_bits(end), timing];
        exact(call("CUMIPMT", args.map(n).to_vec()), f64::from_bits(expected));
    }
}

/// Excel 16.0.20625.20108 (ww29 lx2, dc-j9k.223): PMT, IPMT and PPMT are #NUM! exactly when the
/// exponent product `nper * ln(1 + rate)` overflows binary64 (rate 2: nper >= DBL_MAX / ln 3),
/// where the stored `-inf` exponent used to give -1 for `expm1` and a payment of 0 or a number.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn payment_functions_refuse_an_overflowing_exponent_product() {
    let frontier = [
        (2.0, [1.6363308087894492e308, 1.6363308087894494e308, f64::MAX]),
        (3.0, [1.2967614853529988e308, 1.296761485352999e308, f64::MAX]),
        (4.0, [1.1169695463079406e308, 1.1169695463079408e308, f64::MAX]),
    ];
    for (rate, periods) in frontier {
        for nper in periods {
            error(call("PMT", vec![n(rate), n(nper), n(99.5)]), Num);
            error(call("IPMT", vec![n(rate), n(1.0), n(nper), n(99.5)]), Num);
            error(call("PPMT", vec![n(rate), n(1.0), n(nper), n(99.5)]), Num);
        }
    }
    // The per-sweep rows of the same probe: the period index does not matter.
    error(call("PPMT", vec![n(2.0), n(2.2471164185778949e307), n(1.7e308), n(99.5)]), Num);
}

/// Excel 16.0.20625 (rf7 broker, dc-j9k.223 follow-up): CUMIPMT and CUMPRINC are #NUM! where
/// nper * ln(1 + rate) overflows, as PMT is, and keep their numbers below it (rate 2, nper 1e200 and 1e300);
/// IPMT flushes a subnormal interest to zero but keeps -2.4e-308-sized results that are normal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumulative_payments_refuse_an_overflowing_exponent_product_and_ipmt_flushes_subnormals() {
    {
        { let r = call("CUMIPMT", vec![n(2.0), n(1.6363308087894492e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1.6363308087894492e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1.6363308087894492e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1.6363308087894494e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1.6363308087894494e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1.6363308087894494e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1e+300), n(99.5), n(1.0), n(1.0), n(0.0)]); assert_eq!(number(r).to_bits(), 0xc068e00000000000_u64); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1e+300), n(99.5), n(1.0), n(1.0), n(1.0)]); assert_eq!(number(r).to_bits(), 0x0000000000000000_u64); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1e+300), n(99.5), n(1.0), n(2.0), n(0.0)]); assert_eq!(number(r).to_bits(), 0xc078e00000000000_u64); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1e+200), n(99.5), n(1.0), n(1.0), n(0.0)]); assert_eq!(number(r).to_bits(), 0xc068e00000000000_u64); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1e+200), n(99.5), n(1.0), n(1.0), n(1.0)]); assert_eq!(number(r).to_bits(), 0x0000000000000000_u64); }
        { let r = call("CUMIPMT", vec![n(2.0), n(1e+200), n(99.5), n(1.0), n(2.0), n(0.0)]); assert_eq!(number(r).to_bits(), 0xc078e00000000000_u64); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.2967614853529988e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.2967614853529988e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.2967614853529988e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.296761485352999e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.296761485352999e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.296761485352999e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(3.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.1169695463079406e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.1169695463079406e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.1169695463079406e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.1169695463079408e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.1169695463079408e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.1169695463079408e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMIPMT", vec![n(4.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.6363308087894492e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.6363308087894492e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.6363308087894492e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.6363308087894494e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.6363308087894494e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.6363308087894494e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1e+300), n(99.5), n(1.0), n(1.0), n(0.0)]); assert_eq!(number(r).to_bits(), 0x0000000000000000_u64); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1e+300), n(99.5), n(1.0), n(1.0), n(1.0)]); assert_eq!(number(r).to_bits(), 0xc050955555555555_u64); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1e+300), n(99.5), n(1.0), n(2.0), n(0.0)]); assert_eq!(number(r).to_bits(), 0x0000000000000000_u64); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1e+200), n(99.5), n(1.0), n(1.0), n(0.0)]); assert_eq!(number(r).to_bits(), 0x0000000000000000_u64); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1e+200), n(99.5), n(1.0), n(1.0), n(1.0)]); assert_eq!(number(r).to_bits(), 0xc050955555555555_u64); }
        { let r = call("CUMPRINC", vec![n(2.0), n(1e+200), n(99.5), n(1.0), n(2.0), n(0.0)]); assert_eq!(number(r).to_bits(), 0x0000000000000000_u64); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.2967614853529988e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.2967614853529988e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.2967614853529988e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.296761485352999e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.296761485352999e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.296761485352999e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(3.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.1169695463079406e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.1169695463079406e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.1169695463079406e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.1169695463079408e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.1169695463079408e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.1169695463079408e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(0.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(1.0), n(1.0)]); error(r, Num); }
        { let r = call("CUMPRINC", vec![n(4.0), n(1.7976931348623157e+308), n(99.5), n(1.0), n(2.0), n(0.0)]); error(r, Num); }
    }
    let ipmt = |rate: f64, per: f64, nper: f64, pv: f64| number(call("IPMT", vec![n(rate), n(per), n(nper), n(pv)])).to_bits();
    assert_eq!(ipmt(2.225073858507203e-308, 1.0, 360.0, 2.5207695260133703e-308), 0);
    assert_eq!(ipmt(10.0, 3.0, 5.0, 1e-305), 0x80d18ae256e44d6d);
    assert_eq!(ipmt(10.0, 3.0, 10.0, 1e-300), 0x81dac9a7b1a2e570);
    assert_eq!(ipmt(2.225073858507203e-308, 1.0000000000000009, 360.0, 8.010265890625922e-306), 0);
}

/// Excel 16.0.20625.20108 (ww29 lx2, dc-j9k.221): PMT, IPMT, PPMT and CUMPRINC publish positive
/// zero where the stored payment component is subnormal; they used to refuse as not modelled.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn payment_functions_flush_a_subnormal_result_to_zero() {
    let zero = |result: Result<calc_func::value::CalcValue, calc_func::FunctionFault>, what: &str| {
        let bits = number(result).to_bits();
        assert_eq!(bits, 0, "{what}");
    };
    let rate = 2.225073858507203e-308;
    for pv in [2.5207695260133703e-308, 2.520769526013371e-308, -2.5207695260133703e-308, 8.010265890625922e-306] {
        zero(call("PMT", vec![n(rate), n(360.0), n(pv)]), "PMT");
        zero(call("PPMT", vec![n(rate), n(1.0000000000000009), n(360.0), n(pv)]), "PPMT");
    }
    zero(call("PPMT", vec![n(10.0), n(3.0), n(5.0), n(1e-305)]), "PPMT rate 10");
    zero(call("PPMT", vec![n(10.0), n(3.0), n(10.0), n(1e-300)]), "PPMT rate 10 pv 1e-300");
    zero(call("CUMPRINC", vec![n(10.0), n(5.0), n(1e-305), n(1.0), n(3.0), n(0.0)]), "CUMPRINC");
    zero(call("CUMPRINC", vec![n(10.0), n(10.0), n(1e-300), n(1.0), n(3.0), n(0.0)]), "CUMPRINC 1e-300");
}

/// Excel 16.0.20625.20108 (ww29 lx2, dc-j9k.221): CUMIPMT is `count * PMT` less the principal, and
/// the principal's subnormal discounted terms flush to zero first, so these nine rows keep the
/// whole payment (they differed from Excel in the low bits).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumipmt_keeps_the_payment_where_the_principal_flushes() {
    let rows = [
        (5.0, 1e-305, 1.0, 0x80d18e42c00d47b6_u64),
        (5.0, 1e-305, 2.0, 0x80e18e42c00d47b6),
        (5.0, 1e-305, 3.0, 0x80ea55642013eb91),
        (10.0, 1e-300, 1.0, 0x81dac9a7b3bb9fbe),
        (10.0, 1e-300, 2.0, 0x81eac9a7b3bb9fbe),
        (10.0, 1e-300, 3.0, 0x81f4173dc6ccb7ce),
        (10.0, 1e-305, 1.0, 0x80d18e3b9b3a299c),
        (10.0, 1e-305, 2.0, 0x80e18e3b9b3a299c),
        (10.0, 1e-305, 3.0, 0x80ea555968d73e6a),
    ];
    for (periods, pv, end, bits) in rows {
        exact(
            call("CUMIPMT", vec![n(10.0), n(periods), n(pv), n(1.0), n(end), n(0.0)]),
            f64::from_bits(bits),
        );
    }
}

/// Excel 16.0.20625.20108 (ww29 lx1, dc-j9k.617): RATE(-0.025, pmt, pv) with a huge negative pv
/// answers a number. Where the secant step's numerator overflows and the asymptotic balance is
/// not within tolerance, the secant restarts at the current rate with a fresh 0.001 offset.
/// All 26 recorded rows (the fixture holds Excel's bits and the answer calc-func gave then).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_with_a_huge_pv_restarts_the_secant_when_the_numerator_overflows() {
    // The second file adds 48 more Excel answers (positive pv, nper -0.5, and the #NUM! rows of
    // other periods), asked with the broker on 2026-11-30.
    let sets = [
        include_str!("fixtures/rate-huge-pv-ww29.json"),
        include_str!("fixtures/rate-huge-pv-ww29-extra.json"),
    ];
    let bits = |s: &str| f64::from_bits(u64::from_str_radix(&s[2..], 16).unwrap());
    let mut failures = vec![];
    for set in sets {
        let d: serde_json::Value = serde_json::from_str(set).unwrap();
        for w in d["witnesses"].as_array().unwrap() {
            let args: Vec<_> = w["args"].as_array().unwrap().iter().map(|a| n(bits(a.as_str().unwrap()))).collect();
            let expected = w["expected_bits"].as_str().unwrap();
            let value = call("RATE", args).unwrap();
            let same = if expected == "#NUM!" {
                value.as_error() == Some(Num)
            } else {
                value.as_number().map(f64::to_bits) == Some(bits(expected).to_bits())
            };
            if !same {
                failures.push(format!("{} want {expected} got {value:?}", w["id"].as_str().unwrap()));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Excel 16.0.20625.20108 (broker, 2026-11-30): CUMIPMT and CUMPRINC share the PMT family's
/// frontier, #NUM! where nper * ln(1 + rate) overflows (dc-j9k.223), and answer below it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumulative_payments_share_the_exponent_overflow_frontier() {
    for name in ["CUMIPMT", "CUMPRINC"] {
        for (rate, nper) in [
            (2.0, 1.6363308087894494e308),
            (2.0, f64::MAX),
            (3.0, 1.2967614853529992e308),
            (4.0, f64::MAX),
        ] {
            error(call(name, vec![n(rate), n(nper), n(99.5), n(1.0), n(1.0), n(0.0)]), Num);
        }
    }
    exact(call("CUMIPMT", vec![n(2.0), n(1.6e308), n(99.5), n(1.0), n(1.0), n(0.0)]), f64::from_bits(0xc068e00000000000));
    exact(call("CUMIPMT", vec![n(3.0), n(1.2e308), n(99.5), n(1.0), n(1.0), n(0.0)]), f64::from_bits(0xc072a80000000000));
    exact(call("CUMPRINC", vec![n(2.0), n(1.6e308), n(99.5), n(1.0), n(1.0), n(0.0)]), 0.0);
    exact(call("CUMPRINC", vec![n(3.0), n(1.2e308), n(99.5), n(1.0), n(1.0), n(0.0)]), 0.0);
}

/// Excel 16.0.20625 (Touchstone, fc7, dc-xax77): ACCRINT act/360 with the settlement on or before the first interest
/// date: the issue stub's own period length is its 30/360 day count, as on the settlement-after-first side. Two
/// rows differed (ACCRINT(issue, first, settlement, 0.05, 100, 2, 2, TRUE)); the answers below are Excel's.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_act360_issue_stub_before_first_interest_dc_xax77() {
    let acc = |issue: f64, first: f64, settlement: f64| {
        let mut v = [issue, first, settlement, 0.05, 100.0, 2.0, 2.0].map(n).to_vec();
        v.push(calc_func::value::CalcValue::logical(true));
        dated("ACCRINT", v)
    };
    exact(acc(47949.0, 48822.0, 48450.0), f64::from_bits(0x401b_71c7_1c71_c71c));
    exact(acc(47646.0, 47907.0, 47792.0), f64::from_bits(0x4000_38e3_8e38_e38e));
}

/// Excel 16.0.20625 (Touchstone, fc5 and fc7, dc-n29iq): AMORDEGRC reduces the book value by each period's unrounded
/// charge and reports the rounded one; the rate product is held exactly. The six rows of the bead (each differed by
/// one unit) and AMORDEGRC(1e6, 100, 282, 1000, 1, 0.3) = 349313 (the product 0.3 * 1.5 is a binary64 tie).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amordegrc_unrounded_book_chain_dc_n29iq() {
    let rows: [(f64, f64, f64, f64); 7] = [
        (282.0, 9.0, 0.1, 58446.0),
        (465.0, 4.0, 0.15, 57220.0),
        (465.0, 6.0, 0.15, 47684.0),
        (282.0, 5.0, 0.15, 62068.0),
        (465.0, 3.0, 0.25, 195313.0),
        (282.0, 1.0, 0.3, 349313.0),
        (282.0, 3.0, 0.1, 123144.0),
    ];
    for (first, period, rate, want) in rows {
        let v = [1e6, 100.0, first, 1000.0, period, rate].map(n).to_vec();
        exact(dated("AMORDEGRC", v), want);
    }
    // The life is read rounded up: rate 0.2499 (life 4.0016) takes the 2.0 coefficient, 0.25 (life 4) takes 1.5, and
    // 0.1666 (life 6.0024) takes 2.5 where 0.1667 (5.9988) takes 2.0 (period 0, purchase on the first period's end).
    for (rate, want) in [(0.2399, 479800.0), (0.2499, 499800.0), (0.25, 375000.0), (0.1666, 416500.0), (0.1667, 333400.0)] {
        let v = [1e6, 100.0, 100.0, 0.0, 0.0, rate].map(n).to_vec();
        exact(dated("AMORDEGRC", v), want);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_text_calc_method_is_value_before_any_range_check_dc_j9k_710() {
    // Excel 16.0.20625: any text calc_method ("1", "0.1", "TRUE", "") is #VALUE!, ahead of the
    // date, rate, par, frequency and basis checks that give #NUM! for a numeric calc_method.
    let acc = |freq: f64, par: f64, calc: calc_func::value::CalcValue| {
        let mut v = [43000.0, 43100.0, 43200.0, 0.05, par, freq, 0.0].map(n).to_vec();
        v.push(calc);
        dated("ACCRINT", v)
    };
    for s in ["1", "0.1", "TRUE", "abc", ""] {
        error(acc(2.0, 1000.0, t(s)), Value);
        error(acc(3.0, -6.0, t(s)), Value);
    }
    error(acc(3.0, -6.0, n(1.0)), Num);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_error_calc_method_wins_over_every_other_argument_dc_j9k_795() {
    // Excel 16.0.20625 (Touchstone, fzd2, 98 of 98 rows: 14 defects in the dates, rate, par, frequency and
    // basis, against calc_method #N/A, #DIV/0!, and #N/A together with #DIV/0! in another argument): an
    // error calc_method is the result, ahead of every range check and of an error in another argument.
    for (freq, par, rate) in [(2.0, 1000.0, 0.05), (3.0, 1000.0, 0.05), (2.0, -1.0, 0.05), (2.0, 1000.0, -0.05)] {
        let acc = |calc: calc_func::value::CalcValue| {
            let mut v = [43000.0, 43100.0, 43200.0, rate, par, freq, 0.0].map(n).to_vec();
            v.push(calc);
            dated("ACCRINT", v)
        };
        error(acc(e(NA)), NA);
        error(acc(e(Div0)), Div0);
    }
    let mut v = [43000.0, 43100.0, 43200.0, 0.05, 1000.0].map(n).to_vec();
    v.extend([e(Div0), n(0.0), e(NA)]);
    error(dated("ACCRINT", v), NA);
}

/// Excel 16.0.20625 (cfr2 S24 and sweep280 AC1): ACCRINT's calc_method is TRUE for every number but
/// zero. With B3 = ROUND(8E+307*2,-308), past the double range, `ACCRINT(44000,45180,45100,0.05,1000,2,0,B3)`
/// is 150.69444444444443, as with TRUE, 2^-1074 and 2^-1026; a blank is FALSE.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_calc_method_is_true_for_every_number_but_zero() {
    let acc = |calc: calc_func::value::CalcValue| {
        let mut v = [44000.0, 45180.0, 45100.0, 0.05, 1000.0, 2.0, 0.0].map(n).to_vec();
        v.push(calc);
        dated("ACCRINT", v)
    };
    let from_issue = number(acc(n(1.0)));
    close(Ok(n(from_issue)), 150.69444444444443, 1e-15);
    let past = calc_func::value::CalcValue::excel_overflow_number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)).unwrap();
    exact(acc(past), from_issue);
    exact(acc(n(f64::from_bits(1))), from_issue);
    // 2^-1026 by its bits: `2f64.powi(-1026)` is 0 in a debug build (1 / 2^1026 = 1 / inf).
    exact(acc(n(f64::from_bits(1u64 << 48))), from_issue);
    assert!(number(acc(n(0.0))) < from_issue);
}

/// Excel 16.0.20625 (fx-fn-nu0-6, B3 = ROUND(8E+307*2,-308)): SYD reads every argument before it
/// judges one past the double range, so `=SYD(B3,100,5,"bad")` is #VALUE!; with the others valid it
/// is #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn syd_reads_every_argument_before_judging_a_number_past_the_double_range() {
    let past = || calc_func::value::CalcValue::excel_overflow_number(f64::from_bits(0x7ff1_ccf3_85eb_c8a0)).unwrap();
    error(call("SYD", vec![past(), n(100.0), n(5.0), t("bad")]), Value);
    error(call("SYD", vec![past(), n(100.0), n(5.0), n(1.0)]), Num);
    // Excel 16.0.20625, cfr2 B21: =SYD(C2,100,1E+200,1) is #DIV/0!, the overflowing denominator
    // judged before the cost.
    error(call("SYD", vec![past(), n(100.0), n(1e200), n(1.0)]), Div0);
}

/// Excel 16.0.20625 (dc-j9k.801, sweep seed 9936849851262403177, Touchstone re-read 2026-12-04):
/// IPMT at rate -0.2958, nper "1000" as text, end of period, fv 0, per near 201 where the interest
/// is about 1e-28 and the stored exponent amplifies its rounding. 21 of 21 rows, five of them
/// 194-353 ulp off before the payment functions' logarithm took the atanh term recurrence
/// (dc-j9k.787, dc-7me49).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ipmt_deep_cancellation_rows_match_excel_bit_for_bit() {
    // (rate, per, pv, Excel bits)
    let rows: [(u64, u64, u64, u64); 21] = [
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d77, 0xc0b76f6e272868d8, 0xba45c60406f26a73),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d67, 0xc0b76f6e272868d8, 0xba45c60406f26e88),
        (0xbfd2f11d1c23a802, 0x406925e6809586f0, 0xc0b76f6e272868d8, 0xba45c40f5b741909),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d75, 0xc0b76f6e272868d8, 0xba45c60406f26bcf),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d77, 0xc0476f6e272868d8, 0xb9d5c60406f26a73),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d77, 0xc0776f6e272868d8, 0xba05c60406f26a73),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d73, 0xc0b76f6e272868d8, 0xba45c60406f26bcf),
        (0xbfd2f11d1c23a802, 0x406925de4fa44d5c, 0xc0b76f6e272868d8, 0xba45c603fa20a802),
        (0xbfd2f11d1c23a802, 0x40692dde4f6e9d77, 0xc0b76f6e272868d8, 0xba43f1d5088c53b0),
        (0xbfd2f11d1c23a802, 0x406825de4f6e9d77, 0xc0b76f6e272868d8, 0xba868baa7620f043),
        (0xbfd2f11d1c23a802, 0x406924de4f6e9d77, 0xc0b76f6e272868d8, 0xba46037ad3ca8ad6),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d77, 0xc0b76f6e27286902, 0xba45c60406f26a9a),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d77, 0xc0b76f6e272a1657, 0xba45c60406f3f97e),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d77, 0xc0b76f6e27286be4, 0xba45c60406f26d47),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d65, 0xc0b76f6e272868d8, 0xba45c60406f26fe4),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d77, 0xc0b76f6e272865ef, 0xba45c60406f267be),
        (0xbfd2f11d1c23a802, 0x406925de4f6ea0f2, 0xc0b76f6e27286be4, 0xba45c60406f19a59),
        (0xbfd2f11d1c23a802, 0x406924de4f6e9d77, 0xc0876f6e272868d8, 0xba16037ad3ca8ad6),
        (0xbfd2f11d1c23a802, 0x407925de4f6e9d77, 0xc0b76f6e272a1657, 0xb3e80f86c3b19ff5),
        (0xbfd2f11d1c23a802, 0x406825de4f6e9d77, 0x40b76f6e272868d8, 0x3a868baa7620f043),
        (0xbfd2f11d1c23a802, 0x406925de4f6e9d75, 0xc0b76f6e272a68d8, 0xba45c60406f44781),
    ];
    for (rate, per, pv, excel) in rows {
        let got = call(
            "IPMT",
            vec![n(f64::from_bits(rate)), n(f64::from_bits(per)), t("1000"), n(f64::from_bits(pv))],
        );
        assert_eq!(number(got).to_bits(), excel, "IPMT rate {rate:#x} per {per:#x} pv {pv:#x}");
    }
}
/// Excel 16.0.20625 (Touchstone, fz8, dc-r9d5l): ACCRINT steps the coupon grid back from the first interest date to
/// the issue date and is #NUM! when a step lands before serial 1; act/act always takes one step back; serial 59 and
/// 60 read as one day for an issue of 59 and a first interest date of 60, but only once settlement is past the
/// next coupon date (150 is #NUM!, 151 a value for quarterly); calc_method FALSE is #NUM! with a coupon date of
/// serial 0. Rows are (issue, first, settlement, frequency, basis, calc_method, Excel bits or None for #NUM!).
/// Over 29,040 calc_method TRUE and 9,600 FALSE grid rows, error versus value agrees on every row after the change; value differences near serial 60 stay open (dc-blvln).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_grid_walk_out_of_range_and_serial_59_60_dc_r9d5l() {
    let rows: &[(f64, f64, f64, f64, f64, Option<bool>, Option<u64>)] = &[
        (28.0, 59.0, 30.0, 2.0, 0.0, None, None),
        (28.0, 59.0, 59.0, 4.0, 3.0, None, None),
        (150.0, 59.0, 200.0, 4.0, 1.0, None, None),
        (59.0, 60.0, 150.0, 4.0, 0.0, None, None),
        (59.0, 60.0, 151.0, 4.0, 0.0, None, Some(0x403438e38e38e38e_u64)),
        (59.0, 60.0, 242.0, 2.0, 2.0, None, None),
        (59.0, 60.0, 243.0, 2.0, 2.0, None, Some(0x40441c71c71c71c7_u64)),
        (59.0, 60.0, 300.0, 2.0, 3.0, None, Some(0x404a5b2d96cb65b3_u64)),
        (59.0, 60.0, 450.0, 1.0, 4.0, None, Some(0x4055800000000000_u64)),
        (59.0, 60.0, 450.0, 1.0, 1.0, None, None),
        (59.0, 59.0, 60.0, 2.0, 0.0, None, Some(0xbfcc71c71c71c71d_u64)),
        (90.0, 59.0, 100.0, 2.0, 1.0, None, None),
        (58.0, 600.0, 100.0, 2.0, 0.0, None, Some(0x4022aaaaaaaaaaaa_u64)),
        (58.0, 600.0, 100.0, 1.0, 0.0, None, None),
        (91.0, 91.0, 200.0, 4.0, 0.0, Some(false), None),
        (91.0, 91.0, 200.0, 4.0, 0.0, Some(true), Some(0x4038000000000000_u64)),
    ];
    for &(issue, first, settlement, freq, basis, calc, excel) in rows {
        let mut v = vec![n(issue), n(first), n(settlement), n(0.08), n(1000.0), n(freq), n(basis)];
        if let Some(calc) = calc {
            v.push(b(calc));
        }
        match excel {
            None => error(dated("ACCRINT", v), Num),
            Some(bits) => exact(dated("ACCRINT", v), f64::from_bits(bits)),
        }
    }
}


/// Excel 16.0.20625 (Touchstone, fz9, dc-blvln): a coupon grid that runs through February 1900 steps in the real calendar
/// (a step into it clips to serial 59, never 60) and, with a first interest date of serial 242 (1900-08-29) and
/// settlement not past 1901-02-28, the stub ends at the first interest date. 15 rows over issue 60..237, quarterly
/// and semiannual, bases 0, 3, 4, that differed before.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_grid_through_february_1900_dc_blvln() {
    let rows: [([u64; 8], u64); 15] = [
        ([0x4064_c000_0000_0000, 0x406e_4000_0000_0000, 0x4078_e000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x40496cb65b2d96cc),
        ([0x405e_4000_0000_0000, 0x406e_4000_0000_0000, 0x406e_8000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x403b09602398646e),
        ([0x405b_0000_0000_0000, 0x406e_4000_0000_0000, 0x406e_a000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x403d9d9f824758ca),
        ([0x404f_8000_0000_0000, 0x406e_4000_0000_0000, 0x4070_f000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4046c6a2674a35b6),
        ([0x4051_8000_0000_0000, 0x406e_4000_0000_0000, 0x4075_a000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x404e01e2c511719e),
        ([0x4065_6000_0000_0000, 0x406e_4000_0000_0000, 0x407a_1000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x404abc1c498c05a8),
        ([0x4054_0000_0000_0000, 0x406e_4000_0000_0000, 0x407a_2000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x405270304ed170aa),
        ([0x4064_e000_0000_0000, 0x406e_4000_0000_0000, 0x4076_5000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4044d2dec9d0028c),
        ([0x406d_a000_0000_0000, 0x406e_4000_0000_0000, 0x4073_0000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x402d5882f096023a),
        ([0x404e_0000_0000_0000, 0x406e_4000_0000_0000, 0x4071_0000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x40473b9dcee773ba),
        ([0x4060_a000_0000_0000, 0x406e_4000_0000_0000, 0x4076_4000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4048665620bc2580),
        ([0x405b_8000_0000_0000, 0x406e_4000_0000_0000, 0x4070_f000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4041a4d269349a4d),
        ([0x4060_0000_0000_0000, 0x406e_4000_0000_0000, 0x4076_7000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x40492749b440bf18),
        ([0x4063_4000_0000_0000, 0x406e_4000_0000_0000, 0x4075_a000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x40450dd330262348),
        ([0x4050_0000_0000_0000, 0x406e_4000_0000_0000, 0x4074_3000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x404c1d6329a52a97),
    ];
    for (args, excel) in rows {
        exact(dated("ACCRINT", args.iter().map(|b| n(f64::from_bits(*b))).collect()), f64::from_bits(excel));
    }
}

/// Excel 16.0.20625 (Touchstone, fz9, dc-blvln): a period that starts on serial 60 is measured from serial 59 (the clipped
/// 28 February), so on 30E/360 an issue stub in [60, 150] over a quarter counts its days over 91, not 90. Six
/// rows (issue 61..90, first interest date 60, 30E/360, quarterly and semiannual) that differed before.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_period_starting_on_serial_60_is_measured_from_59_dc_blvln() {
    let rows: [([u64; 8], u64); 6] = [
        ([0x404e_8000_0000_0000, 0x404e_0000_0000_0000, 0x4069_0000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x403e3ac3ac3ac3ac),
        ([0x404f_0000_0000_0000, 0x404e_0000_0000_0000, 0x4069_0000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x403e028028028028),
        ([0x404f_8000_0000_0000, 0x404e_0000_0000_0000, 0x4069_0000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x403dca3ca3ca3ca4),
        ([0x4056_8000_0000_0000, 0x404e_0000_0000_0000, 0x4069_0000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4037db1db1db1db2),
        ([0x404e_8000_0000_0000, 0x404e_0000_0000_0000, 0x4072_c000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x404a0078b1445c68),
        ([0x404f_8000_0000_0000, 0x404e_0000_0000_0000, 0x4072_c000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4000_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4049c7e599390bc9),
    ];
    for (args, excel) in rows {
        exact(dated("ACCRINT", args.iter().map(|b| n(f64::from_bits(*b))).collect()), f64::from_bits(excel));
    }
}

/// Excel 16.0.20625 (Touchstone, fz9, dc-blvln): with a first interest date of 1900-08-29 (serial 242) and settlement before the
/// first clipped date of the forward grid (1901-02-28), the quarterly periods before it are the ones stepped back
/// from it (May 29, then February 28), not the clipped grid walked forward from February 28. Six rows that differed before.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_periods_before_first_follow_the_back_chain_in_1900_dc_blvln() {
    let rows: [([u64; 8], u64); 6] = [
        ([0x404e_8000_0000_0000, 0x406e_4000_0000_0000, 0x4072_c000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x404a1c0e070381c1),
        ([0x404f_8000_0000_0000, 0x406e_4000_0000_0000, 0x4072_c000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4049e3f1f8fc7e40),
        ([0x4056_8000_0000_0000, 0x406e_4000_0000_0000, 0x4072_c000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4046ee773b9dcee8),
        ([0x4056_c000_0000_0000, 0x406e_4000_0000_0000, 0x4072_c000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4008_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4046d269349a4d27),
        ([0x404e_0000_0000_0000, 0x406e_4000_0000_0000, 0x4072_c000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x0000_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x404a7218edc863b6),
        ([0x404f_0000_0000_0000, 0x406e_4000_0000_0000, 0x4072_c000_0000_0000, 0x3fb4_7ae1_47ae_147b, 0x408f_4000_0000_0000, 0x4010_0000_0000_0000, 0x4010_0000_0000_0000, 0x3ff0_0000_0000_0000], 0x4049e4ce4ce4ce4d),
    ];
    for (args, excel) in rows {
        exact(dated("ACCRINT", args.iter().map(|b| n(f64::from_bits(*b))).collect()), f64::from_bits(excel));
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-blvln.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_false_uses_the_issue_period_on_the_backward_grid() {
    for (first, settlement, frequency, basis, expected) in [
        (242.0, 61.0, 4.0, 0.0, 0x3fe5_69c9_aafc_7c0c),
        (242.0, 61.0, 4.0, 1.0, 0x3fdb_ac56_98e3_fda8),
        (242.0, 61.0, 4.0, 2.0, 0x3fdc_9aaf_c7c0_1470),
        (242.0, 61.0, 4.0, 3.0, 0x3fcc_0e07_0381_c0c0),
        (242.0, 61.0, 4.0, 4.0, 0x3fcc_c1cc_1cc1_cc50),
        (425.0, 100.0, 2.0, 4.0, 0x4020_e4ce_4ce4_ce4e),
    ] {
        let args = [60.0, first, settlement, 0.08, 1000.0, frequency, basis, 0.0];
        exact(dated("ACCRINT", args.into_iter().map(n).collect()), f64::from_bits(expected));
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-blvln.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_true_anchors_the_backward_grid_at_the_last_clipped_coupon() {
    for (issue, first, settlement, frequency, basis, expected) in [
        (60.0, 60.0, 450.0, 2.0, 0.0, 0x4055_71f0_051d_156a),
        (60.0, 60.0, 450.0, 4.0, 2.0, 0x4055_7219_dbcc_4868),
        (61.0, 60.0, 450.0, 2.0, 4.0, 0x4055_5555_5555_5555),
        (150.0, 242.0, 450.0, 4.0, 1.0, 0x4050_4de9_bd37_a6f5),
        (48030.0, 48090.0, 48790.0, 4.0, 3.0, 0x4064_d0a8_542a_150b),
    ] {
        let args = [issue, first, settlement, 0.08, 1000.0, frequency, basis];
        exact(dated("ACCRINT", args.into_iter().map(n).collect()), f64::from_bits(expected));
    }
}

/// Excel 16.0.20625.20142 (fuzz sweep, seed 4630025834114654102, dc-j9k.833): ACCRINTM stores
/// par * rate first, and a product below the normal range is +0 before the year fraction scales
/// it (0.5 * 2^-1022 times about 126 years would be a normal 1.4e-306).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrintm_flushes_a_subnormal_principal_rate_product() {
    for (issue, rate) in [(1.0, 0x0010_0000_0000_0000_u64), (31.0, 0x0010_0000_0000_0000), (1.0, 0x0010_0000_0000_0010)] {
        exact(
            dated("ACCRINTM", vec![n(issue), n(45351.0), n(f64::from_bits(rate)), n(0.5)]),
            0.0,
        );
    }
}

/// Excel 16.0.20625.20142 (fuzz sweep, seed 2335835994116838537, dc-j9k.832): PV stores the payment
/// product, and a product below the normal range is +0 before the division by the growth factor
/// (here (1 + rate)^nper is about 5e-63), as FV's payment component is.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pv_flushes_a_subnormal_payment_product() {
    for rate in [0xc05e_0000_0000_0000_u64, 0xc0de_0000_0000_0000, 0xc05e_0010_0000_0000] {
        exact(
            call("PV", vec![n(f64::from_bits(rate)), n(-30.0), n(f64::from_bits(0x0031_fa18_2c40_c60f))]),
            0.0,
        );
    }
}

/// Excel 16.0.20625.20142 (fuzz sweep, seed 14097259457109282749, dc-j9k.829): CUMPRINC's stored
/// discount exp(-(nper - end + 1) ln(1 + rate)) is +0 when it is below the normal range, so the
/// span's principal is 0 even where the quotient times the discount would be normal.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cumprinc_flushes_a_subnormal_discount() {
    for args in [
        [0x401f_68b4_fc1e_a426_u64, 0x4076_0800_0000_0000, 0x41a3_7c15_733e_3a43, 0x3ff0_0000_0000_0000, 0x4038_0000_0000_0000],
        [0x401f_68b4_fc1e_a426, 0x4076_0800_0000_0000, 0x41a3_7c15_733e_3a43, 0x3ff0_0000_0000_0000, 0x4037_ffff_ffff_ffff],
        [0x401f_68b4_fc1e_a417, 0x4076_0800_0000_0000, 0x41a3_7c15_733e_3a43, 0x3ff0_0000_0000_0000, 0x4038_0000_0000_0000],
        [0x401f_68b4_fc1e_a426, 0x4076_07ff_ffe5_280d, 0x41a3_7c15_733e_3a43, 0x3ff0_0000_0000_0000, 0x4038_0000_0000_0000],
        [0x401f_68b4_fc1e_a426, 0x4076_0804_1893_74bc, 0x41a3_7c15_733e_3a43, 0x3ff0_0000_0000_0000, 0x4038_0000_0000_0000],
        [0x401f_68b4_fc1e_a426, 0x4076_0800_0000_0000, 0x41a3_7c15_733e_375f, 0x3ff0_0000_0000_0000, 0x4038_0000_0000_0000],
        [0x401f_68b4_fc1e_a426, 0x4076_0800_0000_0000, 0x41a3_7c15_733e_3a43, 0x3ff0_0000_0000_0004, 0x4038_0000_0000_0000],
        [0x401f_68b4_fc1e_a426, 0x4076_0800_0000_0000, 0x41a3_7c15_733e_3733, 0x3ff0_0000_0000_0000, 0x4038_0000_0000_0000],
    ] {
        let mut values: Vec<_> = args.into_iter().map(|bits| n(f64::from_bits(bits))).collect();
        values.push(n(0.0));
        exact(call("CUMPRINC", values), 0.0);
    }
}

/// Excel 16.0.20625.20174 through Touchstone (jk1, dc-j9k.831): the odd-last coupon count aligns
/// an end-of-February last interest date to month end for annual coupons as well, so with maturity
/// on 29 February 2024 the schedule from 28 February reaches maturity after 124 periods, not 125;
/// the accrual walk keeps the clamped 28th (dc-j9k.445). The fuzz sweep's row (seed
/// 1928607731829866269) and batch rows for last interest 28 Feb 1900, 1901 and 1903.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_last_annual_count_aligns_an_end_of_february_last_interest() {
    let sweep = [
        0x40e3_57c0_0000_0000_u64, 0x40e6_24e0_0000_0000, 0x404d_8000_0000_0000, 0x3fd5_6d55_8b60_98e4,
        0x4116_eefd_8570_7e8b, 0x411b_7892_6b53_16c0, 0x3ff0_0000_0000_0000,
    ];
    exact(
        dated("ODDLYIELD", sweep.into_iter().map(|bits| n(f64::from_bits(bits))).collect()),
        f64::from_bits(0x3f89_c5a6_15ad_bfca),
    );
    let rate = f64::from_bits(0x3fd5_6d54_9731_098d);
    for (function, last, basis, expected) in [
        ("ODDLYIELD", 59.0, 0.0, 0x3f89_c5a6_15d7_f37e_u64),
        ("ODDLPRICE", 59.0, 0.0, 0xc051_b877_dd6e_a5e0_u64),
        ("ODDLYIELD", 59.0, 1.0, 0x3f89_bc26_1ca4_b258_u64),
        ("ODDLPRICE", 59.0, 1.0, 0xc051_f237_fef0_9520_u64),
        ("ODDLYIELD", 59.0, 3.0, 0x3f89_bc26_1ca4_b258_u64),
        ("ODDLPRICE", 59.0, 3.0, 0xc051_f237_fef0_9520_u64),
        ("ODDLYIELD", 425.0, 0.0, 0x3f89_c63b_2799_a8ea_u64),
        ("ODDLPRICE", 425.0, 0.0, 0xc050_5947_5e06_7e80_u64),
        ("ODDLYIELD", 425.0, 1.0, 0x3f89_bcba_f773_f284_u64),
        ("ODDLPRICE", 425.0, 1.0, 0xc050_929b_3540_f920_u64),
        ("ODDLYIELD", 1155.0, 0.0, 0x3f89_c765_5f53_6c60_u64),
        ("ODDLPRICE", 1155.0, 0.0, 0xc04b_35cc_be6c_5fc0_u64),
        ("ODDLYIELD", 1155.0, 1.0, 0x3f89_bde4_c141_584e_u64),
        ("ODDLPRICE", 1155.0, 1.0, 0xc04b_a6c3_43c3_82c0_u64),
    ] {
        let (value, redemption) = if function == "ODDLYIELD" {
            (f64::from_bits(0x4116_eefd_8570_8249), f64::from_bits(0x411b_7892_6b38_d60a))
        } else {
            (0.0125, 100.0)
        };
        exact(
            dated(
                function,
                vec![n(39614.0), n(45351.0), n(last), n(rate), n(value), n(redemption), n(1.0), n(basis)],
            ),
            f64::from_bits(expected),
        );
    }
}

/// Excel 16.0.20625 (cfr2 B09-bonds, flag-15): ACCRINT hands Excel's number past the largest
/// double (of either sign) on as stored in rate and par, so later arguments are still read, the
/// `<= 0.0` checks let it pass, and the non-finite accrual becomes 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_hands_overflow_rate_and_par_on_as_stored() {
    let pos_ovf = call("ROUND", vec![n(8e307 * 2.0), n(-308.0)]).unwrap();
    let neg_ovf = call("ROUND", vec![n(-8e307 * 2.0), n(-308.0)]).unwrap();
    assert!(pos_ovf.is_excel_overflow() && neg_ovf.is_excel_overflow());

    exact(dated("ACCRINT", vec![n(45000.0), n(45180.0), n(45100.0), pos_ovf.clone(), n(1000.0), n(2.0), n(0.0)]), 0.0);
    exact(dated("ACCRINT", vec![n(45000.0), n(45180.0), n(45100.0), n(0.05), pos_ovf.clone(), n(2.0), n(0.0)]), 0.0);

    let call7 = |rate, par, freq, basis| {
        dated("ACCRINT", vec![n(44562.0), n(44743.0), n(44927.0), rate, par, freq, basis])
    };
    let call8 = |rate, par, freq, basis, method| {
        dated("ACCRINT", vec![n(44562.0), n(44743.0), n(44927.0), rate, par, freq, basis, method])
    };
    error(call8(n(0.0), pos_ovf.clone(), n(2.0), n(0.0), b(true)), Num);
    exact(call8(n(0.05), n(1000.0), n(2.0), n(0.0), neg_ovf.clone()), 50.0);
    exact(call8(n(0.05), n(f64::MAX), n(2.0), n(0.0), b(true)), f64::from_bits(0x7fa9_9999_9999_9999));
    error(call7(n(0.05), pos_ovf.clone(), e(NA), n(0.0)), NA);
    error(call7(n(0.05), pos_ovf.clone(), n(2.0), e(NA)), NA);
    exact(call8(n(0.05), pos_ovf.clone(), n(2.0), n(0.0), b(false)), 0.0);
    exact(call8(n(0.05), pos_ovf.clone(), n(2.0), n(0.0), b(true)), 0.0);
    exact(call8(n(0.05), neg_ovf.clone(), n(2.0), n(0.0), b(true)), 0.0);
    exact(call8(n(f64::MAX), n(1000.0), n(2.0), n(0.0), b(true)), 0.0);
    error(call8(pos_ovf.clone(), n(0.0), n(2.0), n(0.0), b(true)), Num);
    error(call7(pos_ovf.clone(), n(1000.0), n(2.0), e(NA)), NA);
    exact(call8(pos_ovf.clone(), n(1000.0), n(2.0), n(0.0), b(false)), 0.0);
    exact(call8(pos_ovf.clone(), n(1000.0), n(2.0), n(0.0), b(true)), 0.0);
    error(call7(pos_ovf.clone(), n(1000.0), n(3.0), n(0.0)), Num);
    exact(call8(pos_ovf.clone(), pos_ovf, n(2.0), n(0.0), b(true)), 0.0);
    exact(call8(neg_ovf, n(1000.0), n(2.0), n(0.0), b(true)), 0.0);
}
