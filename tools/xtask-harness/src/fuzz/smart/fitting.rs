//! Arguments that belong together, as people see to themselves: a column that the table has, a text that is in
//! the other, a period within the loan's life, units of one kind, a database with headings and criteria under the
//! same headings. Without this most everyday calls would only answer with an error.

use super::case::rows;
use super::ordinary::{WORDS, figure};
use crate::fuzz::hints::HintArgKind;
use crate::fuzz::rng::{Rng, hex_f64, parse_hex_bits};
use crate::fuzz::spec_gen::MergedSpec;
use serde_json::{Value, json};

/// Units that turn into each other.
const UNITS: &[&[&str]] = &[
    &["m", "km", "mi", "ft", "in", "cm", "yd", "Nmi", "mm"],
    &["g", "kg", "lbm", "ozm", "stone", "ton"],
    &["C", "F", "K", "Rank"],
    &["l", "gal", "ml", "cup", "pt", "tsp", "m3", "ft3"],
    &["hr", "mn", "sec", "day", "yr", "min"],
    &["J", "cal", "Wh", "BTU", "kJ", "kWh"],
    &["W", "HP", "kW", "PS"],
    &["Pa", "atm", "psi", "mmHg", "hPa"],
    &["m2", "ha", "ft2", "us_acre", "mi2"],
    &["byte", "bit", "kbit", "Mibyte", "kbyte"],
    &["m/s", "km/h", "mph", "kn"],
];

fn number(value: &Value) -> Option<f64> {
    parse_hex_bits(value).map(f64::from_bits)
}

fn whole(rng: &mut Rng, low: i64, high: i64) -> f64 {
    rng.gen_i64_inclusive(low, high.max(low)) as f64
}

