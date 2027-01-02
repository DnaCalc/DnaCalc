//! Ranges of the kinds lookups, criteria and statistics go wrong on: ascending numbers with runs of the same
//! one, descending numbers, all kinds of values mixed, sorted text, neighbouring doubles, blanks between, text
//! with wildcards or digits. What is looked for is taken from the range, or stands just beside one of its values.

use super::ordinary;
use crate::fuzz::hints::HintArgKind;
use crate::fuzz::rng::{Rng, hex_f64, parse_hex_bits, step_ulps};
use crate::fuzz::spec_gen::{GenericArgSpec, MergedSpec};
use serde_json::{Value, json};

pub const KINDS: &[&str] = &["rising", "falling", "mixed", "words", "neighbours", "sparse", "wildcards"];

/// Numbers at which doubles get wider apart, or that decimals do not meet.
const EDGES: &[f64] = &[0.1, 0.2, 0.3, 1.0, 1e15, 9_007_199_254_740_992.0, 123.456, 1e-10];

fn holds_cells(arg: &GenericArgSpec) -> bool {
    arg.is_reference_only() || matches!(arg.kind, HintArgKind::Array | HintArgKind::Reference)
}

pub fn takes_blocks(spec: &MergedSpec) -> bool {
    spec.args.iter().any(holds_cells)
}

/// A number as a person types it, of up to three decimals.
fn figure(rng: &mut Rng) -> f64 {
    let places = rng.gen_i64_inclusive(0, 3) as i32;
    rng.gen_i64_inclusive(-20_000, 200_000) as f64 / 10_f64.powi(places)
}

fn cell(kind: &str, rng: &mut Rng) -> Value {
    match kind {
        "mixed" => match rng.gen_range(10) {
            0..=4 => hex_f64(figure(rng)),
            5 => Value::Null,
            6 => json!(*rng.pick(&["a", "abc", "B", "1", "2.5", "x y", "TRUE", "-", ""])),
            7 => json!(rng.chance(0.5)),
            8 => json!({"error": *rng.pick(&["NA", "Div0", "Value", "Num"])}),
            _ => hex_f64(rng.gen_i64_inclusive(-5, 5) as f64),
        },
        "words" => (0..=rng.gen_range(3)).map(|_| *rng.pick(&["a", "B", "b", "c", "D", "e"])).collect::<String>().into(),
        "neighbours" => {
            let edge = *rng.pick(EDGES);
            hex_f64(step_ulps(edge, rng.gen_i64_inclusive(-3, 3), true).unwrap_or(edge))
        }
        "sparse" if rng.chance(0.6) => Value::Null,
        "wildcards" => json!(*rng.pick(&["a*", "?b", "~", "a~*", "10", "9", "1e3", "abc", "ABC", "a b", "ab"])),
        _ => hex_f64(figure(rng)),
    }
}

fn column(kind: &str, height: usize, rng: &mut Rng) -> Vec<Value> {
    let mut out: Vec<Value> = (0..height).map(|_| cell(kind, rng)).collect();
    let runs = matches!(kind, "rising" | "falling" | "words");
    for i in 1..height {
        if runs && rng.chance(0.2) {
            out[i] = out[i - 1].clone();
        }
    }
    let number = |v: &Value| parse_hex_bits(v).map_or(0.0, f64::from_bits);
    match kind {
        "rising" => out.sort_by(|a, b| number(a).total_cmp(&number(b))),
        "falling" => out.sort_by(|a, b| number(b).total_cmp(&number(a))),
        "words" => out.sort_by_key(|v| v.as_str().unwrap_or("").to_lowercase()),
        _ => {}
    }
    out
}

/// A value to look for: one of the range's, one beside it, or one that is not there.
fn sought(held: &Value, rng: &mut Rng) -> Value {
    if rng.chance(0.5) {
        return held.clone();
    }
    if let Some(value) = parse_hex_bits(held).map(f64::from_bits) {
        let beside = match rng.gen_range(4) {
            0 => step_ulps(value, *rng.pick(&[-1, 1]), true).unwrap_or(value),
            1 => *rng.pick(&[-1e6, 1e6, 0.0]),
            _ => value + *rng.pick(&[0.0005, -0.0005, 0.5, -0.5]),
        };
        return hex_f64(beside);
    }
    match held.as_str() {
        Some(text) => format!("{text}{}", rng.pick(&["*", "?", "a", "~"])).into(),
        None => rng.pick(&[json!(true), json!(""), json!("1"), json!("b*"), json!("?")]).clone(),
    }
}

