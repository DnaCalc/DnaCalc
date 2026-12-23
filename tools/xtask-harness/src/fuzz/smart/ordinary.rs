//! Cases of the kind people have in their workbooks, by what each argument means: money to the cent, rates of
//! a few percent, dates of our time, monthly figures with a season, words, codes and typed criteria. Most
//! faults that matter are met here, and none of the numbers are odd.

use crate::fuzz::hints::HintArgKind;
use crate::fuzz::rng::{Rng, hex_f64, parse_hex_bits};
use crate::fuzz::spec_gen::{GenericArgSpec, MergedSpec};
use serde_json::{Value, json};

const WORDS: &[&str] = &[
    "apple", "Apple", "pear", "North", "South", "East", "Smith", "Jones", "Q1", "Q2", "Total", "A-101", "A-102",
    "B 20", "yes", "no", "New York", "10", "12.5", "007", "", " pad ", "O'Neil", "x~y", "a*b", "50%", "2024-03-01",
    "1,234", "$5.00", "café", "naïve", "東京", "Ünal", "10:30", "TRUE", "N/A", "a,b,c", "one two  three",
    "john@example.com", "ID=42;v=7", "Jan", "March 5, 2024",
];
const FORMATS: &[&str] = &[
    "0", "0.00", "#,##0", "#,##0.00", "0%", "0.0%", "0.00E+00", "yyyy-mm-dd", "dd/mm/yyyy", "d mmm yyyy", "mmmm yyyy",
    "dddd", "ddd d mmm", "h:mm", "hh:mm:ss", "h:mm AM/PM", "[h]:mm", "$#,##0.00", "#,##0;(#,##0)", "0.00;-0.00;zero",
    "@", "000000", "# ?/?", "# ??/??", "General", "#,##0,", "0.0,,\"M\"", "\"No. \"0", "mm/dd/yy", "yyyy", "#.##",
    "[$-409]mmmm", "_(#,##0.00_);(#,##0.00)", "+0;-0;0",
];
const UNITS: &[&str] = &[
    "m", "km", "mi", "ft", "in", "cm", "yd", "g", "kg", "lbm", "ozm", "C", "F", "K", "l", "gal", "hr", "mn", "sec", "day",
    "J", "cal", "Wh", "W", "HP", "Pa", "atm", "psi", "m2", "ha", "byte", "bit", "kbit", "Mibyte",
];
const PATTERNS: &[&str] = &["[0-9]+", "\\d+", "[A-Z]", "^\\w+", "\\s+", "a", "(\\w+) (\\w+)", "[a-z]+$", ".", "o.", "\\bN\\w*"];

/// A number of the size people type: a count, a price, a measurement, a share.
fn figure(rng: &mut Rng) -> f64 {
    let cents = |rng: &mut Rng, top: i64| rng.gen_i64_inclusive(1, top) as f64 / 100.0;
    let value = match rng.gen_range(12) {
        0..=3 => rng.gen_i64_inclusive(0, 20) as f64,
        4 | 5 => rng.gen_i64_inclusive(1, 5000) as f64,
        6..=8 => cents(rng, 1_000_000),
        9 => rng.gen_i64_inclusive(1, 999) as f64 / 1000.0,
        10 => rng.gen_i64_inclusive(1, 5_000) as f64 * 1000.0,
        _ => rng.gen_i64_inclusive(1, 1_000_000) as f64 / 10_000.0,
    };
    if rng.chance(0.15) { -value } else { value }
}

fn date(rng: &mut Rng) -> f64 {
    // 1990 to 2035, month ends and leap days more often than chance has them.
    let day = rng.gen_i64_inclusive(32_874, 49_500);
    match rng.gen_range(6) {
        0 => *rng.pick(&[36_585.0, 45_351.0, 45_382.0, 45_657.0, 45_291.0, 43_890.0, 44_620.0, 45_322.0]),
        _ => day as f64,
    }
}

/// A figure for each of `n` months, days or quarters, most often with a trend, a season and some noise.
fn series(rng: &mut Rng, n: usize) -> Vec<f64> {
    let (level, trend) = (figure(rng).abs() + 10.0, rng.uniform(-0.03, 0.06));
    let period = *rng.pick(&[4, 5, 6, 7, 12]);
    let season: Vec<f64> = (0..period).map(|_| rng.uniform(-0.4, 0.4)).collect();
    let (swing, noise) = (*rng.pick(&[0.0, 0.3, 1.0]), *rng.pick(&[0.0, 0.02, 0.1]));
    let digits = *rng.pick(&[1.0, 10.0, 100.0]);
    (0..n)
        .map(|i| {
            let value = level * (1.0 + trend * i as f64 + swing * season[i % period] + noise * rng.uniform(-1.0, 1.0));
            (value * digits).round() / digits
        })
        .collect()
}

