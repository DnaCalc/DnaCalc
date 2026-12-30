//! GROUPBY needs a function in its third slot. Only the names below go into the
//! formula, never arbitrary text. The direct witness route cannot call them.
use super::case::Case;
use crate::fuzz::rng::{Rng, hex_f64};
use calc_verdict::WitnessInvocation;
use serde_json::{Value, json};

const AGGREGATES: &[&str] = &["SUM", "MAX", "MIN", "COUNT", "COUNTA", "AVERAGE"];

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
        json!(true),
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

/// Also checked for mutations and cuts. Keep the two input ranges and the
/// function, with room for a subtotal per row, a grand total and a header.
pub fn aggregate(case: &Case) -> Option<&str> {
    if case.edge || !(3..=8).contains(&case.args.len()) {
        return None;
    }
    let rows = |a: &Value| {
        let rows = a.get("range")?.as_array()?;
        (rows.len() <= 12 && rows.iter().all(|line| line.as_array().is_some_and(|r| (1..=2).contains(&r.len()))))
            .then_some(rows.len())
    };
    let n = rows(case.args.first()?)?;
    let name = case.args.get(2)?.as_str()?;
    (n > 0 && rows(case.args.get(1)?)? == n && AGGREGATES.contains(&name)).then_some(name)
}

/// Measure the same placed call used for a comparison. Keep the whole spill
/// so a change of region can be seen in a heading or a later group.
pub fn look(case: &Case, context: &WitnessInvocation) -> String {
    let (cells, formula) = match case.alone() {
        Ok(laid) => laid,
        Err(why) => return format!("fault:{why}"),
    };
    let settings = json!({"calculation_settings": {
        "user_culture": context.locale, "international_decimal_separator": context.decimal_separator,
        "international_thousands_separator": context.thousands_separator,
        "calculation_clock": context.calculation_clock, "calculation_clock_after": context.calculation_clock,
    }});
    let answer = super::excel::ours_alone(&cells, &formula, &settings);
    if answer["spill"].is_array() {
        format!("array:{}", answer["spill"])
    } else {
        answer["value"].as_str().unwrap_or("fault:Unshown").to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::smart::{excel, explore, functions, visit};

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
            assert!(formula.contains(&format!(",{}", aggregate(&case).unwrap())));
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
