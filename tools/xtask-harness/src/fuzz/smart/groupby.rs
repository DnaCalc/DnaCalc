//! Sales tables for GROUPBY.
use super::named::AGGREGATES;
use crate::fuzz::rng::{Rng, hex_f64};
use serde_json::{Value, json};

/// Two regions sell the same product for the same amount. A second
/// product in one region makes the group totals different. Sort the
/// table by amount to exercise the order of the tied rows.
fn tied(rng: &mut Rng) -> Vec<Value> {
    let &(a, b) = rng.pick(&[("East", "West"), ("West", "East"), ("North", "South")]);
    let &(x, y) = rng.pick(&[("Pen", "Pad"), ("Book", "Box"), ("S", "L")]);
    let shared = rng.gen_i64_inclusive(2, 200);
    let amount = hex_f64(shared as f64);
    let other = hex_f64(rng.gen_i64_inclusive(1, shared - 1) as f64);
    let parent = if rng.chance(0.5) { a } else { b };
    vec![
        json!({"range": [[a, x], [b, x], [parent, y]]}),
        json!({"range": [[amount], [amount], [other]]}),
        json!(rng.pick(AGGREGATES)),
        hex_f64(0.0),
        hex_f64(0.0),
        hex_f64(if rng.chance(0.5) { -3.0 } else { 3.0 }),
        // With two fields a single TRUE fails before GROUPBY sorts the rows.
        json!({"range": [[true], [true], [true]]}),
        hex_f64(1.0),
    ]
}

/// Small sales tables. A category can be missing or repeated with another spelling.
/// Compare the hierarchy with the table order, in both directions.
pub fn arguments(rng: &mut Rng) -> Vec<Value> {
    if rng.chance(0.2) {
        return tied(rng);
    }
    let n = 3 + rng.gen_range(8);
    let width = 1 + rng.gen_range(2);
    let mut keys = Vec::new();
    let mut amounts = Vec::new();
    let mut include = Vec::new();
    for row in 0..n {
        let mut line = Vec::new();
        for labels in [["East", "West", "east"], ["Pen", "Pad", "Box"]].iter().take(width) {
            line.push(if rng.chance(0.2) { Value::Null } else { json!(rng.pick(labels)) });
        }
        keys.push(line);
        amounts.push([hex_f64(rng.gen_i64_inclusive(1, 200) as f64)]);
        include.push([row == 0 || rng.chance(0.8)]);
    }
    let given = *rng.pick(&[3, 5, 6, 7, 8, 8, 8, 8]);
    let table = given == 8 && rng.chance(0.8);
    let depth = if !table && width == 2 && rng.chance(0.4) { 2.0 } else { *rng.pick(&[0.0, 1.0, -1.0]) };
    let key = 1 + rng.gen_range(width + 1);
    let sort = key as f64 * if rng.chance(0.5) { 1.0 } else { -1.0 };
    let mut args = vec![
        json!({"range": keys}),
        json!({"range": amounts}),
        json!(rng.pick(AGGREGATES)),
        hex_f64(*rng.pick(&[0.0, 0.0, 2.0])),
        hex_f64(depth),
        hex_f64(sort),
        json!({"range": include}),
        hex_f64(if table { 1.0 } else { 0.0 }),
    ];
    args.truncate(given);
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::smart::{Case, excel, explore, functions, named, visit};

    #[test]
    fn tied_sales_keep_all_three_rows_in_the_table() {
        let mut rng = Rng::from_seed(71);
        let cases: Vec<_> = (0..12)
            .map(|_| Case { function: "GROUPBY".to_owned(), args: tied(&mut rng), typed: 0, edge: false })
            .collect();
        for (case, answer) in cases.iter().zip(excel::ours(&cases, &excel::usual_settings())) {
            let rows = answer["spill"].as_array().expect("a sales table");
            assert_eq!(rows.len(), 3, "{}", case.shown());
            assert!(rows.iter().all(|row| row[2].as_str().is_some_and(|v| v.starts_with("0x"))));
        }
    }

    #[test]
    fn table_sort_reaches_ties_between_different_regions() {
        let mut rng = Rng::from_seed(83);
        let cases: Vec<_> = (0..48)
            .map(|_| Case { function: "GROUPBY".to_owned(), args: arguments(&mut rng), typed: 0, edge: false })
            .collect();
        let answers = excel::ours(&cases, &excel::usual_settings());
        for sort in [-3.0, 3.0] {
            assert!(cases.iter().zip(&answers).any(|(case, answer)| {
                case.args.get(5) == Some(&hex_f64(sort))
                    && case.args.get(7) == Some(&hex_f64(1.0))
                    && answer["spill"].as_array().is_some_and(|rows| {
                        rows.len() >= 3 && rows.windows(2).any(|pair| {
                            let (a, b) = (&pair[0], &pair[1]);
                            a[0] != b[0] && a[1] == b[1] && a[2] == b[2] && a[2].as_str().is_some_and(|s| s.starts_with("0x"))
                        })
                    })
            }));
        }
    }

    #[test]
    fn grouped_calls_use_a_named_aggregate_on_the_sheet() {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let all = functions(&hints);
        assert!(all.iter().any(|s| s == "GROUPBY"));
        assert!(!all.iter().any(|s| s == "PIVOTBY"));
        let mut rng = Rng::from_seed(83);
        let settings = excel::usual_settings();
        let mut grouped = 0;
        for _ in 0..12 {
            let mut case = Case { function: "GROUPBY".to_owned(), args: arguments(&mut rng), typed: 0, edge: false };
            let (_, formula) = case.alone().unwrap();
            assert!(formula.contains(&format!(",{}", named::operand(&case).unwrap().unwrap().1)));
            assert!(visit::held_back(&case).is_none());
            let seen = explore::look(&case, &excel::invocation(&settings));
            if seen.answer.starts_with("array:") {
                grouped += 1;
                assert!(excel::ours(&[case.clone()], &settings)[0]["spill"].is_array());
            }
            case.args[2] = json!("SUM(A1)");
            assert!(visit::held_back(&case).is_some());
            case.args[2] = json!("SUM");
            case.args[1] = Value::Null;
            assert!(visit::held_back(&case).is_some());
        }
        assert!(grouped >= 8);
    }
}
