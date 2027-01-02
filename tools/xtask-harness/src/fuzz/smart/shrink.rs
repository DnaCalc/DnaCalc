//! How a failing case becomes a simple one: fewer arguments and cells, then plainer values.

use super::case::{Case, rows};
use super::make::at_mut;
use crate::fuzz::rng::{hex_f64, parse_hex_bits};
use crate::fuzz::spec_gen::MergedSpec;
use serde_json::{Value, json};
use smart_fuzz::shrink::{Reduce, runs};

pub struct Simpler<'a> {
    pub spec: &'a MergedSpec,
}

#[derive(Clone, Debug)]
pub enum Cut {
    /// Only the first so many arguments.
    Arguments(usize),
    /// These rows (or, of a single row, columns) out of every range as long as the longest.
    Lines { first: usize, count: usize },
    /// Columns out of one argument.
    Columns { arg: usize, first: usize, count: usize },
    /// Every range near the sheet's start.
    Inward,
    /// Every single argument in the formula.
    Typed,
    Value(usize, Option<(usize, usize)>, Value),
}

fn weight_of(value: &Value) -> u64 {
    match value {
        Value::Null => 1,
        Value::Bool(_) => 2,
        Value::String(text) => match parse_hex_bits(value).map(f64::from_bits) {
            Some(0.0) => 2,
            Some(x) => {
                let short = format!("{:e}", x.abs());
                let (digits, power) = short.split_once('e').unwrap_or((&short, "0"));
                let power = power.parse::<i64>().unwrap_or(0).unsigned_abs();
                // A power within what people write costs little; so does a minus.
                2 + digits.len() as u64 * 2 + if power <= 6 { power } else { 6 + power.min(400) / 4 } + u64::from(x < 0.0)
            }
            None => 3 + text.chars().count() as u64,
        },
        Value::Array(items) => 2 + items.iter().map(|item| 2 + weight_of(item)).sum::<u64>(),
        Value::Object(map) => 2 + map.get("range").map_or(3, weight_of),
        Value::Number(_) => 3,
    }
}

/// How complicated a case is to read. Every cut makes it smaller, so the search ends.
fn weight(case: &Case) -> u64 {
    case.args
        .iter()
        .enumerate()
        .map(|(i, arg)| 5 + weight_of(arg) + if case.typed >> i & 1 == 1 { 0 } else { 1 })
        .sum::<u64>()
        + if case.edge { 10 } else { 0 }
}

fn plainer(value: &Value) -> Vec<Value> {
    let Some(x) = parse_hex_bits(value).map(f64::from_bits) else {
        return match value {
            Value::String(text) if !text.is_empty() => {
                let half: String = text.chars().take(text.chars().count() / 2).collect();
                let tail: String = text.chars().skip(1).collect();
                let head: String = text.chars().take(text.chars().count() - 1).collect();
                vec![json!(""), json!("a"), half.into(), tail.into(), head.into()]
            }
            Value::Null => Vec::new(),
            _ => vec![Value::Null],
        };
    };
    let rounded = (1..=15).step_by(2).map(|digits| format!("{x:.*e}", digits - 1).parse().unwrap_or(x));
    [0.0, 1.0, x.trunc(), 2.0, 10.0, 0.5].into_iter().chain(rounded).filter(|y| *y != x).map(hex_f64).collect()
}

impl Reduce for Simpler<'_> {
    type Case = Case;
    type Cut = Cut;

    fn cuts(&self, case: &Case) -> Vec<Cut> {
        let mut out: Vec<Cut> = (self.spec.min_arity..case.args.len()).map(Cut::Arguments).collect();
        if case.edge {
            out.push(Cut::Inward);
        }
        out.push(Cut::Typed);
        let longest = |case: &Case| case.args.iter().filter_map(rows).map(|r| r.len().max(if r.len() == 1 { r[0].len() } else { 0 })).max();
        let lines = longest(case).unwrap_or(0);
        out.extend(runs(lines).map(|(first, count)| Cut::Lines { first, count }));
        for (arg, value) in case.args.iter().enumerate() {
            if let Some(rows) = rows(value).filter(|rows| rows.len() > 1 && rows[0].len() > 1) {
                out.extend(runs(rows[0].len()).map(|(first, count)| Cut::Columns { arg, first, count }));
            }
        }
        for (i, arg) in case.args.iter().enumerate() {
            let places: Vec<_> = match rows(arg) {
                None => vec![(None, arg.clone())],
                Some(rows) => {
                    let cells = rows.into_iter().enumerate().flat_map(|(r, row)| {
                        row.into_iter().enumerate().map(move |(c, value)| (Some((r, c)), value))
                    });
                    cells.collect()
                }
            };
            for (place, value) in places {
                out.extend(plainer(&value).into_iter().map(|value| Cut::Value(i, place, value)));
            }
        }
        out
    }

    fn apply(&self, case: &Case, cut: &Cut) -> Option<Case> {
        let mut new = case.clone();
        match cut {
            Cut::Arguments(count) => new.args.truncate(*count),
            Cut::Inward => new.edge = false,
            Cut::Typed => new.typed = (1 << new.args.len().min(31)) - 1,
            Cut::Lines { first, count } => {
                let length = |arg: &Value| rows(arg).map(|r| if r.len() == 1 { r[0].len() } else { r.len() });
                let longest = case.args.iter().filter_map(length).max()?;
                for arg in &mut new.args {
                    if length(arg) != Some(longest) {
                        continue;
                    }
                    let mut left = rows(arg)?;
                    let lines = first..&(first + count);
                    if left.len() == 1 {
                        left[0] = cut_out(&left[0], *lines.start, *lines.end);
                    } else {
                        left = cut_out(&left, *lines.start, *lines.end);
                    }
                    if left.is_empty() || left[0].is_empty() {
                        return None;
                    }
                    put(arg, left);
                }
            }
            Cut::Columns { arg, first, count } => {
                let left: Vec<Vec<Value>> =
                    rows(&new.args[*arg])?.iter().map(|row| cut_out(row, *first, first + count)).collect();
                if left[0].is_empty() {
                    return None;
                }
                put(&mut new.args[*arg], left);
            }
            Cut::Value(arg, place, value) => {
                if value.is_null() && place.is_none() && self.spec.args.get(*arg).is_some_and(|a| a.is_reference_only()) {
                    return None;
                }
                *at_mut(&mut new.args, (*arg, *place)) = value.clone();
            }
        }
        (weight(&new) < weight(case) && self.spec.is_valid_arity(new.args.len())).then_some(new)
    }

    fn name(&self, case: &Case) -> u64 {
        // Typing an argument can leave the very same question on the sheet.
        // A range still occupies cells and an array is already in the formula.
        match case.alone() {
            Ok((cells, formula)) => smart_fuzz::hash64(format!("{formula}|{}", Value::Object(cells)).as_bytes()),
            Err(_) => case.key(),
        }
    }
}

