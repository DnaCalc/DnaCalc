//! A few worksheet functions take a function name. Only one of these
//! aggregates can be placed bare in a formula, including after a mutation.
use super::case::Case;
use calc_verdict::WitnessInvocation;
use serde_json::{Value, json};

pub(super) const AGGREGATES: &[&str] = &["SUM", "MAX", "MIN", "COUNT", "COUNTA", "AVERAGE"];

/// Local names have no cell address and need no workbook names.
pub(super) const LOCALS: &[&str] = &["Qty", "Units", "cost", "tax", "FEE", "AMOUNT"];

/// These two readers need the actual contents of the cells on a sheet.
pub(super) fn reads_formulas(function: &str) -> bool {
    matches!(function, "FORMULATEXT" | "ISFORMULA")
}

/// These readers can be asked once their arguments are placed on a sheet.
pub(super) fn sheet_reader(function: &str) -> bool {
    reads_formulas(function) || function == "INDIRECT"
}

/// A cut or a mutation must still leave a known aggregate, a small integer
/// and, for a local binding, a name from the list above.
pub(super) fn input_formula(function: &str, call: &Value, cell: &Value) -> Result<String, &'static str> {
    let name = call.get("aggregate").unwrap_or(call).as_str()
        .filter(|s| reads_formulas(function) && AGGREGATES.iter().any(|a| a.eq_ignore_ascii_case(s)))
        .ok_or("a formula reader needs a known aggregate")?;
    let n = crate::fuzz::rng::parse_hex_bits(cell).map(f64::from_bits)
        .filter(|n| (0.0..=9999.0).contains(n) && n.fract() == 0.0)
        .ok_or("the input formula needs a small integer")?;
    if call.is_string() {
        return Ok(format!("={name}({n})"));
    }
    let local = call["name"].as_str()
        .filter(|s| function == "FORMULATEXT" && LOCALS.contains(s))
        .ok_or("a known local name is required")?;
    let used = if local == local.to_ascii_lowercase() { local.to_ascii_uppercase() } else { local.to_ascii_lowercase() };
    match call["binding"].as_str() {
        Some("LET") => Ok(format!("=LET({local},{n},{name}({used}))")),
        Some("LAMBDA") => Ok(format!("=LAMBDA({local},{name}({used}))({n})")),
        _ => Err("a local name needs LET or LAMBDA"),
    }
}

/// MAP here pairs two lists. Other numbers of lists need a different position.
pub(super) fn position(function: &str) -> Option<usize> {
    match function {
        "BYROW" | "BYCOL" => Some(1),
        "GROUPBY" | "REDUCE" | "SCAN" | "MAP" | "MAKEARRAY" => Some(2),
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
        // A mutated dimension must stay small even if a number becomes
        // text or a range and would be coerced when placed on the sheet.
        "MAKEARRAY" => case.args.len() == 3 && case.args[..2].iter().all(|value| {
            crate::fuzz::rng::parse_hex_bits(value).map(f64::from_bits).is_some_and(|n| (0.0..=8.0).contains(&n))
        }),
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
    fn formula_readers_see_a_call_and_the_same_number_entered_directly() {
        let all = functions(&crate::fuzz::hints::load_default_hints().unwrap());
        let settings = excel::usual_settings();
        let context = excel::invocation(&settings);
        let n = crate::fuzz::rng::hex_f64(12.0);
        for function in ["FORMULATEXT", "ISFORMULA"] {
            assert!(all.iter().any(|s| s == function));
            let args = vec![json!({"range": [[n], [n]], "call": "sUm"})];
            let mut case = Case { function: function.into(), args, typed: 0, edge: false };
            let (cells, formula) = case.alone().unwrap();
            assert_eq!(cells["B1"], "=sUm(12)");
            assert_eq!(cells["B2"], n);
            assert_eq!(formula, format!("={function}(B1:B2)"));
            assert!(explore::look(&case, &context).answer.starts_with("array:"));
            let result = &excel::ours(std::slice::from_ref(&case), &settings)[0];
            if function == "ISFORMULA" {
                assert_eq!(result["spill"], json!([["logical:True"], ["logical:False"]]));
            } else {
                assert!(result["value"].as_str().unwrap().eq_ignore_ascii_case("text:=SUM(12)"));
                assert_eq!(result["spill"][1][0], "error:NA");
            }
            case.args[0]["call"] = json!("SUM(A1)");
            assert!(visit::held_back(&case).is_some());
            case.args[0]["call"] = json!("sum");
            case.args[0]["range"][0][0] = json!("12");
            assert!(visit::held_back(&case).is_some());
        }
    }

    #[test]
    fn formula_text_reads_a_local_name_used_in_a_different_case() {
        let n = crate::fuzz::rng::hex_f64(12.0);
        let settings = excel::usual_settings();
        for (binding, local, entered) in [
            ("LET", "Qty", "=LET(Qty,12,sum(qty))"),
            ("LAMBDA", "cost", "=LAMBDA(cost,sum(COST))(12)"),
        ] {
            let call = json!({"binding": binding, "name": local, "aggregate": "sum"});
            let args = vec![json!({"range": [[n], [n]], "call": call})];
            let mut case = Case { function: "FORMULATEXT".into(), args, typed: 0, edge: false };
            let (cells, formula) = case.alone().unwrap();
            assert_eq!(cells["B1"], entered);
            assert_eq!(formula, "=FORMULATEXT(B1:B2)");
            assert!(visit::held_back(&case).is_none());
            let result = &excel::ours(std::slice::from_ref(&case), &settings)[0];
            assert!(result["value"].as_str().unwrap().eq_ignore_ascii_case(&format!("text:{entered}")));
            assert_eq!(result["spill"][1][0], "error:NA");
            for (field, value) in [("name", "A1"), ("binding", "IF"), ("aggregate", "SUM(A1)")] {
                case.args[0]["call"] = call.clone();
                case.args[0]["call"][field] = json!(value);
                assert!(visit::held_back(&case).is_some());
            }
        }
    }

    #[test]
    fn makearray_bounds_both_dimensions_after_mutation() {
        use crate::fuzz::rng::hex_f64;
        let mut case = Case {
            function: "MAKEARRAY".to_owned(),
            args: vec![hex_f64(2.0), hex_f64(3.0), json!("SUM")],
            typed: u32::MAX,
            edge: false,
        };
        assert_eq!(case.alone().unwrap().1, "=MAKEARRAY(2,3,SUM)");
        let answer = &excel::ours(std::slice::from_ref(&case), &excel::usual_settings())[0];
        let grid = answer["spill"].as_array().unwrap();
        assert_eq!((grid.len(), grid[0].as_array().unwrap().len()), (2, 3));
        assert_eq!(grid[1][2], hex_f64(5.0));
        for index in [0, 1] {
            let before = case.args[index].clone();
            for changed in [hex_f64(900.0), json!("900"), json!({"range": [[hex_f64(900.0)]]})] {
                case.args[index] = changed;
                assert!(visit::held_back(&case).is_some());
            }
            case.args[index] = before;
        }
    }

    #[test]
    fn named_aggregates_run_on_the_sheet_and_survive_only_valid_cuts() {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let all = functions(&hints);
        let mut rng = Rng::from_seed(29);
        let settings = excel::usual_settings();
        let context = excel::invocation(&settings);
        for function in ["BYROW", "BYCOL", "SCAN", "REDUCE", "MAP", "MAKEARRAY"] {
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
