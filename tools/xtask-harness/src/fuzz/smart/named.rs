//! A few worksheet functions take a function name. Only one of these
//! aggregates can be placed bare in a formula, including after a mutation.
use super::case::Case;
use calc_verdict::WitnessInvocation;
use serde_json::{Value, json};

pub(super) const AGGREGATES: &[&str] = &["SUM", "MAX", "MIN", "COUNT", "COUNTA", "AVERAGE"];

/// MAP here pairs two lists. Other numbers of lists need a different position.
pub(super) fn position(function: &str) -> Option<usize> {
    match function {
        "BYROW" | "BYCOL" => Some(1),
        "GROUPBY" | "REDUCE" | "SCAN" | "MAP" => Some(2),
        _ => None,
    }
}

/// Bound the inputs before trying a changed case. Even one subtotal per
/// row, a header and a grand total must fit in a question's band.
pub(super) fn operand(case: &Case) -> Result<Option<(usize, &str)>, &'static str> {
    let Some(at) = position(&case.function) else { return Ok(None) };
    let name = case.args.get(at).and_then(Value::as_str).filter(|s| AGGREGATES.contains(s))
        .ok_or("a named aggregate is required")?;
    let shape = |index: usize, width: usize| {
        let rows = case.args.get(index)?.get("range")?.as_array()?;
        let valid = |row: &Value| row.as_array().is_some_and(|r| (1..=width).contains(&r.len()));
        ((1..=12).contains(&rows.len()) && rows.iter().all(valid)).then_some(rows.len())
    };
    let fits = match case.function.as_str() {
        "GROUPBY" => case.args.len() <= 8 && shape(0, 2).is_some_and(|n| shape(1, 2) == Some(n)),
        "BYROW" | "BYCOL" => case.args.len() == 2 && shape(0, 8).is_some(),
        "MAP" => case.args.len() == 3 && shape(0, 8).is_some() && shape(1, 8).is_some(),
        _ => case.args.len() == 3 && !case.args[0].is_array() && case.args[0].get("range").is_none() && shape(1, 8).is_some(),
    };
    if case.edge || !fits {
        return Err("a call with a named aggregate needs small ranges");
    }
    Ok(Some((at, name)))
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
    use crate::fuzz::domain::DomainSpec;
    use crate::fuzz::rng::Rng;
    use crate::fuzz::smart::{excel, explore, functions, ordinary, visit};

    #[test]
    fn named_aggregates_run_on_the_sheet_and_survive_only_valid_cuts() {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let all = functions(&hints);
        let mut rng = Rng::from_seed(29);
        let settings = excel::usual_settings();
        let context = excel::invocation(&settings);
        for function in ["BYROW", "BYCOL", "SCAN", "REDUCE", "MAP"] {
            assert!(all.iter().any(|s| s == function));
            let spec = DomainSpec::for_function_with_hints(function, &hints).unwrap();
            let mut seen = false;
            for _ in 0..8 {
                let args = ordinary::arguments(&spec.merged, &mut rng);
                let mut case = Case { function: function.to_owned(), args, typed: 0, edge: false };
                let (at, name) = operand(&case).unwrap().unwrap();
                assert!(case.alone().unwrap().1.ends_with(&format!(",{name})")));
                assert!(visit::held_back(&case).is_none());
                let answer = &excel::ours(std::slice::from_ref(&case), &settings)[0];
                let shown = explore::look(&case, &context).answer;
                if function == "REDUCE" {
                    seen |= shown.starts_with("0x") && answer["value"] == shown;
                } else {
                    seen |= shown.starts_with("array:") && answer["spill"].is_array();
                }
                case.args[at] = json!("SUM(A1)");
                assert!(visit::held_back(&case).is_some());
                case.args.truncate(at);
                assert!(visit::held_back(&case).is_some());
                if seen {
                    break;
                }
            }
            assert!(seen, "{function} gave no value");
        }
    }
}
