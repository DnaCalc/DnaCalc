//! The pinned witness sets (bead dc-ymjf.2): per function, Excel's readings drawn from the banks
//! of the evidence repository by `cargo xtask witness pin`, judged bit for bit through
//! `calc_func::invoke` under the application's numeric mode. A row calc-func matched when it was
//! pinned must still equal Excel's reading; a row it did not match carries the result calculated
//! then (`calc_func`) and must still produce exactly that. So a regression and a gain both fail
//! here, and a fix updates the pin (`cargo xtask witness pin --func <F>`) in the same commit, where
//! the diff of `crates/calc-func/witness-status.tsv` shows it.

#[path = "witnesses/index.rs"]
mod index;

#[path = "witnesses/call.rs"]
mod witness_call;

use crate::x87_cpu;
use calc_verdict::WitnessSet;

/// Touchstone, Excel 16.0.20625.20142, dc-7me49.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_keeps_the_normalizer_in_x87_registers() {
    for (x, a, b, expected) in [
        ("0x3febf9b29068a886", "0x4045512631b3ada8", "0x3fe92ac4e601ca2a", "0x3f5e838369e4616f"),
        ("0x3fee7ab97c0c5824", "0x40473a5120df3e98", "0x3fdb6d4e33ba3bc0", "0x3f9b8fbfaf04f926"),
    ] {
        let args = serde_json::json!([x, a, b]);
        assert_eq!(
            witness_call::calculate("BETADIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49. The rows separate the
/// extended difference in g from the stored coefficient division.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_stages_the_normalizer_difference_and_series_coefficient() {
    let cases = [
        ("0x3fe982da169867c5", "0x4036bb8532ab24b1", "0x3fdd3f077d3f1783", "0x3f53aaaf287ccabd"),
        ("0x3fe755e2bc96c1f3", "0x40462ae7fed0c743", "0x3f7f1054c1e11ec1", "0x3e0180d8d06822e1"),
    ];
    for (x, a, b, expected) in cases {
        let args = serde_json::json!([x, a, b]);
        assert_eq!(
            witness_call::calculate("BETADIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-ua443. Adjacent b values can
/// cross the correction underflow threshold several times at the same x and a.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_flushes_the_separately_scaled_correction() {
    for (x, a, b, expected) in [
        ("0x3fed32e136eee28d", "0x40bdb6ccde0ca160", "0x3fe5408f87b6dce8", "0x0000000000000000"),
        ("0x3fed32e136eee28d", "0x40bdb6ccde0ca160", "0x3fe5408f87b6dce9", "0x00e09512a1406d38"),
        ("0x3fed32e136eee28d", "0x40bdb6ccde0ca160", "0x3fe5408f87b6dcea", "0x0000000000000000"),
        ("0x3fed32e136eee28d", "0x40bdb6ccde0ca160", "0x3fe5408f87b6dceb", "0x00e09512a1406d41"),
        ("0x3feffc3b847bb8a6", "0x4136a7cc09e70728", "0x3fcaf65bc06ab572", "0x01c1141796122ce4"),
        ("0x3feffc3b847bb8a6", "0x4136a7cc09e70728", "0x3fcaf65bc06ab575", "0x0000000000000000"),
        ("0x3feffc3b847bb8a6", "0x4136a7cc09e70728", "0x3fcaf65bc06ab577", "0x01c1141796122ceb"),
        ("0x3fe8459ff3759f4a", "0x40a3c69807a66aea", "0x3feb564cf8349d3e", "0x0000000000000000"),
        ("0x3fe8459ff3759f4a", "0x40a3c69807a66aea", "0x3feb564cf8349d3f", "0x00c0ccd7e65e24e4"),
    ] {
        let args = serde_json::json!([x, a, b, true]);
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_complement_stores_the_x87_inner_subtraction() {
    for (k, n, p, expected) in [
        ("0x40e359a000000000", "0x40e365c000000000", "0x3fefe18062048eee", "0x3feffff92528ddbd"),
        ("0x4020000000000000", "0x4051000000000000", "0x3f83d0d24df72c2e", "0x3feffffff43f42f5"),
        ("0x4020000000000000", "0x4030000000000000", "0x3fa8181818496686", "0x3feffffffadcffd7"),
        ("0x4065e00000000000", "0x4069200000000000", "0x3fe81edb3259c94f", "0x3fefffe3f54a7b2d"),
        ("0x40cd128000000000", "0x40e5f90000000000", "0x3fd496b8745c80da", "0x3fefffd7fc5c3071"),
    ] {
        let args = serde_json::json!([k, n, p, true]);
        for function in ["BINOM.DIST", "BINOMDIST"] {
            assert_eq!(
                witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
                expected,
                "{function} {args}"
            );
        }
    }
}

/// Touchstone, Excel 16.0.20527.20150 (AMD Ryzen 7 4800H), dc-ymjf.2.38: Excel's internal
/// `ln(1 + u)` reads a subnormal `u` as zero. In the beta inverse's power start (a < 1, huge b,
/// a subnormal start) the density's `(b - 1) ln(1 - x)` is then 0, which moves the #NUM! edge
/// of the density overflow (cb14-34 at b = ...fb9 is #NUM!, Excel's edge is ...f42f/...f430); in
/// ln B the term `b ln(1 + a/b)` is 0 once `a/b` is subnormal, so BETA.DIST's density at
/// b > a / DBL_MIN is e^-a times the exact one. PMT's `(1 + rate)^nper` is then 1 and #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn subnormal_log1p_arguments_read_as_zero() {
    let p1 = "0x3f816872b020c49c"; // 0.0085
    let a1 = "0x3fc70a3d70a3d70a"; // 0.18
    for (args, expected) in [
        ([p1, a1, "0x7e16ae8c86b2f42f"], "0x0000000000000000"),
        ([p1, a1, "0x7e16ae8c86b2f430"], "error:Num"),
        ([p1, a1, "0x7e16ae8c86b32fb9"], "error:Num"),
        (["0x3f8999999999999a", "0x3fd147ae147ae148", "0x7ef300f757555c6c"], "error:Num"),
        // p = 0.45, a = 0.18: a/b is subnormal, ln B is a larger and the start's density stays finite.
        (["0x3fdccccccccccccd", a1, "0x7fb844c4c48b224d"], "0x0000000000000000"),
        (["0x3fdccccccccccccd", "0x3fb999999999999a", "0x7f72d2950e9ba7af"], "error:Num"),
        (["0x3fdccccccccccccd", "0x3fb999999999999a", "0x7f72d2950e9ba7ae"], "0x0000000000000000"),
    ] {
        let args = serde_json::json!(args);
        for function in ["BETA.INV", "BETAINV"] {
            assert_eq!(
                witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
                expected,
                "{function} {args}"
            );
        }
    }
    for (args, expected) in [
        (serde_json::json!(["0x0031fa182c40c60d", "0x3fb999999999999a", "0x7fac7b1f3cac7433", false]), "0x7f5fe39016e6c4de"),
        (serde_json::json!(["0x004580cb954aa9ba", "0x3fb4395810624dd3", "0x7fa9b41ec7c261f7", false]), "0x7f2c6cfcea47b244"),
        (serde_json::json!(["0x0017fffaea8d5c9f", "0x3fef22d0e5604189", "0x7fd82675df1b2de6", false]), "0x7f8d372608524c99"),
        // A normal a/b keeps the term (control).
        (serde_json::json!(["0x0021fa182c40c60d", "0x3fc999999999999a", "0x7f86c8e5ca239029", false]), "0x7f8c55bf33cd0f15"),
    ] {
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "BETA.DIST {args}"
        );
    }
    // The rate is computed in the formula (a cell write would store it as 0).
    let in_formula = calc_verdict::WitnessInvocation {
        input_transport: Some("formula_literals".into()),
        ..Default::default()
    };
    let pmt = serde_json::json!(["0x000012688b70e62b", "0x430c6bf526340000", "0x3ff0000000000000"]);
    assert_eq!(
        witness_call::calculate("PMT", pmt.as_array().unwrap(), None, Some(&in_formula), true),
        "error:Num",
        "PMT {pmt}"
    );
}

/// Touchstone, Excel 16.0.20527.20150 (AMD Ryzen 7 4800H), dc-ymjf.2.47: the incomplete beta takes
/// the tiny-shape quotient b / (a + b) only below DBL_EPSILON^2 = 2^-104 (the larger shape decides);
/// above it the series answers a little off 0.5 at x = 0.5 and equal shapes, and the inverse's
/// first Newton step from the start 0.5 then lands in (2/3, 1) (the four live BETAINV rows).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn incomplete_beta_takes_the_tiny_shape_quotient_below_epsilon_squared() {
    let half = "0x3fe0000000000000";
    for (a, b, expected) in [
        ("0x3c30000000000000", "0x3c30000000000000", "0x3fe0000000000020"), // 2^-60
        ("0x39b0000000000000", "0x39b0000000000000", "0x3fdfffffffffffe0"), // 2^-100
        ("0x3970000000000000", "0x3970000000000000", "0x3fe000000000000e"), // 2^-104
        ("0x396fffffffffffff", "0x396fffffffffffff", "0x3fe0000000000000"), // next below 2^-104
        ("0x3970000000000000", "0x3910000000000000", "0x3f8f81f81f81f7f9"), // (2^-104, 2^-110)
        ("0x3910000000000000", "0x3970000000000000", "0x3fef81f81f81f820"),
        ("0x3b0b9f379eb88bd6", "0x3b0b9f379eb88bd6", "0x3fdfffffffffffdb"),
    ] {
        let args = serde_json::json!([half, a, b, true]);
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "BETA.DIST {args}"
        );
    }
    for (a, expected) in [
        ("0x3b0b9f379eb88bd6", "0x3fe9e663e7fd94bd"),
        ("0x3aaaff4f73b0b46d", "0x3fea994ad626353c"),
        ("0x3a1830db40a3732c", "0x3fe69cb02445ec2f"),
        ("0x3b7b7b305d4103ae", "0x3feab8c4d5bbee9c"),
    ] {
        let args = serde_json::json!([half, a, a]);
        for function in ["BETA.INV", "BETAINV"] {
            assert_eq!(
                witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
                expected,
                "{function} {args}"
            );
        }
    }
}

/// Touchstone, Excel 16.0.20527.20150 (AMD Ryzen 7 4800H), dc-ymjf.2.29: the zero-success mass
/// at bank row oc69559 (n = 55) and its predecessor probability, which once missed by 18 ULP,
/// and the same pair at n = 1000 (463 ULP). Both forms store (1 - p)^n alike.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_zero_successes_at_adjacent_probabilities() {
    for (n, expected) in [("0x404b800000000000", "0x3ea1b79145aacfdf"), ("0x408f400000000000", "0x283cf4a1901ad16c")] {
        for p in ["0x3fcd94e5784bdeed", "0x3fcd94e5784bdeec"] {
            for cumulative in [false, true] {
                let args = serde_json::json!(["0x0000000000000000", n, p, cumulative]);
                for function in ["BINOM.DIST", "BINOMDIST"] {
                    assert_eq!(
                        witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
                        expected,
                        "{function} {args}"
                    );
                }
            }
        }
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-j9k.76.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binomial_mass_cdf_and_inverse_store_the_complement() {
    let mass = serde_json::json!([
        "0x4044000000000000", "0x412a0dc200000000", "0x3f0126ec2a975fff", false,
    ]);
    for name in ["BINOM.DIST", "BINOMDIST"] {
        assert_eq!(
            witness_call::calculate(name, mass.as_array().unwrap(), None, None, true),
            "0x3f79eb4abb9ec82b",
            "{name} {mass}",
        );
    }
    for (name, args, expected) in [
        (
            "BINOM.DIST",
            serde_json::json!(["0x4050800000000000", "0x411e5c1800000000", "0x3f1b21ccfbd02fff", true]),
            "0x3fef501c59869aa0",
        ),
        (
            "BINOM.INV",
            serde_json::json!(["0x41b7436008000000", "0x3e8e2202385fff00", "0x3fe00f3e11b63c18"]),
            "0x4056000000000000",
        ),
    ] {
        assert_eq!(
            witness_call::calculate(name, args.as_array().unwrap(), None, None, true),
            expected,
            "{name} {args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn incomplete_beta_stores_the_coordinate_complement() {
    let (x, a, b) = ("0x3e7de3fa8fbfff00", "0x4060600000000000", "0x41d429d656400000");
    let expected = "0x3fee79faaafd5d86";
    for (name, args, expected) in [
        ("BETA.DIST", serde_json::json!([x, a, b, true]), expected),
        ("BETADIST", serde_json::json!([x, a, b]), expected),
        ("NEGBINOM.DIST", serde_json::json!(["0x41d429d656000000", a, x, true]), expected),
        (
            "BINOM.DIST.RANGE",
            serde_json::json!([
                "0x410c31d000000000", "0x3f16d74abf54efff", "0x403b000000000000", "0x4048000000000000",
            ]),
            "0x3fb50d7599ba5511",
        ),
    ] {
        assert_eq!(
            witness_call::calculate(name, args.as_array().unwrap(), None, None, true),
            expected,
            "{name} {args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_flushes_the_correction_in_a_normal_tail() {
    for (x, a, b, expected) in [
        ("0x3fefffffd8d4b45c", "0x4200e999d12565f6", "0x3f9c9ae301a3a55f", "0x03506de5c539e275"),
        ("0x3fefffffd8d4b45c", "0x4200e999d12565f6", "0x3f9c9ae31ba5edc8", "0x03506de5d7190568"),
        ("0x3fefffffd8d4b45c", "0x4200e999d12565f6", "0x3f9c9ae31bea94ee", "0x03506de5d74831e4"),
        ("0x3fefffffbab7cd06", "0x41f35a863e095a5c", "0x3fe98f8fb66976dd", "0x03595e5068dd599d"),
    ] {
        let args = serde_json::json!([x, a, b, true]);
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_scales_the_correction_before_storing_the_tail() {
    for (name, x, a, b, expected) in [
        ("BETA.DIST", "0x3fe666666666668c", "0x4034000000000000", "0x3fd3333333333333", "0x3f12856646003a6a"),
        ("BETADIST", "0x3febf9b29068a886", "0x4045512631b3ada8", "0x3fe92ac4e601ca2a", "0x3f5e838369e4616f"),
        ("BETA.DIST", "0x3fe8f904d9e67891", "0x401332aada065950", "0x3fed8a793a276a88", "0x3fd1bac04e3f79c8"),
    ] {
        let args = if name == "BETA.DIST" {
            serde_json::json!([x, a, b, true])
        } else {
            serde_json::json!([x, a, b])
        };
        assert_eq!(
            witness_call::calculate(name, args.as_array().unwrap(), None, None, true),
            expected,
            "{name} {args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142 and Excel 16.0.20527, dc-7me49.
/// The Bol'shev leading incomplete gamma tail `q = Q(b, z)` already equals
/// `q exp(g) (1 + sum_k d_k (b)_{2k} / (4 nu^2)^k)`, so `bgrat` adds the binary64-stored
/// correction directly to `q` without `exp(g)` or `from_gamma`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_adds_stored_correction_to_gamma_tail_directly() {
    for (x, a, b, cumulative, expected) in [
        ("0x3fe709144aea8bd6", "0x4039000000000000", "0x3fceb851eb851eb8", serde_json::json!(true), "0x3eefbb241f234e64"),
        ("0x3fef7d481656f183", "0x40637637b94a8614", "0x3fdccccccccccccd", serde_json::json!("0x3ff0000000000000"), "0x3f96062b2d9b876d"),
        ("0x3fe966178d9e5747", "0x4050100000000000", "0x3fe0000000000000", serde_json::json!(true), "0x3e6ce2260b038476"),
        ("0x3fef14636930ab36", "0x4060080000000000", "0x3fe0000000000000", serde_json::json!(true), "0x3f79af1d2440391a"),
        ("0x3fe8be12db7bb0b6", "0x4038400000000000", "0x3fe0000000000000", serde_json::json!(true), "0x3f3ce7a3a0655dba"),
        ("0x3fea2075fec7cac5", "0x4048200000000000", "0x3fe0000000000000", serde_json::json!(true), "0x3ee57343b997c164"),
        ("0x3fee1b09ab9e5bb3", "0x402dd3a099cb8a62", "0x3fee31cda0a64fe4", serde_json::json!(true), "0x3fd82b5de6b47714"),
    ] {
        let args = serde_json::json!([x, a, b, cumulative]);
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-ua443.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_stores_the_correction_power_before_dividing() {
    for (x, a, b, expected) in [
        ("0x3fea3e2b75f6fd9e", "0x40ab5b137a06f4f8", "0x3fc31170df0434bd", "0x0000000000000000"),
        ("0x3fea3e2b75f6fd9e", "0x40ab5b137a06f4f8", "0x3fc31170df0434be", "0x00a6544e0bc2446a"),
        ("0x3fef7c2e48807e33", "0x40e4c5b3c0693d54", "0x3fcae7eac8ce0e39", "0x0000000000000000"),
        ("0x3fef7c2e48807e33", "0x40e4c5b3c0693d54", "0x3fcae7eac8ce0e3a", "0x011c1c38a2368595"),
    ] {
        let args = serde_json::json!([x, a, b, true]);
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142 and Excel 16.0.20527, dc-ua443.
/// Excel stages the asymptotic series arrays `c[k]` and `d[k]` as binary64 doubles, forming
/// `d[k] = st(st(st(b * cn) - cn) + s / k)` with stored inner Cauchy steps rather than
/// `((b - 0.5) - 0.5) * cn` in x87 extended registers.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_stages_the_series_coefficient_from_stored_c() {
    for (x, a, b, expected) in [
        ("0x3fe83246ee43986a", "0x4041000000000000", "0x3fe8000000000000", "0x3f025dde6f9573ba"),
        ("0x3feaf98050a60ebb", "0x40afe9d7c4002504", "0x3fef278ccaa502b1", "0x0000000000000000"),
        ("0x3fec8944b8e69741", "0x40b7c27fe95a769a", "0x3fef5de47181a6d4", "0x0000000000000000"),
        ("0x3febdeb56ee01d41", "0x40b3b84fd1ac8409", "0x3feef4a11c82617f", "0x0102c07d959b065c"),
        ("0x3fe75f61b6026ce0", "0x4045dd29a7439358", "0x3feb5d89be9d48ad", "0x3ea6ad8efd5177c4"),
        ("0x3fe7798067254a3c", "0x4038a0218c4448df", "0x3fec3e303476fc3a", "0x3f37429e90fc1fb2"),
        ("0x3febbc8ef16d3a36", "0x40502e2534bccb41", "0x3fef757970af18b3", "0x3f17e9df297ef9d4"),
    ] {
        let args = serde_json::json!([x, a, b, true]);
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49. The extended product for z
/// and the sum for nu can each land on a binary64 midpoint.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_rounds_nu_and_z_through_x87() {
    for (x, a, b, expected) in [
        ("0x3fe9751b7cfe7617", "0x4035cccccccccccd", "0x3fe0000000000000", "0x3f5ba8d1cd20d231"),
        ("0x3fee37c5920fc273", "0x40ae3ddf86917023", "0x3fbdb1a47e61800b", "0x2b512ec3c5c87ee7"),
    ] {
        let args = serde_json::json!([x, a, b]);
        assert_eq!(
            witness_call::calculate("BETADIST", args.as_array().unwrap(), None, None, true),
            expected,
        );
        let cumulative = serde_json::json!([x, a, b, true]);
        assert_eq!(
            witness_call::calculate("BETA.DIST", cumulative.as_array().unwrap(), None, None, true),
            expected,
        );
    }
}

/// Recorded fnb rows (lanes cs4, crb1) and fresh Touchstone rows, Excel 16.0.20625, dc-ua443:
/// the correction's normalization `exp(-z - LN(nu) - ln B)` is the compensated exponential.
/// The extended `exp(-z) / exp(LN(nu) + ln B)` gave each of these one ulp off or flushed the
/// wrong side of `DBL_MIN`. Three rows this test held when the compensated exponential landed
/// (BETADIST(0x3fe70a3d70a3d69f, ..) = 0, BETA.DIST(0x3fe6bb941999ce45, ..) ...f0e9 and
/// BETA.DIST(0x3fe66e978d4fdf3b, 0x409e7ebb6d19f990, ..) = 0) are ties the remaining residual
/// decides after the stored powered sum below; they count as failures in the full banks.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_normalizes_the_correction_with_the_compensated_exponential() {
    for (function, args, expected) in [
        ("BETADIST", serde_json::json!(["0x3fe66eb891f5226a", "0x4032f791906f0e0d", "0x3fe2b89742625592"]), "0x3f3798ea51b0c84e"),
        ("BETADIST", serde_json::json!(["0x3fe682c6e37a5b6e", "0x4047000000000000", "0x3fc999999999999a"]), "0x3e24e63d38981e15"),
        ("BETADIST", serde_json::json!(["0x3fe778732a953971", "0x4076928acd974605", "0x3fcce75f475df3ad"]), "0x356482336765658e"),
        ("BETADIST", serde_json::json!(["0x3fe9700cf10f03b5", "0x407344e8b8aa8d99", "0x3fd3521a6d6119e5"]), "0x3931d926f8a7a2a7"),
        ("BETA.DIST", serde_json::json!(["0x3fe66e978d4fdf3b", "0x409e872c2b5aef96", "0x3fa99a447af9985b", true]), "0x0088ea3424c0a00e"),
    ] {
        assert_eq!(
            witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
            expected,
            "{function} {args}",
        );
    }
}

/// Recorded fnb rows, Excel 16.0.20625, dc-ua443 (lane fxd1 run 8): the power times the scaled
/// series sum, `(-ln x)^(b + 1) * s_no * nu^2 / z`, is a stored double before the compensated
/// normalization multiplies it, and the series' `b + 2n + 1` is stored. With both in the
/// register these were one ulp off or flushed the wrong side of `DBL_MIN` (T.DIST.2T through
/// its incomplete beta).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_bgrat_stores_the_powered_sum_before_normalizing() {
    for (function, args, expected) in [
        ("BETA.DIST", serde_json::json!(["0x3fe6cb0499f1af13", "0x404b26614b93461c", "0x3fd997f30cc55013", true]), "0x3e0ce0f9f335f3b3"),
        ("BETA.DIST", serde_json::json!(["0x3fe7564c72df5239", "0x4032400000000000", "0x3fe0000000000000", true]), "0x3f4874cebc963a41"),
        ("BETA.DIST", serde_json::json!(["0x3fe6b8d269a27cf4", "0x409fefc0af7dac30", "0x3fe7a74b95a7e081", true]), "0x00a876ec5a3b6606"),
        ("BETA.DIST", serde_json::json!(["0x3fe9e43ed959a30a", "0x40a9c95c1b16e4e0", "0x3feb11f64e6c0e57", "0x3ff0000000000000"]), "0x0000000000000000"),
        ("BETADIST", serde_json::json!(["0x3fe6ac4de45a8b02", "0x4049800000000000", "0x3fd3333333333333"]), "0x3e139e45a3221c59"),
        ("BETADIST", serde_json::json!(["0x3fe6b4a844cb5660", "0x4038800000000000", "0x3fc999999999999a"]), "0x3ee3c334fbf0f61f"),
        ("BETADIST", serde_json::json!(["0x3fe70a3d70a3d70e", "0x40a09f0e497c614a", "0x3fe1ef321a95875d"]), "0x009f879ad1a59567"),
        ("BETADIST", serde_json::json!(["0x3fe70a3d70a3d732", "0x40a09f010bcb4be3", "0x3fe1e337548c5c1c"]), "0x0000000000000000"),
        ("T.DIST.2T", serde_json::json!(["0x4012545d6b3fdab5", "0x404d000000000000"]), "0x3efa1f888698ef92"),
    ] {
        assert_eq!(
            witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
            expected,
            "{function} {args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_asymptotic_first_coefficient_is_binary64() {
    for (function, failures, trials_or_successes, p, expected) in [
        (
            "BINOMDIST",
            "0x40cd128000000000",
            "0x40e5f90000000000",
            "0x3fd58896360aa55e",
            "0x3f761298426e14ac",
        ),
        (
            "NEGBINOM.DIST",
            "0x4130279a00000000",
            "0x4144db8c00000000",
            "0x3fe6e1ded620cf39",
            "0x237b6e754d956c3d",
        ),
    ] {
        let args = serde_json::json!([failures, trials_or_successes, p, true]);
        assert_eq!(
            witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
            expected,
            "{function} {args}"
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_asymptotic_stores_the_scaled_first_seed() {
    let p = "0x3fe2fa5922328fdb";
    for (name, args) in [
        ("NEGBINOM.DIST", serde_json::json!(["0x4130e32e00000000", "0x4139102c00000000", p, true])),
        ("BETA.DIST", serde_json::json!([p, "0x4139102c00000000", "0x4130e32f00000000", true])),
    ] {
        assert_eq!(
            witness_call::calculate(name, args.as_array().unwrap(), None, None, true),
            "0x35b87927a6c28e5d",
            "{name} {args}",
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-7me49.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_asymptotic_stores_the_combined_correction() {
    let p = "0x3fe43ada338dab49";
    for (name, args, expected) in [
        (
            "NEGBINOM.DIST",
            serde_json::json!(["0x4123a16e00000000", "0x4131705700000000", p, true]),
            "0x2b1c70efb1abf993",
        ),
        (
            "BETA.DIST",
            serde_json::json!([p, "0x4131705700000000", "0x4123a17000000000", true]),
            "0x2b1c70efb1abf993",
        ),
        (
            "BETA.DIST",
            serde_json::json!(["0x3fe4742c67aab8ee", "0x4131186900000000", "0x412285f600000000", true]),
            "0x217077b7963661b2",
        ),
    ] {
        assert_eq!(
            witness_call::calculate(name, args.as_array().unwrap(), None, None, true),
            expected,
            "{name} {args}",
        );
    }
}

/// Touchstone Excel 16.0.20625.20142, AMD Ryzen 7 4800H (dc-j9k.811).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn devsq_stores_x87_sums_and_differences() {
    let cases: &[(&[&str], &str)] = &[
        // Running sum of squared deviations.
        (
            &[
                "0x3fb170ebd96aef18",
                "0x3ff0924b1130c134",
                "0xbfdcfbc1446903b8",
                "0x3fc97f2c2902eb0c",
            ],
            "0x3ff2433df8d61f00",
        ),
        // Running sum before division by the count.
        (
            &["0xbfe459da8a1d2c54", "0xc081ccf4639a5fb0", "0xbecb3b21e7ff1686"],
            "0x410a602c65acec60",
        ),
        // Subtraction of the mean.
        (
            &[
                "0x40e350c241f7fc0a",
                "0x40bf32516fefe1aa",
                "0xbf57cbd928bff880",
                "0x3f75d811e4b3b30c",
            ],
            "0x41cfb1e60599d57d",
        ),
    ];
    for (args, expected) in cases {
        let args: Vec<_> = args.iter().copied().map(serde_json::Value::from).collect();
        assert_eq!(
            witness_call::calculate("DEVSQ", &args, None, None, true),
            *expected,
        );
    }
}

/// Touchstone Excel 16.0.20625.20142, AMD Ryzen 7 4800H (dc-j9k.680).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn lognorm_density_keeps_the_full_exponent_residual() {
    let args = serde_json::json!([
        "0x4059000000000000",
        "0xbfe0000000000000",
        "0x4202a05f20000000",
        false,
    ]);
    assert_eq!(
        witness_call::calculate("LOGNORM.DIST", args.as_array().unwrap(), None, None, true),
        "0x3d5c12b489644ecf",
    );
}

/// Touchstone Excel 16.0.20625.20108, pz1 XMATCH match_mode 3.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xmatch_regex_mode_validates_lookup_array_shape() {
    let two_columns = serde_json::json!([
        ["0x3ff0000000000000", "0x4024000000000000"],
        ["0x4000000000000000", "0x4034000000000000"],
        ["0x4008000000000000", "0x403e000000000000"],
    ]);
    let cases = [
        serde_json::json!([
            "0xc0476d90aad54b5b",
            [
                ["0x3ff0000000000000", "0x4000000000000000", "0x4008000000000000"],
                ["0x4024000000000000", "0x4034000000000000", "0x403e000000000000"],
            ],
            "0x4008000000000000",
            "0xc000000000000000",
        ]),
        serde_json::json!(["ß", two_columns, "0x4008000000000000"]),
        serde_json::json!([true, two_columns, "0x4008000000000000"]),
    ];
    let results: Vec<_> = cases
        .iter()
        .map(|args| witness_call::calculate("XMATCH", args.as_array().unwrap(), None, None, true))
        .collect();
    assert_eq!(results, ["error:Value"; 3]);
}

/// Touchstone Excel 16.0.20625.20108, pz1 control-8 and rv1 SORT sheet cases (dc-j9k.232).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sort_validates_array_key_arguments() {
    use serde_json::json;

    let number = |value: f64| format!("0x{:016x}", value.to_bits());
    let column = json!([[number(30.)], [number(10.)], [number(20.)]]);
    let row = json!([[number(30.), number(10.), number(20.)]]);
    let wide = json!([
        [number(30.), number(2.)],
        [number(10.), number(3.)],
        [number(20.), number(1.)]
    ]);
    let expected_rows = json!([wide[0], wide[2], wide[1]]);
    let expected_spill = calc_verdict::encode_result(
        &calc_verdict::decode_argument(&expected_rows, "Excel SORT spill").unwrap(),
    )
    .unwrap();
    let one = number(1.);
    let two = number(2.);
    let descending = number(-1.);
    let div0 = json!({"error": "Div0"});
    let na = json!({"error": "NA"});
    let bad = "error:Value";

    let cases = [
        (
            "conflict",
            json!([column, [[one], [one]], [[descending], [one]]]),
            bad,
        ),
        (
            "index_error",
            json!([column, [[one], [one], [div0]], [[descending], [one], [one]]]),
            bad,
        ),
        (
            "order_error",
            json!([column, [[one], [one], [one]], [[descending], [one], [na]]]),
            bad,
        ),
        (
            "same_order",
            json!([column, [[one], [one]], [[one], [one]]]),
            bad,
        ),
        ("scalar_order", json!([column, [[one], [one]], one]), bad),
        (
            "fits_width_conflict",
            json!([wide, [[one], [one]], [[descending], [one]]]),
            expected_spill.as_str(),
        ),
        (
            "fits_width_distinct",
            json!([wide, [[one], [two]], [[descending], [one]]]),
            expected_spill.as_str(),
        ),
        (
            "transposed_conflict",
            json!([row, [[one, one]], [[descending, one]], true]),
            bad,
        ),
        (
            "two_errors",
            json!([column, [[one], [one], [div0]], [[descending], [one], [na]]]),
            bad,
        ),
        (
            "fits_width_index_error",
            json!([wide, [[one], [div0]], [[one], [one]]]),
            bad,
        ),
        (
            "fits_width_order_error",
            json!([wide, [[one], [two]], [[one], [na]]]),
            bad,
        ),
        (
            "fits_width_both_errors",
            json!([wide, [[one], [div0]], [[one], [na]]]),
            bad,
        ),
        (
            "width_two_overlong_same",
            json!([wide, [[one], [two], [one]], [[one], [one], [one]]]),
            bad,
        ),
        (
            "width_two_overlong_scalar",
            json!([wide, [[one], [two], [one]], one]),
            bad,
        ),
        (
            "overlong_scalar_order_error",
            json!([column, [[one], [one]], na]),
            "error:NA",
        ),
        (
            "overlong_scalar_index_error",
            json!([column, div0, [[one], [one]]]),
            "error:Div0",
        ),
        (
            "overlong_default_order",
            json!([column, [[one], [one]]]),
            bad,
        ),
        (
            "single_index_array_error",
            json!([column, [[div0]], one]),
            bad,
        ),
        (
            "single_order_array_error",
            json!([column, one, [[na]]]),
            bad,
        ),
        (
            "single_index_cell_error",
            json!([column, {"range": [[div0]]}, one]),
            "error:Div0",
        ),
        (
            "single_order_cell_error",
            json!([column, one, {"range": [[na]]}]),
            "error:NA",
        ),
        (
            "range_index_error",
            json!([wide, {"range": [[div0], [one]]}, [[one], [one]]]),
            bad,
        ),
        (
            "range_order_error",
            json!([wide, [[one], [two]], {"range": [[one], [na]]}]),
            bad,
        ),
    ];
    let mut matched = 0;
    for (id, args, expected) in &cases {
        let actual = witness_call::calculate("SORT", args.as_array().unwrap(), None, None, true);
        if actual == *expected {
            matched += 1;
        } else {
            println!(
                "SORT witness {}",
                json!({"id": id, "args": args, "expected": expected, "calc_func": actual})
            );
        }
    }
    println!("SORT matched {matched}/{} Excel readings", cases.len());
    assert_eq!(matched, cases.len());
}

/// Touchstone Excel 16.0.20625.20108, rv1 ODDLYIELD basis boundary (dc-4airv).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn oddlyield_rejects_negative_basis_before_truncation() {
    let cases = [
        (-0.5, "error:Num"),
        (-f64::MIN_POSITIVE, "error:Num"),
        (0.0, "0x3fa1111111111111"),
        (0.5, "0x3fa1111111111111"),
        (4.5, "0x3fa1111111111111"),
        (5.0, "error:Num"),
    ];
    for (basis, expected) in cases {
        let args = [36526.0, 43831.0, 32874.0, 0.05, 100.0, 100.0, 4.0, basis]
            .map(|number| serde_json::Value::String(format!("0x{:016x}", number.to_bits())));
        let result = witness_call::calculate("ODDLYIELD", &args, None, None, true);
        assert_eq!(result, expected, "basis {basis}");
    }
}

/// Touchstone Excel 16.0.20625.20108, raw compounding controls (dc-j9k.500).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mirr_checks_the_stored_time_zero_growth_product() {
    let number = |value: f64| serde_json::Value::String(format!("0x{:016x}", value.to_bits()));
    let finance = number(-1e-10);
    let representative = serde_json::json!([
        [
            ["0xc202a05f20000000"], ["0x3cd203af9ee75616"], ["0x0010000000000000"],
            ["0x4340000000000000"], ["0x4330000000000000"], ["0x4340000000000000"],
            ["0x7e37e43c8800759c"],
        ],
        finance,
        number(-1e10),
    ]);
    assert_eq!(
        witness_call::calculate("MIRR", representative.as_array().unwrap(), None, None, true),
        "error:Num",
    );
    for (count, rate, terminal, expected) in [
        (4, 2.0, 0x7fd5555555555554, "0x548a92d3e91b91b8"),
        (6, 9.0, 0x7fb9999999999999, "error:Num"),
        (4, 32.0, 0x7f9f07c1f07c1f07, "error:Num"),
        (2, 96.0, 0x7f851d07eae2f815, "0x7d7222e2dee8139d"),
    ] {
        let mut flows = vec![[number(0.0)]; count];
        flows[0] = [number(-1e10)];
        flows[count - 1] = [number(f64::from_bits(terminal))];
        let args = serde_json::json!([flows, finance, number(rate)]);
        assert_eq!(
            witness_call::calculate("MIRR", args.as_array().unwrap(), None, None, true),
            expected,
            "count {count}, reinvestment rate {rate}",
        );
    }
    let zero_finance = serde_json::json!([
        [[number(0.0)], [number(-1e10)], [number(1e300)]],
        number(-1.0),
        number(1e10 - 1.0),
    ]);
    assert_eq!(
        witness_call::calculate("MIRR", zero_finance.as_array().unwrap(), None, None, true),
        "error:Div0",
    );
}

/// Touchstone Excel 16.0.20625.20108, pz1 FILTERXML character references.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn filterxml_character_reference_text_nodes() {
    use calc_func::value::{CalcArray, CalcValue};
    use calc_verdict::{WitnessInvocation, decode_result, encode_result};

    let mut differences = Vec::new();
    let context = WitnessInvocation {
        locale: Some("en-US".into()),
        decimal_separator: Some(".".into()),
        thousands_separator: Some("\u{a0}".into()),
        ..Default::default()
    };
    let cases = [
        ("<a><b>x&amp;y</b><b>7</b></a>", "//b/text()", ["error:Value", "error:Value"]),
        ("<a><b>x&#32;y</b><b>7</b></a>", "//b/text()", ["error:Value", "error:Value"]),
        ("<a><b>x&#32;y</b><b>7</b></a>", "//b", ["text:x y", "0x401c000000000000"]),
        ("<a><b>&#32;</b><b>7</b></a>", "//b/text()", ["error:Value", "error:Value"]),
        ("<a><b>&#32;</b><b>7</b></a>", "//b", ["error:Value", "0x401c000000000000"]),
    ];
    for (xml, xpath, expected) in cases {
        let args = [serde_json::json!(xml), serde_json::json!(xpath)];
        let expected = expected.map(|cell| vec![decode_result(cell).unwrap()]);
        let expected = CalcValue::array(CalcArray::from_rows(expected.to_vec()).unwrap());
        let expected = encode_result(&expected).unwrap();
        let actual = witness_call::calculate("FILTERXML", &args, None, Some(&context), true);
        if actual != expected {
            differences.push(format!("{xml} {xpath}: Excel {expected}, DNA Calc {actual}"));
        }
    }
    let matched = cases.len() - differences.len();
    println!("FILTERXML character references: {matched}/{} matched", cases.len());
    assert!(differences.is_empty(), "{differences:#?}");
}

/// Touchstone Excel 16.0.20625.20108, Ryzen 4800H, dc-ufazo.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_inverse_matches_excel_at_extreme_probabilities() {
    for (p, df, expected) in [
        ("0x01a56e1fc2f8f359", "0x4024000000000000", "0x464158966e99f7b0"),
        ("0x01a56e1fc2f8f359", "0x4059000000000000", "0x40c30b0aa30d7e65"),
        ("0x01a56e1fc2f8f359", "0x408f400000000000", "0x404b2bbf8478dd06"),
        ("0x0031fa182c40c60d", "0x4059000000000000", "0x40c65facd9cf2fcc"),
    ] {
        let args = [serde_json::json!(p), serde_json::json!(df)];
        for function in ["TINV", "T.INV.2T"] {
            assert_eq!(
                witness_call::calculate(function, &args, None, None, true),
                expected,
                "{function}({p}, {df})"
            );
        }
    }
}

/// Excel 16.0.20527, ax2/f-density-masses-answers.jsonl row 63.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_dist_flushes_subnormal_density() {
    let args = serde_json::json!([
        "0x40368acbfa739b28", "0x4058000000000000", "0x40b6cd0000000000", false
    ]);
    assert_eq!(
        witness_call::calculate("F.DIST", args.as_array().unwrap(), None, None, true),
        "0x0000000000000000"
    );
}

/// Touchstone, Excel 16.0.20625.20142, dc-m0wqw.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_dist_cumulative_unequal_degrees_of_freedom() {
    for (x, d1, d2, expected) in [
        ("0x3fdcbaa40d59aea0", "0x40e7164000000000", "0x405f400000000000", "0x3d40c5b9ad5bbcc5"),
        ("0x3fea55c586ff39a0", "0x411348f000000000", "0x406fc00000000000", "0x3f861dbcee2a4bc2"),
        ("0x3fea5cc577490f7c", "0x40e5560000000000", "0x4071a00000000000", "0x3f80f19a79abf55d"),
    ] {
        let args = serde_json::json!([x, d1, d2, true]);
        assert_eq!(
            witness_call::calculate("F.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}"
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-m0wqw.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn f_dist_unit_first_shape_at_smallest_normal_x() {
    for (d2, expected) in [
        ("0x3ff0000000000000", "0x0010000000000000"),
        ("0x4000000000000000", "0x001000000000007c"),
        ("0x4008000000000000", "0x0000000000000000"),
        ("0x4024000000000000", "error:Num"),
    ] {
        let args = serde_json::json!(["0x0010000000000000", "0x4000000000000000", d2, true]);
        assert_eq!(
            witness_call::calculate("F.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}"
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-j9k.763.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binom_dist_range_underflow_of_the_tail_operands() {
    for (args, expected) in [
        (["0x412e848000000000", "0x3f47345b0573ed37", "0x3ff0000000000000", "0x412e848000000000"], "0x3ff0000000000000"),
        (["0x412e848000000000", "0x3f47345b0573ed38", "0x3ff0000000000000", "0x412e848000000000"], "error:Div0"),
        (["0x412e848000000000", "0x3f48684d628b8011", "0x3ff0000000000000", "0x412e848000000000"], "error:Div0"),
        (["0x412e848000000000", "0x3f48684d628b8012", "0x3ff0000000000000", "0x412e848000000000"], "0x3ff0000000000000"),
        (["0x4090840000000000", "0x3f9c46f5f61ac90b", "0x4078000000000000", "0x4078500000000000"], "0x00144864197f543b"),
        (["0x4081b00000000000", "0x3feed94e4b4eae9e", "0x406e000000000000", "0x406e200000000000"], "0x00350243ac0224ea"),
        (["0x408f400000000000", "0x3fe0447363546236", "0x0000000000000000", "0x0000000000000000"], "0x00033802fd28b3c3"),
        (["0x408f400000000000", "0x3fdf771939573b94", "0x408f400000000000", "0x408f400000000000"], "0x00033802fd28b3c3"),
        (["0x41448e1e00000000", "0x3f30b7f0b3a8d246", "0x3ff0000000000000", "0x4000000000000000"], "0x0311de2ea76c8fb1"),
    ] {
        let args = args.map(|arg| serde_json::json!(arg));
        assert_eq!(
            witness_call::calculate("BINOM.DIST.RANGE", &args, None, None, true),
            expected,
            "{args:?}"
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-j9k.763.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binom_dist_preserves_subnormal_endpoint_powers() {
    for (k, p, cumulative) in [
        ("0x0000000000000000", "0x3fe0447363546236", false),
        ("0x0000000000000000", "0x3fe0447363546236", true),
        ("0x408f400000000000", "0x3fdf771939573b94", false),
    ] {
        let args = serde_json::json!([k, "0x408f400000000000", p, cumulative]);
        for function in ["BINOM.DIST", "BINOMDIST"] {
            assert_eq!(
                witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
                "0x00033802fd28b3c3",
                "{function} {args}"
            );
        }
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-j9k.763.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binom_dist_range_rounds_the_probability_complement_through_x87() {
    for (n, p, last, expected) in [
        ("0x403d000000000000", "0x3ee0b5f114e88010", "0x4018000000000000", "0x3f2e48e78aa63d01"),
        ("0x4000000000000000", "0x3e25232657ffffc0", "0x4000000000000000", "0x3e3523265f904db8"),
        ("0x413e848000000000", "0x3e27ac38d7ffffc0", "0x413e848000000000", "0x3f768394791e8d5e"),
    ] {
        let args = serde_json::json!([n, p, "0x3ff0000000000000", last]);
        assert_eq!(
            witness_call::calculate("BINOM.DIST.RANGE", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}"
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-5ne91.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binom_dist_range_uses_the_stored_complement_for_multiple_counts() {
    let last_q_equal_to_one = "0x3c90020000000000";
    let first_q_below_one = "0x3c90020000000001";
    let zero = "0x0000000000000000";
    let one = "0x3ff0000000000000";
    let two = "0x4000000000000000";
    let three = "0x4008000000000000";
    for (n, p, start, end, expected) in [
        (three, last_q_equal_to_one, one, two, zero),
        (three, last_q_equal_to_one, two, three, zero),
        (three, first_q_below_one, one, two, "0x3cb7ffffffffffff"),
        (three, first_q_below_one, two, three, "0x3948060060000030"),
        (three, last_q_equal_to_one, zero, one, one),
        (three, last_q_equal_to_one, one, one, "0x3ca802ffffffffef"),
        ("0x41dfffffff800000", "0x3c90000000000000", zero, one, "0x3fefffffffffffc0"),
    ] {
        let args = serde_json::json!([n, p, start, end]);
        assert_eq!(
            witness_call::calculate("BINOM.DIST.RANGE", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}"
        );
    }
}

/// Touchstone, Excel 16.0.20625.20142, dc-urnlv.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn negbinom_dist_large_shape_cumulative_tail_rounding() {
    for (failures, successes, p, expected) in [
        ("0x411c182400000000", "0x413c192b00000000", "0x3fe9810bfe035280", "0x39c2974f7886fb0b"),
        ("0x4123a16e00000000", "0x4131705600000000", "0x3fe44caf6f0115f4", "0x351563acd111ae23"),
        ("0x4162753500000000", "0x40fb164000000000", "0x3f86de665289cdba", "0x3e92d3853f7c59fb"),
    ] {
        let args = serde_json::json!([failures, successes, p, true]);
        assert_eq!(
            witness_call::calculate("NEGBINOM.DIST", args.as_array().unwrap(), None, None, true),
            expected,
            "{args}"
        );
    }
}

/// Excel 16.0.20527 from ax2, nx2 and cb5's retained discrepancy sets.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_dist_flushes_subnormal_results() {
    for args in [
        serde_json::json!(["0x0010000000000000", "0x3fefffffffffffff", "0x3da8089f6e924e68", true]),
        serde_json::json!(["0x3f8f709c24b9fa3c", "0x4068ab5b2480b046", "0x4041ab5fe7a9160a", true]),
        serde_json::json!(["0x3e923126e978d4fe", "0x404ad9999999999a", "0x4047a66666666666", false]),
    ] {
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
            "0x0000000000000000",
            "{args}"
        );
    }
}

/// Excel 16.0.20527, ax2/beta-inverse-boundary-cdf-answers.jsonl row 262.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_dist_cdf_at_minimum_normal_coordinate() {
    let args = serde_json::json!([
        "0x0010000000000000", "0x3e33fc282eeff1bc", "0x4000000000000000", true
    ]);
    assert_eq!(
        witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, None, true),
        "0x3feffff91f729bc4"
    );
}

/// Touchstone Excel 16.0.20625.20108, dc-j9k.225. An odd significand loses a bit
/// if the internal logarithm stores half the input before doubling it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn distribution_log_preserves_smallest_normal_inputs() {
    for (function, args, expected) in [
        (
            "GAMMA.INV",
            serde_json::json!(["0x0010000000000001", "0x3ff0000000000000", "0x7fe0000000000000"]),
            "0x4000000000000001",
        ),
        (
            "BETA.DIST",
            serde_json::json!(["0x0010000000000001", "0x3ff0000000000000", "0x4008000000000000", true]),
            "0x0028000000000002",
        ),
    ] {
        assert_eq!(
            witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
            expected,
            "{function} {args}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn every_pinned_witness_row_calculates_as_pinned() {
    assert!(!index::SETS.is_empty(), "no pinned witness sets");
    let mut rows = 0;
    let mut failures = Vec::new();
    for (file, text) in index::SETS {
        let set = WitnessSet::decode(text.as_bytes()).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(
            *file,
            format!("{}.json", set.function),
            "{file} names its function"
        );
        for row in &set.witnesses {
            rows += 1;
            let context = set
                .readings
                .iter()
                .find(|source| source.id == row.reading)
                .and_then(|source| source.invocation.as_ref());
            let actual =
                witness_call::calculate(&set.function, &row.args, row.result_index, context, true);
            let pinned = row.calc_func.as_deref().unwrap_or(&row.expected);
            let cpu_row = match row.args.as_slice() {
                [arg] => arg
                    .as_str()
                    .and_then(|s| s.strip_prefix("0x"))
                    .and_then(|s| u64::from_str_radix(s, 16).ok())
                    .and_then(|input| x87_cpu::find(&set.function, input)),
                _ => None,
            };
            // Excel itself on Intel has not been measured for these inputs. Check the
            // hardware result for this CPUID vendor without changing the Excel reading.
            let want = if let Some(cpu_row) = cpu_row {
                assert_eq!(
                    pinned,
                    format!(
                        "0x{:016x}",
                        cpu_row.for_vendor(x87_cpu::AMD_RYZEN_7_4800H.vendor).bits
                    ),
                    "original pin"
                );
                format!("0x{:016x}", cpu_row.expected_bits())
            } else {
                pinned.to_owned()
            };
            if actual != want {
                let what = if actual == row.expected {
                    "now matches Excel (a gain: re-pin)"
                } else if row.calc_func.is_none() {
                    "no longer matches Excel (a regression)"
                } else {
                    "changed and still differs from Excel"
                };
                failures.push(format!(
                    "{} {} {:?}: Excel {}, pinned {want}, calculated {actual}: {what}",
                    set.function, row.id, row.args, row.expected
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {rows} pinned witness rows changed:\n{}",
        failures.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The retained W111 typed run explicitly recorded CompatibilityVersion2. LEN's raw
/// Value2 answer for w111typed-00072 is3; this exercises the shared native/pinned-bank caller.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn recorded_compatibility_version_reaches_the_witness_call() {
    let context = calc_verdict::WitnessInvocation {
        compatibility_version: Some("2".into()),
        ..Default::default()
    };
    let args = [serde_json::json!("A😀B")];
    assert_eq!(
        witness_call::calculate("LEN", &args, None, Some(&context), true),
        "0x4008000000000000"
    );
    assert_eq!(
        witness_call::calculate("LEN", &args, None, None, true),
        "0x4010000000000000"
    );
}

/// Pinned minimal representatives for every discrepancy cluster discovered by `cargo xtask fuzz`
/// on live Excel 16.0.20625.20108 (AMD Ryzen 7 4800H, lane sf2, bead dc-ztvv.21). Fixed clusters
/// (`RATE` R1/R3 after 3766bca80) omit `calc_func` and must match Excel bit-for-bit; open Carbon
/// clusters (`dc-j9k.79`, `dc-j9k.97`..`dc-j9k.105`) carry `calc_func` so both regressions and
/// future gains fail here and prompt re-pinning.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn fuzz_cluster_representatives_calculate_as_pinned() {
    const SETS: &[(&str, &str)] = &[
        (
            "RATE.json",
            include_str!("witnesses/fuzz_representatives/RATE.json"),
        ),
        (
            "YIELD.json",
            include_str!("witnesses/fuzz_representatives/YIELD.json"),
        ),
        (
            "IRR.json",
            include_str!("witnesses/fuzz_representatives/IRR.json"),
        ),
        // dc-htmie (lane fxo3, Excel 16.0.20625.20174): the CEILING and FLOOR family's 15-digit
        // rounding of quotients far past 2^53 and of scaled quotients near a half.
        (
            "CEILING.json",
            include_str!("witnesses/fuzz_representatives/CEILING.json"),
        ),
        (
            "CEILING.MATH.json",
            include_str!("witnesses/fuzz_representatives/CEILING.MATH.json"),
        ),
        (
            "CEILING.PRECISE.json",
            include_str!("witnesses/fuzz_representatives/CEILING.PRECISE.json"),
        ),
        (
            "FLOOR.json",
            include_str!("witnesses/fuzz_representatives/FLOOR.json"),
        ),
        (
            "FLOOR.MATH.json",
            include_str!("witnesses/fuzz_representatives/FLOOR.MATH.json"),
        ),
        (
            "FLOOR.PRECISE.json",
            include_str!("witnesses/fuzz_representatives/FLOOR.PRECISE.json"),
        ),
        (
            "ISO.CEILING.json",
            include_str!("witnesses/fuzz_representatives/ISO.CEILING.json"),
        ),
    ];
    let mut rows = 0;
    let mut failures = Vec::new();
    for (file, text) in SETS {
        let set = WitnessSet::decode(text.as_bytes()).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(*file, format!("{}.json", set.function));
        for row in &set.witnesses {
            rows += 1;
            let context = set
                .readings
                .iter()
                .find(|source| source.id == row.reading)
                .and_then(|source| source.invocation.as_ref());
            let actual =
                witness_call::calculate(&set.function, &row.args, row.result_index, context, true);
            let want = row.calc_func.as_deref().unwrap_or(&row.expected);
            if actual != want {
                let what = if actual == row.expected {
                    "now matches Excel (a gain: drop calc_func from this representative)"
                } else if row.calc_func.is_none() {
                    "no longer matches Excel (a regression)"
                } else {
                    "changed and still differs from Excel"
                };
                failures.push(format!(
                    "{} {} {:?}: Excel {}, pinned {want}, calculated {actual}: {what}",
                    set.function, row.id, row.args, row.expected
                ));
            }
        }
    }
    assert!(rows >= 25, "expected pinned cluster representatives");
    assert!(
        failures.is_empty(),
        "{} of {rows} fuzz cluster representatives changed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Excel 16.0.20625 (dc-j9k.594): IMPOWER is #NUM! once either part's ratio to the other overflows
/// (1e-300-1e9i, 1e300+1e-9i), for every exponent; 1e-300+1e8i (ratio 1e308) still computes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn impower_is_num_when_the_part_ratio_overflows() {
    for z in ["1e-300-1e9i", "1e-300+1e9i", "1e300+1e-9i", "1e300-1e-9i", "1e-200+1e110i"] {
        for n in ["0x3ff0000000000000", "0xc0657a3d70a3d70a", "0x3fe0000000000000"] {
            let args = [serde_json::json!(z), serde_json::json!(n)];
            assert_eq!(witness_call::calculate("IMPOWER", &args, None, None, true), "error:Num", "{z} {n}");
        }
    }
    let args = [serde_json::json!("1e-300+1e8i"), serde_json::json!("0x4000000000000000")];
    assert_eq!(
        witness_call::calculate("IMPOWER", &args, None, None, true),
        "text:-10000000000000000+1.22514845490862i"
    );
}

/// Excel 16.0.20625 (dc-j9k.595): off the axes IMPOWER takes POWER's magnitude, the circular
/// argument reduction and IMARGUMENT's angle; 602 of 602 random rows matched, 276 before.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn impower_off_axis_matches_excel() {
    for (z, n, expected) in [
        ("1-i", "0x40731997550d0444", "text:3.07512769180747E+45-9.4502853831412E+45i"),
        ("1+i", "0x4000000000000000", "text:1.22514845490862E-16+2i"),
        ("-0.25+0.0001i", "0x4043000000000000", "text:1.3233401165453E-23-2.01163179471153E-25i"),
    ] {
        let args = [serde_json::json!(z), serde_json::json!(n)];
        assert_eq!(witness_call::calculate("IMPOWER", &args, None, None, true), expected, "{z} {n}");
    }
}

/// Excel 16.0.20625 (dc-j9k.645): IMPOWER flushes subnormal `scale * cos` / `scale * sin` parts
/// to 0.0 before complex formatting, so a subnormal imaginary part is omitted rather than
/// formatted as `+0i`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn impower_flushes_subnormal_components_before_formatting() {
    for (z, n, expected) in [
        ("0xc000000000000000", "0xc08f400000000000", "text:9.33263618503219E-302"),
        ("0xc000000000000000", "0xc08f3fffffffff4d", "text:9.33263618516439E-302"),
    ] {
        let args = [serde_json::json!(z), serde_json::json!(n)];
        assert_eq!(witness_call::calculate("IMPOWER", &args, None, None, true), expected, "{z} {n}");
    }
}

/// Excel 16.0.20625 (dc-j9k.628): TREND/LINEST/LOGEST/GROWTH accept ASCII spelled logicals
/// ("TRUE"/"FALSE", case-insensitive) in their boolean flag positions via standard logical
/// coercion, while rejecting other text with #VALUE!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn trend_and_linest_accept_spelled_logical_text_flags() {
    let rep_args = [
        serde_json::json!([["0xc068b4019b7b26f5"], ["0x408efe54ef0386b2"]]),
        serde_json::json!([["0xc087da202a45c690"], ["0xc0631d9b21135968"]]),
        serde_json::json!([["0xc0779745c863d088"], ["0xc08a4b4fd8f1fa2e"], ["0xc0502403ab12c588"]]),
        serde_json::json!("FALSE"),
    ];
    let expected = r#"array:{"array":{"rows":3,"columns":1,"cells":[{"number":"3fe088145deb82ac"},{"number":"3ff26d086c4a0c04"},{"number":"3fb69f19662fffc1"}]}}"#;
    assert_eq!(witness_call::calculate("TREND", &rep_args, None, None, true), expected);

    let rep_lower = [rep_args[0].clone(), rep_args[1].clone(), rep_args[2].clone(), serde_json::json!("false")];
    assert_eq!(witness_call::calculate("TREND", &rep_lower, None, None, true), expected);

    let y = serde_json::json!([["0x4000000000000000"], ["0x4010000000000000"]]);
    let x = serde_json::json!([["0x3ff0000000000000"], ["0x4000000000000000"]]);
    assert_eq!(
        witness_call::calculate("LINEST", &[y.clone(), x.clone(), serde_json::json!("TRUE")], None, None, true),
        witness_call::calculate("LINEST", &[y.clone(), x.clone(), serde_json::json!(true)], None, None, true),
    );
    assert_eq!(
        witness_call::calculate("LINEST", &[y.clone(), x.clone(), serde_json::json!("FALSE"), serde_json::json!("TRUE")], None, None, true),
        witness_call::calculate("LINEST", &[y.clone(), x.clone(), serde_json::json!(false), serde_json::json!(true)], None, None, true),
    );
    assert_eq!(
        witness_call::calculate("TREND", &[y.clone(), x.clone(), x.clone(), serde_json::json!("0")], None, None, true),
        "error:Value",
    );
    assert_eq!(
        witness_call::calculate("TREND", &[y, x.clone(), x, serde_json::json!("abc")], None, None, true),
        "error:Value",
    );
}

/// Excel 16.0.20625 (dc-j9k.646, dc-j9k.634): ACCRINT treats any non-zero numeric `calc_method`
/// (including fractional values in (-1, 0) U (0, 1) such as 0.005, 0.5, -0.5) as TRUE, without
/// truncating toward zero first.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn accrint_fractional_calc_method_is_true() {
    let cases = [
        // dc-j9k.646 representative (calc_method = 0.005, omitted basis)
        (
            vec![
                serde_json::json!("0x40c3fa8000000000"),
                serde_json::json!("0x40dbedc000000000"),
                serde_json::json!("0x40cbbb8000000000"),
                serde_json::json!("0x3fd44368231ae8d2"),
                serde_json::json!("0x40bc7e3b0483f9f8"),
                serde_json::json!("0x3ff0000000000000"),
                serde_json::Value::Null,
                serde_json::json!("0x3f747ae147ae147b"),
            ],
            "0x40d883a0d3576308",
        ),
        // dc-j9k.634 representative (calc_method = -0.5, basis = 0)
        (
            vec![
                serde_json::json!("0x411f0b4000000000"),
                serde_json::json!("0x4136660700000000"),
                serde_json::json!("0x4131828d00000000"),
                serde_json::json!("0x3fe6b4eb398d2e0c"),
                serde_json::json!("0x411684ac8b72e79e"),
                serde_json::json!("0x4010000000000000"),
                serde_json::json!("0x0000000000000000"),
                serde_json::json!("0xbfe0000000000000"),
            ],
            "0x41bb4bbc82fc273f",
        ),
        // seed 15493621199296574740 sweep-ACCRINT-00003 (calc_method = +0.5, basis = 3)
        (
            vec![
                serde_json::json!("0x41308fe26afc0f6c"),
                serde_json::json!("0x413c2f6f00000000"),
                serde_json::json!("0x41364ce900000000"),
                serde_json::json!("0x3fecf996585f68c1"),
                serde_json::json!("0x4101e97315b7310e"),
                serde_json::json!("0x3ff0000000000000"),
                serde_json::json!("0x4008000000000000"),
                serde_json::json!("0x3fe0000000000000"),
            ],
            "0x41a04c0951aa627b",
        ),
    ];
    for (args, expected) in cases {
        assert_eq!(witness_call::calculate("ACCRINT", &args, None, None, true), expected);
    }
}

/// Excel 16.0.20625 (dc-j9k.620): ODDLYIELD with last_interest=60 (1900-02-29), quarterly,
/// basis 3 matches Excel bit-exact after 20eb612e7 separated coupon counting from accrual dates.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn oddlyield_serial_60_quarterly_matches_excel() {
    let args = [
        serde_json::json!("0x40e347a000000000"),
        serde_json::json!("0x40e624e000000000"),
        serde_json::json!("0x404e000000000000"),
        serde_json::json!("0x3ff0000000000000"),
        serde_json::json!("0x4058f835d68b70ca"),
        serde_json::json!("0x3ff0000000000000"),
        serde_json::json!("0x4010000000000000"),
        serde_json::json!("0x4008000000000000"),
    ];
    assert_eq!(
        witness_call::calculate("ODDLYIELD", &args, None, None, true),
        "0x3f81a503fe6f3caa"
    );
}

/// Excel 16.0.20625 (dc-j9k.603): ISPMT flushes subnormal stored intermediates (e.g.
/// `present_value * (period_index - periods)` below `f64::MIN_POSITIVE`) to 0.0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ispmt_flushes_subnormal_intermediates_to_zero() {
    for pv in ["0x3e7ad7f29abcaf48", "0x3e2ad7f29abcaf48"] {
        let args = [
            serde_json::json!("0xbfb999999999999a"),
            serde_json::json!("0x0000000000000000"),
            serde_json::json!("0x0010000000000001"),
            serde_json::json!(pv),
        ];
        assert_eq!(
            witness_call::calculate("ISPMT", &args, None, None, true),
            "0x0000000000000000",
            "{pv}"
        );
    }
}

/// Excel 16.0.20625 (dc-j9k.601): YIELDMAT (and PRICEMAT) Actual/Actual multi-year basis
/// averages real calendar year lengths (1900 = 365 days), matching `excel_actual_actual_year`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn yieldmat_actual_actual_uses_real_1900_year_length() {
    for rate in ["0x3e7ad7f29abcaf48", "0x3e7ad7f29abcb267"] {
        let args = [
            serde_json::json!("0x40e61d8000000000"),
            serde_json::json!("0x4141e9b100000000"),
            serde_json::json!("0x0000000000000000"),
            serde_json::json!(rate),
            serde_json::json!("0x4049000000000000"),
            serde_json::json!("0x3ff0000000000000"),
        ];
        assert_eq!(
            witness_call::calculate("YIELDMAT", &args, None, None, true),
            "0x3f24d129ff48cca4",
            "{rate}"
        );
    }
}

/// Excel 16.0.20625 (dc-j9k.444): ODDLPRICE with last_interest=59/60, quarterly, basis 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn oddlprice_serial_59_60_quarterly_matches_excel() {
    let cases = [
        (
            [
                "0x41405cb980000000",
                "0x4145e74a80000000",
                "0x404d800000000000",
                "0x3fd84d9c81d008c8",
                "0x3fe50549b7e893b3",
                "0x4127ef085ea010d0",
                "0x4010000000000000",
            ],
            "0xc10b1dbe404cfb62",
        ),
        (
            [
                "0x41405cb980000000",
                "0x4145e74a80000000",
                "0x404d800000000000",
                "0x3fd84d9c81d008c8",
                "0x3fa50549b7e893b3",
                "0x4127ef085ea010d0",
                "0x4010000000000000",
            ],
            "0xc1099ca3410f4b60",
        ),
        (
            [
                "0x41405cb980000000",
                "0x4145e74a80000000",
                "0x404e000000000000",
                "0x3fd84d9c81d008c8",
                "0x3fe50549b7e893b3",
                "0x4127ef085ea010d0",
                "0x4010000000000000",
            ],
            "0xc10b1dbe404cfb62",
        ),
    ];
    for (args, expected) in cases {
        let jargs: Vec<_> = args.into_iter().map(|s| serde_json::json!(s)).collect();
        assert_eq!(witness_call::calculate("ODDLPRICE", &jargs, None, None, true), expected);
    }
}

/// Excel 16.0.20625 (dc-j9k.170, dc-j9k.171): all 5 negative fractional-period RATE sweep rows
/// from seed 9263716721810018933 match Excel bit-exact after a17b99fc9.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_negative_half_period_seed_rows_match_excel() {
    let cases = [
        (
            [
                "0xbfe0000000000000",
                "0xc0012a4bd446d9c6",
                "0xbfba436d5d1a78f3",
                "0xbfef0c29fcea645e",
                "0x0000000000000000",
                "0x0000000000000000",
            ],
            "0xbe70bc3b81fdca90",
        ),
        (
            [
                "0xbfe0000000000000",
                "0xc0012a4bd446d9c6",
                "0xbfba436d5d1a78f3",
                "0xbfef0c29fcea645e",
                "0x3ff0000000000000",
                "0x0000000000000000",
            ],
            "0xbe93bd4670d419ba",
        ),
        (
            [
                "0xbfe0000000000000",
                "0xc0012a4bd446d9c6",
                "0xbfba436d5d1a78f3",
                "0xbfef0c29fcea645e",
                "0x0000000000000000",
                "0xbf847ae147ae147b",
            ],
            "0x3e58d76e16e0a8e7",
        ),
        (
            [
                "0xbfe0000000000000",
                "0xc0012a4bd446d9c6",
                "0xbfba436d5d1a78f3",
                "0xbfef0c29fcea60c0",
                "0x0000000000000000",
                "0x0000000000000000",
            ],
            "0xbe495287396a8379",
        ),
        (
            [
                "0xbfe0000000000000",
                "0xc0012a4bd446d9c6",
                "0xbfba436d5d1a78f2",
                "0xbfef0c29fcea645e",
                "0x0000000000000000",
                "0x0000000000000000",
            ],
            "0xbe70bc3b81fdca90",
        ),
    ];
    for (args, expected) in cases {
        let jargs: Vec<_> = args.into_iter().map(|s| serde_json::json!(s)).collect();
        assert_eq!(witness_call::calculate("RATE", &jargs, None, None, true), expected);
    }
}

/// Excel 16.0.20625 (dc-j9k.644): SERIESSUM returns #NUM! when the running exponent
/// `n + k * m` overflows to +/-infinity before evaluating a term.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn seriessum_overflowing_exponent_returns_num() {
    let coeffs = serde_json::json!([
        ["0xc059000000000000"],
        ["0x4076800000000000"],
        ["0x54b249ad2594c37d"],
        ["0x7fefffffffffffff"],
        ["0x4340000000000000"],
        ["0x3ff0000000000000"]
    ]);
    for (n, m) in [
        ("0xbfb999999999999a", "0xffefffbfffffffff"),
        ("0xbfb999999999999a", "0xffefffffffffffff"),
        ("0xbfc999999999999a", "0xffefffffffffffff"),
    ] {
        let args = [
            serde_json::json!("0x3ffffffffffffffe"),
            serde_json::json!(n),
            serde_json::json!(m),
            coeffs.clone(),
        ];
        assert_eq!(
            witness_call::calculate("SERIESSUM", &args, None, None, true),
            "error:Num",
            "{n} {m}"
        );
    }
}

/// Excel 16.0.20625 (dc-j9k.637, IMPOWER sweep 00003021): when `|y| * ln(x)` overflows binary64
/// (including to `-inf` for `0 < x < 1`), Excel treats the positive power `x^|y|` as `+inf`,
/// yielding `0.0` (`1 / +inf`) for `y < 0` and `#NUM!` for `y > 0`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn power_log_product_overflow_returns_zero_for_negative_exp_and_num_for_positive() {
    for (x, y) in [
        ("0x0d10000000000000", "0xffa0000000000000"),
        ("0x0510000000000000", "0xffa0000000000000"),
        ("0x0d10000000000000", "0xff70000000000000"),
    ] {
        let args = [serde_json::json!(x), serde_json::json!(y)];
        assert_eq!(
            witness_call::calculate("POWER", &args, None, None, true),
            "0x0000000000000000",
            "{x} {y}"
        );
    }
    // Positive exponent counterpart confirmed by IMPOWER sweep 00003021 (0.001, DBL_MAX):
    let args = [
        serde_json::json!("0x3f50624dd2f1a9fc"),
        serde_json::json!("0x7fefffffffffffff"),
    ];
    assert_eq!(witness_call::calculate("IMPOWER", &args, None, None, true), "error:Num");
    assert_eq!(witness_call::calculate("POWER", &args, None, None, true), "error:Num");
}

/// Excel 16.0.20625 (dc-j9k.615): PV treats a subnormal growth factor `(1+r)^n < DBL_MIN`
/// as zero at the division (DAZ), returning `#DIV/0!` rather than overflowing to `#NUM!`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pv_subnormal_growth_factor_returns_div0() {
    for (rate, pmt, timing) in [
        ("0xbfb9930be0ded289", "0xc1c9ae417f4763c5", "0x3ff0000000000000"),
        ("0xbfb999999999999a", "0xc1c9ae417f4763c5", "0x0000000000000000"),
    ] {
        let args = [
            serde_json::json!(rate),
            serde_json::json!("0x40bb973a19c8fbc0"),
            serde_json::json!(pmt),
            serde_json::json!("0x3fe0000000000000"),
            serde_json::json!(timing),
        ];
        assert_eq!(
            witness_call::calculate("PV", &args, None, None, true),
            "error:Div0",
            "{rate} {timing}"
        );
    }
}

/// Excel 16.0.20625 (dc-j9k.607): PPMT computes the discounted principal directly from the
/// stored quotient without requiring PMT or IPMT to stay finite (`quotient * rate` may
/// overflow even while `(quotient * exp(-m * L)) * rate` underflows to `0`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ppmt_large_rate_uses_direct_principal_without_pmt_overflow() {
    for (rate, per, nper, pv) in [
        ("0x7feffffffffffffd", "0x4059500000000000", "0x5490000000000000", "0x5730000000000000"),
        ("0x7fefffffffffffff", "0x4059500000000000", "0x5490000000000000", "0x5730000000000000"),
        ("0x7fefffffffffffff", "0x4159500000000000", "0x5490000000000000", "0x5730000000000000"),
        ("0x7fafffffffffffff", "0x4059500000000000", "0x5490000000000000", "0x5730000000000000"),
        ("0x7fefffffffffffff", "0x5069500000000000", "0x5490000000000000", "0x5730000000000000"),
        ("0x7fefffffffffffff", "0x4059500000000000", "0x5490000000000000", "0x57b0000000000000"),
    ] {
        let args = [
            serde_json::json!(rate),
            serde_json::json!(per),
            serde_json::json!(nper),
            serde_json::json!(pv),
        ];
        assert_eq!(
            witness_call::calculate("PPMT", &args, None, None, true),
            "0x0000000000000000",
            "{rate} {per} {nper} {pv}"
        );
    }
}

/// Excel 16.0.20625 (dc-j9k.653, dc-j9k.631): CHISQ.INV.RT and CHIINV do not short-circuit
/// at `df >= 5e10`; they flow through `gamma_halley_unit`, which returns Goldstein's starting
/// value when `gamma_dist_kernel(x, df/2, 1, false) == 0.0` (e.g. `p = 0.99999, df = 5e10` or
/// `p = 1 - 2^-53, df = 1e11`), and iterates to `#NUM!` when the density at Goldstein's start
/// is still normal (e.g. `p >= 0.999999999999, df = 5e10`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chisq_inv_rt_and_chiinv_5e10_near_one_run_halley() {
    // dc-j9k.653 (CHISQ.INV.RT) & dc-j9k.631 (CHIINV): density at Goldstein start is normal -> #NUM!
    for (func, p, df) in [
        ("CHISQ.INV.RT", "0x3feffffffffffffc", "0x42274876e8000000"),
        ("CHISQ.INV.RT", "0x3feffffffffffffa", "0x42274876e8000000"),
        ("CHISQ.INV.RT", "0x3feffffffffffc59", "0x42274876e8000000"),
        ("CHISQ.INV.RT", "0x3fefffffffffffec", "0x42274876e8000000"),
        ("CHISQ.INV.RT", "0x3feffffffffffffe", "0x42274876e8000000"),
        ("CHISQ.INV.RT", "0x3feffffffffffffc", "0x42274876e8010000"),
        ("CHIINV", "0x3fefffffffffdcd1", "0x42274876e8000002"),
    ] {
        let args = [serde_json::json!(p), serde_json::json!(df)];
        assert_eq!(
            witness_call::calculate(func, &args, None, None, true),
            "error:Num",
            "{func}({p}, {df})"
        );
    }
    // Recorded Excel controls where density at Goldstein start underflows to 0.0 -> Goldstein value:
    for (func, p, df, expected) in [
        ("CHISQ.INV.RT", "0x3fefffeb074a771d", "0x42274876e8000000", "0x422749e35b3dda3c"), // p=0.99999, df=5e10
        ("CHIINV", "0x3fefffffffffffff", "0x42374876e8000000", "0x423749d47dcdbca7"), // p=1-2^-53, df=1e11
        ("CHIINV", "0x3fefffffffffffff", "0x4202a05f20080000", "0x42029fd1680c37c8"), // p=1-2^-53, df=1e10+1
    ] {
        let args = [serde_json::json!(p), serde_json::json!(df)];
        assert_eq!(
            witness_call::calculate(func, &args, None, None, true),
            expected,
            "{func}({p}, {df})"
        );
    }
}

/// Excel 16.0.20625.20108 (nl27, dc-j9k.108): PRICE, DURATION, MDURATION, and YIELDMAT
/// map finite out-of-range dates to `#NUM!`, reject logicals as `#VALUE!`, and YIELDMAT
/// admits serial 0 (all 513/513 banked nl27 rows match on master).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_108_bond_sibling_date_and_logical_admissions() {
    use serde_json::json;
    let cases: &[(&str, Vec<serde_json::Value>, &str)] = &[
        // nl27-PRICE-00001 (out-of-range negative settlement -> #NUM!)
        ("PRICE", vec![json!("0xc059000000000000"), json!("0x3f50624dd2f1a9fc"), json!("0x5180000000000000"), json!("0x404e000000000000"), json!("0x1ef0000000000000"), json!("0x3ddb7cdfd9d7bdbb")], "error:Num"),
        // nl27-DURATION-00001 (logical maturity -> #VALUE!)
        ("DURATION", vec![json!("0x40a3e00000000000"), json!(true), json!("0x3fa2b26f35059ca0"), json!("0x3fe2166412e9e79c"), json!("0x4004000000000000")], "error:Value"),
        // nl27-DURATION-00002 (out-of-range maturity -> #NUM!)
        ("DURATION", vec![json!("0x3f1a36e2eb1c432d"), json!("0xc059000000000000"), json!("0x3fa999999999999a"), json!("0xbfe0000000000000"), json!("0x1320000000000000")], "error:Num"),
        // nl27-MDURATION-00001 (out-of-range settlement -> #NUM!)
        ("MDURATION", vec![json!("0xc340000000000000"), json!("0x4330000000000000"), json!("0xc000000000000000"), json!("0x408f400000000000"), json!("0x3ff0000000000000"), json!("0xd4b249ad2594c37d")], "error:Num"),
        // nl27-MDURATION-00003 (logical yield -> #VALUE!)
        ("MDURATION", vec![json!("0x40ec4ca000000000"), json!("0x40d5860000000000"), json!("0x3fe8814713ef6530"), json!(true), json!("0xc000000000000000"), json!("0x3feccccccccccccd")], "error:Value"),
        // nl27-YIELDMAT-00001 (logical basis -> #VALUE!)
        ("YIELDMAT", vec![json!("0x404e000000000001"), json!("0x414692407fffffff"), json!("0x404e000000000000"), json!("0x3fbbc7c725bc7504"), json!("0x4062b485c75e100f"), json!(false)], "error:Value"),
        // nl27-YIELDMAT-00010 (boundary date returning 0.0)
        ("YIELDMAT", vec![json!("0x4146924000000000"), json!("0x4146924080000000"), json!("0x40e624e000000000"), json!("0x01a56e1fc2f8f359"), json!("0x4059000000000000")], "0x0000000000000000"),
    ];
    for (func, args, expected) in cases {
        assert_eq!(
            witness_call::calculate(func, args, None, None, true),
            *expected,
            "{func}({args:?})"
        );
    }
}

/// Excel 16.0.20625.20108 (cb30, dc-j9k.625): `HYPGEOM.DIST` 5..32 ULP sweep cluster
/// (Sweep 00001831 C01 minimal and worst representatives) matches Excel at 0 ULP.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_625_hypgeom_dist_5_to_32_ulp_cluster() {
    use serde_json::json;
    for (args, expected) in [
        // fuzz-HYPGEOM.DIST-r00-000076 (minimal_rep, was +5 ULP)
        (
            vec![
                json!("0x4010000000000000"),
                json!("0x4024000000000000"),
                json!("0x413c08ef00000000"),
                json!("0x41459b8b80000000"),
                json!("0x0000000000000000"),
            ],
            "0x3fb1e36d016f7008",
        ),
        // fuzz-HYPGEOM.DIST-r01-000131 (worst_rep, fractional s below 4 -> 3, was -17 ULP)
        (
            vec![
                json!("0x400ffffffffffe8b"),
                json!("0x4024000000000000"),
                json!("0x413c08ef00000000"),
                json!("0x41459b8b80000000"),
                json!("0x0000000000000000"),
            ],
            "0x3f9623c5b18a00db",
        ),
    ] {
        assert_eq!(
            witness_call::calculate("HYPGEOM.DIST", &args, None, None, true),
            expected,
            "HYPGEOM.DIST({args:?})"
        );
    }
}

/// Excel 16.0.20625.20108 (cb30, dc-j9k.502): `MIRR` 5..32 ULP sweep clusters
/// (Sweep 00000906 C04 minimal/worst and Sweep 00003030 C02) match Excel at 0 ULP.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_502_mirr_5_to_32_ulp_cluster() {
    use serde_json::json;
    for (args, expected) in [
        // Sweep 00000906 C04 minimal_rep (finance_rate = -1.0, 6 flows, was -8 ULP)
        (
            vec![
                json!([
                    ["0xc0f86a0000000000"],
                    ["0x40e30b0000000000"],
                    ["0x40dd4c0000000000"],
                    ["0x40d4820000000000"],
                    ["0x40e2110000000000"],
                    ["0x40e6760000000000"]
                ]),
                json!("0xbff0000000000000"),
                json!("0x3fbeb851eb851eb8"),
            ],
            "0x3fc57e3684a10a28",
        ),
        // Sweep 00000906 C04 worst_rep (4 flows, was -9 ULP)
        (
            vec![
                json!([
                    ["0xbfec8081e7c88787"],
                    ["0x419325e14bc6ade7"],
                    ["0x40941b1d6d25ecec"],
                    ["0x419bf6ab02ee8baa"]
                ]),
                json!("0xc0d5863a8cb1830b"),
                json!("0x3f34a1c8141971f8"),
            ],
            "0x4082e36177d2f671",
        ),
        // Sweep 00003030 C02 minimal_rep (2 flows [-100, 110], was -16 ULP)
        (
            vec![
                json!([["0xc059000000000000"], ["0x405b800000000000"]]),
                json!("0x401996ea3f0aa65a"),
                json!("0x4001ec18a1c79cc2"),
            ],
            "0x3fb99999999999b0",
        ),
    ] {
        assert_eq!(
            witness_call::calculate("MIRR", &args, None, None, true),
            expected,
            "MIRR({args:?})"
        );
    }
}

/// Excel 16.0.20625.20108 (cb30, dc-j9k.627): `HYPGEOM.DIST` 2..4 ULP sweep cluster
/// (Sweep 00001831 C03 minimal and worst representatives) matches Excel at 0 ULP.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_627_hypgeom_dist_2_to_4_ulp_cluster() {
    use serde_json::json;
    for (args, expected) in [
        // fuzz-HYPGEOM.DIST-r01-000137 (minimal_rep, was -3 ULP)
        (
            vec![
                json!("0x4010000000000000"),
                json!("0x4024000000000000"),
                json!("0x413c08ef00000000"),
                json!("0x41859b8b80000000"),
                json!("0x0000000000000000"),
            ],
            "0x3f3d03b37dd1824c",
        ),
        // fuzz-HYPGEOM.DIST-r01-000129 (worst_rep, fractional n below 10 -> 9, was -3 ULP)
        (
            vec![
                json!("0x4010000000000000"),
                json!("0x4023ffffffffffff"),
                json!("0x413c08ef00000000"),
                json!("0x41459b8b80000000"),
                json!("0x0000000000000000"),
            ],
            "0x3fbe8e06aec3dacc",
        ),
    ] {
        assert_eq!(
            witness_call::calculate("HYPGEOM.DIST", &args, None, None, true),
            expected,
            "HYPGEOM.DIST({args:?})"
        );
    }
}

/// Excel 16.0.20625.20108 (cb30, dc-j9k.633): `HYPGEOMDIST` 2..4 ULP logical-coercion cluster
/// (Sweep 00001955 C04, plus C01 24 ULP and C02 68 ULP) matches Excel at 0 ULP.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_633_hypgeomdist_coercion_and_sweep_clusters() {
    use serde_json::json;
    for (args, expected) in [
        // Sweep 00001955 C04 (dc-j9k.633: false -> 0, q = 1 - p vs (N - n)/N, was -2 ULP)
        (
            vec![
                json!(false),
                json!("0x4056000000000000"),
                json!("0x3ff0000000000000"),
                json!("0x405b400000000000"),
            ],
            "0x3fc8a919d5b98a95",
        ),
        // Sweep 00001955 C01 (was -24 ULP)
        (
            vec![
                json!("0x4000000000000000"),
                json!("0x4010000000000000"),
                json!("0x4059000000000000"),
                json!("0x41dfffffffbfffef"),
            ],
            "0x3d0d00ffd4b88227",
        ),
        // Sweep 00001955 C02 (was +68 ULP)
        (
            vec![
                json!("0x4000000000000000"),
                json!("0x4059000000000000"),
                json!("0x411d76cc00000000"),
                json!("0x4133a8b400000000"),
            ],
            "0x3c60a528354a0c81",
        ),
    ] {
        assert_eq!(
            witness_call::calculate("HYPGEOMDIST", &args, None, None, true),
            expected,
            "HYPGEOMDIST({args:?})"
        );
    }
}

/// dc-j9k.653 follow-up (review nr3): GAMMA.INV shares CHISQ.INV.RT's Halley route below
/// `2*alpha < 2^1000`; with p = 1e-12 and alpha = 2.5e10 the density at Goldstein's start is
/// normal, so Halley exhausts to `#NUM!` as CHISQ.INV.RT does at p = 1 - 1e-12, df = 5e10.
/// (Excel unread for GAMMA.INV here: probe in rv9/RUN-ON-WINDOWS.txt.) Controls keep their values.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn gamma_inv_huge_alpha_runs_halley_like_chisq_inv_rt() {
    let hex = |v: f64| serde_json::json!(format!("{:#018x}", v.to_bits()));
    for (p, alpha, expected) in [
        (1e-12, 2.5e10, "error:Num"),
        (0.3, 2.5e10, "0x42274a077592a303"),
        (0.999999, 2.5e10, "0x42274a3a66bba333"),
        (0.5, 1e12, "0x427d1c8fa6a7c7ac"),
    ] {
        let args = [hex(p), hex(alpha), hex(2.0)];
        assert_eq!(witness_call::calculate("GAMMA.INV", &args, None, None, true), expected, "p={p} alpha={alpha}");
    }
}

/// dc-j9k.157: GAMMA.INV iterates plain Halley steps, with no sign-change step limit and no damping
/// stop; it ends at a zero stored residual or a step of one relative epsilon of x. Excel 16.0.20625
/// answers (Touchstone, 2026-12-04, shape 0.3..1): our earlier damping stopped 82 of 1,500 rows 1..25
/// ulp from Excel's answer; 8,000 fresh rows (beta 1) then matched 8,000.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_157_gamma_inv_small_shape_halley_runs_without_damping() {
    const ROWS: [(&str, &str, &str, &str); 82] = [
    ("3fe82315d27c5253", "3feaafc2161cd9e0", "3fe0000000000000", "3fe2b884ce15e896"),
    ("3fcdeed21541207d", "3fef319280c037e0", "3fe0000000000000", "3fc029780dea7e6e"),
    ("3fc41406889ee525", "3fe9dd985685a924", "404e000000000000", "40178397edb3c359"),
    ("3fe06a56ff735366", "3fed37024dec9ae8", "3ff0000000000000", "3fe44785df592bdf"),
    ("3fd7e3d8acaf980b", "3fe724910217e682", "4000000000000000", "3fe0c093565384a4"),
    ("3fe8ed35f6653683", "3fe7a3f73af8a55f", "3fe0000000000000", "3fe1fe0d733ce298"),
    ("3fc9efd995b6b817", "3fed37009eb20754", "401d000000000000", "3ff55fd88bfaf361"),
    ("3fe5b9457a441bf3", "3fe8bec0842579a6", "4000000000000000", "3ffb296763a6fc49"),
    ("3fe9cbc84d4c9541", "3fede712c461fee2", "401d000000000000", "40265c5610eccbe2"),
    ("3fe00420d557fd45", "3fe2d7512c944188", "4000000000000000", "3fe399661cfa8230"),
    ("3fe7a9d605fb785b", "3fed5fdae0ac924c", "404e000000000000", "40527e5bb59dcb6d"),
    ("3fdb298c48985699", "3fe7f498aa19cb34", "4059000000000000", "40412cc379614774"),
    ("3fed4cad3b1e50d9", "3fe029e931597cd3", "3ff0000000000000", "3ff8022ca81d40e6"),
    ("3fd17e8921f07c7b", "3fdf29986dfc86c4", "3fe0000000000000", "3f9ce2eeb96c3784"),
    ("3fd4ffb99b6ecc3e", "3fdb1cb260753edd", "3fe0000000000000", "3f9cd7700a9b2d39"),
    ("3fd1dd5afbd8b28e", "3feb26288140a76e", "3ff0000000000000", "3fce2527ad7fa926"),
    ("3fe94f79526bccea", "3fecbfe3fc079f52", "401d000000000000", "40248629b6486274"),
    ("3fd2aad3eff4e922", "3fec5878caad35ce", "401d000000000000", "3fffa00962581f42"),
    ("3fdfe82b2a98c188", "3fe0bfbec05c2b2c", "3ff0000000000000", "3fcf7fd0c778b76e"),
    ("3fd0e733c81b07e7", "3fe6762c0bd389d2", "3fe0000000000000", "3fb23428d319ad83"),
    ("3fd3a68ce967edbb", "3fe9b6d4141dfede", "4000000000000000", "3fdebc453fa5eb1a"),
    ("3fc280db1cb446c5", "3fdedf9f470bce30", "3ff0000000000000", "3f8d2e46a0ec3079"),
    ("3fe63a7cfbb3090f", "3fe472871705c317", "401d000000000000", "4014b4b2afee4c9b"),
    ("3fe062b2726765ad", "3fef70b12616ce0e", "4000000000000000", "3ff668cd48b5682d"),
    ("3fca90e0184e75ce", "3fe92b686e49d09a", "4059000000000000", "402a808ee2ceb3a6"),
    ("3fdd61952fccc53a", "3fd6b0605e6cf2a7", "401d000000000000", "3fe3d098e0811c66"),
    ("3feb4d49f66a8bfc", "3fe1d534606ccbba", "4000000000000000", "400292e24625215c"),
    ("3fdbd1c7a5a5d46c", "3fdff963a139187f", "404e000000000000", "4023cce0b0831fe8"),
    ("3fd234d714361ba8", "3fec860dfd42aa5e", "4000000000000000", "3fe11a60173e228c"),
    ("3fd1bf64a71da053", "3fe88ad672b19279", "401d000000000000", "3ff5c7bb53113fb6"),
    ("3fde5951cc45440c", "3fe623ea5567a6cc", "401d000000000000", "40050f1e7aff2c4a"),
    ("3fd5fb7c9e8dad5f", "3febd308f8616b02", "3fe0000000000000", "3fc4f6c40455f9d5"),
    ("3fdceddf154809a3", "3fd537c7f7f7fac2", "3fe0000000000000", "3fa176927eea3ab0"),
    ("3fe66111d73b953b", "3fef91e7dab2f4c6", "4000000000000000", "4002f3bac3f112be"),
    ("3fdb3cf34d9c7d92", "3feabf1daa84a44c", "4000000000000000", "3feaa2de7f7b141a"),
    ("3feb894f63c5158e", "3fe95c3692c22219", "4059000000000000", "40644d8e82df37db"),
    ("3fd9646caacd655d", "3fed4cc30fd7b80a", "4000000000000000", "3fec012086ac76e9"),
    ("3fd760855174ba3c", "3fec5b8a5df79332", "401d000000000000", "4005671dd0b19f5d"),
    ("3fd2133e470d0095", "3fe8ffdd80917f7e", "4059000000000000", "4034138f05749d54"),
    ("3fdb980450d74615", "3feff058e7b7f4f6", "4059000000000000", "404c1feb336692dd"),
    ("3fdab1f86879745a", "3fe3e651077fe94a", "3ff0000000000000", "3fce50abc9e2a22f"),
    ("3fe15ff0e9225a7c", "3fe604c861447c9a", "3ff0000000000000", "3fdda4088402cefd"),
    ("3febaa13d6db03df", "3fe5b12eaeb129f2", "401d000000000000", "402501b3b1fcfcc3"),
    ("3fbd32900666bc6f", "3fef1085c1fbcdee", "401d000000000000", "3fe9e42c0a3b3acc"),
    ("3fe8d34a7043419f", "3febe6ce10699c42", "4000000000000000", "4004f5d6e4eaae3b"),
    ("3fe9fc0c9fd581dc", "3fe925ab93d0bc2c", "404e000000000000", "40541ee14ef259c6"),
    ("3fde0b9f32e6271d", "3fef251bac3feaae", "3ff0000000000000", "3fe37f151459756d"),
    ("3fe0f99600854195", "3fd94d987f627ce8", "3fe0000000000000", "3fb56721e5b3b819"),
    ("3fda1f5862b72a3a", "3fdcf74223dcc455", "3fe0000000000000", "3fad338e9832f6ad"),
    ("3fbed686628cffaf", "3fe85f613919aa34", "3fe0000000000000", "3f9d859469d3db94"),
    ("3fd89a4671eeab57", "3fe9bdbbb4105ef8", "3fe0000000000000", "3fc562b7fab93372"),
    ("3fe871bcca11ce35", "3fefc6aa214d2606", "404e000000000000", "405580fd74502f00"),
    ("3fdefd68a3962af6", "3fd7baed0c40ad12", "3ff0000000000000", "3fbc94d8e76a195f"),
    ("3fddcb6b9b31bb29", "3fde99a142748606", "401d000000000000", "3ff46e4006dad5a8"),
    ("3fdecf51c0a3da25", "3fe155a68c05887d", "4000000000000000", "3fdf13f38f5950e4"),
    ("3fe4ab62057e32d2", "3fe8bde4749943be", "401d000000000000", "40162cce550d9c4d"),
    ("3fd59dfb0bed788f", "3fea168487ae059e", "3fe0000000000000", "3fc220f8a08f5fb9"),
    ("3fe92091b1971440", "3fed08aef35f5e3e", "401d000000000000", "402457251ac454c6"),
    ("3fd4b5273f449ec4", "3fe787e0c1a20b02", "404e000000000000", "4029ebb22f5a0889"),
    ("3feb8ee7f65f2021", "3fe8a295f2a84c1c", "3fe0000000000000", "3fe96f429e232a4a"),
    ("3fd7d486ec560875", "3feb79018b0ffc2e", "4000000000000000", "3fe6eec41c503e9b"),
    ("3fdb80279e9713da", "3fe2fa69a56828a7", "4000000000000000", "3fdd413661c22688"),
    ("3fe97f4f492cc500", "3fee37db628b107c", "4059000000000000", "4062e393172354c6"),
    ("3fdee5c7a5fee4fd", "3fea98344edf5dc2", "4000000000000000", "3ff00daff9972c37"),
    ("3fe0bcefefe013f2", "3fe91e645a10849a", "3ff0000000000000", "3fe0d68579d44e1b"),
    ("3fdead820b1a9f8c", "3fefd1089e289c7e", "401d000000000000", "4012c578f42ede61"),
    ("3fc66e60dff60666", "3feb79c35a271fa6", "3fe0000000000000", "3fb0fbfd1114fed1"),
    ("3fceb1c59c02bb83", "3fe2c189f5f788bb", "3fe0000000000000", "3fa351e00be507c6"),
    ("3fdd99fbe77d2061", "3fee17b435a81fe0", "4059000000000000", "404c565e96945138"),
    ("3f784dceb665a3c0", "3fd6d133bfb597bc", "3fe0000000000000", "3e8b89180a2179f9"),
    ("3fe82c21bc1d2b26", "3fecc2c85293edfe", "4059000000000000", "405fa8706712b32b"),
    ("3fd90582e23a06e0", "3fdbff94cce7eaf0", "3fe0000000000000", "3fa8329cd06b1e49"),
    ("3fe91a97a2bcbec5", "3feaab7894f54fd2", "3ff0000000000000", "3ff4a374bcb9f9ac"),
    ("3febb09b24cb79bb", "3fea24444c9cbdc2", "3fe0000000000000", "3feb2cffc5d4c37d"),
    ("3fb53899b6899aa6", "3feb3176b06294b8", "3ff0000000000000", "3faa4dcc7acfb5a1"),
    ("3fe283a242a8a55f", "3fde9601f66e2653", "3ff0000000000000", "3fd33289e7097d0e"),
    ("3fde530384f6cd72", "3fd74208f7fb7cd6", "3ff0000000000000", "3fb98e285526a22b"),
    ("3fe07726003128a5", "3feb9d2696ddd632", "401d000000000000", "40110a49090a0a7b"),
    ("3fd399197d216c58", "3fe5da8142051e5c", "4059000000000000", "4030dd8cba67c7bd"),
    ("3fe08a0242f23a86", "3fea5e14f864712c", "4000000000000000", "3ff1b70fa6752e20"),
    ("3fecd105420bae67", "3fed15f0f04925ae", "404e000000000000", "40601b5be18c87c5"),
    ("3fe613107b76deae", "3fee628589297f20", "4059000000000000", "405ba8a89933eb2b"),
    ];
    let mut bad = Vec::new();
    for (p, alpha, beta, expected) in ROWS {
        let args = [p, alpha, beta].map(|h| serde_json::json!(format!("0x{h}")));
        let got = witness_call::calculate("GAMMA.INV", &args, None, None, true);
        if got != format!("0x{expected}") {
            bad.push(format!("GAMMA.INV({p},{alpha},{beta}) = {got}, Excel 0x{expected}"));
        }
    }
    assert!(bad.is_empty(), "{} of 82 differ: {:?}", bad.len(), &bad[..bad.len().min(5)]);
}

/// dc-j9k.725: POISSON.DIST(x, mean, FALSE) rows where the deviance series' stored S = V + tail sat on a
/// tie of S's grid (fzg3 found them 1 ulp off, 10..117 ulp in the answer), and the CHIDIST representative
/// fuzz-CHIDIST-r00-000041 (41 ulp). Excel 16.0.20625 answers (Touchstone, 2026-12-04); all now calculate
/// them through the term-recurrence tail (dc-7me49).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_725_deviance_series_tie_rows_match_excel() {
    const POISSON: [(&str, &str, &str); 21] = [
    ("406ce00000000000", "4064aab3844a0205", "3e9045f4add254d0"),
    ("4070c00000000000", "4077093a5175a2c3", "3e3adc1ed48e85de"),
    ("4070e00000000000", "40683b5036ae6201", "3e659c064edc89f1"),
    ("404d800000000000", "405290cd18e86a7e", "3f83a1385d23af4b"),
    ("4041000000000000", "403a3c0c66df049b", "3f9873cabd81c1f7"),
    ("4072e00000000000", "407723fb1e41e493", "3efd208979039e4d"),
    ("4078500000000000", "4073ef95c89854bc", "3ef02c0ad9db45d3"),
    ("406ac00000000000", "406fad268858448e", "3f518abfc36733d7"),
    ("406e800000000000", "406647a83fc91348", "3ea05ec1c729f46f"),
    ("406fc00000000000", "406935a9d2c66cbf", "3f08ea46175e9331"),
    ("4071200000000000", "406b71c4a51aa9f7", "3f0850bf85d9390c"),
    ("406ec00000000000", "4068291680cc0214", "3f01eb00d041338e"),
    ("4063200000000000", "405b7a66b1b5e7cc", "3ef25da4314aa841"),
    ("4069200000000000", "406605a2d4e15442", "3f75a490eccf60f3"),
    ("406cc00000000000", "4066fab6876f5160", "3f20218de965b492"),
    ("4056000000000000", "40516fa6c84a0634", "3f73330dcc935272"),
    ("4070200000000000", "406885002a079aac", "3ecd8c3137c32736"),
    ("4066a00000000000", "406cf279b1a2642b", "3f13babc3fb1a94a"),
    ("4071500000000000", "406b95b798a8b2ab", "3f005d0a02e2db33"),
    ("406dc00000000000", "4065d0ff888b30ce", "3eabb9260881fad0"),
    ("4056c00000000000", "405e7d53bce46e31", "3f425c6c79b143fb"),
    ];
    let hex = |h: &str| serde_json::json!(format!("0x{h}"));
    for (x, mean, expected) in POISSON {
        let args = [hex(x), hex(mean), serde_json::json!(false)];
        assert_eq!(witness_call::calculate("POISSON.DIST", &args, None, None, true), format!("0x{expected}"), "POISSON.DIST({x},{mean})");
    }
    let args = [hex("4078cfffffffffff"), hex("40728fff00000000")];
    assert_eq!(witness_call::calculate("CHIDIST", &args, None, None, true), "0x3f146712ee7385bc");
}

/// dc-j9k.727, Excel 16.0 fuzz row fuzz-MIRR-r01-000132: the reinvestment growth (1.86e86^5)
/// overflows, and the finance divisor (2.89e161^4) overflows at the last negative flow.
/// Excel answers #DIV/0!, not #NUM!.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_727_mirr_finance_divisor_overflow_beats_growth_overflow() {
    use serde_json::json;
    let args = [
        json!([
            ["0xc07c9a42a3783d03"],
            ["0x3f97218230b8aec1"],
            ["0x405c567ec405cb69"],
            ["0x4192ba753fe71f8d"],
            ["0xbf68c29e05cdf24b"]
        ]),
        json!("0x61748f293bc67af5"),
        json!("0x51d7e2a847b731ac"),
    ];
    assert_eq!(witness_call::calculate("MIRR", &args, None, None, true), "error:Div0");
}

/// dc-j9k.730, Excel fuzz row fuzz-NUMBERVALUE-r01-000138: the numeric group separator argument
/// 0.000321... reads as "0", which is every character of the text 0; the text empties to 0.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_730_numbervalue_text_made_only_of_group_separators_is_zero() {
    let args = [
        serde_json::json!("0x0000000000000000"),
        serde_json::json!("0xc0441c1188304c41"),
        serde_json::json!("0x3f35173f033aec0a"),
    ];
    assert_eq!(witness_call::calculate("NUMBERVALUE", &args, None, None, true), "0x0000000000000000");
}

/// dc-j9k.731, Excel fuzz row fuzz-DCOUNT-r01-000165: DCOUNT counts the numbers of a matching
/// record set and does not return a #N/A held in the counted column.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_731_dcount_skips_an_error_in_the_counted_column() {
    use serde_json::json;
    let args = [
        json!({"range": [["Name", "Age", "Score"], ["Alice", null, "0x4055400000000000"], ["Bob", "text", true], ["Carol", "0x4044000000000000", {"error": "NA"}]]}),
        json!("0x4008000000000000"),
        json!({"range": [["Name"], [""]]}),
    ];
    assert_eq!(witness_call::calculate("DCOUNT", &args, None, None, true), "0x3ff0000000000000");
}

/// dc-j9k.217 (and sibling C02 dc-j9k.218), sweep 00000187 seed 15318314845153885687:
/// all 10 NEGBINOM.DIST cumulative `bfrac` rows match Excel 16.0.20625.20108 bit-for-bit
/// after dc-7me49 (`10f359011`, `b60ebeab7`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_217_negbinom_dist_sweep_00000187_matches_excel() {
    use serde_json::json;
    for (args, expected) in [
        (["0x4048000000000000", "0x4069000000000000", "0x3fe8b5b430f9d7c5", "0xc014000000000000"], "0x3fbc8ec1bcac3d22"),
        (["0x4048000000000000", "0x4069000000000002", "0x3fe8b5b430f9d7c5", "0xc014000000000000"], "0x3fbc8ec1bcac3d22"),
        (["0x4048000000000000", "0x4069000000000000", "0x3fe8b5b430f9d894", "0xc014000000000000"], "0x3fbc8ec1bcac6a87"),
        (["0x4048000000000000", "0x4069000000000000", "0x3fe8b5b430f9d7c5", "0xc014000004000000"], "0x3fbc8ec1bcac3d22"),
        (["0x4048000000d6bf95", "0x4069000000000000", "0x3fe8b5b430f9d7c5", "0xc014000000000000"], "0x3fbc8ec1bcac3d22"),
        (["0x4048000000000000", "0x4069000000000000", "0x3fe8b5b430f9d7c5", "0xc013fffffffffffc"], "0x3fbc8ec1bcac3d22"),
        (["0x4048000000000000", "0x406900000035afe5", "0x3fe8b5b430f9d7c5", "0xc014000000000000"], "0x3fbc8ec1bcac3d22"),
        (["0x4048000000000000", "0x4069000000000000", "0x3fe8b5b430f9d7d5", "0xc014000000000000"], "0x3fbc8ec1bcac40b1"),
        (["0x4048000000000000", "0x4069000000000000", "0x3fe8b5b430f9d7c5", "0xc014010624dd2f1b"], "0x3fbc8ec1bcac3d22"),
        (["0x4048000000100000", "0x4069000000000000", "0x3fe8b5b430f9d7c5", "0xc014000000000000"], "0x3fbc8ec1bcac3d22"),
    ] {
        let jargs = args.map(|s| json!(s));
        assert_eq!(
            witness_call::calculate("NEGBINOM.DIST", &jargs, None, None, true),
            expected,
            "NEGBINOM.DIST({args:?})"
        );
    }
}

/// dc-j9k.673, sweep 00003954 seed 350520457059747081 (`fuzz-BETA.DIST-r00-000082`) and all 15
/// `bfrac`/`bpser` scaled-interval `BETA.DIST` rows from `fc12`'s grid (the single `b = 3`
/// `bup_160` row remains on `dc-j9k.86` / `dc-7me49`): resolved bit-for-bit against Excel
/// 16.0.20625 after dc-7me49 (`595249365`, `10f359011`, `b60ebeab7`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_673_beta_dist_sweep_00003954_and_fc12_grid_match_excel() {
    use serde_json::json;
    for (args, expected) in [
        (vec![json!("0x3fe0000000000000"), json!("0x4044000000000000"), json!("0x4044000000000000"), json!("0x3ff0000000000000"), json!("0x3e7ad7f29abcaf48")], "0x3fdffffe820ec0e2"),
        (vec![json!("0x3fe0000000000000"), json!("0x4044000000000000"), json!("0x4044000000000000"), json!(true), json!("0x3e7ad7f29abcaf48")], "0x3fdffffe820ec0e2"),
        (vec![json!("0x3ff334e930c15fb1"), json!("0x404e000000000000"), json!("0x4044000000000000"), json!(true), json!("0x3e7ad7f29abcaf48"), json!("0x4000000000000000")], "0x3fdfc2b61f9ab3a4"),
        (vec![json!("0x3fecd87533fa4d34"), json!("0x4044000000000000"), json!("0x4044000000000000"), json!(true), json!("0x3f69d1e624ec624d"), json!("0x4000000000000000")], "0x3fc7ac5431026e75"),
        (vec![json!("0x3fe05e0385acbccd"), json!("0x404e000000000000"), json!("0x4044000000000000"), json!(true), json!("0x3e7ad7f29abcaf48"), json!("0x3ff0000000000000")], "0x3fa2ebc59e98d5e4"),
        (vec![json!("0x3fdd5ceede20ed12"), json!("0x4044800000000000"), json!("0x4044000000000000"), json!(true), json!("0x0000000000000000"), json!("0x3ff0000000000000")], "0x3fc937792dbb405c"),
        (vec![json!("0x3fec0ab19aebbd99"), json!("0x404e000000000000"), json!("0x4044000000000000"), json!(true), json!("0xbfd9f1de6b0f9fde"), json!("0x3ffbde9abfa8d304")], "0x3fde0bbea70d0710"),
        (vec![json!("0x3ff7dc2963249427"), json!("0x404e000000000000"), json!("0x4044000000000000"), json!(true), json!("0x3e7ad7f29abcaf48"), json!("0x4007c3d386bdcebe")], "0x3f98aee23381ca77"),
        (vec![json!("0x3fe0d42b518e3ce5"), json!("0x4044000000000000"), json!("0x4044800000000000"), json!(true), json!("0x3e7ad7f29abcaf48"), json!("0x3ff0000000000000")], "0x3fe6f9796648e6a8"),
        (vec![json!("0x3fe3ef7913e99db1"), json!("0x404e000000000000"), json!("0x4044800000000000"), json!(true), json!("0x3fc8d5b701eb7711"), json!("0x3ff0000000000000")], "0x3fba94992b7848eb"),
        (vec![json!("0x3fddd01e99ed4492"), json!("0x4044000000000000"), json!("0x4044000000000000"), json!(true), json!("0x0000000000000000"), json!("0x3ff0000000000000")], "0x3fd15661f30a9355"),
        (vec![json!("0x3ff80655fc472097"), json!("0x4059000000000000"), json!("0x4044800000000000"), json!(true), json!("0x0000000000000000"), json!("0x4002449db4e98e89")], "0x3fb758690e68876b"),
        (vec![json!("0x3fd2629cbeb889ea"), json!("0x4029000000000000"), json!("0x4044000000000000"), json!(true), json!("0x3fb3399ff3b57eb3"), json!("0x3ff0000000000000")], "0x3fdda9e889ae448c"),
        (vec![json!("0x3ff15c126b55ec32"), json!("0x404e000000000000"), json!("0x404e000000000000"), json!(true), json!("0x3fb8e0fdcad72f34"), json!("0x4000000000000000")], "0x3fe530089a35520e"),
        (vec![json!("0x3fd88d452327fd16"), json!("0x4044000000000000"), json!("0x4044800000000000"), json!(true), json!("0xbfe2cfdbde4d9ff7"), json!("0x3ff4fdc641aada5a")], "0x3fe3f6684b343786"),
        (vec![json!("0x3fe79d66e793157f"), json!("0x4044000000000000"), json!("0x404e000000000000"), json!(true), json!("0x3fa8bdb7cd8e1b79"), json!("0x3ffda87412999e56")], "0x3fd7218d04ce9d8e"),
    ] {
        assert_eq!(
            witness_call::calculate("BETA.DIST", &args, None, None, true),
            expected,
            "BETA.DIST({args:?})"
        );
    }
}

/// dc-j9k.688, sweep 00004438 seed 826677429857431828 (`fuzz-BINOM.DIST-r01-000154`) and all 23
/// `fc12` random `BINOM.DIST` cumulative grid rows: resolved bit-for-bit against Excel 16.0.20625
/// after dc-7me49 (`595249365`, `10f359011`, `b60ebeab7`).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_j9k_688_binom_dist_sweep_00004438_and_fc12_grid_match_excel() {
    use serde_json::json;
    for (args, expected) in [
        (vec![json!("0x4066400000000000"), json!("0x4076800000000000"), json!("0x3fe32f8193c460ab"), json!("0x405e000000000000")], "0x3f0248ea74df39e4"),
        (vec![json!("0x406e200000000000"), json!("0x4076800000000000"), json!("0x3fe4d9d98184b9da"), json!(true)], "0x3fe8e159054b7113"),
        (vec![json!("0x4070300000000000"), json!("0x4076800000000000"), json!("0x3fea8fa703a4078d"), json!(true)], "0x3e8037f0b5d5ee15"),
        (vec![json!("0x406a800000000000"), json!("0x4076800000000000"), json!("0x3fe5459434b128da"), json!(true)], "0x3f59eb6040e44283"),
        (vec![json!("0x4065c00000000000"), json!("0x408f400000000000"), json!("0x3fc5947f78092b4c"), json!(true)], "0x3fe63121c3afdedb"),
        (vec![json!("0x4049800000000000"), json!("0x4059000000000000"), json!("0x3fe070d1456013e4"), json!(true)], "0x3fe04d3ac179936a"),
        (vec![json!("0x4059800000000000"), json!("0x4076800000000000"), json!("0x3fd6341d98cacdce"), json!(true)], "0x3f787f79a026e419"),
        (vec![json!("0x4036000000000000"), json!("0x4069000000000000"), json!("0x3fef77d273035d95"), json!(true)], "0x042d793ae7f96afe"),
        (vec![json!("0x407c900000000000"), json!("0x407f400000000000"), json!("0x3fed7bb6113613a6"), json!(true)], "0x3fd2c22330f99b7d"),
        (vec![json!("0x4045800000000000"), json!("0x4069000000000000"), json!("0x3fd08290cbe2e240"), json!(true)], "0x3fb7f9d7920f6ff2"),
        (vec![json!("0x4050000000000000"), json!("0x407f400000000000"), json!("0x3fc1ba3af42553a0"), json!(true)], "0x3fd172aa33b9f527"),
        (vec![json!("0x4059400000000000"), json!("0x4069000000000000"), json!("0x3fe20ce0999ab547"), json!(true)], "0x3fab8391e848ad01"),
        (vec![json!("0x4086700000000000"), json!("0x408f400000000000"), json!("0x3fe790bcb9dbeedb"), json!(true)], "0x3fb98db2c06b2fdb"),
        (vec![json!("0x4076400000000000"), json!("0x408f400000000000"), json!("0x3fd89312dc1ed592"), json!(true)], "0x3fa2b3eb0f8a77ee"),
        (vec![json!("0x4040800000000000"), json!("0x4049000000000000"), json!("0x3fef6629b45c9249"), json!(true)], "0x3c7c44b6532579c5"),
        (vec![json!("0x4085f80000000000"), json!("0x408f400000000000"), json!("0x3fe669bd8c53f9fa"), json!(true)], "0x3fe2a63c3eb40855"),
        (vec![json!("0x405b000000000000"), json!("0x4076800000000000"), json!("0x3fdce89a25b82fde"), json!(true)], "0x3e2764cffa5ed22f"),
        (vec![json!("0x4055000000000000"), json!("0x4069000000000000"), json!("0x3fdfc3eb4cbfbb1a"), json!(true)], "0x3f92a93cb4858217"),
        (vec![json!("0x408a200000000000"), json!("0x408f400000000000"), json!("0x3feb0f577cc48863"), json!(true)], "0x3fcb09d7576e5896"),
        (vec![json!("0x406e000000000000"), json!("0x407f400000000000"), json!("0x3fe0093d2d7b23a7"), json!(true)], "0x3fc78e369a2d912f"),
        (vec![json!("0x4077b00000000000"), json!("0x408f400000000000"), json!("0x3fd9c3c84a7587fa"), json!(true)], "0x3fb16a8aaa307b85"),
        (vec![json!("0x408c680000000000"), json!("0x408f400000000000"), json!("0x3fedecbe1ff7dfce"), json!(true)], "0x3f4bf6b0408c0fca"),
        (vec![json!("0x4051c00000000000"), json!("0x4069000000000000"), json!("0x3fdebaba4d9039d8"), json!(true)], "0x3f2e9f306b285792"),
        (vec![json!("0x407cd00000000000"), json!("0x408f400000000000"), json!("0x3fe11cc7c099040f"), json!(true)], "0x3ebd8e55c7f20b35"),
    ] {
        assert_eq!(
            witness_call::calculate("BINOM.DIST", &args, None, None, true),
            expected,
            "BINOM.DIST({args:?})"
        );
    }
}


/// Live Excel 16.0.20625 distinguishes the stored x87 running sum from a binary64 sum.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2pfoa_ztest_rounds_each_addition_in_the_sample_mean() {
    use serde_json::json;

    let cases = [
        (
            &[
                "0xc08d07a10581f900",
                "0x40d3571097941d30",
                "0xc06cd01d6a74cb65",
                "0x3fe0c06c80d1c004",
                "0x3f469e3e0bdaa8e1",
            ][..],
            "0x40b0cc9dc11d6eb9",
            "0x3fe1ced13860a777",
        ),
        (
            &["0xbf8af9ab8984a6fe", "0xc120812f7743c136", "0x3fe0762985c8006f"],
            "0xc12330aae67efafd",
            "0x3f7a4cb63dbfa39c",
        ),
        (
            &["0x3fa3e207b8150c84", "0xc0f035fce56474a8", "0xbfc452ef1303ffd7"],
            "0xc0eaccd50c6a5a76",
            "0x3fb1c81f9725d843",
        ),
    ];
    for (values, x, expected) in cases {
        let column: Vec<_> = values.iter().map(|cell| json!([cell])).collect();
        let args = [json!(column), json!(x)];
        for name in ["ZTEST", "Z.TEST"] {
            assert_eq!(
                witness_call::calculate(name, &args, None, None, true),
                expected,
                "{name}({args:?})"
            );
        }
    }

    // With a small supplied sigma, this reads 0.5 only at the rounded sample mean.
    let column: Vec<_> = cases[0].0.iter().map(|cell| json!([cell])).collect();
    let args = [json!(column), json!("0x40ad22216792072a"), json!("0x3d90000000000000")];
    assert_eq!(witness_call::calculate("ZTEST", &args, None, None, true), "0x3fe0000000000000");
}