fn cut_out<T: Clone>(items: &[T], from: usize, to: usize) -> Vec<T> {
    items.iter().enumerate().filter(|(i, _)| *i < from || *i >= to).map(|(_, item)| item.clone()).collect()
}

fn put(arg: &mut Value, rows: Vec<Vec<Value>>) {
    if let Some(range) = arg.get_mut("range") {
        *range = json!(rows);
    } else {
        *arg = json!(rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::domain::DomainSpec;

    #[test]
    fn a_cut_changes_the_question_only_if_it_changes_the_formula_or_the_cells() {
        let spec = DomainSpec::for_function("SUM").unwrap();
        let simpler = Simpler { spec: &spec.merged };
        let mut case = Case {
            function: "SUM".to_owned(),
            args: vec![json!({"range": [[hex_f64(5.0)]]}), json!([[hex_f64(3.0)]]), hex_f64(2.0)],
            typed: 0,
            edge: false,
        };
        let initial = simpler.name(&case);
        case.typed = 0b011;
        assert_eq!(simpler.name(&case), initial);
        case.typed = 0b111;
        assert_ne!(simpler.name(&case), initial);
        case.typed = 0;
        case.args[0]["range"][0][0] = hex_f64(6.0);
        assert_ne!(simpler.name(&case), initial);

        // INDIRECT can spell the address in a cell or in the formula.
        let spec = DomainSpec::for_function("INDIRECT").unwrap();
        let simpler = Simpler { spec: &spec.merged };
        let target = Case {
            function: "INDIRECT".into(),
            args: vec![json!({"range": [[hex_f64(5.0)]], "join": ":"})],
            typed: 0,
            edge: false,
        };
        let entered = simpler.apply(&target, &Cut::Typed).unwrap();
        assert_ne!(simpler.name(&target), simpler.name(&entered));
        assert_eq!(target.alone().unwrap().1, "=INDIRECT(C1)");
        assert_eq!(entered.alone().unwrap().1, "=INDIRECT(\"B1:B1\")");
    }

    #[test]
    fn a_long_case_comes_down_to_what_makes_it_fail() {
        let spec = DomainSpec::for_function("SUMIF").unwrap();
        let column = |f: fn(usize) -> f64| {
            json!({"range": (0..30).map(|i| vec![hex_f64(f(i))]).collect::<Vec<_>>()})
        };
        let case = Case {
            function: "SUMIF".to_owned(),
            args: vec![column(|i| i as f64), json!(">12.25"), column(|i| i as f64 * 1.37)],
            typed: 0,
            edge: false,
        };
        // It fails while a cell holds 17 times 1.37 or some other number above 23, and the criterion is a text.
        let fails = |case: &Case| {
            let over = |arg: &Value| {
                rows(arg).into_iter().flatten().flatten().any(|v| parse_hex_bits(&v).is_some_and(|b| f64::from_bits(b) > 23.0))
            };
            case.args.len() == 3 && over(&case.args[2]) && case.args[1].is_string() && parse_hex_bits(&case.args[1]).is_none()
        };
        let small = smart_fuzz::shrink::minimize(Simpler { spec: &spec.merged }, case, 5000, fails);
        assert_eq!(rows(&small.args[2]).unwrap().len(), 1, "{}", small.shown());
        assert_eq!(small.args[1], json!(""));
        assert!(small.shown().len() < 60, "{}", small.shown());
    }
}