fn text(rng: &mut Rng) -> Value {
    let word = |rng: &mut Rng| (*rng.pick(WORDS)).to_owned();
    Value::from(match rng.gen_range(4) {
        0 => format!("{} {}", word(rng), word(rng)),
        1 => format!("{}, {}; {}", word(rng), word(rng), word(rng)),
        _ => word(rng),
    })
}

fn criterion(rng: &mut Rng) -> Value {
    let number = figure(rng);
    match rng.gen_range(8) {
        0 => hex_f64(number),
        1..=3 => format!("{}{number}", rng.pick(&[">", ">=", "<", "<=", "<>", "="])).into(),
        4 => format!("{}*", rng.pick(&["a", "A", "N", "*th", "?"])).into(),
        5 => format!("<>{}", rng.pick(WORDS)).into(),
        6 => json!(*rng.pick(&["", "<>", "=", "*", "?*"])),
        _ => json!(*rng.pick(WORDS)),
    }
}

/// How the cells of one case's ranges are filled. All its ranges have the same rows, as columns of a table do.
struct Table {
    rows: usize,
    /// Which of the kinds below most ranges hold.
    mix: usize,
}

fn column(table: &Table, name: &str, rng: &mut Rng) -> Vec<Value> {
    let n = table.rows;
    let numbers = |values: Vec<f64>| values.into_iter().map(hex_f64).collect::<Vec<_>>();
    if name.contains("timeline") || name.contains("date") || name.contains("holiday") {
        let (start, step) = (date(rng), *rng.pick(&[1.0, 7.0, 0.0, 30.0]));
        // A step of 0 stands for months, whose first days are not evenly apart.
        let at = |i: usize| if step > 0.0 { start + step * i as f64 } else { start + (30.4375 * i as f64).floor() };
        return numbers((0..n).map(at).collect());
    }
    if name.contains("prob") || name.contains("weight") {
        return vec![hex_f64(1.0 / n as f64); n];
    }
    match table.mix {
        0 | 1 => numbers(series(rng, n)),
        2 => (0..n).map(|_| Value::from(*rng.pick(&WORDS[..14]))).collect(),
        3 => {
            let mut values: Vec<f64> = (0..n).map(|_| figure(rng)).collect();
            values.sort_by(f64::total_cmp);
            numbers(values)
        }
        4 => (0..n)
            .map(|_| match rng.gen_range(12) {
                0 => Value::Null,
                1 => json!(*rng.pick(WORDS)),
                2 => json!(rng.chance(0.5)),
                _ => hex_f64(figure(rng)),
            })
            .collect(),
        5 => (0..n).map(|_| hex_f64(rng.gen_i64_inclusive(0, 6) as f64)).collect(),
        _ => (0..n).map(|_| hex_f64(figure(rng))).collect(),
    }
}

fn block(table: &Table, name: &str, rng: &mut Rng) -> Value {
    let wide = ["table", "array", "matrix", "database", "xs", "reference"].iter().any(|part| name.contains(part));
    let width = if wide && rng.chance(0.4) { 1 + rng.gen_range(4) } else { 1 };
    let columns: Vec<_> = (0..width)
        .map(|at| {
            let mix = if at > 0 { rng.gen_range(7) } else { table.mix };
            column(&Table { rows: table.rows, mix }, name, rng)
        })
        .collect();
    let rows: Vec<Vec<Value>> = (0..table.rows).map(|r| columns.iter().map(|c| c[r].clone()).collect()).collect();
    if width == 1 && table.rows <= 32 && table.mix % 2 == 1 && !wide {
        // The same figures along a row, in every range of the case alike.
        return json!({"range": [rows.concat()]});
    }
    json!({ "range": rows })
}

fn whole(rng: &mut Rng, low: i64, high: i64) -> Value {
    hex_f64(rng.gen_i64_inclusive(low, high) as f64)
}