/// An everyday call whose ranges hold cells of `kind`: the first column all, further ones often another kind.
pub fn arguments(spec: &MergedSpec, kind: &str, rng: &mut Rng) -> Vec<Value> {
    let mut out = ordinary::arguments(spec, rng);
    let height = *rng.pick(&[1, 2, 3, 5, 8, 13, 24, 40, 60]);
    let mut first: Option<Vec<Value>> = None;
    // MAP repeats one parameter for further arrays and the final function.
    // Give its actual ranges a common height and leave the function alone.
    let map = spec.function == "MAP";
    for (arg, value) in spec.args.iter().zip(out.iter_mut()) {
        let range = if map { value.get("range").is_some() } else { holds_cells(arg) };
        if !range {
            continue;
        }
        // A series with runs or gaps becomes the top row of HLOOKUP.
        let horizontal = spec.function == "HLOOKUP";
        let axis = if horizontal { &value["range"] } else { &value["range"][0] };
        let width = axis.as_array().map_or(1, Vec::len).min(6);
        let along = !horizontal && value["range"].as_array().is_some_and(|rows| rows.len() == 1);
        let columns: Vec<_> = (0..if along { 1 } else { width })
            .map(|at| {
                let other = (at > 0 || first.is_some()) && rng.chance(0.5);
                column(if other { *rng.pick(KINDS) } else { kind }, height, rng)
            })
            .collect();
        first.get_or_insert_with(|| columns[0].clone());
        *value = if horizontal {
            json!({"range": columns})
        } else if along && !arg.name.to_ascii_lowercase().contains("table") {
            json!({"range": [columns[0]]})
        } else {
            json!({"range": (0..height).map(|r| columns.iter().map(|c| &c[r]).collect::<Vec<_>>()).collect::<Vec<_>>()})
        };
    }
    if map {
        return out;
    }
    let Some(first) = first else { return out };
    for (arg, value) in spec.args.iter().zip(out.iter_mut()).filter(|(arg, _)| !holds_cells(arg)) {
        let criteria = arg.semantic_tag == "criteria";
        if (criteria || arg.semantic_tag == "any" || arg.name.to_ascii_lowercase().contains("lookup")) && rng.chance(0.8) {
            *value = sought(rng.pick(&first), rng);
            if criteria
                && rng.chance(0.4)
                && let Some(number) = parse_hex_bits(value).map(f64::from_bits)
            {
                *value = format!("{}{number}", rng.pick(&[">", ">=", "<", "<=", "<>", "="])).into();
            }
        }
    }
    out
}

/// Counts and options that can also be read from a row or column of cells.
pub fn reshape_settings(function: &str) -> Option<&'static [i32]> {
    Some(match function {
        "TOCOL" | "TOROW" => &[0, 1, 2, 3],
        "TAKE" => &[1, -1, 2, -2],
        "DROP" => &[0, 1, -1],
        "WRAPROWS" | "WRAPCOLS" => &[1, 2, 3],
        _ => return None,
    })
}

/// A blank from the fallback can give an error at every setting. A single
/// setting would hide the difference between one error and a whole spill.
pub fn selected_with_settings(settings: &[i32], rng: &mut Rng) -> Vec<Value> {
    let length = *rng.pick(&[1, 1, 2, 3, 5]);
    let mut entries: Vec<_> = (0..length).map(|_| hex_f64(rng.gen_i64_inclusive(1, 50) as f64)).collect();
    entries[rng.gen_range(length)] = Value::Null;
    let mut source = ordinary::records(vec![entries], false);
    source["via"] = json!(rng.pick(&["IFNA", "IFERROR"]));
    let choices = (0..(2 + rng.gen_range(3))).map(|_| hex_f64(f64::from(*rng.pick(settings)))).collect();
    vec![source, ordinary::records(vec![choices], rng.chance(0.5))]
}

