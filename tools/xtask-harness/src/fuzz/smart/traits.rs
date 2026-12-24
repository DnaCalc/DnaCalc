//! What makes a function hard, and what counts as new for it because of that.
//!
//! The counters in our code say little about a formula of one line, which every call reaches, or about two options
//! that are wrong only together. So a function is first looked at on our side: whether its answers have full
//! digits, whether several single arguments can combine, whether it takes tables or text, and whether another
//! region changes its answers. It can have several of these traits. Each adds to what a case shows, so that more is
//! left to settle where more can be wrong, and to the ways cases are made ([`super::explore`]).

use super::case::{Case, rows};
use super::excel::{invocation, usual_settings};
use super::explore::look;
use super::ordinary;
use crate::fuzz::hints::HintArgKind;
use crate::fuzz::rng::{Rng, hex_f64, parse_hex_bits};
use crate::fuzz::spec_gen::{GenericArgSpec, MergedSpec};
use calc_verdict::WitnessInvocation;
use serde_json::{Value, json};
use smart_fuzz::hash64;

/// The everyday calls a function is judged by.
const CALLS: usize = 200;

/// The arguments whose combinations are counted; what follows repeats them.
const COMBINED: usize = 6;

/// The regions a function's answers are compared under, with their decimal and thousands separators.
pub const REGIONS: &[(&str, &str, &str)] = &[
    ("de-DE", ",", "."), ("en-US", ".", ","), ("fr-FR", ",", "\u{202f}"), ("ja-JP", ".", ","), ("tr-TR", ",", "."), ("de-CH", ".", "\u{2019}"), ("en-IN", ".", ","),
];

