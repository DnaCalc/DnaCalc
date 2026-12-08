//! The portfolio classifier against its reference (`tests/fixtures/portfolio/golden.json`, written
//! by `classify.py`): kinds, strata, result classes, BINOM.DIST's regime cells and the measures of
//! three pinned witness sets; and the axes language's refusals.

use calc_verdict::portfolio::{self, Axes, Form, Row};
use calc_verdict::value::CalcValue;
use calc_verdict::{WitnessSet, decode_argument, decode_formed_argument, decode_result};
use serde_json::Value;

const GOLDEN: &[u8] = include_bytes!("fixtures/portfolio/golden.json");
const BINOM_DIST_AXES: &[u8] =
    include_bytes!("../../../crates/calc-func/tests/canaries/BINOM.DIST.axes.json");
const SUM_AXES: &[u8] = include_bytes!("../../../crates/calc-func/tests/canaries/SUM.axes.json");
const PRODUCT_AXES: &[u8] =
    include_bytes!("../../../crates/calc-func/tests/canaries/PRODUCT.axes.json");
const PINNED: [(&str, &[u8]); 3] = [
    (
        "crates/calc-func/tests/witnesses/BINOM.DIST.json",
        include_bytes!("../../../crates/calc-func/tests/witnesses/BINOM.DIST.json"),
    ),
    (
        "crates/calc-func/tests/witnesses/ISEVEN.json",
        include_bytes!("../../../crates/calc-func/tests/witnesses/ISEVEN.json"),
    ),
    (
        "crates/calc-func/tests/witnesses/SIN.json",
        include_bytes!("../../../crates/calc-func/tests/witnesses/SIN.json"),
    ),
];

fn golden() -> Value {
    serde_json::from_slice(GOLDEN).unwrap()
}