fn forecasts(function: &str) -> bool {
    matches!(function, "FORECAST" | "FORECAST.LINEAR")
}

fn reads_pair(function: &str) -> bool {
    function == "FREQUENCY" || super::fitting::paired_series(function) || forecasts(function)
}

pub(super) fn selects_result(function: &str) -> bool {
    matches!(function, "IFS" | "SWITCH")
}

/// Put an empty cell in the result the condition actually selects. ISBLANK
/// can distinguish a blank from zero before both look like zero on the sheet.
fn selected_result(function: &str, rng: &mut Rng) -> Vec<Value> {
    let first = rng.chance(0.5);
    let blank = json!({"range": [[null]], "via": rng.pick(&["IFNA", "IFERROR"]), "check_blank": true});
    let other = hex_f64(rng.gen_i64_inclusive(1, 100) as f64);
    let (a, b) = if first { (blank, other) } else { (other, blank) };
    if function == "IFS" {
        vec![json!(first), a, json!(true), b]
    } else {
        vec![hex_f64(if first { 1.0 } else { 2.0 }), hex_f64(1.0), a, b]
    }
}

/// Read a selected range before the worksheet can turn its blanks into zeros.
/// The same cells also work in an ordinary question with `via` removed.
pub fn reads_selected(function: &str) -> bool {
    matches!(function,
        "AVERAGE" | "COUNT" | "COUNTA" | "MAX" | "MIN" | "MEDIAN" | "PRODUCT" | "SUM" | "SUMSQ" |
        "STDEV.S" | "VAR.S" | "ISBLANK" | "COUNTBLANK" | "ROWS" | "COLUMNS" | "TOCOL" | "TOROW" | "HSTACK" | "VSTACK")
        || reads_pair(function) || selects_result(function)
}