/// A single value for `arg`.
fn single(arg: &GenericArgSpec, rng: &mut Rng) -> Value {
    if matches!(arg.kind, HintArgKind::Text) && !arg.specials.is_empty() && rng.chance(0.4) {
        return rng.pick(&arg.specials).clone();
    }
    match arg.semantic_tag {
        "criteria" => criterion(rng),
        "format-text" => json!(*rng.pick(FORMATS)),
        "unit-text" => json!(*rng.pick(UNITS)),
        "regex-pattern" => json!(*rng.pick(PATTERNS)),
        "delimiter" => json!(*rng.pick(&[",", " ", ";", "-", ", ", "o", "=", ""])),
        "date-text" => json!(*rng.pick(&[
            "2024-03-01", "1 March 2024", "3/4/2024", "13/4/2024", "Mar-24", "2024/02/29", "1-Jan", "31 Dec 1999", "5 May",
            "2024-02-30", "01.02.2024", "March 5, 2024",
        ])),
        "time-text" => json!(*rng.pick(&["10:30", "10:30:15", "1:05 PM", "23:59", "24:00", "9 AM", "0:00:01.5", "25:10"])),
        "radix-text" => json!(*rng.pick(&["1010", "FF", "777", "XIV", "MCMXCIX", "ff", "0", "1111111111", "7F", "12"])),
        "complex-text" => json!(*rng.pick(&["3+4i", "1-2j", "i", "-i", "5", "0", "2.5+0.5i", "-3.2i", "1E2+3i"])),
        "date-serial" => hex_f64(date(rng) + if rng.chance(0.1) { 0.75 } else { 0.0 }),
        "time-fraction" => hex_f64((rng.gen_range(86_400) as f64) / 86_400.0),
        "probability" => hex_f64(*rng.pick(&[0.05, 0.01, 0.1, 0.5, 0.9, 0.95, 0.975, 0.99, 0.25, 0.001])),
        "rate" => {
            let rate = rng.gen_i64_inclusive(0, 2000) as f64 / 10_000.0;
            hex_f64(if rng.chance(0.3) { rate / 12.0 } else { rate })
        }
        "guess" => hex_f64(*rng.pick(&[0.1, 0.01, 0.05, 0.2])),
        "periods" => hex_f64(*rng.pick(&[1.0, 2.0, 5.0, 10.0, 12.0, 24.0, 36.0, 60.0, 120.0, 240.0, 360.0])),
        "amount" => hex_f64((rng.gen_i64_inclusive(-2_000_000, 5_000_000) as f64) / 100.0),
        "year" => whole(rng, 1990, 2035),
        "month" => whole(rng, 1, 12),
        "day" => whole(rng, 1, 31),
        "hour" => whole(rng, 0, 23),
        "minute" | "second" => whole(rng, 0, 59),
        "digits" => whole(rng, -2, 6),
        "frequency" => hex_f64(*rng.pick(&[1.0, 2.0, 4.0])),
        "tails" => whole(rng, 1, 2),
        "integer" => whole(rng, 1, 12),
        "logical" => json!(rng.chance(0.5)),
        "any" => match rng.gen_range(5) {
            0 => text(rng),
            1 => json!(rng.chance(0.5)),
            2 => hex_f64(date(rng)),
            _ => hex_f64(figure(rng)),
        },
        _ => match arg.kind {
            HintArgKind::Text => text(rng),
            HintArgKind::Integer if !arg.valid_ranges.is_empty() => {
                let [low, high] = arg.valid_ranges[0];
                whole(rng, low as i64, high.min(1e6) as i64)
            }
            _ if !arg.valid_ranges.is_empty() && rng.chance(0.5) => {
                let [low, high] = *rng.pick(&arg.valid_ranges);
                let value = rng.uniform(low.max(-1e6), high.min(1e6));
                hex_f64((value * 1000.0).round() / 1000.0)
            }
            _ => hex_f64(figure(rng)),
        },
    }
}