/// With 4,095 values the division can also distinguish the two rounding paths.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_2pfoa_ztest_rounds_the_sample_mean_quotient() {
    use serde_json::json;

    let mut column = vec![json!(["0x0000000000000000"]); 4095];
    column[0] = json!(["0x3ffc2bebdafac99d"]);
    let args = [json!(column), json!("0x3f3c2daeb5e62800"), json!("0x3c20000000000000")];
    assert_eq!(witness_call::calculate("ZTEST", &args, None, None, true), "0x3fe0000000000000");
}

/// Touchstone, Excel 16.0.20527.20150 (AMD Ryzen 7 4800H), dc-n4jwx: with both shapes above 1, an
/// A&S 26.5.20 start that underflows to zero (`b * exp(2 w)` overflows at tiny p) is the interior start
/// 0.5, not #NUM!. The search then descends from 0.5 until a correction falls to the 1e-150 tolerance
/// (answers near 1e-151, far above the true roots), or publishes 0.5 when the density there underflows
/// (second shapes from about 1e3). A huge second shape keeps #NUM! (dc-j9k.559). calc-func answered
/// #NUM! for every row below.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_inverse_start_that_underflows_is_the_interior_half() {
    for (function, p, a, b, expected) in [
        ("BETAINV", "0x024ebf4a7668f2f8", "0x3ff01acd971c3f09", "0x40538eec17b47761", "0x208b8d0268e3f000"),
        ("BETAINV", "0x0534d3f8d82ab5db", "0x3ff187bd14534d6d", "0x4053382507ba4b2b", "0x20b1db6ef25670d8"),
        ("BETAINV", "0x082b05e9b22127d7", "0x3ff0573b09328c32", "0x40200f68f2e07bec", "0x20a0d9cf99cf5ba0"),
        ("BETAINV", "0x00b6fa47d4e4a3d0", "0x3ff2962d7143bde9", "0x404744801ebbbc14", "0x20c21168118c8108"),
        ("BETAINV", "0x0c52b41fad9f8b95", "0x3ff1884c9ee6704b", "0x40a11c4231b438bf", "0x3fe0000000000000"),
        ("BETAINV", "0x1f5339ec5754e023", "0x3ffcdeee48008aff", "0x7c07df38793a42cb", "0x3fe0000000000000"),
        ("BETA.INV", "0x06f9220a1a698835", "0x3ff139fb656d969f", "0x4080d4f63a46a40b", "0x209017756df0d308"),
        ("BETA.INV", "0x05a3982c21f85d32", "0x3ff273d65be40256", "0x40770d8521dba4fc", "0x20c22b8050eeeadc"),
        ("BETA.INV", "0x1677716f181daf37", "0x3ffd7cfed19d6fc8", "0x7ca9289093dd2ddc", "0x3fe0000000000000"),
    ] {
        let args = serde_json::json!([p, a, b]);
        assert_eq!(
            witness_call::calculate(function, args.as_array().unwrap(), None, None, true),
            expected,
            "{function} {args}"
        );
    }
}