pub fn selected(function: &str, rng: &mut Rng) -> Vec<Value> {
    if selects_result(function) {
        return selected_result(function, rng);
    }
    let paired = reads_pair(function);
    if paired && rng.chance(0.125) {
        // A fallback can pass a blank value where a direct reference would
        // pass an empty cell. An error on the other side reveals which wins.
        let blank = json!({"range": [[null]], "via": rng.pick(&["IFNA", "IFERROR"])});
        let error = json!({"error": rng.pick(&["NA", "Div0", "Num", "Ref"])});
        if forecasts(function) {
            // The target takes one value. Try text or another blank before
            // the error, which can be entered directly or read from a cell.
            let target = if rng.chance(0.5) { blank.clone() } else { json!(rng.pick(&["pending", "Q1", "12"])) };
            return vec![target, error, blank];
        }
        let error = json!({"range": [[error]]});
        return if rng.chance(0.5) { vec![error, blank] } else { vec![blank, error] };
    }
    // A zero among positive numbers leaves MAX unchanged. SUM and SUMSQ
    // need a number stored as text, which a reader can count or skip.
    let text = matches!(function, "SUM" | "SUMSQ");
    let union = matches!(function, "HSTACK" | "VSTACK")
        || matches!(function, "TOCOL" | "TOROW") && rng.chance(0.25);
    let height = if union {
        2 + rng.gen_range(3)
    } else if text && rng.chance(0.7) {
        1
    } else if paired {
        // Most lists still give STEYX enough observations after skipping a row.
        1 + rng.gen_range(12)
    } else {
        *rng.pick(&[1, 2, 3, 4, 6])
    };
    let width = if union {
        2 + rng.gen_range(3)
    } else if function == "COLUMNS" || (height > 1 && !paired && rng.chance(0.3)) {
        2
    } else {
        1
    };
    let sign = if function == "MAX" { -1.0 } else { 1.0 };
    let numbers = |height, rng: &mut Rng| {
        let rows: Vec<Vec<_>> = (0..height)
            .map(|_| (0..width).map(|_| hex_f64(sign * rng.gen_i64_inclusive(1, 50) as f64)).collect())
            .collect();
        json!({"range": rows})
    };
    let mut selected = numbers(height, rng);
    let labels = union && rng.chance(0.5);
    if labels {
        for row in 0..height {
            selected["range"][row][0] = json!(rng.pick(ordinary::WORDS));
        }
    }
    let row = rng.gen_range(height);
    let first = usize::from(labels);
    let col = first + rng.gen_range(width - first);
    selected["range"][row][col] = if text {
        rng.gen_i64_inclusive(1, 50).to_string().into()
    } else if rng.chance(0.8) {
        Value::Null
    } else {
        hex_f64(0.0)
    };
    // COUNTBLANK requires a reference. Excel rejects an IFNA or IFERROR fallback on entry.
    let ways: &[&str] = if function == "COUNTBLANK" { &["IF", "CHOOSE"] } else { &["IF", "CHOOSE", "IFNA", "IFERROR"] };
    selected["via"] = if union { json!("UNION") } else { json!(rng.pick(ways)) };
    if union && function == "TOROW" {
        // Read by column across the split between rows.
        return vec![selected, hex_f64(1.0), json!(true)];
    }
    if matches!(function, "TOROW" | "TOCOL") {
        // Ignore blanks so a zero left in their place changes the spill.
        return vec![selected, hex_f64(1.0)];
    }
    if !paired {
        return vec![selected];
    }
    let other = numbers(if function == "FREQUENCY" { 3 } else { height }, rng);
    let mut pair = if rng.chance(0.5) { vec![selected, other] } else { vec![other, selected] };
    if forecasts(function) {
        pair.insert(0, hex_f64(rng.gen_i64_inclusive(1, 50) as f64));
    }
    pair
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::domain::DomainSpec;
    use crate::fuzz::smart::case::{Case, rows};

    #[test]
    fn a_selected_range_keeps_its_blanks_and_branch_on_the_sheet_and_after_a_cut() {
        use crate::fuzz::smart::{excel, explore, shrink, visit};
        use smart_fuzz::shrink::Reduce;
        let settings = excel::usual_settings();
        let context = excel::invocation(&settings);
        let mut case = Case {
            function: "COUNT".into(),
            args: vec![json!({"range": [[null], [hex_f64(4.0)], [hex_f64(8.0)]], "via": "IFNA"})],
            typed: 1,
            edge: false,
        };
        let mut cells = serde_json::Map::new();
        assert_eq!(case.place("D!", 71, &mut cells).unwrap(), "=COUNT(IFNA(#N/A,D!B71:B73))");
        assert!(!cells.contains_key("B71"));
        assert_eq!(cells["B72"], hex_f64(4.0));
        let spec = DomainSpec::for_function("COUNT").unwrap();
        let simpler = shrink::Simpler { spec: &spec.merged };
        let cut = simpler.apply(&case, &shrink::Cut::Lines { first: 2, count: 1 }).unwrap();
        assert_eq!(cut.alone().unwrap().1, "=COUNT(IFNA(#N/A,B1:B2))");
        assert_eq!(explore::look(&cut, &context).answer, excel::ours(&[cut], &settings)[0]["value"]);
        let input = json!({"via":"IFNA", "range":[[hex_f64(4.0)]]});
        let changed = crate::fuzz::domain::mutate_case(&spec, &[input], &mut Rng::from_seed(7));
        assert_eq!(changed[0]["via"], "IFNA");
        case.args[0]["via"] = json!("OTHER");
        assert!(visit::held_back(&case).is_some());
        case.args[0] = json!({"via":"IF", "range":vec![vec![Value::Null]; 65]});
        assert!(visit::held_back(&case).is_some());
        case.args[0] = json!({"via":"IF", "range":[[null]]});
        case.function = "SEQUENCE".into();
        assert!(visit::held_back(&case).is_some());

        let mut rng = Rng::from_seed(23);
        for function in ["COUNT", "AVERAGE", "ISBLANK", "FREQUENCY", "CORREL", "MAX", "SUM", "SUMSQ", "COUNTBLANK", "TOROW", "TOCOL"] {
            let spec = DomainSpec::for_function(function).unwrap();
            let mut both = [false; 2];
            for _ in 0..40 {
                let args = selected(function, &mut rng);
                assert!(spec.merged.is_valid_arity(args.len()));
                let at = args.iter().position(|a| a.get("via").is_some()).unwrap();
                both[at] = true;
                let cells = rows(&args[at]).unwrap();
                match function {
                    "MAX" => assert!(cells.iter().flatten().filter_map(parse_hex_bits).all(|n| f64::from_bits(n) <= 0.0)),
                    "SUM" | "SUMSQ" => assert!(cells.iter().flatten().any(|v| v.is_string() && parse_hex_bits(v).is_none())),
                    "COUNTBLANK" => assert!(matches!(args[at]["via"].as_str(), Some("IF" | "CHOOSE"))),
                    "TOROW" | "TOCOL" => assert_eq!(args[1], hex_f64(1.0)),
                    _ => {}
                }
                let case = Case { function: function.into(), args, typed: 0, edge: false };
                assert!(visit::held_back(&case).is_none(), "{}", case.shown());
            }
            assert_eq!(both, [true, matches!(function, "FREQUENCY" | "CORREL")]);
        }
    }

    #[test]
    fn splitting_a_range_can_change_the_scan_order_or_pad_a_stack() {
        use crate::fuzz::smart::{excel, explore, visit};
        let mut rng = Rng::from_seed(103);
        let settings = excel::usual_settings();
        let context = excel::invocation(&settings);
        for function in ["TOCOL", "TOROW", "VSTACK", "HSTACK"] {
            let args = (0..64).map(|_| selected(function, &mut rng)).find(|a| a[0]["via"] == "UNION").unwrap();
            let mut case = Case { function: function.into(), args, typed: 7, edge: false };
            assert!(visit::held_back(&case).is_none());
            let cells: Vec<Vec<_>> = (0..3).map(|r| (1..=3).map(|c| hex_f64(f64::from(3 * r + c))).collect()).collect();
            case.args[0]["range"] = json!(cells);
            let formula = case.place("D!", 71, &mut serde_json::Map::new()).unwrap();
            let areas = match function {
                "VSTACK" | "TOCOL" => "(D!B71:B73,D!C71:D73)",
                _ => "(D!B71:D71,D!B72:D73)",
            };
            assert!(formula.contains(areas), "{formula}");
            assert!(explore::look(&case, &context).answer.starts_with("array:"));
            let answer = excel::ours(&[case.clone()], &settings);
            let spill = &answer[0]["spill"];
            match function {
                "TOCOL" => assert_eq!(spill[1][0], hex_f64(4.0)),
                "TOROW" => assert_eq!(spill[0][4], hex_f64(7.0)),
                "VSTACK" => assert_eq!(spill[0][1], "error:NA"),
                _ => assert_eq!(spill[1][0], "error:NA"),
            }
            case.args[0]["range"] = json!([[hex_f64(1.0)]]);
            assert!(visit::held_back(&case).is_some());
        }
    }

    #[test]
    fn a_blank_check_stays_around_both_the_direct_and_the_selected_result() {
        use crate::fuzz::smart::{excel, explore, make::{Maker, Taught}, visit};
        let settings = excel::usual_settings();
        let context = excel::invocation(&settings);
        for function in ["IFS", "SWITCH"] {
            let spec = DomainSpec::for_function(function).unwrap();
            let taught = Taught::new();
            let maker = Maker { spec: &spec, designed: &[], constants: Vec::new(), taught: &taught };
            assert!(!maker.arms().iter().any(|arm| arm.starts_with("branch/")));
            let mut explorer = explore::Explorer::new(maker, &context, 661);
            let cases: Vec<_> = explorer.choose(128).into_iter()
                .filter(|c| c.arm.starts_with("branch/")).map(|c| c.case).collect();
            let answers = excel::ours(&cases, &settings);
            let mut positions = [false; 2];
            assert!(cases.len().is_multiple_of(2));
            for (pair, results) in cases.chunks_exact(2).zip(answers.chunks_exact(2)) {
                let at = pair[1].args.iter().position(|a| a.get("via").is_some()).unwrap();
                positions[usize::from(at + 1 == pair[1].args.len())] = true;
                assert!(pair[0].args[at].get("via").is_none());
                assert_eq!(pair[0].alone().unwrap().0, pair[1].alone().unwrap().0);
                for (case, result) in pair.iter().zip(results) {
                    assert!(visit::held_back(case).is_none());
                    assert!(case.alone().unwrap().1.starts_with(&format!("=ISBLANK({function}(")));
                    assert_eq!(result["value"], explore::look(case, &context).answer);
                }
                assert_eq!(results[0]["value"], "logical:True");
                if function == "IFS" {
                    assert_eq!(results[1]["value"], "logical:False");
                }
            }
            assert_eq!(positions, [true, true], "{function}");
        }
    }

    #[test]
    fn forecasts_try_a_target_before_a_sample_error_and_a_blank() {
        use crate::fuzz::smart::{excel, explore, make::{Maker, Taught}, visit};
        let settings = excel::usual_settings();
        let context = excel::invocation(&settings);
        let mut rng = Rng::from_seed(211);
        for function in ["FORECAST", "FORECAST.LINEAR"] {
            let spec = DomainSpec::for_function(function).unwrap();
            let taught = Taught::new();
            let maker = Maker { spec: &spec, designed: &[], constants: Vec::new(), taught: &taught };
            let arm = maker.arms().into_iter().find(|a| a.starts_with("branch/range/")).unwrap();
            let (mut series, mut between_blanks, mut after_text) = (false, false, false);
            for _ in 0..256 {
                let case = maker.make(&arm, None, &mut rng).unwrap();
                assert_eq!(case.args.len(), 3);
                assert!(visit::held_back(&case).is_none());
                if case.args[1].get("error").is_none() {
                    series |= parse_hex_bits(&case.args[0]).is_some() && case.has_branch();
                    continue;
                }
                let (cells, formula) = case.alone().unwrap();
                assert!(formula.contains("(#N/A,"), "{formula}");
                if case.args[0].get("via").is_some() {
                    assert_eq!(formula.matches("(#N/A,").count(), 2);
                    between_blanks |= cells.is_empty();
                } else if matches!(case.args[0].as_str(), Some("pending" | "Q1")) {
                    after_text |= cells.values().any(|v| v.as_str().unwrap().starts_with("=#"));
                }
                let answers = excel::ours(std::slice::from_ref(&case), &settings);
                assert_eq!(answers[0]["value"], explore::look(&case, &context).answer);
            }
            assert!(series && between_blanks && after_text, "{function}");
        }
    }

    #[test]
    fn paired_readers_get_a_blank_fallback_on_either_side_of_an_error_cell() {
        use crate::fuzz::smart::{excel, visit};
        let mut rng = Rng::from_seed(827);
        for function in ["CORREL", "FREQUENCY", "PEARSON", "SUMXMY2", "COVARIANCE.P", "INTERCEPT"] {
            assert!(reads_selected(function));
            let mut orders = [false; 2];
            let mut long_series = false;
            let mut cases = Vec::new();
            for _ in 0..128 {
                let args = selected(function, &mut rng);
                long_series |= args.iter().any(|a| a["range"].as_array().unwrap().len() > 6);
                let Some(at) = args.iter().position(|arg| arg["range"][0][0].get("error").is_some()) else { continue };
                orders[at] = true;
                let case = Case { function: function.into(), args, typed: 3, edge: false };
                assert!(visit::held_back(&case).is_none());
                let (cells, formula) = case.alone().unwrap();
                assert_eq!(cells.len(), 1);
                assert!(cells[["B1", "C1"][at]].as_str().unwrap().starts_with("=#"));
                let blank = ["C1", "B1"][at];
                assert!(formula.contains(&format!("(#N/A,{blank})")), "{formula}");
                cases.push(case);
            }
            assert_eq!(orders, [true, true], "{function}");
            assert!(long_series, "{function}");
            for answer in excel::ours(&cases, &excel::usual_settings()) {
                assert!(answer["value"].as_str().unwrap().starts_with("error:"), "{function}: {answer}");
            }
        }
    }

    #[test]
    fn a_lookup_gets_a_range_in_order_and_mostly_a_value_it_holds() {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let mut rng = Rng::from_seed(5);
        let spec = DomainSpec::for_function_with_hints("MATCH", &hints).unwrap();
        let mut held = 0;
        for _ in 0..200 {
            let args = arguments(&spec.merged, "rising", &mut rng);
            let rows = rows(&args[1]).unwrap();
            // One row can be several columns, each of its own kind.
            let cells: Vec<_> = if rows.len() == 1 { rows[0][..1].to_vec() } else { rows.iter().map(|row| row[0].clone()).collect() };
            let numbers: Vec<f64> = cells.iter().map(|v| f64::from_bits(parse_hex_bits(v).unwrap())).collect();
            assert!(numbers.is_sorted(), "{numbers:?}");
            held += usize::from(cells.contains(&args[0]));
        }
        assert!((40..180).contains(&held), "{held} of 200");
    }

    #[test]
    fn horizontal_lookups_search_across_the_top_and_return_another_row() {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let spec = DomainSpec::for_function_with_hints("HLOOKUP", &hints).unwrap();
        for ordered in [false, true] {
            let mut rng = Rng::from_seed(31);
            let mut later = 0;
            for _ in 0..200 {
                let args = if ordered { arguments(&spec.merged, "rising", &mut rng) } else { ordinary::arguments(&spec.merged, &mut rng) };
                let Some(table) = rows(&args[1]) else { continue };
                let keys = &table[0];
                if ordered {
                    let numbers = keys.iter().map(|v| f64::from_bits(parse_hex_bits(v).unwrap()));
                    assert!(numbers.is_sorted());
                }
                let row = parse_hex_bits(&args[2]).map(f64::from_bits).unwrap_or(0.0);
                if row >= 2.0 && row <= table.len() as f64 && args[0] != keys[0] && keys.contains(&args[0]) {
                    later += 1;
                }
            }
            assert!(later >= 10, "ordered {ordered}: only {later} lookups after the first key");
        }
    }

    #[test]
    fn map_pairs_ranges_and_still_tests_unequal_lengths() {
        use crate::fuzz::smart::{excel, named};
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let spec = DomainSpec::for_function_with_hints("MAP", &hints).unwrap();
        let mut rng = Rng::from_seed(37);
        let mut pairs = Vec::new();
        let mut unequal = 0;
        for kind in KINDS.iter().cycle().take(100) {
            let args = arguments(&spec.merged, kind, &mut rng);
            let shape = |a: &Value| {
                let grid = rows(a).unwrap();
                (grid.len(), grid[0].len())
            };
            let equal = shape(&args[0]) == shape(&args[1]);
            let case = Case { function: "MAP".to_owned(), args, typed: 0, edge: false };
            if named::operand(&case).is_ok() && equal {
                pairs.push(case);
            }
            let ordinary = ordinary::arguments(&spec.merged, &mut rng);
            unequal += usize::from(shape(&ordinary[0]) != shape(&ordinary[1]));
        }
        assert!(unequal > 0);
        assert!(pairs.len() >= 30, "only {} matching pairs", pairs.len());
        pairs.sort_by_key(Case::size);
        let results = excel::ours(&pairs[..24], &excel::usual_settings());
        let numeric = results.iter().filter(|r| {
            r["spill"].as_array().is_some_and(|grid| {
                grid.iter().flat_map(|row| row.as_array().unwrap()).all(|cell| parse_hex_bits(cell).is_some())
            })
        }).count();
        assert!(numeric >= 10, "only {numeric} fully numeric spills");
    }

    #[test]
    fn every_kind_gives_calls_the_functions_take() {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let mut rng = Rng::from_seed(6);
        for function in ["SUM", "SUMIFS", "XLOOKUP", "VLOOKUP", "HLOOKUP", "INDEX", "COUNTIF", "CORREL", "SUBTOTAL", "RANK.EQ"] {
            let spec = DomainSpec::for_function_with_hints(function, &hints).unwrap();
            assert!(takes_blocks(&spec.merged), "{function}");
            for kind in KINDS.iter().cycle().take(70) {
                let args = arguments(&spec.merged, kind, &mut rng);
                assert!(spec.merged.is_valid_arity(args.len()), "{function}");
                Case { function: function.to_owned(), args, typed: 0, edge: false }.alone().unwrap();
            }
        }
        assert!(!takes_blocks(&DomainSpec::for_function_with_hints("SIN", &hints).unwrap().merged));
    }
}