/// What people see to themselves: payments that pay the loan off, dates in order, an outlay before the income.
fn sensible(spec: &MergedSpec, out: &mut [Value], rng: &mut Rng) {
    let number = |value: &Value| parse_hex_bits(value).map(f64::from_bits);
    let given = out.len();
    let place = |name: &str| spec.args.iter().take(given).position(|arg| arg.name.eq_ignore_ascii_case(name));
    if let (Some(nper), Some(pmt), Some(pv)) = (place("nper"), place("pmt"), place("pv"))
        && let (Some(count), Some(loan)) = (number(&out[nper]), number(&out[pv]))
    {
        let payment = -loan / count.max(1.0) * rng.uniform(1.0, 1.8);
        out[pmt] = hex_f64((payment * 100.0).round() / 100.0);
        if let Some(fv) = place("fv").filter(|_| rng.chance(0.7)) {
            out[fv] = hex_f64(*rng.pick(&[0.0, 0.0, 1000.0, -1000.0]));
        }
    }
    let dates: Vec<usize> =
        (0..out.len()).filter(|i| spec.args[(*i).min(spec.args.len() - 1)].semantic_tag == "date-serial" && number(&out[*i]).is_some()).collect();
    if dates.len() > 1 && rng.chance(0.9) {
        // In the order of a security's life: issued, bought, first coupon, matured.
        let rank = |i: &usize| {
            let name = spec.args[*i].name.to_ascii_lowercase();
            ["issue", "purchased", "start", "last", "settlement", "first", "end", "maturity"].iter().position(|part| name.contains(part)).unwrap_or(4)
        };
        let mut ordered = dates.clone();
        ordered.sort_by_key(rank);
        let mut values: Vec<f64> = dates.iter().filter_map(|i| number(&out[*i])).collect();
        values.sort_by(f64::total_cmp);
        for (i, value) in ordered.into_iter().zip(values) {
            out[i] = hex_f64(value);
        }
    }
    if spec.function.contains("IRR") || spec.function.ends_with("NPV") {
        for (arg, value) in spec.args.iter().zip(out.iter_mut()).filter(|(arg, _)| arg.name.to_ascii_lowercase().contains("value")) {
            let Some(rows) = value.get_mut("range").and_then(Value::as_array_mut) else { continue };
            let total: f64 = rows.iter().flat_map(|row| row.as_array().into_iter().flatten()).filter_map(number).sum();
            if total.abs() > 1.0
                && !arg.optional
                && let Some(first) = rows.first_mut().and_then(|row| row.get_mut(0))
            {
                *first = hex_f64(-(total.abs() * rng.uniform(0.3, 1.1)).round());
            }
        }
    }
}

/// The arguments of an everyday call.
pub fn arguments(spec: &MergedSpec, rng: &mut Rng) -> Vec<Value> {
    let count = match (spec.min_arity, spec.max_arity) {
        (low, high) if high > low && rng.chance(0.5) => {
            // Everyday calls leave most of what may be left out.
            (low..=(low + 2).min(high)).filter(|n| spec.is_valid_arity(*n)).max().unwrap_or(low)
        }
        _ => spec.pick_valid_arity(rng),
    };
    let rows = *rng.pick(&[2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 24, 30]);
    let table = Table { rows, mix: rng.gen_range(7) };
    let mut out: Vec<Value> = Vec::with_capacity(count);
    for arg in spec.args.iter().take(count) {
        let name = arg.name.to_ascii_lowercase();
        let reference = arg.is_reference_only() || arg.kind == HintArgKind::Reference;
        let takes_table = reference || arg.kind == HintArgKind::Array || arg.lifting.takes_whole_array() && rng.chance(0.3);
        out.push(if takes_table && (reference || rng.chance(0.93)) { block(&table, &name, rng) } else { single(arg, rng) });
    }
    sensible(spec, &mut out, rng);
    // What is looked up is most often there.
    let held = out.iter().filter_map(|arg| arg["range"].as_array()).find(|_| rng.chance(0.7)).cloned();
    if let Some(rows) = held {
        let found = rng.pick(&rows).get(0).filter(|v| parse_hex_bits(v).is_some() || v.is_string()).cloned();
        for (arg, spec) in out.iter_mut().zip(&spec.args) {
            let name = spec.name.to_ascii_lowercase();
            if arg.get("range").is_none() && (name.contains("lookup") || matches!(spec.semantic_tag, "criteria" | "any")) {
                *arg = found.clone().unwrap_or(arg.clone());
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::domain::DomainSpec;
    use crate::fuzz::smart::case::Case;

    /// Every function gets calls it takes, with numbers a person could type.
    #[test]
    fn everyday_calls_are_ordinary_and_have_the_right_shape() {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let mut rng = Rng::from_seed(3);
        for function in ["SUM", "SUMIFS", "FORECAST.ETS", "RATE", "TEXT", "VLOOKUP", "XIRR", "CONVERT", "PI", "DSUM"] {
            let spec = DomainSpec::for_function_with_hints(function, &hints).unwrap();
            let mut plain = 0;
            for _ in 0..200 {
                let args = arguments(&spec.merged, &mut rng);
                assert!(spec.merged.is_valid_arity(args.len()), "{function} {}", args.len());
                let case = Case { function: function.to_owned(), args, typed: 0 };
                case.alone().unwrap();
                plain += usize::from(case.ordinary());
            }
            assert!(plain >= 100, "{function}: {plain} of 200");
        }
    }
}