/// Touchstone, Excel 16.0.20527.20150 (AMD Ryzen 7 4800H), dc-exlvh: BETA.DIST with a positive
/// subnormal x computed in the formula (`POWER(2,-1022)*(1+m*2^-52)-POWER(2,-1022)`; a cell write
/// stores 0) is 0 on the default unit interval, density and cumulative alike: the stored coordinate
/// flushes as it does on a scaled interval. calc-func returned the density or the cdf at x.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn beta_dist_subnormal_x_on_the_unit_interval_is_the_bound() {
    let in_formula = calc_verdict::WitnessInvocation {
        input_transport: Some("formula_literals".into()),
        ..Default::default()
    };
    for (x, a, b, cumulative) in [
        ("0x000012688b70e62b", "0x3fe0000000000000", "0x7e37e43c8800759c", false),
        ("0x00000585c36eab73", "0x3fd3333333333333", "0x7e6ddd4baa009303", false),
        ("0x000012688b70e62b", "0x3fe0000000000000", "0x4008000000000000", false),
        ("0x000012688b70e62b", "0x3fe0000000000000", "0x7e37e43c8800759c", true),
        ("0x000000bc807527ed", "0x3feccccccccccccd", "0x7f423a516e82d9ba", false),
        ("0x000e61acf033d1a4", "0x3fe0000000000000", "0x7e37e43c8800759c", false),
    ] {
        let args = serde_json::json!([x, a, b, cumulative]);
        assert_eq!(
            witness_call::calculate("BETA.DIST", args.as_array().unwrap(), None, Some(&in_formula), true),
            "0x0000000000000000",
            "BETA.DIST {args}"
        );
    }
}