fn value(node: &Value) -> CalcValue {
    portfolio::typed_value(node).unwrap_or_else(|e| panic!("{node}: {e}"))
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn kinds_strata_and_result_classes_match_the_reference() {
    let g = golden();
    assert_eq!(g["classifier"], portfolio::CLASSIFIER);
    for case in g["kinds"].as_array().unwrap() {
        assert_eq!(
            portfolio::kind(&value(&case["value"]), Form::Cell),
            case["kind"],
            "{}",
            case["value"]
        );
    }
    for case in g["strata"].as_array().unwrap() {
        let bits = u64::from_str_radix(case["number"].as_str().unwrap(), 16).unwrap();
        assert_eq!(
            portfolio::stratum(f64::from_bits(bits)),
            case["stratum"],
            "{bits:016x}"
        );
    }
    for case in g["results"].as_array().unwrap() {
        assert_eq!(
            portfolio::result_class(&value(&case["value"])),
            case["class"],
            "{}",
            case["value"]
        );
    }
    let literal = portfolio::kind(&CalcValue::number(1.0), Form::Literal);
    assert_eq!(literal, "number@literal");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn binom_dist_regime_cells_match_the_reference() {
    let g = golden();
    let axes = Axes::decode(BINOM_DIST_AXES).unwrap();
    assert_eq!(axes.function(), "BINOM.DIST");
    assert_eq!(
        axes.declared_cells().len() as u64,
        g["axes"]["declared"].as_u64().unwrap()
    );
    assert_eq!(g["axes"]["cells"], 576);
    for case in g["cells"].as_array().unwrap() {
        let args: Vec<CalcValue> = case["args"].as_array().unwrap().iter().map(value).collect();
        let cell = axes.cell(&args).unwrap();
        let want: Option<Vec<String>> = case["cell"]
            .as_array()
            .map(|c| c.iter().map(|s| s.as_str().unwrap().to_owned()).collect());
        assert_eq!(cell, want, "{}", case["args"]);
    }
}

/// A variadic file with both forms (SUM's axes): the positions of a row, its cell from `count`,
/// `total`, `least`, `greatest` and `largest`, the literal kinds, and a measure, as the reference.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn variadic_cells_and_literal_forms_match_the_reference() {
    let g = &golden()["variadic"];
    let axes = Axes::decode(SUM_AXES).unwrap();
    assert!(axes.variadic() && axes.literal_forms());
    assert_eq!(axes.declared_cells().len() as u64, g["declared"].as_u64().unwrap());
    for case in g["literal_kinds"].as_array().unwrap() {
        assert_eq!(
            portfolio::kind(&value(&case["value"]), Form::Literal),
            case["kind"],
            "{}",
            case["value"]
        );
    }
    let form = |f: &Value| match f.as_str() {
        Some("literal") => Form::Literal,
        _ => Form::Cell,
    };
    let mut rows = Vec::new();
    for case in g["rows"].as_array().unwrap() {
        let args: Vec<CalcValue> = case["args"].as_array().unwrap().iter().map(value).collect();
        let forms: Option<Vec<Form>> = case["forms"].as_array().map(|f| f.iter().map(form).collect());
        let want: Option<Vec<String>> = case["cell"]
            .as_array()
            .map(|c| c.iter().map(|s| s.as_str().unwrap().to_owned()).collect());
        assert_eq!(axes.cell(&args).unwrap(), want, "{}", case["args"]);
        let positions: Vec<usize> = case["positions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_u64().unwrap() as usize)
            .collect();
        let (projected, pforms) = axes.project(&args, forms.as_deref());
        let expect: Vec<CalcValue> = positions.iter().map(|i| args[*i].clone()).collect();
        assert_eq!(projected.len(), expect.len(), "{}", case["args"]);
        assert_eq!(pforms.map(|f| f.len()), forms.map(|_| positions.len()));
        rows.push((args, case["forms"].clone()));
    }
    let decoded: Vec<(Vec<CalcValue>, Option<Vec<Form>>)> = rows
        .into_iter()
        .map(|(args, f)| (args, f.as_array().map(|f| f.iter().map(form).collect())))
        .collect();
    let zero = CalcValue::number(0.0);
    let range = portfolio::measure(
        decoded.iter().map(|(args, forms)| Row {
            args,
            forms: forms.as_deref(),
            result: &zero,
        }),
        Some(&axes),
    )
    .unwrap();
    let m = &g["measure"];
    let n = |key: &str| m[key].as_u64().unwrap() as usize;
    assert_eq!(
        (range.rows, range.signatures, range.typed, range.typed_declared),
        (n("rows"), n("signatures"), n("typed"), n("typed_declared"))
    );
    assert_eq!((range.strata, range.strata_declared), (n("strata"), n("strata_declared")));
    assert_eq!(range.cells, Some((n("cells"), n("cells_declared"), 0)));
    // The names product and smallest, through PRODUCT's axes.
    let products = &g["products"];
    let axes = Axes::decode(PRODUCT_AXES).unwrap();
    assert_eq!(axes.declared_cells().len() as u64, products["declared"].as_u64().unwrap());
    for case in products["rows"].as_array().unwrap() {
        let args: Vec<CalcValue> = case["args"].as_array().unwrap().iter().map(value).collect();
        let want: Option<Vec<String>> = case["cell"]
            .as_array()
            .map(|c| c.iter().map(|s| s.as_str().unwrap().to_owned()).collect());
        assert_eq!(axes.cell(&args).unwrap(), want, "{}", case["args"]);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn pinned_set_measures_match_the_reference() {
    let g = golden();
    let axes = Axes::decode(BINOM_DIST_AXES).unwrap();
    for case in g["measures"].as_array().unwrap() {
        let path = case["path"].as_str().unwrap();
        let bytes = PINNED.iter().find(|(p, _)| *p == path).unwrap().1;
        let set = WitnessSet::decode(bytes).unwrap();
        let rows: Vec<(Vec<CalcValue>, CalcValue)> = set
            .witnesses
            .iter()
            .map(|w| {
                let args = w
                    .args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| decode_argument(a, &format!("{}[{i}]", w.id)).unwrap())
                    .collect();
                (args, decode_result(&w.expected).unwrap())
            })
            .collect();
        let use_axes = case["axes"].is_string().then_some(&axes);
        let range = portfolio::measure(
            rows.iter().map(|(args, result)| Row {
                args,
                forms: None,
                result,
            }),
            use_axes,
        )
        .unwrap();
        let m = &case["measure"];
        let n = |key: &str| m[key].as_u64().unwrap() as usize;
        assert_eq!(range.rows, n("rows"), "{path}");
        assert_eq!(range.signatures, n("signatures"), "{path}");
        assert_eq!(
            (range.typed, range.typed_declared),
            (n("typed"), n("typed_declared")),
            "{path}"
        );
        assert_eq!(
            (range.strata, range.strata_declared),
            (n("strata"), n("strata_declared")),
            "{path}"
        );
        let results: Vec<&str> = m["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap())
            .collect();
        assert_eq!(
            range.results.iter().map(String::as_str).collect::<Vec<_>>(),
            results,
            "{path}"
        );
        let cells = m
            .get("cells")
            .map(|_| (n("cells"), n("cells_declared"), n("cells_outside_declared")));
        assert_eq!(range.cells, cells, "{path}");
    }
}

fn axes_with(condition: &str) -> String {
    format!(
        r#"{{"format": "dnacalc-axes/1", "function": "F", "arity": 1, "inputs": ["number"],
            "axes": [{{"name": "x", "strata": [["s", "{condition}"], ["rest", "true"]]}}]}}"#
    )
}

fn stratum_of(condition: &str, x: f64) -> Result<String, String> {
    let axes = Axes::decode(axes_with(condition).as_bytes())?;
    Ok(axes.cell(&[CalcValue::number(x)])?.unwrap().remove(0))
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_axes_language_holds_its_grammar_and_refuses_the_rest() {
    // Precedence, short circuit, min and max of several, exact pow2 down to the least subnormal.
    assert_eq!(
        stratum_of("not a1 < 2 or 3 >= 3 and -2 * -3 == 6", 1.0).unwrap(),
        "s"
    );
    assert_eq!(stratum_of("true or 1 / 0 == 1", 1.0).unwrap(), "s");
    assert_eq!(
        stratum_of(
            "min(3, 1, 2) == 1 and max(3, 1, 2) == 3 and abs(-2) == 2",
            1.0
        )
        .unwrap(),
        "s"
    );
    assert_eq!(
        stratum_of("pow2(-1074) * pow2(1023) == pow2(-51)", 1.0).unwrap(),
        "s"
    );
    assert_eq!(
        stratum_of("floor(a1) == 2 and sqrt(a1) > 1.5", 2.5).unwrap(),
        "s"
    );
    assert_eq!(stratum_of(".5e1 == 5 and 1. == 1", 0.0).unwrap(), "s");
    // Refusals, at decoding or at evaluation, never a stratum.
    for bad in [
        "1 < 2 < 3",
        "a1 +",
        "true + 1",
        "0x10 > 1",
        "1_0 > 1",
        "not 1",
        "floor(1, 2) > 0",
        "min(1) > 0",
        "sqrt(-1) > 0",
        "pow2(0.5) > 0",
        "pow2(1024) > 0",
        "1 / 0 > 0",
        "1 / -0 > 0",
        "b > 0",
        "a1 # 1",
        "a1",
    ] {
        assert!(stratum_of(bad, 1.0).is_err(), "{bad} was accepted");
    }
    let unknown = r#"{"format": "dnacalc-axes/1", "function": "F", "arity": 1, "inputs": ["number"],
        "axes": [{"name": "x", "strata": [["rest", "true"]]}],
        "unreachable": [{"where": {"x": "nowhere"}, "reason": "-"}]}"#;
    assert!(Axes::decode(unknown.as_bytes()).is_err());
}

/// The version 2 vector `golden.py` writes with `witness_set.py`'s ids: calc-verdict recomputes
/// every id, writes the file back byte for byte, and measures what the Python reader measures.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_version_2_vector_decodes_with_its_ids_and_writes_back_unchanged() {
    let bytes: &[u8] = include_bytes!("fixtures/portfolio/witness-set-2.vector.jsonl");
    let set = WitnessSet::decode(bytes).unwrap();
    assert_eq!(set.function, "FORMAT.VECTOR");
    assert_eq!(set.witnesses.len(), 5);
    assert_eq!(set.encode_v2().unwrap().as_bytes(), bytes);
    let rows: Vec<(Vec<CalcValue>, Option<Vec<Form>>, CalcValue)> = set
        .witnesses
        .iter()
        .map(|w| {
            let args = w
                .args
                .iter()
                .map(|a| decode_formed_argument(a, &w.id).unwrap().0)
                .collect();
            let forms = calc_verdict::token_forms(&w.args, &w.id).unwrap();
            assert_eq!(forms, w.v2.as_ref().and_then(|v| v.forms.clone()));
            (args, forms, decode_result(&w.expected).unwrap())
        })
        .collect();
    let range = portfolio::measure(
        rows.iter().map(|(args, forms, result)| Row {
            args,
            forms: forms.as_deref(),
            result,
        }),
        None,
    )
    .unwrap();
    // As `python3 witness_set.py witness-set-2.vector.jsonl` reports them.
    assert_eq!(
        (
            range.rows,
            range.signatures,
            range.typed,
            range.typed_declared,
            range.strata,
            range.strata_declared
        ),
        (5, 4, 9, 510, 1, 54)
    );
}

/// The declared items the canary selector lists as holes count what `measure` declares.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn declared_items_count_as_the_measure_declares() {
    assert_eq!(portfolio::declared_typed(4, false).len(), 968);
    assert_eq!(portfolio::declared_typed(3, false).len(), 510);
    // A literal is never blank or missing: 12 kinds in a cell and 10 written in the formula.
    assert_eq!(portfolio::declared_typed(1, true).len(), 22 + 14);
    assert_eq!(portfolio::declared_strata(4).len(), 72);
    let one = CalcValue::number(1.0);
    let items = portfolio::typed_items(&[one.clone(), CalcValue::missing()], None);
    assert_eq!(
        items,
        ["kind 0 number", "pair 0 number 1 missing", "kind 1 missing"]
    );
    assert_eq!(portfolio::strata_items(&[one]), ["stratum 0 pos/one"]);
    let declared = portfolio::declared_typed(2, false);
    assert!(items.iter().all(|i| declared.contains(i)));
}