/// Excel's settings under one of [`REGIONS`].
pub fn settings_of(region: &str) -> Option<Value> {
    let (culture, decimal, thousands) = REGIONS.iter().find(|(culture, ..)| *culture == region)?;
    let mut settings = usual_settings();
    let rules = &mut settings["calculation_settings"];
    rules["user_culture"] = json!(culture);
    rules["international_decimal_separator"] = json!(decimal);
    rules["international_thousands_separator"] = json!(thousands);
    Some(settings)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traits {
    /// Many answers have more digits than a person types: they are computed, and their last digits can be wrong.
    pub numerics: bool,
    /// Two or more single arguments, whose kinds can combine.
    pub combinations: bool,
    pub tables: bool,
    pub text: bool,
}

fn number(value: &Value) -> Option<f64> {
    parse_hex_bits(value).map(f64::from_bits)
}

fn answered(answer: &str) -> Option<f64> {
    u64::from_str_radix(answer.strip_prefix("0x").filter(|digits| digits.len() == 16)?, 16).ok().map(f64::from_bits)
}

/// Whether an argument takes any number, so that its size and digits matter.
pub fn takes_figures(arg: &GenericArgSpec) -> bool {
    matches!(arg.kind, HintArgKind::Number | HintArgKind::Any) && !arg.is_reference_only()
        && !matches!(arg.semantic_tag, "date-serial" | "integer" | "digits" | "frequency" | "tails" | "logical")
}

fn single(arg: &GenericArgSpec) -> bool {
    !arg.is_reference_only() && !matches!(arg.kind, HintArgKind::Reference | HintArgKind::Array)
}

impl Traits {
    pub fn of(spec: &MergedSpec, context: &WitnessInvocation) -> Self {
        let mut rng = Rng::from_seed_and_tag(1, &spec.function);
        let (mut numbers, mut long, mut texts) = (0, 0, 0);
        for _ in 0..CALLS {
            let case = Case { function: spec.function.clone(), args: ordinary::arguments(spec, &mut rng), typed: 0, edge: false };
            if crate::fuzz::known::excel_hang_risk(&case.function, &case.args) {
                continue;
            }
            let answer = look(&case, context).answer;
            if let Some(value) = answered(&answer) {
                // Far out a probability is 0 or 1, which says nothing of the function.
                numbers += usize::from(value.fract() != 0.0);
                long += usize::from(format!("{value:.11e}").parse() != Ok(value));
            }
            texts += usize::from(!answer.starts_with("0x") && !answer.starts_with("error:") && !answer.starts_with("array:") && !answer.starts_with("logical:"));
        }
        Self {
            numerics: long >= CALLS / 20 && long * 2 >= numbers,
            combinations: spec.args.iter().take(COMBINED).filter(|arg| single(arg)).count() >= 2,
            tables: spec.args.iter().any(|arg| !single(arg)),
            text: texts * 5 >= CALLS || spec.args.iter().any(|arg| arg.kind == HintArgKind::Text),
        }
    }

    pub fn names(self) -> Vec<String> {
        let all = [(self.numerics, "numerics"), (self.combinations, "combinations"), (self.tables, "tables"), (self.text, "text")];
        all.into_iter().filter(|(has, _)| *has).map(|(_, name)| name.to_owned()).collect()
    }

    /// What `case` shows beside the places it reached in our code, as the traits have it.
    pub fn marks(self, spec: &MergedSpec, case: &Case, answer: &str) -> Vec<u64> {
        let mut out = Vec::new();
        let mut mark = |what: String| out.push(1 << 63 | hash64(what.as_bytes()) >> 1);
        if self.numerics && let Some(value) = answered(answer) {
            // An answer of 0 or 1 says little of the digits: only a full number counts for the sizes it came from.
            if format!("{value:.11e}").parse() != Ok(value) {
                mark(format!("answer {}", size(value)));
                for (i, (arg, value)) in spec.args.iter().zip(&case.args).enumerate() {
                    if let Some(x) = number(value).filter(|_| takes_figures(arg)) {
                        mark(format!("argument {i} {}", size(x)));
                    }
                }
            }
        }
        if self.combinations {
            let given = spec.args.iter().take(COMBINED).enumerate();
            let kinds: Vec<(usize, String)> = given.filter(|(_, arg)| single(arg)).map(|(i, _)| (i, kind(case, i))).collect();
            for (n, (i, first)) in kinds.iter().enumerate() {
                for (j, second) in &kinds[n + 1..] {
                    mark(format!("{i} {first} with {j} {second}"));
                }
            }
        }
        out
    }
}

/// The sign and the power of two of a number, the far ones together.
fn size(x: f64) -> String {
    if x == 0.0 {
        return "zero".to_owned();
    }
    format!("{} {}", x < 0.0, (x.abs().log2().floor() as i32).clamp(-40, 40))
}

/// What stands in one place of a call: small whole numbers by value, as options are numbers of this sort.
fn kind(case: &Case, at: usize) -> String {
    let Some(value) = case.args.get(at) else { return "not given".to_owned() };
    if let Some(x) = number(value) {
        return match x {
            _ if x.fract() == 0.0 && x.abs() <= 5.0 => format!("{x}"),
            _ if x < 0.0 => "negative".to_owned(),
            _ if x.fract() != 0.0 => "fraction".to_owned(),
            _ => "whole".to_owned(),
        };
    }
    match value {
        Value::Null if case.typed >> at & 1 == 1 => "left out".to_owned(),
        Value::Null => "empty".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::String(text) if text.is_empty() => "no text".to_owned(),
        Value::String(text) if text.trim().parse::<f64>().is_ok() => "number as text".to_owned(),
        Value::String(_) => "text".to_owned(),
        _ if rows(value).is_some() => "several".to_owned(),
        _ => "error".to_owned(),
    }
}

/// Puts two kinds of value in two single arguments of an everyday call, whatever they are meant for.
pub fn two_kinds(spec: &MergedSpec, case: &mut Case, rng: &mut Rng) {
    let places: Vec<usize> = spec.args.iter().take(COMBINED.min(case.args.len())).enumerate().filter(|(_, arg)| single(arg)).map(|(i, _)| i).collect();
    if places.is_empty() {
        return;
    }
    for _ in 0..2 {
        let at = *rng.pick(&places);
        case.typed &= !(1 << at);
        case.args[at] = match rng.gen_range(12) {
            0..=4 => hex_f64(rng.gen_i64_inclusive(-1, 5) as f64),
            5 => {
                case.typed |= 1 << at;
                Value::Null
            }
            6 => Value::Null,
            7 => json!(rng.chance(0.5)),
            8 => json!(*rng.pick(&["1", "0", "2.5", "", "abc"])),
            9 => hex_f64(*rng.pick(&[0.5, 1.5, -0.5, 2.999])),
            10 => json!({"error": *rng.pick(&["NA", "Div0", "Value"])}),
            _ => hex_f64(-(rng.gen_i64_inclusive(6, 5000) as f64)),
        };
    }
}

/// Moves the numbers of a call to where its answer moves with them: far out a probability is 0 or 1 whatever the
/// digits. Half of them have the few digits people type, half all the digits a cell holds.
pub fn move_to_life(spec: &MergedSpec, case: &mut Case, context: &WitnessInvocation, rng: &mut Rng) {
    let given = case.args.len();
    let places: Vec<usize> = spec.args.iter().take(given).enumerate().filter(|(_, arg)| takes_figures(arg)).map(|(i, _)| i).collect();
    for at in places {
        let Some(now) = number(&case.args[at]) else { continue };
        let typed = rng.chance(0.5);
        for _ in 0..8 {
            let value = match rng.gen_range(5) {
                0 | 1 => rng.uniform(-6.0, 6.0),
                2 => now * rng.uniform(0.3, 3.0),
                3 => rng.log_uniform(-7, 14, true),
                _ => match spec.args[at].valid_ranges[..] {
                    [[low, high], ..] => rng.uniform(low.max(-1e6), high.min(1e6)),
                    _ => rng.uniform(0.0, 1.0),
                },
            };
            let value = if typed { format!("{value:.3e}").parse().unwrap_or(value) } else { value };
            let mut answer = |value: f64| {
                let mut tried = case.clone();
                tried.args[at] = hex_f64(value);
                let sound = !crate::fuzz::known::excel_hang_risk(&tried.function, &tried.args);
                sound.then(|| look(&tried, context).answer).filter(|answer| answered(answer).is_some())
            };
            if let (Some(here), Some(near)) = (answer(value), answer(value * 1.01))
                && here != near
            {
                case.args[at] = hex_f64(value);
                break;
            }
        }
    }
}

/// Whether another region changes what everyday calls of the function answer.
pub fn follows_the_region(spec: &MergedSpec) -> bool {
    let usual = invocation(&usual_settings());
    let others: Vec<WitnessInvocation> = REGIONS.iter().filter_map(|(region, ..)| settings_of(region)).map(|settings| invocation(&settings)).collect();
    let mut rng = Rng::from_seed_and_tag(2, &spec.function);
    let mut changed = 0;
    for _ in 0..40 {
        let case = Case { function: spec.function.clone(), args: ordinary::arguments(spec, &mut rng), typed: 0, edge: false };
        if crate::fuzz::known::excel_hang_risk(&case.function, &case.args) {
            continue;
        }
        let here = look(&case, &usual).answer;
        changed += usize::from(others.iter().any(|other| look(&case, other).answer != here));
    }
    changed >= 2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::domain::DomainSpec;

    fn spec(function: &str) -> MergedSpec {
        DomainSpec::for_function_with_hints(function, &crate::fuzz::hints::load_default_hints().unwrap()).unwrap().merged
    }

    #[test]
    fn each_function_has_the_traits_that_make_it_hard() {
        let context = invocation(&usual_settings());
        for (function, names) in [
            ("NORM.S.DIST", "numerics combinations"), ("SIN", "numerics"), ("PMT", "numerics combinations"), ("PRICE", "numerics combinations"),
            ("XIRR", "numerics tables"), ("VLOOKUP", "combinations tables"), ("SUBSTITUTE", "combinations text"), ("ISEVEN", ""),
        ] {
            assert_eq!(Traits::of(&spec(function), &context).names().join(" "), names, "{function}");
        }
        assert!(["TEXT", "VALUE", "DOLLAR", "DATEVALUE"].iter().all(|function| follows_the_region(&spec(function))));
        assert!(!["SIN", "PMT", "VLOOKUP"].iter().any(|function| follows_the_region(&spec(function))));
    }

    #[test]
    fn numbers_move_to_where_the_answer_does() {
        let (spec, context, mut rng) = (spec("NORM.S.DIST"), invocation(&usual_settings()), Rng::from_seed(5));
        let mut alive = 0;
        for _ in 0..100 {
            let mut case = Case { function: "NORM.S.DIST".to_owned(), args: vec![hex_f64(4000.0), json!(true)], typed: 0, edge: false };
            move_to_life(&spec, &mut case, &context, &mut rng);
            alive += usize::from(number(&case.args[0]).is_some_and(|x| x.abs() < 40.0));
        }
        assert!(alive >= 95, "{alive}");
    }

    #[test]
    fn options_that_meet_for_the_first_time_are_new() {
        let traits = Traits { combinations: true, ..Traits::default() };
        let spec = spec("PRICE");
        let price = |frequency: f64, basis: f64| {
            let args = [45_000.0, 47_000.0, 0.05, 0.06, 100.0, frequency, basis].map(hex_f64).to_vec();
            traits.marks(&spec, &Case { function: "PRICE".to_owned(), args, typed: 0, edge: false }, "0x4059000000000000")
        };
        assert_eq!(price(2.0, 1.0), price(2.0, 1.0));
        assert!(price(4.0, 1.0).iter().any(|mark| !price(2.0, 1.0).contains(mark)));
    }
}
