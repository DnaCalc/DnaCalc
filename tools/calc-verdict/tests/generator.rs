use calc_verdict::generator::{self, Batch};
use serde_json::Value;
use std::collections::BTreeSet;

const SOURCES: &[(&str, &[u8])] = &[
    (
        "recipes/detect.gen",
        include_bytes!("fixtures/generator/recipes/detect.gen"),
    ),
    (
        "recipes/extra.gen",
        include_bytes!("fixtures/generator/recipes/extra.gen"),
    ),
    (
        "recipes/kinds.gen",
        include_bytes!("fixtures/generator/recipes/kinds.gen"),
    ),
    (
        "recipes/pilot.gen",
        include_bytes!("fixtures/generator/recipes/pilot.gen"),
    ),
    (
        "recipes/plan-3.1.gen",
        include_bytes!("fixtures/generator/recipes/plan-3.1.gen"),
    ),
    (
        "recipes/plan-appendix-a.gen",
        include_bytes!("fixtures/generator/recipes/plan-appendix-a.gen"),
    ),
];

fn fixtures(mut check: impl FnMut(&Batch, &Value)) {
    let golden: Value =
        serde_json::from_slice(include_bytes!("fixtures/generator/golden.json")).unwrap();
    let rows = golden["batches"].as_array().unwrap();
    let mut names = BTreeSet::new();
    for &(file, source) in SOURCES {
        let parsed = generator::parse(std::str::from_utf8(source).unwrap())
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        for b in parsed {
            assert!(
                names.insert(b.name.clone()),
                "duplicate fixture batch {}",
                b.name
            );
            let row = rows
                .iter()
                .find(|r| r["name"] == b.name && r["file"] == file)
                .unwrap();
            check(&b, row);
        }
    }
    assert_eq!(names.len(), 39);
    assert_eq!(rows.len(), 39);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn indexed_arguments_and_identities_match_all_reference_batches() {
    let mut vectors = 0;
    fixtures(|b, row| {
        assert_eq!(b.canonical, row["canonical"], "{}", b.name);
        assert_eq!(b.batch_id, row["batch_id"], "{}", b.name);
        assert_eq!(b.text_id, row["text_id"], "{}", b.name);
        assert_eq!(b.len(), row["len"].as_u64().unwrap(), "{}", b.name);
        assert_eq!(b.calls.len(), row["calls"].as_array().unwrap().len());
        for (c, call) in b.calls.iter().enumerate() {
            assert_eq!(call.function, row["calls"][c]["function"]);
            assert_eq!(call.run_id, row["calls"][c]["run_id"]);
        }
        for v in row["vectors"].as_array().unwrap() {
            let index = v["index"].as_u64().unwrap();
            for c in 0..b.calls.len() {
                let args = b
                    .at(index, c)
                    .unwrap()
                    .iter()
                    .map(|v| v.token())
                    .collect::<Vec<_>>();
                assert_eq!(
                    serde_json::json!(args),
                    v["args"][c],
                    "{} call {c} index {index}",
                    b.name
                );
            }
            vectors += 1;
        }
        assert!(b.at(b.len(), 0).is_err());
    });
    assert_eq!(vectors, 422);
}

#[cfg(feature = "generator-conformance")]
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn complete_indexed_streams_match_independent_reference_hashes() {
    let mut rows = 0;
    let mut invocations = 0;
    let mut templates = 0;
    fixtures(|b, row| {
        // The reviewed fixtures share an argument list across sibling functions.
        // Check that precondition before using call zero's independent stream hashes.
        let calls = row["calls"].as_array().unwrap();
        let argument_list = |i: usize| {
            calls[i]["canonical"]
                .as_str()
                .unwrap()
                .split_once('(')
                .unwrap()
                .1
        };
        for (c, call) in b.calls.iter().enumerate() {
            assert_eq!(
                argument_list(c),
                argument_list(0),
                "{} needs its own reference stream",
                call.function
            );
            let summary = b.scan(c, false).unwrap();
            assert_eq!(
                summary.first_chunk_sha256, row["chunk0_args_sha256"],
                "{} {} first chunk",
                b.name, call.function
            );
            assert_eq!(
                summary.all_args_sha256, row["all_args_sha256"],
                "{} {} entire batch",
                b.name, call.function
            );
            invocations += summary.rows;
            templates += 1;
        }
        rows += b.len();
    });
    assert_eq!(rows, 35_057_762);
    assert_eq!(templates, 55);
    assert_eq!(invocations, 63_244_238);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rejects_invalid_recipes_and_non_transportable_inputs() {
    let cases: Vec<(String, String, String)> =
        serde_json::from_slice(include_bytes!("fixtures/generator/refusals.json")).unwrap();
    assert_eq!(cases.len(), 23);
    for (name, body, _) in cases {
        let result = generator::parse(&format!("gen 1\n{body}")).and_then(|batches| {
            for b in batches {
                b.visit(0..b.len().min(32), 0, |_, _| Ok(()))?;
            }
            Ok(())
        });
        assert!(
            result.is_err(),
            "{name}: invalid recipe or arguments accepted"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn signed_zero_ragged_lengths_and_u64_sample_indices() {
    let src = "gen 1\nbatch t\nclaim c\ncall F(y)\na = list 0 -0.0\nx = distinct(a, 0)\ny = abs(x)\nspace a * x";
    let b = generator::parse(src).unwrap().remove(0);
    assert_eq!(b.len(), 3);
    let s = b.scan(0, true).unwrap();
    assert_eq!(s.distinct, Some(1));
    let src = "gen 1\nbatch t\nclaim sampled\ncall F(a)\na = list 1\nspace sample 18446744073709551615 of (a) seed 0";
    let b = generator::parse(src).unwrap().remove(0);
    assert_eq!(b.len(), u64::MAX);
    assert_eq!(
        b.at(u64::MAX - 1, 0).unwrap()[0].token(),
        "3ff0000000000000"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn text_escapes_preserve_units_and_row_fingerprints() {
    let src = r#"gen 1
batch t
claim finite
call F(s)
s = list "\uD800" "�" "\n\r\t\\" "\uD83D\uDE00" "😀" "a""b"
space s"#;
    let b = generator::parse(src).unwrap().remove(0);
    let want = [
        "t:d800",
        "t:fffd",
        "t:000a000d0009005c",
        "t:d83dde00",
        "t:d83dde00",
        "t:006100220062",
    ];
    for (i, w) in want.iter().enumerate() {
        assert_eq!(&b.at(i as u64, 0).unwrap()[0].token(), w);
    }
    assert_eq!(b.scan(0, true).unwrap().distinct, Some(5));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn each_call_counts_the_values_it_actually_receives() {
    let src = "gen 1\nbatch t\nclaim finite\ncall F(a)\ncall G(x)\na\u{a0}= ints -1..1\nx = abs(a)\nspace a";
    let batch = generator::parse(src).unwrap().remove(0);
    let original = batch.scan(0, true).unwrap();
    let absolute = batch.scan(1, true).unwrap();
    assert_eq!((original.distinct, absolute.distinct), (Some(3), Some(2)));
    assert_ne!(original.all_args_sha256, absolute.all_args_sha256);
    assert_ne!(batch.calls[0].run_id, batch.calls[1].run_id);
    assert_eq!(
        batch.canonical,
        generator::parse(&src.replace('\u{a0}', " ")).unwrap()[0].canonical
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn arithmetic_nan_has_one_identity_inside_ragged_spaces() {
    for expr in [
        "sqrt(-a)",
        "(a - a) / 0",
        "(a - a) * 0x7ff0000000000000",
        "a + 0x7ff8000000000001",
        "powi(0x7ff8000000000001, a)",
    ] {
        let src = format!(
            "gen 1
batch t/nan
claim finite
call F(y)
a = list 1
x = distinct({expr}, 0x7ff8000000000000)
z = distinct(x, 0x7ff8000000000001)
y = min(1, z)
space a * x * z"
        );
        let b = generator::parse(&src).unwrap().remove(0);
        assert_eq!(b.len(), 2, "{expr}");
        for i in 0..b.len() {
            assert_eq!(b.at(i, 0).unwrap()[0].token(), "3ff0000000000000");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn wide_integer_operands_match_the_reference_at_u64_indices() {
    let golden: Value =
        serde_json::from_slice(include_bytes!("fixtures/generator/golden-mix.json")).unwrap();
    let mut count = 0;
    for case in golden["wide_integer_inputs"].as_array().unwrap() {
        let src = case["source"].as_str().unwrap();
        let batch = generator::parse(src).unwrap().remove(0);
        assert_eq!(batch.len(), case["length"].as_u64().unwrap());
        for vector in case["vectors"].as_array().unwrap() {
            let i = vector["i"].as_u64().unwrap();
            assert_eq!(
                batch.at(i, 0).unwrap()[0].token(),
                vector["arg"],
                "index {i} in {src}"
            );
            count += 1;
        }
    }
    assert_eq!(count, 39);
    let src = "gen 1\nbatch limits/refusal\nclaim finite\ncall F(a)\na = around 2 170141183460469231731687303715884105727..170141183460469231731687303715884105727\nspace a";
    let batch = generator::parse(src).unwrap().remove(0);
    assert!(
        batch
            .at(0, 0)
            .unwrap_err()
            .contains("an ulp step leaves the finite doubles")
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn exhaustive_space_may_repeat_an_input_through_another_axis() {
    let src = "gen 1\nbatch repeated\nclaim exhaustive\ncall F(a)\na = ints 1..3\nb = ints 1..2\nspace a * b";
    let batch = generator::parse(src).unwrap().remove(0);
    let summary = batch.scan(0, true).unwrap();
    assert_eq!((summary.rows, summary.distinct), (6, Some(3)));
}