/// Excel for Windows 16.0.20625.20206, en-ZA. Each row differed before the fix.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn bill_discount_and_currency_position_overflow() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-TBILLPRICE.json").as_slice(),
        include_bytes!("fixtures/fb1-TEXT.json").as_slice(),
        include_bytes!("fixtures/fb1-ROUND.json").as_slice(),
        include_bytes!("fixtures/fb1-DOLLAR.json").as_slice(),
        include_bytes!("fixtures/fb1-USDOLLAR.json").as_slice(),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn complex_hyperbolic_reciprocals_and_series() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-IMSINH.json"),
        include_bytes!("fixtures/fb1-IMCOSH.json"),
        include_bytes!("fixtures/fb1-IMCSCH.json"),
        include_bytes!("fixtures/fb1-IMSECH.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sample_errors_and_disjoint_numeric_positions() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-CHISQ.TEST.json"),
        include_bytes!("fixtures/fb1-CHITEST.json"),
        include_bytes!("fixtures/fb1-SUMXMY2.json"),
        include_bytes!("fixtures/fb1-SUMX2MY2.json"),
        include_bytes!("fixtures/fb1-SUMX2PY2.json"),
        include_bytes!("fixtures/fb1-T.TEST.json"),
        include_bytes!("fixtures/fb1-TTEST.json"),
        include_bytes!("fixtures/fb1-F.TEST.json"),
        include_bytes!("fixtures/fb1-FTEST.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regression_pair_error_order_and_steyx_underflow() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-FORECAST.json"),
        include_bytes!("fixtures/fb1-FORECAST.LINEAR.json"),
        include_bytes!("fixtures/fb1-INTERCEPT.json"),
        include_bytes!("fixtures/fb1-SLOPE.json"),
        include_bytes!("fixtures/fb1-STEYX.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn student_t_density_and_tail_arguments() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-T.DIST.json"),
        include_bytes!("fixtures/fb1-T.DIST.2T.json"),
        include_bytes!("fixtures/fb1-T.DIST.RT.json"),
        include_bytes!("fixtures/fb1-TDIST.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn harmonic_reciprocals_and_inverse_normal_scale() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-HARMEAN.json"),
        include_bytes!("fixtures/fb1-NORM.INV.json"),
        include_bytes!("fixtures/fb1-NORMINV.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn ets_timelines_and_seasons_at_their_limits() {
    // Most of these timelines have gaps of 2^31 steps and more, or readings that all but tie for a slot,
    // and most of the seasonal histories sit on a tie between two periods, one last bit either side.
    // Excel's answers to them are kept, but not chased (dc-mdn6p.12). Eight of the seasons that differ are
    // 17-point histories on the tie between lags 11 and 12 that decides for a season of 5: agreeing there
    // was luck until such seasons were found at all (dc-mdn6p.27).
    for (rows, most) in [
        (include_bytes!("fixtures/fb1-FORECAST.ETS.json").as_slice(), 136),
        (include_bytes!("fixtures/fb1-FORECAST.ETS.CONFINT.json"), 51),
        (include_bytes!("fixtures/fb1-FORECAST.ETS.STAT.json"), 986),
        (include_bytes!("fixtures/fb1-FORECAST.ETS.SEASONALITY.json"), 382),
    ] {
        let (rows, different) = excel_differences(rows);
        assert!(different.len() <= most, "{} of {rows} answers are not Excel's", different.len());
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn annuity_product_stores_cancellation_and_payment_overflow() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-NPER.json"),
        include_bytes!("fixtures/fb1-ISPMT.json"),
        include_bytes!("fixtures/fb1-IPMT.json"),
        include_bytes!("fixtures/fb1-CUMPRINC.json"),
        include_bytes!("fixtures/fb1-PMT.json"),
        include_bytes!("fixtures/fb1-PV.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_first_coupon_calendar_accrual_discount_and_slope() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-ODDFPRICE.json"),
        include_bytes!("fixtures/fb1-ODDFYIELD.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn odd_last_coupon_count_and_accrual_dates() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-ODDLPRICE.json"),
        include_bytes!("fixtures/fb1-ODDLYIELD.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn bond_half_periods_coupon_weights_and_overflow() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-DURATION.json"),
        include_bytes!("fixtures/fb1-MDURATION.json"),
        include_bytes!("fixtures/fb1-PRICE.json"),
        include_bytes!("fixtures/fb1-YIELD.json"),
        include_bytes!("fixtures/fb1-PRICEMAT.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn amor_february_endpoints_first_charge_and_salvage() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-AMORLINC.json"),
        include_bytes!("fixtures/fb1-AMORDEGRC.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn control_characters_case_pairs_and_word_boundaries() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-CLEAN.json"),
        include_bytes!("fixtures/fb1-CODE.json"),
        include_bytes!("fixtures/fb1-UPPER.json"),
        include_bytes!("fixtures/fb1-LOWER.json"),
        include_bytes!("fixtures/fb1-PROPER.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regression_predictor_sums_reflector_range_and_constant_only_fits() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-GROWTH.json"),
        include_bytes!("fixtures/fb1-LOGEST.json"),
        include_bytes!("fixtures/fb1-TREND.json"),
        include_bytes!("fixtures/fb1-LINEST.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn stored_arithmetic_in_aggregates_intervals_and_short_bills() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-PERCENTOF.json"),
        include_bytes!("fixtures/fb1-SUMIF.json"),
        include_bytes!("fixtures/fb1-SUMIFS.json"),
        include_bytes!("fixtures/fb1-AVERAGEIF.json"),
        include_bytes!("fixtures/fb1-AVERAGEIFS.json"),
        include_bytes!("fixtures/fb1-AVEDEV.json"),
        include_bytes!("fixtures/fb1-ERF.json"),
        include_bytes!("fixtures/fb1-RSQ.json"),
        include_bytes!("fixtures/fb1-SKEW.json"),
        include_bytes!("fixtures/fb1-SKEW.P.json"),
        include_bytes!("fixtures/fb1-TBILLEQ.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn engineering_range_and_workday_origin() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-BESSELI.json"),
        include_bytes!("fixtures/fb1-BESSELK.json"),
        include_bytes!("fixtures/fb1-DECIMAL.json"),
        include_bytes!("fixtures/fb1-IMEXP.json"),
        include_bytes!("fixtures/fb1-WORKDAY.INTL.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn depreciation_underflow_and_stored_lognormal_arguments() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-DB.json"),
        include_bytes!("fixtures/fb1-DDB.json"),
        include_bytes!("fixtures/fb1-LOGNORM.DIST.json"),
        include_bytes!("fixtures/fb1-LOGNORMDIST.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn negative_binomial_mass_uses_stored_density_arguments() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-NEGBINOMDIST.json"),
        include_bytes!("fixtures/fb1-NEGBINOM.DIST.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn randbetween_with_a_single_possible_integer() {
    check_excel_differences(&[include_bytes!("fixtures/fb1-RANDBETWEEN.json")]);
}

fn check_excel_differences(fixtures: &[&[u8]]) {
    for data in fixtures {
        assert_eq!(excel_differences(data).1, Vec::<String>::new());
    }
}

/// The number of rows of a fixture, and each one whose answer is not Excel's.
fn excel_differences(data: &[u8]) -> (usize, Vec<String>) {
    let set = WitnessSet::decode(data).unwrap();
    assert!(!set.witnesses.is_empty());
    let differences = set.witnesses.iter().filter_map(|row| {
        let source = set.readings.iter().find(|r| r.id == row.reading).unwrap();
        let actual = witness_call::calculate(&set.function, &row.args, row.result_index, source.invocation.as_ref(), true);
        (actual != row.expected).then(|| format!("{}: {actual:?}, Excel {:?}", row.id, row.expected))
    });
    (set.witnesses.len(), differences.collect())
}

/// Dotted A1 ranges and R1C1 suffixes in ADDRESS sheet names.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn address_quotes_dotted_references() {
    check_excel_differences(&[include_bytes!("fixtures/fb1-ADDRESS.json").as_slice()]);
}

/// Fresh differences on the two sides of a binary64 midpoint in the final sum.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn atan2_and_atanh_store_the_pc64_sum() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-ATAN2.json").as_slice(),
        include_bytes!("fixtures/fb1-ATANH.json").as_slice(),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn roundup_compares_the_wider_store_to_the_truncation() {
    check_excel_differences(&[include_bytes!("fixtures/fb1-ROUNDUP.json").as_slice()]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn poisson_mass_and_tail_reject_overflowing_deviance_denominator() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-POISSON.json").as_slice(),
        include_bytes!("fixtures/fb1-POISSON.DIST.json").as_slice(),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chi_square_tails_use_stored_ratios_between_temme_terms() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-CHISQ.DIST.json"),
        include_bytes!("fixtures/fb1-CHISQ.DIST.RT.json"),
        include_bytes!("fixtures/fb1-CHIDIST.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn xirr_later_flow_sum_and_bisection_endpoints() {
    check_excel_differences(&[include_bytes!("fixtures/fb1-XIRR.json").as_slice()]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn regex_unicode_letter_classes() {
    check_excel_differences(&[
        include_bytes!("fixtures/fb1-REGEXTEST.json"),
        include_bytes!("fixtures/fb1-REGEXEXTRACT.json"),
        include_bytes!("fixtures/fb1-REGEXREPLACE.json"),
    ]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn match_with_one_mode_in_an_array() {
    check_excel_differences(&[include_bytes!("fixtures/fb1-MATCH.json")]);
}
