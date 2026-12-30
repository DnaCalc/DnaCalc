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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::domain::DomainSpec;
    use crate::fuzz::smart::case::{Case, rows};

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
