//! Cases of the kind people have in their workbooks, by what each argument means: money to the cent, rates of
//! a few percent, dates of our time, monthly figures with a season, words, codes and typed criteria. Most
//! faults that matter are met here, and none of the numbers are odd.

use super::fitting;
use crate::fuzz::hints::HintArgKind;
use crate::fuzz::rng::{Rng, hex_f64, parse_hex_bits};
use crate::fuzz::spec_gen::{GenericArgSpec, MergedSpec};
use serde_json::{Value, json};

pub(super) const WORDS: &[&str] = &[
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
pub(super) fn figure(rng: &mut Rng) -> f64 {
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

/// A number or date format put together from the parts people use, with one to four sections.
fn format(rng: &mut Rng) -> String {
    let dates = rng.chance(0.5);
    let section = |rng: &mut Rng| if dates { date_format(rng) } else { number_format(rng) };
    let mut out = section(rng);
    for _ in 1..*rng.pick(&[1, 1, 1, 2, 3, 4]) {
        out.push(';');
        if !rng.chance(0.15) {
            out += &section(rng);
        }
    }
    if rng.chance(0.1) { out + ";@" } else { out }
}

fn number_format(rng: &mut Rng) -> String {
    let digits = ["0", "#", "?", "00", "#,##0", "# ##0", "#,###", "0000", "???0", "000-00-0000", "(000) 000-0000"];
    let mut body = (*rng.pick(&digits[..])).to_owned();
    match rng.gen_range(8) {
        0..=2 => body += *rng.pick(&[".0", ".00", ".##", ".0#", ".??", ".", ".000", ".0,0"]),
        3 => body += *rng.pick(&["E+00", ".0E+0", ".00E-00", ".##E+0", "e+0"]),
        4 => body += *rng.pick(&[" ?/?", " ?/8", " #/100", " ??/??", " 0/0", "/4", " ???/???"]),
        _ => {}
    }
    body += *rng.pick(&["", "", "", "", "%", "%%", ",", ",,", " %"]);
    let before = ["", "", "", "", "$", "R ", "-", "(", "+", "[Red]", "[Color 5]", "[>=100]", "[<1]", "[=0]", "[$€-407]", "[$R-1C09] ", "\"No. \"", "\\x", "* ", "_-"];
    let after = ["", "", "", "", ")", "_)", " \"kg\"", "\\m", "* ", "-", " €", "\"\"", "!", " General"];
    format!("{}{body}{}", *rng.pick(&before[..]), *rng.pick(&after[..]))
}

fn date_format(rng: &mut Rng) -> String {
    let parts = [
        "d", "dd", "ddd", "dddd", "m", "mm", "mmm", "mmmm", "mmmmm", "yy", "yyyy", "y", "h", "hh", "m", "mm", "s", "ss", "ss.0", "ss.00",
        "ss.000", "[h]", "[mm]", "[s]", "AM/PM", "A/P", "am/pm", "D", "MMM", "YYYY", "e",
    ];
    let mut out = (*rng.pick(&["", "", "", "", "[$-409]", "[$-407]", "[$-40C]", "[$-1C09]", "[$-F800]", "[$-F400]", "[Blue]", "[>40000]"])).to_owned();
    for i in 0..rng.gen_i64_inclusive(1, 5) {
        if i > 0 {
            out += *rng.pick(&["/", "-", " ", ":", ":", ".", ", ", "", "\\-", " \"of\" ", "T", "\"h\""]);
        }
        out += *rng.pick(&parts[..]);
    }
    out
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
    /// The columns of a range that may have several.
    width: usize,
    /// The figures of each range go along a row.
    along: bool,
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

/// The columns one range has: those of the table, or one where the function looks something up.
fn width(table: &Table, name: &str) -> usize {
    let one = ["lookup_array", "vector", "include", "by_array", "criteria", "timeline", "ys", "holiday", "weight", "prob"];
    let wide = ["table", "array", "matrix", "xs", "reference"];
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    if has(&one) || !has(&wide) { 1 } else { table.width }
}

fn block(table: &Table, name: &str, rng: &mut Rng) -> Value {
    if name == "include" {
        let flags: Vec<Value> = (0..table.rows).map(|_| json!(rng.chance(0.5))).collect();
        return if table.along { json!({ "range": [flags] }) } else { json!({"range": flags.into_iter().map(|flag| [flag]).collect::<Vec<_>>()}) };
    }
    let columns: Vec<_> = (0..width(table, name))
        .map(|at| {
            let mix = if at > 0 { rng.gen_range(7) } else { table.mix };
            column(&Table { mix, ..*table }, name, rng)
        })
        .collect();
    records(columns, table.along)
}

/// Equal-length fields, one per column or one per row.
pub(super) fn records(columns: Vec<Vec<Value>>, along: bool) -> Value {
    if along {
        return json!({ "range": columns });
    }
    json!({"range": (0..columns[0].len()).map(|r| columns.iter().map(|c| &c[r]).collect::<Vec<_>>()).collect::<Vec<_>>()})
}

fn whole(rng: &mut Rng, low: i64, high: i64) -> Value {
    hex_f64(rng.gen_i64_inclusive(low, high) as f64)
}

/// A single value for `arg`.
fn single(arg: &GenericArgSpec, rng: &mut Rng) -> Value {
    if matches!(arg.kind, HintArgKind::Text) && !arg.specials.is_empty() && rng.chance(0.4) {
        return rng.pick(&arg.specials).clone();
    }
    if arg.kind == HintArgKind::Number
        && let [[low, high]] = arg.valid_ranges[..]
        && high - low <= 1.0
        && arg.semantic_tag == "integer"
    {
        // The share a percentile takes, whatever the tag says.
        return hex_f64(*rng.pick(&[0.1, 0.25, 0.5, 0.75, 0.9, 0.95, 0.05, 0.333]));
    }
    // Months, days and the like have ranges of their own below.
    let part_of_date = matches!(arg.semantic_tag, "year" | "month" | "day" | "hour" | "minute" | "second" | "digits" | "frequency" | "periods");
    if arg.kind == HintArgKind::Integer && !arg.valid_ranges.is_empty() && !part_of_date {
        let [low, high] = arg.valid_ranges[0];
        // Most whole numbers people give are small.
        let top = low.max(0.0) + rng.pick(&[5.0, 12.0, 100.0, 5000.0]);
        return whole(rng, low.max(-1e6) as i64, high.min(top) as i64);
    }
    match arg.semantic_tag {
        "criteria" => criterion(rng),
        "format-text" => if rng.chance(0.4) { json!(*rng.pick(FORMATS)) } else { json!(format(rng)) },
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
            2 => hex_f64(date(rng) + if rng.chance(0.4) { *rng.pick(&[0.25, 0.5, 0.75, 0.375, 0.6, 0.999]) } else { 0.0 }),
            _ => hex_f64(figure(rng)),
        },
        _ => match arg.kind {
            HintArgKind::Text => text(rng),
            _ if !arg.valid_ranges.is_empty() && rng.chance(0.5) => {
                let [low, high] = *rng.pick(&arg.valid_ranges);
                let value = rng.uniform(low.max(-1e6), high.min(1e6));
                hex_f64((value * 1000.0).round() / 1000.0)
            }
            _ => hex_f64(figure(rng)),
        },
    }
}

/// Named functions avoid inventing a LAMBDA. Give MAP two lists,
/// occasionally of different lengths, and a fold a starting value or none.
fn with_aggregate(function: &str, rng: &mut Rng) -> Vec<Value> {
    if function == "MAKEARRAY" {
        return vec![whole(rng, 1, 8), whole(rng, 1, 8), json!(rng.pick(super::named::AGGREGATES))];
    }
    let mut table = Table { rows: 3 + rng.gen_range(6), width: 2 + rng.gen_range(3), mix: rng.gen_range(7), along: rng.chance(0.5) };
    let first = block(&table, "array", rng);
    let operation = json!(rng.pick(super::named::AGGREGATES));
    match function {
        "BYROW" | "BYCOL" => vec![first, operation],
        "MAP" => {
            if rng.chance(0.25) {
                table.rows -= 1;
            }
            vec![first, block(&table, "array", rng), operation]
        }
        _ => {
            let start = if rng.chance(0.3) { Value::Null } else { whole(rng, 0, 20) };
            vec![start, first, operation]
        }
    }
}

/// A quantity between two price breaks. LOOKUP reads either one table
/// or separate vectors, which can run in different directions.
fn quantity_discounts(rng: &mut Rng) -> Vec<Value> {
    let n = rng.gen_i64_inclusive(4, 10);
    let step = *rng.pick(&[5, 10, 20, 50, 100]);
    let at = rng.gen_i64_inclusive(0, n - 2);
    let quantity = whole(rng, at * step + 1, (at + 1) * step - 1);
    let price = rng.gen_i64_inclusive(20, 500);
    let breaks = (0..n).map(|i| hex_f64((i * step) as f64)).collect();
    let prices = (0..n).map(|i| hex_f64((price - i) as f64)).collect();
    let along = rng.chance(0.5);
    if rng.chance(0.5) {
        vec![quantity, records(vec![breaks, prices], along)]
    } else {
        vec![quantity, records(vec![breaks], along), records(vec![prices], rng.chance(0.5))]
    }
}

/// Round a list of prices. The places can line up, stop one price
/// short, or run across the top to try several precisions per price.
fn price_places(rng: &mut Rng) -> Vec<Value> {
    let n = 3 + rng.gen_range(4);
    let mut prices: Vec<_> = (0..n).map(|_| hex_f64(rng.gen_i64_inclusive(-500_000, 500_000) as f64 / 100.0)).collect();
    let short = rng.chance(0.5);
    if short {
        // Missing places can compete with an earlier error or with a
        // price that first needs converting to a number (ms-roundgrid).
        prices[n - 1] = match rng.gen_range(6) {
            0..=2 => json!("pending"),
            3 => json!("12"),
            4 => json!({"error": "Div0"}),
            _ => Value::Null,
        };
    }
    let places = (0..n - usize::from(short)).map(|_| whole(rng, -2, 3)).collect();
    let along = rng.chance(0.5);
    let cross = !short && rng.chance(0.4);
    vec![records(vec![prices], along), records(vec![places], along ^ cross)]
}

/// SUM sees a different value from what spills on the sheet. Put a list
/// of options in cells or write the same kind of list in the formula.
fn total_by_option(group: bool, rng: &mut Rng) -> Vec<Value> {
    let count = 2 + rng.gen_range(3);
    let amounts = (0..count).map(|_| whole(rng, 1, 150)).collect::<Vec<_>>();
    let mut amounts = records(vec![amounts], false);
    let first = rng.chance(0.5);
    let mut options = |choices: &[f64]| {
        let values = (0..2 + rng.gen_range(2)).map(|_| [hex_f64(*rng.pick(choices))]).collect::<Vec<_>>();
        if rng.chance(0.7) { json!({"range": values}) } else { json!(values) }
    };
    if group {
        let keys = &["East", "West", "North", "South"][..count];
        let mut args = vec![
            json!({"range": keys.iter().map(|k| [k]).collect::<Vec<_>>(), "total": true}),
            amounts, json!("SUM"), hex_f64(0.0), hex_f64(0.0),
        ];
        if first {
            args[3] = options(&[0.0, 1.0, 2.0, 3.0]);
        } else {
            args[4] = options(&[-1.0, 0.0, 1.0]);
        }
        args
    } else {
        amounts["total"] = json!(true);
        let modes = options(&[0.0, 1.0, 2.0, 3.0]);
        if first { vec![amounts, modes] } else { vec![amounts, hex_f64(3.0), modes] }
    }
}

/// Put two labels on either side of 255 UTF-16 code units. A wildcard
/// matches both prefixes, so skipping the longer label changes a price.
/// A pair of criteria reads each label separately in the same formula.
fn text_limit(function: &str, rng: &mut Rng) -> Vec<Value> {
    let range = |rows| records(rows, true);
    let prefix = *rng.pick(&["Order-", "Ref-", "Item-", "Code-"]);
    let stem = format!("{prefix}{}", "x".repeat(254 - prefix.len()));
    let short = json!(format!("{stem}B"));
    let long = json!(format!("{stem}{}", rng.pick(&["AA", "12", "📦", "🚚"])));
    let pattern = json!(format!("{prefix}*"));
    let price = rng.gen_i64_inclusive(1, 500) as f64;
    let (a, b) = (hex_f64(price), hex_f64(price + 1.0));
    let second = hex_f64(2.0);
    match function {
        "MATCH" => vec![pattern, range(vec![vec![long], vec![short]]), hex_f64(0.0)],
        "VLOOKUP" => vec![pattern, range(vec![vec![long, a], vec![short, b]]), second, json!(false)],
        "HLOOKUP" => vec![pattern, range(vec![vec![long, short], vec![a, b]]), second, json!(false)],
        _ => {
            let labels = range(vec![vec![short], vec![long]]);
            match function {
                "ERROR.TYPE" => vec![labels],
                "COUNTIF" => vec![labels.clone(), labels],
                _ => vec![labels.clone(), labels, range(vec![vec![a], vec![b]])],
            }
        }
    }
}

/// The arguments of an everyday call.
pub fn arguments(spec: &MergedSpec, rng: &mut Rng) -> Vec<Value> {
    if matches!(spec.function.as_str(), "MATCH" | "VLOOKUP" | "HLOOKUP" | "COUNTIF" | "SUMIF" | "AVERAGEIF" | "ERROR.TYPE")
        && rng.chance(1.0 / 32.0)
    {
        return text_limit(&spec.function, rng);
    }
    if matches!(spec.function.as_str(), "TRIMRANGE" | "GROUPBY") && rng.chance(0.2) {
        return total_by_option(spec.function == "GROUPBY", rng);
    }
    if spec.function == "INDIRECT" {
        let table = Table { rows: 2 + rng.gen_range(5), width: 1 + rng.gen_range(3), mix: rng.gen_range(7), along: rng.chance(0.5) };
        let mut target = block(&table, "reference", rng);
        target["join"] = json!(*rng.pick(&[":", ":", ":", ":", " : ", "..", " .. ", ".", "..."]));
        return if rng.chance(0.3) { vec![target, json!(false)] } else { vec![target] };
    }
    if super::named::reads_formulas(&spec.function) {
        let mut name = rng.pick(super::named::AGGREGATES).to_string();
        match rng.gen_range(3) {
            0 => name.make_ascii_lowercase(),
            1 => name[1..].make_ascii_lowercase(),
            _ => {}
        }
        let value = whole(rng, 1, 999);
        let mut rows = vec![vec![value.clone()]];
        if rng.chance(0.75) {
            rows.push(vec![value]);
        }
        let call = if spec.function == "FORMULATEXT" && rng.chance(0.25) {
            json!({"aggregate": name, "binding": rng.pick(&["LET", "LAMBDA"]), "name": rng.pick(super::named::LOCALS)})
        } else {
            json!(name)
        };
        return vec![json!({"range": rows, "call": call})];
    }
    if super::named::position(&spec.function).is_some() {
        return if spec.function == "GROUPBY" { super::groupby::arguments(rng) } else { with_aggregate(&spec.function, rng) };
    }
    if spec.function == "LOOKUP" && rng.chance(0.45) {
        return quantity_discounts(rng);
    }
    if matches!(spec.function.as_str(), "ROUND" | "ROUNDUP" | "ROUNDDOWN" | "TRUNC" | "DOLLAR" | "FIXED") && rng.chance(0.25) {
        return price_places(rng);
    }
    if matches!(spec.function.as_str(), "MATCH" | "XMATCH" | "XLOOKUP") && rng.chance(0.4) {
        return fitting::repeated_key(&spec.function, rng);
    }
    let count = match (spec.min_arity, spec.max_arity) {
        (low, high) if high > low && rng.chance(0.5) => {
            // Everyday calls leave most of what may be left out.
            (low..=(low + 2).min(high)).filter(|n| spec.is_valid_arity(*n)).max().unwrap_or(low)
        }
        _ => spec.pick_valid_arity(rng),
    };
    let rows = *rng.pick(&[2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 24, 30]);
    // Give a lookup a price or quantity to return besides the keys themselves.
    let lookup = matches!(spec.function.as_str(), "VLOOKUP" | "HLOOKUP");
    let selection = fitting::selects_axis(&spec.function);
    let width = if rng.chance(if lookup || selection { 0.8 } else { 0.35 }) { 2 + rng.gen_range(3) } else { 1 };
    let mix = rng.gen_range(7);
    let along = if lookup { spec.function == "HLOOKUP" } else { rows <= 20 && rng.chance(0.2) };
    let table = Table { rows, mix, width, along };
    let mut out: Vec<Value> = Vec::with_capacity(count);
    for arg in spec.args.iter().take(count) {
        let name = arg.name.to_ascii_lowercase();
        let reference = arg.is_reference_only() || arg.kind == HintArgKind::Reference;
        let takes_table = reference || arg.kind == HintArgKind::Array || arg.lifting.takes_whole_array() && arg.kind != HintArgKind::Integer && rng.chance(0.3);
        out.push(if takes_table && (reference || rng.chance(0.93)) { block(&table, &name, rng) } else { single(arg, rng) });
    }
    fitting::fit(spec, &mut out, rng);
    // What is looked up is most often there.
    let database = spec.args.first().is_some_and(|arg| arg.name == "database");
    let held = out.iter().filter(|_| !database).filter_map(|arg| arg["range"].as_array()).find(|_| rng.chance(0.7)).cloned();
    if let Some(rows) = held {
        let key = if spec.function == "HLOOKUP" {
            rows[0].as_array().map(|keys| rng.pick(keys))
        } else {
            rng.pick(&rows).get(0)
        };
        let found = key.filter(|v| parse_hex_bits(v).is_some() || v.is_string()).cloned();
        for (arg, spec) in out.iter_mut().zip(&spec.args) {
            let name = spec.name.to_ascii_lowercase();
            if arg.get("range").is_none() && (name.contains("lookup") || spec.semantic_tag == "any") {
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

    #[test]
    fn totals_take_options_from_cells_and_from_the_formula() {
        use crate::fuzz::smart::{case::rows, excel, explore};
        let context = excel::invocation(&excel::usual_settings());
        let mut rng = Rng::from_seed(829);
        for function in ["TRIMRANGE", "GROUPBY"] {
            let spec = DomainSpec::for_function(function).unwrap();
            let mut reached = [[false; 2]; 2];
            for _ in 0..160 {
                let args = arguments(&spec.merged, &mut rng);
                let case = Case { function: function.into(), args, typed: 0, edge: false };
                if !case.has_total() {
                    continue;
                }
                let start = if function == "TRIMRANGE" { 1 } else { 3 };
                let pos = case.args[start..].iter().position(|v| rows(v).is_some()).unwrap();
                let inline = case.args[start + pos].is_array();
                let (cells, formula) = case.alone().unwrap();
                assert!(formula.starts_with(&format!("=SUM({function}(")));
                assert_eq!(formula.contains('{'), inline);
                let on_sheet = excel::ours_alone(&cells, &formula, &excel::usual_settings());
                assert_eq!(explore::look(&case, &context).answer, on_sheet["value"]);
                let together = excel::ours(&[case.clone(), case], &excel::usual_settings());
                assert_eq!(together, [on_sheet.clone(), on_sheet.clone()], "{formula}");
                if on_sheet["value"].as_str().is_some_and(|x| x.starts_with("0x")) {
                    reached[pos][usize::from(inline)] = true;
                }
            }
            assert_eq!(reached, [[true; 2]; 2], "{function}");
        }
    }

    #[test]
    fn prices_and_places_line_up_run_short_or_cross() {
        use crate::fuzz::smart::{case::rows, excel};
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let mut rng = Rng::from_seed(317);
        for function in ["ROUND", "ROUNDUP", "ROUNDDOWN", "TRUNC", "DOLLAR", "FIXED"] {
            let spec = DomainSpec::for_function_with_hints(function, &hints).unwrap();
            let mut seen = [false; 4];
            for _ in 0..300 {
                let args = arguments(&spec.merged, &mut rng);
                let Some(prices) = rows(&args[0]) else { continue };
                let places = rows(&args[1]).unwrap();
                let (height, width) = (prices.len().max(places.len()), prices[0].len().max(places[0].len()));
                let kind = if prices.len() > 1 && places.len() == 1 || prices.len() == 1 && places.len() > 1 {
                    0
                } else if prices.len() == places.len() && prices[0].len() == places[0].len() {
                    1
                } else {
                    assert_eq!(prices.len() * prices[0].len(), places.len() * places[0].len() + 1);
                    if prices.last().unwrap().last().unwrap() != "pending" { continue }
                    if height > 1 { 2 } else { 3 }
                };
                if seen[kind] { continue }
                let case = Case { function: function.to_owned(), args, typed: 0, edge: false };
                assert!(case.ordinary());
                let answer = &excel::ours(&[case], &excel::usual_settings())[0];
                let spill = answer["spill"].as_array().unwrap();
                assert_eq!((spill.len(), spill[0].as_array().unwrap().len()), (height, width));
                assert!(!answer["value"].as_str().unwrap().starts_with("error:"));
                if kind >= 2 {
                    assert!(spill[height - 1][width - 1].as_str().unwrap().starts_with("error:"));
                }
                seen[kind] = true;
                if seen.iter().all(|&s| s) { break }
            }
            assert_eq!(seen, [true; 4], "{function}");
        }
    }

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
                let case = Case { function: function.to_owned(), args, typed: 0, edge: false };
                case.alone().unwrap();
                plain += usize::from(case.ordinary());
            }
            assert!(plain >= 100, "{function}: {plain} of 200");
        }
    }
}