/// Payments that pay the loan off, dates in order, an outlay before the income.
fn money_and_dates(spec: &MergedSpec, out: &mut [Value], rng: &mut Rng) {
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

/// A table with headings, the heading of one of its number columns, and criteria of one to three rows.
fn database(one_row: bool, rng: &mut Rng) -> [Value; 3] {
    let heads = ["Region", "Product", "Units", "Price", "Year"];
    let words: Vec<&str> = (0..4).map(|_| *rng.pick(&WORDS[..14])).collect();
    let line = |rng: &mut Rng| {
        vec![
            json!(*rng.pick(&["North", "South", "East", "north"])),
            json!(*rng.pick(&words)),
            hex_f64(whole(rng, 0, 40)),
            if rng.chance(0.08) { Value::Null } else { hex_f64(figure(rng)) },
            hex_f64(whole(rng, 2020, 2025)),
        ]
    };
    let mut table = vec![heads.iter().map(|head| json!(head)).collect::<Vec<_>>()];
    table.extend((0..2 + rng.gen_range(20)).map(|_| line(rng)));
    let field = 2 + rng.gen_range(3);
    let named = if rng.chance(0.7) { json!(heads[field]) } else { hex_f64(field as f64 + 1.0) };
    let tested: Vec<usize> = (0..1 + rng.gen_range(2)).map(|_| rng.gen_range(5)).collect();
    let mut criteria = vec![tested.iter().map(|at| json!(heads[*at])).collect::<Vec<_>>()];
    for _ in 0..if one_row { 1 } else { 1 + rng.gen_range(2) } {
        let row = rng.pick(&table[1..]).clone();
        let test = |at: &usize, rng: &mut Rng| match number(&row[*at]) {
            Some(value) if rng.chance(0.6) => json!(format!("{}{value}", rng.pick(&[">", ">=", "<", "<=", "<>"]))),
            _ if rng.chance(0.1) => Value::Null,
            _ => row[*at].clone(),
        };
        criteria.push(tested.iter().map(|at| test(at, rng)).collect());
    }
    [json!({ "range": table }), named, json!({ "range": criteria })]
}

/// Dates of a bond in the order and at the distance bonds have them, and prices for each 100.
fn bond(spec: &MergedSpec, out: &mut [Value], settlement: usize, rng: &mut Rng) {
    let Some(bought) = number(&out[settlement]) else { return };
    let half_years = rng.gen_range(20) as f64;
    let first = bought + whole(rng, 5, 170);
    for (arg, value) in spec.args.iter().zip(out.iter_mut()) {
        let date = match arg.name.to_ascii_lowercase().as_str() {
            "issue" | "last_interest" => bought - whole(rng, 5, 170),
            "first_coupon" => first,
            "maturity" if spec.function.starts_with("TBILL") => bought + whole(rng, 14, 364),
            "maturity" if spec.function.starts_with("ODDL") => first,
            "maturity" => (first + half_years * 182.625).round(),
            "pr" | "redemption" => {
                *value = hex_f64(if rng.chance(0.4) { 100.0 } else { whole(rng, 8_500, 11_500) / 100.0 });
                continue;
            }
            _ => continue,
        };
        *value = hex_f64(date);
    }
}

/// A part of `text`, by whole characters.
fn part(text: &str, rng: &mut Rng) -> String {
    let letters: Vec<char> = text.chars().collect();
    let from = rng.gen_range(letters.len().max(1));
    letters.iter().skip(from).take(1 + rng.gen_range(3)).collect()
}

/// Puts right what does not fit together in the arguments of an everyday call. One call in ten stays as drawn.
pub fn fit(spec: &MergedSpec, out: &mut [Value], rng: &mut Rng) {
    if rng.chance(0.1) {
        return;
    }
    let function = spec.function.as_str();
    let given = out.len();
    let named = |name: &str| spec.args.iter().take(given).position(|arg| arg.name.eq_ignore_ascii_case(name));
    let pair = |a: &str, b: &str| named(a).zip(named(b));
    money_and_dates(spec, out, rng);

    if let (Some(0), Some(1), Some(2)) = (named("database"), named("field"), named("criteria")) {
        let [table, field, criteria] = database(function == "DGET", rng);
        (out[0], out[1], out[2]) = (table, field, criteria);
        return;
    }
    if matches!(function, "MMULT" | "MDETERM" | "MINVERSE") {
        let size = 1 + rng.gen_range(4);
        for value in out.iter_mut() {
            let line = |rng: &mut Rng| (0..size).map(|_| hex_f64(whole(rng, -9, 12))).collect::<Vec<_>>();
            *value = json!({"range": (0..size).map(|_| line(rng)).collect::<Vec<_>>()});
        }
        return;
    }

    // A row or column the table has.
    if let Some(table) = out.first().filter(|arg| arg.get("range").is_some()).and_then(rows).or_else(|| out.get(1).and_then(rows)) {
        let (height, width) = (table.len() as i64, table.first().map_or(1, Vec::len) as i64);
        for (arg, value) in spec.args.iter().zip(out.iter_mut()).filter(|(arg, _)| arg.kind == HintArgKind::Integer) {
            let name = arg.name.to_ascii_lowercase();
            let most = match name.as_str() {
                "rows" if function == "EXPAND" => {
                    *value = hex_f64(whole(rng, height, height + 4));
                    continue;
                }
                "columns" if function == "EXPAND" => {
                    *value = hex_f64(whole(rng, width, width + 3));
                    continue;
                }
                "area_num" => 1,
                "sort_index" | "column_num" | "col_index_num" | "columns" => width,
                "row_num" | "row_index_num" | "rows" => height,
                _ if name.starts_with("col_num") => width,
                _ if name.starts_with("row_num") => height,
                _ => continue,
            };
            if number(value).is_some() {
                *value = hex_f64(whole(rng, 1, most));
            }
        }
    }
    if function == "CHOOSE" {
        out[0] = hex_f64(whole(rng, 1, given as i64 - 1));
    }
    for (arg, value) in spec.args.iter().zip(out.iter_mut()) {
        if arg.name.to_ascii_lowercase().starts_with("sort_order") && number(value).is_some() {
            *value = hex_f64(*rng.pick(&[1.0, -1.0]));
        }
    }

    // What is looked for is there.
    for (needle, hay) in [pair("find_text", "within_text"), pair("delimiter", "text"), pair("old_text", "text")].into_iter().flatten() {
        if let Some(text) = out[hay].as_str().filter(|text| !text.is_empty() && !out[needle].is_array()) {
            out[needle] = part(text, rng).into();
            for (arg, value) in spec.args.iter().zip(out.iter_mut()) {
                if matches!(arg.name.to_ascii_lowercase().as_str(), "start_num" | "instance_num") {
                    *value = hex_f64(*rng.pick(&[1.0, 1.0, 2.0]));
                }
            }
        }
    }
    if let Some((x, held)) = pair("number", "ref").or_else(|| pair("x", "array"))
        && let Some(value) = rows(&out[held]).map(|rows| rows.concat()).and_then(|cells| cells.into_iter().find(|v| number(v).is_some()))
    {
        out[x] = value;
    }
    // Each criterion is a value of the range it tests, or compares with one.
    for i in 1..given {
        let tested = spec.args.get(i).is_some_and(|arg| arg.semantic_tag == "criteria") && out[i].get("range").is_none();
        if !tested || rng.chance(0.4) {
            continue;
        }
        let Some(cells) = rows(&out[i - 1]).map(|rows| rows.concat()).filter(|cells| !cells.is_empty()) else { continue };
        let held = rng.pick(&cells).clone();
        out[i] = match number(&held) {
            Some(value) if rng.chance(0.6) => format!("{}{value}", rng.pick(&[">", ">=", "<", "<=", "<>"])).into(),
            None if !held.is_string() => continue,
            _ => held,
        };
    }

    if let Some((from, to)) = pair("from_unit", "to_unit") {
        let kind = rng.pick(UNITS);
        (out[from], out[to]) = (json!(rng.pick(kind)), json!(rng.pick(kind)));
    }
    if let (Some((start, end)), Some(unit)) = (pair("start_date", "end_date"), named("unit")) {
        if number(&out[start]) > number(&out[end]) {
            out.swap(start, end);
        }
        out[unit] = json!(*rng.pick(&["Y", "M", "D", "MD", "YM", "YD", "y", "m", "d"]));
    }
    if let Some(settlement) = named("settlement").filter(|_| named("maturity").is_some()) {
        bond(spec, out, settlement, rng);
    }
    if let (Some((bought, first)), Some(period)) = (pair("date_purchased", "first_period"), named("period"))
        && let Some(day) = number(&out[bought])
    {
        out[first] = hex_f64(day + whole(rng, 20, 360));
        out[period] = hex_f64(whole(rng, 0, 6));
        if let Some(rate) = named("rate") {
            out[rate] = hex_f64(*rng.pick(&[0.1, 0.15, 0.2, 0.25, 0.3]));
        }
    }
    if let Some((target, timeline)) = pair("target_date", "timeline")
        && let Some(last) = rows(&out[timeline]).and_then(|rows| rows.concat().iter().filter_map(number).next_back())
    {
        out[target] = hex_f64(last + whole(rng, 1, 60));
    }
    // A part is not more than the whole it is taken from.
    for (part, all) in [("number_s", "trials"), ("number_s2", "trials"), ("number_sample", "number_pop"), ("population_s", "number_pop"), ("sample_s", "number_sample")] {
        if let Some((part, all)) = pair(part, all)
            && let Some(count) = number(&out[all])
        {
            out[part] = hex_f64(whole(rng, 0, count as i64));
        }
    }
    if let (Some((low, high)), "BINOM.DIST.RANGE") = (pair("number_s", "number_s2"), function)
        && number(&out[low]) > number(&out[high])
    {
        out.swap(low, high);
    }
    if let Some(suffix) = named("suffix") {
        out[suffix] = json!(*rng.pick(&["i", "j"]));
    }
    let digits: &[&str] = match function.split('2').next() {
        Some("BIN") if function.contains('2') => &["1010", "1", "0", "11111111", "1111111111", "1000000000", "101"],
        Some("OCT") if function.contains('2') => &["777", "12", "0", "7777777777", "1", "17"],
        Some("HEX") if function.contains('2') => &["FF", "1F", "0", "a5", "FFFFFFFFFF", "7", "1A"],
        _ => &[],
    };
    if !digits.is_empty() {
        out[0] = json!(*rng.pick(digits));
        if let Some(places) = out.get_mut(1) {
            *places = hex_f64(whole(rng, 4, 10));
        }
    }

    // Periods lie within the life of the thing, and what is left at its end is less than its cost.
    if let Some(life) = named("life").or_else(|| named("nper"))
        && let Some(count) = number(&out[life]).filter(|count| *count >= 1.0)
    {
        for name in ["period", "per", "start_period", "end_period"] {
            if let Some(at) = named(name) {
                out[at] = hex_f64(whole(rng, 1, count as i64));
            }
        }
        if let Some((start, end)) = pair("start_period", "end_period")
            && number(&out[start]) > number(&out[end])
        {
            out.swap(start, end);
        }
    }
    if let Some((cost, salvage)) = pair("cost", "salvage")
        && let Some(price) = number(&out[cost]).map(f64::abs)
    {
        out[cost] = hex_f64(price);
        out[salvage] = hex_f64((price * *rng.pick(&[0.0, 0.1, 0.2, 0.05])).round());
    }
}

#[cfg(test)]
mod tests {
    use crate::fuzz::domain::DomainSpec;
    use crate::fuzz::rng::Rng;
    use crate::fuzz::smart::case::Case;
    use crate::fuzz::smart::{explore, ordinary};
    use crate::fuzz::steer::touchstone_bulk_context;

    /// Before the arguments were fitted to each other, nine in ten of these calls only gave an error.
    #[test]
    fn most_everyday_calls_have_a_value() {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let (mut rng, context) = (Rng::from_seed(11), touchstone_bulk_context());
        for function in [
            "VLOOKUP", "INDEX", "FIND", "SEARCH", "DSUM", "DAVERAGE", "RANK.EQ", "PERCENTILE.INC", "PERCENTRANK", "MMULT", "MDETERM",
            "CHOOSECOLS", "SORT", "FILTER", "CONVERT", "DATEDIF", "TBILLPRICE", "AMORLINC", "CUMIPMT", "DDB", "HEX2BIN",
            "SUMPRODUCT", "SUMIFS", "TEXTBEFORE", "BINOM.DIST.RANGE", "FORECAST.ETS", "PRICE",
        ] {
            let spec = DomainSpec::for_function_with_hints(function, &hints).unwrap();
            let errors = (0..200)
                .map(|_| Case { function: function.to_owned(), args: ordinary::arguments(&spec.merged, &mut rng), typed: 0 })
                .filter(|case| explore::look(case, &context).answer.starts_with("error:"))
                .count();
            assert!(errors < 110, "{function}: {errors} of 200 calls give an error");
        }
    }
}
