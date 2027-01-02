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

/// The first day of a month, counted from January 1900.
fn month_start(month: i64) -> f64 {
    let (years, month) = (month.div_euclid(12), month.rem_euclid(12));
    let days = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][month as usize];
    // 1900 is a leap year to Excel, so every fourth year from 1900 on has a day more until 2099.
    let leaps = years / 4 + i64::from(years % 4 != 0 || month > 1);
    (years * 365 + days + leaps + 1) as f64
}

/// A history with a season, as shops, sites and meters have them: its values and its dates. The season is a wave, a
/// sharp peak in each period, or a level for each part of it.
fn history(rng: &mut Rng) -> (Value, Value) {
    let period = *rng.pick(&[4, 6, 7, 12, 12, 12, 24]);
    let count = (period * (2 + rng.gen_range(5)) + rng.gen_range(period)).min(60);
    let (level, trend) = (whole(rng, 20, 5000), rng.uniform(-0.01, 0.03));
    let (swing, noise) = (rng.uniform(0.1, 1.5), *rng.pick(&[0.0, 0.01, 0.05, 0.2]));
    let (way, peak) = (rng.gen_range(3), rng.gen_range(period));
    let parts: Vec<f64> = (0..period).map(|_| rng.uniform(-0.5, 0.5)).collect();
    let digits = *rng.pick(&[1.0, 1.0, 100.0]);
    let value = |i: usize, rng: &mut Rng| {
        let season = match way {
            0 => (std::f64::consts::TAU * (i % period) as f64 / period as f64).sin() * 0.5,
            1 => f64::from(u8::from(i % period == peak)) * 2.0,
            _ => parts[i % period],
        };
        let value = level * (1.0 + trend * i as f64 + swing * season + noise * rng.uniform(-1.0, 1.0));
        hex_f64((value * digits).round() / digits)
    };
    let start = rng.gen_i64_inclusive(1440, 1500);
    let (step, first) = (rng.gen_range(5), whole(rng, 43_800, 45_600));
    let date = |i: i64| match step {
        0 | 1 => month_start(start + i),
        2 => first + i as f64,
        3 => first + 7.0 * i as f64,
        _ => i as f64 + 1.0,
    };
    let column = |cells: Vec<Value>| json!({"range": cells.into_iter().map(|cell| [cell]).collect::<Vec<_>>()});
    (column((0..count).map(|i| value(i, rng)).collect()), column((0..count as i64).map(|i| hex_f64(date(i))).collect()))
}

/// Counts near the one expected, among tens to a thousand million trials: far from it every chance is 0 or 1.
fn counts(spec: &MergedSpec, out: &mut [Value], rng: &mut Rng) {
    let given = out.len();
    let named = |name: &str| spec.args.iter().take(given).position(|arg| arg.name.eq_ignore_ascii_case(name));
    if rng.chance(0.5) {
        return;
    }
    let near = |mean: f64, spread: f64, rng: &mut Rng| (mean + spread * rng.uniform(-6.0, 6.0)).round().max(0.0);
    if let (Some(trials), Some(chance)) = (named("trials"), named("probability_s"))
        && let Some(p) = number(&out[chance]).filter(|p| *p > 0.0 && *p < 1.0)
    {
        let n = (10.0_f64).powf(rng.uniform(1.0, 9.0)).round();
        out[trials] = hex_f64(n);
        let spread = (n * p * (1.0 - p)).sqrt();
        if let Some(low) = named("number_s") {
            let from = near(n * p, spread, rng).min(n);
            out[low] = hex_f64(from);
            if let Some(high) = named("number_s2") {
                let wide = if rng.chance(0.5) { whole(rng, 0, 20) } else { (spread * rng.uniform(0.0, 3.0)).round() };
                out[high] = hex_f64((from + wide).min(n));
            }
        }
    }
    if let (Some(x), Some(mean), true) = (named("x"), named("mean"), spec.function.starts_with("POISSON")) {
        let expected = ((10.0_f64).powf(rng.uniform(0.0, 5.0)) * 10.0).round() / 10.0;
        out[mean] = hex_f64(expected);
        out[x] = hex_f64(near(expected, expected.sqrt(), rng));
    }
}

/// A line of fields or a small table. Adjacent separators leave a field empty,
/// short rows need padding and two delimiters can have a common prefix.
fn delimited(split: bool, out: &mut [Value], rng: &mut Rng) {
    let &(column, alternate, row) = rng.pick(&[
        (",", ";", "|"),
        (",", ", ", ";"),
        ("-", "--", "/"),
        (":", "::", ";"),
        (" ", "/", "|"),
        ("x", "X", ";"),
        ("=", ":", ","),
    ]);
    let several = rng.chance(0.4);
    let records = if split && out.len() > 2 { 2 + rng.gen_range(3) } else { 1 };
    let mut text = String::new();
    for r in 0..records {
        if r > 0 {
            text.push_str(row);
        }
        let fields = if r == 0 { 3 + rng.gen_range(3) } else { 1 + rng.gen_range(4) };
        for c in 0..fields {
            if c > 0 {
                text.push_str(if several && rng.chance(0.5) { alternate } else { column });
            }
            if rng.chance(0.8) {
                text.push_str(*rng.pick(&["A", "B", "42", "007", "East", "West", "café", "東京"]));
            }
        }
    }
    out[0] = text.into();
    out[1] = if several { json!([column, alternate]) } else { json!(column) };
    if let Some(third) = out.get_mut(2) {
        *third = if split { json!(row) } else { hex_f64(*rng.pick(&[-3.0, -2.0, -1.0, 1.0, 2.0, 3.0])) };
    }
    for flag in out.iter_mut().take(5).skip(3) {
        *flag = hex_f64(whole(rng, 0, 1));
    }
}

/// A small ledger with at least one line in the intersection. Two other
/// lines miss just the first or just the second condition.
fn intersecting(count: bool, out: &mut [Value], rng: &mut Rng) {
    let rows = 5 + rng.gen_range(8);
    let line = rng.gen_range(rows);
    let horizontal = rng.chance(0.2);
    let range = |values: Vec<Value>| {
        if horizontal {
            json!({ "range": [values] })
        } else {
            json!({ "range": values.into_iter().map(|v| [v]).collect::<Vec<_>>() })
        }
    };
    let first = usize::from(!count);
    if !count {
        out[0] = range((0..rows).map(|_| hex_f64(whole(rng, 1, 1000))).collect());
    }
    for (i, pair) in out[first..].chunks_exact_mut(2).enumerate() {
        let (test, yes, no) = match rng.gen_range(6) {
            0 => (json!("paid"), json!("Paid"), json!("Pending")),
            1 => (json!("E*"), json!("East"), json!("West")),
            2 => (json!("<>closed"), json!("Open"), json!("Closed")),
            3 => (json!("A~*"), json!("A*"), json!("AB")),
            _ => {
                let cut = whole(rng, 2, 99);
                (json!(format!(">={cut}")), hex_f64(cut), hex_f64(cut - 1.0))
            }
        };
        let cell = |r| {
            let hit = match (r + rows - line) % rows {
                0 => true,
                1 => i != 0,
                2 => i != 1,
                _ => rng.chance(0.6),
            };
            if hit { yes.clone() } else { no.clone() }
        };
        pair[0] = range((0..rows).map(cell).collect());
        pair[1] = test;
    }
}

/// An order can have several tags or quantities. Only one of them
/// satisfies the filter. Try it first, then last, and sometimes leave
/// another order without the field at all.
fn xml_orders(rng: &mut Rng) -> [Value; 2] {
    let (field, miss, hit, test) = if rng.chance(0.5) {
        let &(a, b) = rng.pick(&[("Red", "Blue"), ("Open", "Paid"), ("New", "Used")]);
        ("tag", a.to_owned(), b.to_owned(), format!("tag!='{a}'"))
    } else {
        let limit = rng.gen_i64_inclusive(2, 20);
        let low = rng.gen_i64_inclusive(1, limit - 1).to_string();
        let high = rng.gen_i64_inclusive(limit + 1, 40).to_string();
        if rng.chance(0.5) {
            ("qty", low, high, format!("qty>{limit}"))
        } else {
            ("qty", high, low, format!("qty<{limit}"))
        }
    };
    let pair = if rng.chance(0.5) { vec![&hit, &miss] } else { vec![&miss, &hit] };
    let mut records = vec![pair, vec![&hit], vec![&miss]];
    if rng.chance(0.5) {
        records.push(Vec::new());
    }
    let mut xml = String::from("<list>");
    for fields in records {
        let amount = rng.gen_i64_inclusive(10, 999);
        xml += &format!("<order amount='{amount}'>");
        for value in fields {
            xml += &format!("<{field}>{value}</{field}>");
        }
        xml += "</order>";
    }
    xml += "</list>";
    [xml.into(), format!("//order[{test}]/@amount").into()]
}

/// Each product has a label in the default language and one translation.
/// Only the translation has its own language attribute.
fn xml_labels(rng: &mut Rng) -> [Value; 2] {
    let &(lang, book, pen) = rng.pick(&[
        ("fr", "Livre", "Stylo"), ("de", "Buch", "Stift"), ("es", "Libro", "Bolígrafo"), ("it", "Libro", "Penna"),
    ]);
    let tag = rng.pick(&["name", "title", "label"]);
    let region = rng.pick(&["en-GB", "en-US", "en-AU"]);
    let mut list = format!("<list xml:lang='{region}'>");
    for (original, translation) in [("Book", book), ("Pen", pen)] {
        list.push_str(&format!("<{tag}>{original}</{tag}><{tag} xml:lang='{lang}'>{translation}</{tag}>"));
    }
    list.push_str("</list>");
    let test = match rng.gen_range(5) {
        0 => "not(@xml:lang)".to_owned(),
        4 => format!("@xml:lang='{lang}'"),
        1 => format!("lang('{lang}')"),
        2 => format!("lang('{region}')"),
        _ => "lang('en')".to_owned(),
    };
    [list.into(), format!("//{tag}[{test}]").into()]
}

/// A date followed by a timestamp from a log. Ask for both in one
/// column so a change of type is visible even when the first date agrees.
fn xml_times(rng: &mut Rng) -> [Value; 2] {
    let month = rng.gen_i64_inclusive(1, 12);
    let day = rng.gen_i64_inclusive(1, 27);
    let hour = rng.gen_i64_inclusive(0, 23);
    let minute = rng.pick(&["00", "15", "30", "45"]);
    let suffix = rng.pick(&["", ":00", ":00Z"]);
    let date = format!("2024-{month:02}-{day:02}");
    let time = format!("2024-{month:02}-{:02}T{hour:02}:{minute}{suffix}", day + 1);
    if rng.chance(0.5) {
        [format!("<log><at>{date}</at><at>{time}</at></log>").into(), "//at".into()]
    } else {
        [format!("<log><entry at='{date}'/><entry at='{time}'/></log>").into(), "//entry/@at".into()]
    }
}

/// A list and a path into it. Put plain and signed numbers in the same list
/// so a comparison in the path can select a different set than one on the sheet.
fn xml(rng: &mut Rng) -> [Value; 2] {
    if rng.chance(0.25) {
        return xml_orders(rng);
    }
    if rng.chance(0.16) {
        return xml_labels(rng);
    }
    let &(namespace, prefix) =
        rng.pick(&[("", ""), ("", ""), (" xmlns='urn:list'", ""), (" xmlns:p='urn:list'", "p:")]);
    let tag = format!("{prefix}{}", rng.pick(&["item", "price", "entry"]));
    let count = 2 + rng.gen_range(3);
    let choice = rng.gen_range(9);
    // Each position after the prefix should find two items, so either
    // filter tests both which items match and how their IDs spill.
    let count = if choice == 7 { 4 } else { count };
    let suffix = if choice == 7 { *rng.pick(&["A", "Pro", "-12"]) } else { "" };
    let path = match choice {
        0 => format!("//{tag}/@id"),
        1 => format!("//{tag}[{}]", 1 + rng.gen_range(count)),
        2 => format!("//{tag}[@id=\"{}\"]", 1 + rng.gen_range(count)),
        3 => format!("/list/{tag}"),
        4 => format!("//{tag}/@id | //{tag}/@amount"),
        5 => format!("//{tag}[@amount>0]"),
        6 => format!("//{tag}[.>0]"),
        7 => format!("//{tag}[substring(.,{})='{suffix}']/@id", rng.pick(&[2, 3])),
        8 if rng.chance(0.8) => return xml_times(rng),
        _ => format!("//{tag}"),
    };
    let values =
        ["007", "2.50", "12%", "-1", "TRUE", "False", "9:30", "2024-03-01", "East", "A &amp; B", " café ", "#N/A"];
    let mut list = format!("<list{namespace}>");
    for id in 1..=count {
        let amount = match id {
            1 => *rng.pick(&["+6", "2E1", "8.50"]),
            2 => "15",
            _ => *rng.pick(&["-4", "0", "1.5", "+10"]),
        };
        // The same code after a one-unit and a two-unit UTF-16 prefix.
        let value = match (choice, id) {
            (7, 1 | 4) => format!("{}{suffix}", rng.pick(&["📦", "𠀀", "😀"])),
            (7, 2 | 3) => format!("{}{suffix}", rng.pick(&["X", "é", "4"])),
            (6, _) => amount.to_owned(),
            _ => (*rng.pick(&values)).to_owned(),
        };
        // A union of attributes can give a different answer when the
        // document puts amount first, even on just one of the items.
        let fields = if choice == 4 && rng.chance(0.5) {
            format!("amount='{amount}' id='{id}'")
        } else {
            format!("id='{id}' amount='{amount}'")
        };
        list += &format!("<{tag} {fields}>{value}</{tag}>");
    }
    list += "</list>";
    [list.into(), path.into()]
}

/// Put holidays near the dates people are counting, in both directions.
fn holidays(function: &str, out: &mut [Value], rng: &mut Rng) {
    let Some(start) = number(&out[0]).map(f64::trunc) else { return };
    let span = whole(rng, 1, 31);
    let sign = if rng.chance(0.3) { -1.0 } else { 1.0 };
    let days = sign * span;
    out[1] = hex_f64(if function.starts_with("NETWORK") { start + days } else { days });
    let intl = function.ends_with(".INTL");
    if intl && out.len() > 2 {
        out[2] = if rng.chance(0.5) {
            let first = if rng.chance(0.5) { 1 } else { 11 };
            hex_f64(whole(rng, first, first + 6))
        } else {
            // At least one working day.
            format!("{:07b}", rng.gen_range(127)).into()
        };
    }
    if let Some(list) = out.get_mut(if intl { 3 } else { 2 }) {
        let day = |offset: f64| hex_f64(start + sign * offset);
        let holiday = whole(rng, 1, span as i64);
        let second = if rng.chance(0.3) { holiday } else { holiday + 1.0 };
        *list = json!({"range": [[day(holiday)], [day(second)], [day(0.0)], [day(span)]]});
    }
}

/// An import with margins, gaps and missing readings. A gap is a genuine
/// blank, unlike a zero. Keep two populated corners so both dimensions matter.
fn import_table(trim: bool, out: &mut [Value], rng: &mut Rng) {
    let (rows, cols) = (4 + rng.gen_range(5), 4 + rng.gen_range(4));
    let mut cells = vec![vec![Value::Null; cols]; rows];
    let margin = |rng: &mut Rng| usize::from(trim && rng.chance(0.75));
    let (top, left, last, right) = (margin(rng), margin(rng), rows - 1 - margin(rng), cols - 1 - margin(rng));
    for row in &mut cells[top..=last] {
        for item in &mut row[left..=right] {
            *item = match rng.gen_range(10) {
                0 | 1 => Value::Null,
                2 => json!({"error": "NA"}),
                3 => json!("missing"),
                _ => hex_f64(whole(rng, 0, 50)),
            };
        }
    }
    cells[top][left] = json!("A");
    cells[last][right] = hex_f64(0.0);
    out[0] = json!({"range": cells});
    if let Some(mode) = out.get_mut(1) {
        *mode = hex_f64(whole(rng, 0, 3));
    }
    if let Some(mode) = out.get_mut(2) {
        *mode = if trim { hex_f64(whole(rng, 0, 3)) } else { json!(rng.chance(0.5)) };
    }
}

/// A code with and without its optional first character. In 0*0 the same
/// digit can fill either position, so the single zero must still match.
fn optional_prefix(rng: &mut Rng) -> (Value, Value, Value) {
    let last = *rng.pick(&["0", "7", "A", "X", "-", "é", "東"]);
    let first = if rng.chance(0.5) { last } else { "0" };
    let repeat = rng.pick(&["*", "?", "{0,2}"]);
    let end = if rng.chance(0.5) { "$" } else { "" };
    (json!(format!("{first}{repeat}{last}{end}")), json!(last), json!(format!("{first}{last}")))
}

/// A list of transactions with different amounts on the first and last match.
/// Match a repeated key, or find two distinct order codes with one regular expression.
pub(super) fn repeated_key(function: &str, rng: &mut Rng) -> Vec<Value> {
    let &(key, other, pattern) = rng.pick(&[
        ("East", "West", "E*"),
        ("A-12", "B-12", "A-??"),
        ("x*y", "xby", "x~*y"),
        ("007", "008", "*7"),
        ("R?", "R1", "R~?"),
    ]);
    let len = 4 + rng.gen_range(9);
    let first = rng.gen_range(len / 2);
    let last = len - 1 - rng.gen_range(len / 2);
    let along = rng.chance(0.5);
    let wild = function == "MATCH" || rng.chance(0.35);
    let (word, labels, mode) = if !wild && rng.chance(0.125) {
        let (pattern, short, long) = optional_prefix(rng);
        let mut labels = vec![json!("other"); len];
        labels[first] = short;
        labels[last] = long;
        (pattern, labels, 3.0)
    } else if !wild && rng.chance(0.35) {
        // A prefix alone would also take the short codes. Only the two
        // different three-digit codes match the whole pattern.
        let prefix = rng.pick(&["AB", "NY", "Ref", "ID"]);
        let start = rng.gen_range(1000);
        let end = (start + 1 + rng.gen_range(999)) % 1000;
        let mut labels = vec![json!(format!("{prefix}-{:02}", start % 100)); len];
        labels[first] = json!(format!("{prefix}-{start:03}"));
        labels[last] = json!(format!("{prefix}-{end:03}"));
        (json!(format!(r"^{prefix}-\d{{3}}$")), labels, 3.0)
    } else {
        let labels = (0..len).map(|i| json!(if i == first || i == last { key } else { other })).collect();
        (json!(if wild { pattern } else { key }), labels, if wild { 2.0 } else { 0.0 })
    };
    let mut args = vec![word, super::ordinary::records(vec![labels], along)];
    if function == "XLOOKUP" {
        let price = rng.gen_i64_inclusive(1, 500);
        let mut fields = vec![(0..len).map(|i| hex_f64((price + i as i64) as f64)).collect()];
        if rng.chance(0.45) {
            fields.push((0..len).map(|_| hex_f64(whole(rng, 1, 10))).collect());
        }
        args.push(super::ordinary::records(fields, along));
        args.push(json!("missing"));
    }
    if function == "MATCH" {
        args.push(hex_f64(0.0));
    } else {
        args.push(hex_f64(mode));
        args.push(hex_f64(if rng.chance(0.7) { -1.0 } else { 1.0 }));
    }
    args
}

/// A run of ranks, like the top three sales or a summary of quartiles.
/// Some requests include an endpoint that only part of the family accepts.
fn ranks(function: &str, rng: &mut Rng) -> [Value; 2] {
    let n = 9 + rng.gen_range(10);
    let sales: Vec<_> = (0..n).map(|_| [hex_f64(whole(rng, 1, 200))]).collect();
    let ends = rng.chance(0.3);
    let positions = match function {
        "LARGE" | "SMALL" if ends => [1.0, n as f64, (n + 1) as f64],
        "LARGE" | "SMALL" => [1.0, 2.0, 3.0],
        _ if function.starts_with("QUARTILE") && ends => [0.0, 2.0, 4.0],
        _ if function.starts_with("QUARTILE") => [1.0, 2.0, 3.0],
        _ if ends => [0.0, 0.5, 1.0],
        _ => [0.25, 0.5, 0.75],
    };
    let picks = positions.map(hex_f64);
    let grid = if rng.chance(0.5) { json!([picks]) } else { json!(picks.map(|p| [p])) };
    let selectors = if rng.chance(0.5) { json!({"range": grid}) } else { grid };
    [json!({"range": sales}), selectors]
}

/// Move between February's last day and the end of a longer month. The
/// existing day-count and unit choices still apply to the same pair.
fn month_ends(function: &str, out: &mut [Value], rng: &mut Rng) {
    let february = 12 * rng.gen_i64_inclusive(90, 135) + 1;
    let end = |month| hex_f64(month_start(month + 1) - 1.0);
    let offset = *rng.pick(&[-13, -6, -2, -1, 1, 2, 6, 11]);
    let other = february + offset;
    if matches!(function, "EDATE" | "EOMONTH") {
        out[0] = end(other);
        out[1] = hex_f64(-offset as f64);
    } else {
        out[0] = end(february.min(other));
        out[1] = end(february.max(other));
    }
}

/// Two series with one observation on each side of a pair.
pub(super) fn paired_series(function: &str) -> bool {
    matches!(
        function,
        "SUMXMY2" | "SUMX2MY2" | "SUMX2PY2" | "CORREL" | "PEARSON" | "COVAR" | "COVARIANCE.P" | "COVARIANCE.S"
        | "RSQ" | "SLOPE" | "INTERCEPT" | "STEYX"
    )
}

/// Two measurements of the same series. A gap on either side should
/// leave a different pair out. One series may be laid out across a row.
fn paired(rng: &mut Rng) -> [Value; 2] {
    let n = 6 + rng.gen_range(7);
    let first = rng.gen_range(n);
    let second = (first + 1 + rng.gen_range(n - 1)) % n;
    [first, second].map(|gap| {
        let mut values: Vec<_> = (0..n).map(|_| hex_f64(whole(rng, 0, 100))).collect();
        values[gap] = match rng.gen_range(3) {
            0 => Value::Null,
            1 => json!("pending"),
            _ => json!(false),
        };
        super::ordinary::records(vec![values], rng.chance(0.5))
    })
}

/// A small import with two or three separators used in rotation. Keep a
/// blank cell among the fields so ignoring gaps changes which separator
/// goes before the next one.
fn join_records(out: &mut [Value], rng: &mut Rng) {
    let &(first, second) = rng.pick(&[(", ", "; "), (" | ", " / "), ("-", ":"), ("=", ",")]);
    let mut separators = vec![first, second];
    if rng.chance(0.3) {
        separators.push(" · ");
    }
    out[0] = if rng.chance(0.5) {
        json!([separators])
    } else {
        json!({"range": separators.iter().map(|s| [s]).collect::<Vec<_>>()})
    };
    out[1] = json!(rng.chance(0.5));
    let mut cells = Vec::new();
    for _ in 0..2 + rng.gen_range(4) {
        let label = rng.pick(&["North", "East", "A-101", "007"]);
        let item = rng.pick(&["Open", "Box", "East", "XL"]);
        cells.push([json!(label), json!(item), hex_f64(whole(rng, 0, 50))]);
    }
    cells[0][1] = Value::Null;
    out[2] = json!({"range": cells});
}

/// Give a pattern something to match twice. Extract both matches or the fields of one code.
fn regex_records(extract: bool, out: &mut [Value], rng: &mut Rng) {
    let (text, pattern, mode) = if rng.chance(0.3) {
        // Two code points per flag. A dot before \X moves the start inside a pair.
        let flags = ["🇿🇦", "🇨🇦", "🇮🇳", "🇧🇷", "🇩🇪", "🇳🇱"];
        let count = *rng.pick(&[2, 2, 3]);
        let text: String = (0..count).map(|_| *rng.pick(&flags)).collect();
        let unit = *rng.pick(&[r"\X", r".\X", ".."]);
        let pattern = if extract { unit.to_owned() } else { format!("^{}$", unit.repeat(count)) };
        (text, pattern, 1.0)
    } else {
        let code = |rng: &mut Rng| {
            let prefix = rng.pick(&["AB", "NY", "de", "ÉT", "AA"]);
            let separator = rng.pick(&["-", "/"]);
            format!("{prefix}{separator}{:03}", rng.gen_range(1000))
        };
        let text = format!("{}; {}", code(rng), code(rng));
        let pattern = *rng.pick(&[r"([A-Z]{2})[-/](\d{3})", r"(\w{2})([-/])(\d+)", r"(\p{L}{2})[-/](\d{3})"]);
        (text, pattern.to_owned(), *rng.pick(&[1.0, 2.0]))
    };
    out[0] = text.into();
    out[1] = pattern.into();
    if extract && let Some(arg) = out.get_mut(2) {
        *arg = hex_f64(mode);
    }
    if let Some(arg) = out.get_mut(if extract { 3 } else { 2 }) {
        *arg = hex_f64(whole(rng, 0, 1));
    }
}

/// A part of `text`, by whole characters.
fn part(text: &str, rng: &mut Rng) -> String {
    let letters: Vec<char> = text.chars().collect();
    let from = rng.gen_range(letters.len().max(1));
    letters.iter().skip(from).take(1 + rng.gen_range(3)).collect()
}

/// These functions select rows or columns of a table.
pub(super) fn selects_axis(function: &str) -> bool {
    matches!(function, "INDEX" | "TAKE" | "DROP" | "CHOOSECOLS" | "CHOOSEROWS")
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

    if matches!(function, "REGEXTEST" | "REGEXEXTRACT" | "REGEXREPLACE") && rng.chance(1.0 / 16.0) {
        let (pattern, short, long) = optional_prefix(rng);
        out[0] = super::ordinary::records(vec![vec![short, long]], rng.chance(0.5));
        out[1] = pattern;
        // Compare first matches. Extracting all matches could give a nested array.
        out[2..].fill(hex_f64(0.0));
        if function == "REGEXREPLACE" {
            out[2] = json!("new");
        }
        return;
    }
    if matches!(function, "REGEXEXTRACT" | "REGEXTEST") && rng.chance(0.6) {
        regex_records(function == "REGEXEXTRACT", out, rng);
        return;
    }
    if matches!(function, "TEXTSPLIT" | "TEXTBEFORE" | "TEXTAFTER") && rng.chance(0.75) {
        delimited(function == "TEXTSPLIT", out, rng);
        return;
    }
    if matches!(function, "SUMIFS" | "AVERAGEIFS" | "COUNTIFS" | "MINIFS" | "MAXIFS") && given >= 4 && rng.chance(0.6) {
        intersecting(function == "COUNTIFS", out, rng);
        return;
    }
    if function == "FILTERXML" {
        let [list, path] = xml(rng);
        (out[0], out[1]) = (list, path);
        return;
    }
    if matches!(function, "NETWORKDAYS" | "NETWORKDAYS.INTL" | "WORKDAY" | "WORKDAY.INTL") && rng.chance(0.75) {
        holidays(function, out, rng);
        return;
    }
    if matches!(function, "TRIMRANGE" | "TOCOL" | "TOROW") && rng.chance(0.65) {
        import_table(function == "TRIMRANGE", out, rng);
        return;
    }
    if matches!(
        function,
        "LARGE" | "SMALL" | "QUARTILE" | "QUARTILE.INC" | "QUARTILE.EXC" | "PERCENTILE" | "PERCENTILE.INC" | "PERCENTILE.EXC"
    ) && rng.chance(0.35) {
        let [data, choices] = ranks(function, rng);
        (out[0], out[1]) = (data, choices);
        return;
    }
    if matches!(function, "EDATE" | "EOMONTH" | "DAYS360" | "DATEDIF" | "YEARFRAC") && rng.chance(0.45) {
        month_ends(function, out, rng);
    }
    if paired_series(function) && rng.chance(0.4) {
        let [left, right] = paired(rng);
        (out[0], out[1]) = (left, right);
        return;
    }
    if function == "TEXTJOIN" && rng.chance(0.5) {
        join_records(out, rng);
        return;
    }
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
        // In a real table INDEX can return a whole row or column. A negative
        // position selects from the other end in the newer array functions.
        if selects_axis(function) && height > 1 && width > 1 && given >= 3 && rng.chance(0.7) {
            let mut position = |n| whole(rng, 1, n) * if rng.chance(0.5) { 1.0 } else { -1.0 };
            match function {
                "INDEX" => {
                    out[1] = hex_f64(whole(rng, 1, height));
                    out[2] = hex_f64(whole(rng, 1, width));
                    out[1 + rng.gen_range(2)] = hex_f64(0.0);
                    if let Some(area) = out.get_mut(3) {
                        *area = hex_f64(1.0);
                    }
                    return;
                }
                "TAKE" | "DROP" => {
                    out[1] = hex_f64(position(height - 1));
                    out[2] = hex_f64(position(width - 1));
                    return;
                }
                "CHOOSECOLS" | "CHOOSEROWS" => {
                    let n = if function == "CHOOSECOLS" { width } else { height };
                    for arg in &mut out[1..] {
                        *arg = hex_f64(position(n));
                    }
                    return;
                }
                _ => {}
            }
        }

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
    if let Some(at) = named("timeline").filter(|_| rng.chance(0.8)) {
        let (values, timeline) = history(rng);
        out[at] = timeline;
        if let Some(at) = named("values") {
            out[at] = values;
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
    counts(spec, out, rng);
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
    use super::month_start;
    use crate::fuzz::domain::DomainSpec;
    use crate::fuzz::rng::Rng;
    use crate::fuzz::smart::case::Case;
    use crate::fuzz::smart::{explore, ordinary};
    use crate::fuzz::steer::touchstone_bulk_context;

    fn everyday_cases(function: &str, seed: u64) -> Vec<Case> {
        let hints = crate::fuzz::hints::load_default_hints().unwrap();
        let spec = DomainSpec::for_function_with_hints(function, &hints).unwrap();
        let mut rng = Rng::from_seed(seed);
        (0..96)
            .map(|_| Case {
                function: function.to_owned(),
                args: ordinary::arguments(&spec.merged, &mut rng),
                typed: if rng.chance(0.5) { u32::MAX } else { 0 },
                edge: false,
            })
            .collect()
    }

    #[test]
    fn a_pattern_can_match_a_code_even_without_its_prefix() {
        use crate::fuzz::smart::excel;
        for function in ["REGEXTEST", "REGEXEXTRACT", "REGEXREPLACE", "XMATCH", "XLOOKUP"] {
            let pattern = usize::from(function.starts_with("REGEX"));
            let mut pairs = Vec::new();
            for mut case in everyday_cases(function, 914) {
                let Some(text) = case.args[pattern].as_str() else { continue };
                if !text.contains(['*', '?', '{']) || (pattern == 0 && case.args[case.args.len() - 2] != crate::fuzz::rng::hex_f64(3.0)) {
                    continue;
                }
                let required = text.replace("{0,2}", "{1,2}").replace('*', "+").replace('?', "{1}");
                if required == text {
                    continue;
                }
                if pattern == 0 {
                    // Forward search visits the shorter code first.
                    *case.args.last_mut().unwrap() = crate::fuzz::rng::hex_f64(1.0);
                }
                pairs.push(case.clone());
                case.args[pattern] = required.into();
                pairs.push(case);
            }
            let answers = excel::ours(&pairs, &excel::usual_settings());
            assert!(answers.chunks_exact(2).any(|pair| {
                if pattern == 0 {
                    pair[0] != pair[1] && pair.iter().all(|answer| super::number(&answer["value"]).is_some())
                } else {
                    pair[0]["value"] != pair[1]["value"] && pair.iter().all(|answer| answer["spill"].is_array())
                }
            }), "{function}");
        }
    }

    #[test]
    fn regex_patterns_reach_multiple_codes_their_fields_and_the_middle_of_a_flag() {
        use crate::fuzz::smart::excel;
        for function in ["REGEXEXTRACT", "REGEXTEST"] {
            let cases = everyday_cases(function, 73);
            let answers = excel::ours(&cases, &excel::usual_settings());
            let mut modes = [0; 2];
            let mut pairs = 0;
            let mut matched = 0;
            for (case, answer) in cases.iter().zip(answers) {
                if case.args[1].as_str().is_some_and(|pattern| pattern.contains(r".\X")) {
                    let text = case.args[0].as_str().unwrap();
                    assert!(text.chars().all(|c| ('\u{1f1e6}'..='\u{1f1ff}').contains(&c)));
                    assert!(matches!(text.chars().count(), 4 | 6));
                    pairs += 1;
                }
                if !case.args[0].as_str().is_some_and(|text| text.contains("; ")) {
                    continue;
                }
                matched += usize::from(answer["value"] == "logical:True");
                if answer["spill"][0].as_array().is_some_and(|row| row.len() >= 2) {
                    for (index, mode) in [1.0, 2.0].into_iter().enumerate() {
                        modes[index] += usize::from(case.args.get(2).and_then(super::number) == Some(mode));
                    }
                }
            }
            assert!(pairs > 0, "{function}");
            if function == "REGEXEXTRACT" {
                assert!(modes.iter().all(|&n| n > 0), "{modes:?}");
            } else {
                assert!(matched > 0);
            }
        }
    }

    #[test]
    fn everyday_delimiters_split_tables_and_find_fields_from_the_right() {
        use crate::fuzz::smart::excel;
        for function in ["TEXTSPLIT", "TEXTBEFORE", "TEXTAFTER"] {
            let cases = everyday_cases(function, 19);
            let answers = excel::ours(&cases, &excel::usual_settings());
            let reached = cases
                .iter()
                .zip(&answers)
                .filter(|(case, answer)| {
                    if function == "TEXTSPLIT" {
                        let spill = &answer["spill"];
                        spill.as_array().is_some_and(|rows| rows.len() > 1)
                            && spill[0].as_array().is_some_and(|row| row.len() > 1)
                    } else {
                        case.args.get(2).and_then(super::number).is_some_and(|n| n < 0.0)
                            && answer["value"].as_str().is_some_and(|v| v.starts_with("text:") && v != "text:")
                    }
                })
                .count();
            assert!(reached >= 8, "{function} reached only {reached} of 96");
        }
    }

    #[test]
    fn removing_either_condition_changes_the_answer() {
        use crate::fuzz::smart::excel;
        for function in ["SUMIFS", "AVERAGEIFS", "COUNTIFS", "MINIFS", "MAXIFS"] {
            let first = usize::from(function != "COUNTIFS");
            let mut cases = everyday_cases(function, 7);
            cases.retain(|case| case.args.len() >= first + 4);
            let answers = excel::ours(&cases, &excel::usual_settings());
            let without = |index: usize| {
                let mut shorter = cases.clone();
                for case in &mut shorter {
                    case.args.drain(index..index + 2);
                }
                excel::ours(&shorter, &excel::usual_settings())
            };
            let mut different = 0;
            for ((both, left), right) in answers.iter().zip(without(first + 2)).zip(without(first)) {
                if let (Some(b), Some(l), Some(r)) =
                    (super::number(&both["value"]), super::number(&left["value"]), super::number(&right["value"]))
                    && b != 0.0
                    && b != l
                    && b != r
                {
                    different += 1;
                }
            }
            assert!(different >= 3, "{function}: both conditions mattered only {different} times");
        }
    }

    #[test]
    fn everyday_xml_selects_values_and_fields_of_the_same_item() {
        use crate::fuzz::smart::excel;
        let cases = everyday_cases("FILTERXML", 42);
        let answers = excel::ours(&cases, &excel::usual_settings());
        let spills = |path: &str| {
            cases.iter().zip(&answers).any(|(case, answer)| {
                answer["spill"].is_array() && case.args[1].as_str().is_some_and(|s| s.contains(path))
            })
        };
        assert!(spills(" | "));
        assert!(spills("[.>0]"));
        assert!(spills("[@amount>0]"));
        assert!(spills("[substring("));
        for (case, answer) in cases.iter().zip(&answers) {
            let path = case.args[1].as_str().unwrap_or_default();
            if path.contains("[substring(") && answer["spill"].is_array() {
                let ids = if path.contains(".,2)") { [2.0, 3.0] } else { [1.0, 4.0] };
                assert_eq!(answer["spill"], serde_json::json!(ids.map(|id| [super::hex_f64(id)])), "{path}");
            }
        }
        assert!(cases.iter().zip(&answers).any(|(case, answer)| {
            let list = case.args[0].as_str().unwrap_or_default();
            case.args[1].as_str().is_some_and(|path| path.contains(" | "))
                && list.contains("' amount='") && list.contains("' id='") && answer["spill"].is_array()
        }));
        for kind in ["0x", "text:", "logical:"] {
            assert!(answers.iter().any(|answer| answer["value"].as_str().is_some_and(|s| s.starts_with(kind))));
        }
        assert!(answers.iter().any(|a| a["spill"].is_null() && a["value"].as_str().is_some_and(|s| s.starts_with("0x"))));
    }

    #[test]
    fn log_times_select_both_entries_from_elements_and_attributes() {
        use crate::fuzz::smart::excel;
        let mut rng = Rng::from_seed(97);
        let logs: Vec<_> = (0..48).map(|_| Case {
            function: "FILTERXML".into(), args: super::xml_times(&mut rng).to_vec(), typed: 0, edge: false,
        }).collect();
        let answers = excel::ours(&logs, &excel::usual_settings());
        for path in ["//at", "//entry/@at"] {
            let mut forms = [false; 3];
            for (case, result) in logs.iter().zip(&answers).filter(|(c, _)| c.args[1] == path) {
                assert_eq!(result["spill"].as_array().unwrap().len(), 2);
                assert!(result["value"].as_str().unwrap().starts_with("0x"));
                let stamp = case.args[0].as_str().unwrap().split_once('T').unwrap().1;
                let kind = match (stamp.matches(':').count(), stamp.contains('Z')) {
                    (1, false) => 0,
                    (2, false) => 1,
                    (2, true) => 2,
                    _ => panic!("unexpected log time {stamp}"),
                };
                forms[kind] = true;
            }
            assert_eq!(forms, [true; 3]);
        }
    }

    #[test]
    fn xml_labels_include_direct_and_inherited_language_tests() {
        use crate::fuzz::smart::excel;
        let mut rng = Rng::from_seed(11);
        let cases: Vec<_> = (0..64)
            .map(|_| Case { function: "FILTERXML".into(), args: super::xml_labels(&mut rng).to_vec(), typed: 0, edge: false })
            .collect();
        let answers = excel::ours(&cases, &excel::usual_settings());
        let mut reached = [false; 4];
        for (case, answer) in cases.iter().zip(answers) {
            let path = case.args[1].as_str().unwrap();
            let list = case.args[0].as_str().unwrap();
            assert_eq!(list.matches("xml:lang=").count(), 3);
            if path.contains("not(@xml:lang)") {
                assert_eq!(answer["spill"], serde_json::json!([["text:Book"], ["text:Pen"]]));
                reached[3] = true;
            } else if path.contains("@xml:lang") {
                assert_eq!(answer["spill"].as_array().unwrap().len(), 2);
                let word = answer["value"].as_str().unwrap().strip_prefix("text:").unwrap();
                let condition = path.split_once('@').unwrap().1.trim_end_matches(']');
                assert!(list.contains(&format!("{condition}>{word}</")));
                reached[0] = true;
            } else {
                assert!(path.contains("[lang("));
                reached[if path.contains("lang('en") { 1 } else { 2 }] = true;
            }
        }
        assert_eq!(reached, [true; 4]);
    }

    #[test]
    fn xml_filters_repeat_the_field_inside_an_order() {
        use crate::fuzz::smart::excel;
        let cases: Vec<_> = everyday_cases("FILTERXML", 39)
            .into_iter()
            .filter(|c| c.args[0].as_str().is_some_and(|s| s.contains("<order ")))
            .collect();
        let answers = excel::ours(&cases, &excel::usual_settings());
        for (field, op) in [("tag", "!="), ("qty", ">"), ("qty", "<")] {
            let adjacent = format!("</{field}><{field}>");
            assert!(cases.iter().zip(&answers).any(|(case, answer)| {
                case.args[0].as_str().is_some_and(|s| s.contains(&adjacent))
                    && case.args[1].as_str().is_some_and(|s| s.contains(op))
                    && super::number(&answer["value"]).is_some()
            }), "{field} {op}");
        }
    }

    #[test]
    fn everyday_holidays_change_working_days_in_both_directions() {
        use crate::fuzz::smart::excel;
        for function in ["WORKDAY", "NETWORKDAYS", "WORKDAY.INTL", "NETWORKDAYS.INTL"] {
            let cases = everyday_cases(function, 23);
            let with = excel::ours(&cases, &excel::usual_settings());
            let mut plain = cases.clone();
            let count = if function.ends_with(".INTL") { 4 } else { 3 };
            for case in &mut plain {
                case.args.truncate(count - 1);
            }
            let without = excel::ours(&plain, &excel::usual_settings());
            let mut changed = [0; 2];
            for ((case, answer), other) in cases.iter().zip(with).zip(without) {
                if case.args.len() == count
                    && case.args[count - 1].get("range").is_some()
                    && let (Some(a), Some(b)) = (super::number(&answer["value"]), super::number(&other["value"]))
                    && a != b
                {
                    changed[usize::from(a > b)] += 1;
                }
            }
            assert!(changed.iter().all(|&n| n > 0), "{function}: {changed:?}");
        }
    }

    #[test]
    fn ordinary_imports_lose_blank_borders_or_skip_gaps_and_errors() {
        use crate::fuzz::smart::excel;
        let settings = excel::usual_settings();
        for function in ["TRIMRANGE", "TOCOL", "TOROW"] {
            let cases = everyday_cases(function, 53);
            // Stop after the first example. Each input can fill many spill cells.
            let answers = cases.chunks(6).flat_map(|part| excel::ours(part, &settings));
            let reached = cases.iter().zip(answers).any(|(case, answer)| {
                let Some(rows) = case.args[0]["range"].as_array() else { return false };
                let Some(spill) = answer["spill"].as_array() else { return false };
                let (height, width) = (rows.len(), rows[0].as_array().unwrap().len());
                if height < 2 || width < 2 {
                    return false;
                }
                let (h, w) = (spill.len(), spill[0].as_array().unwrap().len());
                if function == "TRIMRANGE" {
                    return h < height && w < width;
                }
                let cells = rows.iter().flat_map(|row| row.as_array().unwrap());
                let blanks = cells.clone().filter(|v| v.is_null()).count();
                let errors = cells.filter(|v| v.get("error").is_some()).count();
                blanks > 0 && errors > 0 && h * w + blanks + errors == height * width
            });
            assert!(reached, "{function} did not exercise the import");
        }
    }

    #[test]
    fn regex_lookup_direction_selects_different_codes_and_amounts() {
        use crate::fuzz::smart::excel;
        for function in ["XMATCH", "XLOOKUP"] {
            let mut rng = Rng::from_seed(449);
            let mut cases = Vec::new();
            for _ in 0..64 {
                let mut args = super::repeated_key(function, &mut rng);
                if super::number(&args[args.len() - 2]) != Some(3.0) {
                    continue;
                }
                for direction in [1.0, -1.0] {
                    *args.last_mut().unwrap() = super::hex_f64(direction);
                    cases.push(Case { function: function.to_owned(), args: args.clone(), typed: 0, edge: false });
                }
            }
            assert!(!cases.is_empty(), "{function}");
            let answers = excel::ours(&cases, &excel::usual_settings());
            for (pair, results) in cases.chunks_exact(2).zip(answers.chunks_exact(2)) {
                let labels = super::rows(&pair[0].args[1]).unwrap().concat();
                let hits: Vec<_> = labels.iter().enumerate().filter(|(_, v)| {
                    v.as_str().unwrap().split_once('-').unwrap().1.len() == 3
                }).collect();
                assert_eq!(hits.len(), 2);
                assert_ne!(hits[0].1, hits[1].1);
                let expected = |i: usize| {
                    if function == "XMATCH" {
                        super::hex_f64((i + 1) as f64)
                    } else {
                        let amounts = super::rows(&pair[0].args[2]).unwrap();
                        if amounts.len() == labels.len() { amounts[i][0].clone() } else { amounts[0][i].clone() }
                    }
                };
                for ((index, _), answer) in hits.iter().zip(results) {
                    assert_eq!(answer["value"], expected(*index), "{}", pair[0].shown());
                }
            }
        }
    }

    #[test]
    fn repeated_keys_reach_the_last_match_and_literal_wildcards() {
        use crate::fuzz::smart::excel;
        use crate::fuzz::rng::hex_f64;
        for function in ["XLOOKUP", "XMATCH", "MATCH"] {
            let cases = everyday_cases(function, 19);
            let actual = excel::ours(&cases, &excel::usual_settings());
            let mut escaped = false;
            let mut reverse = false;
            if function == "XLOOKUP" {
                assert!(cases.iter().zip(&actual).any(|(case, answer)| {
                    case.args.last() == Some(&hex_f64(-1.0)) && answer["spill"].is_array()
                }));
            }
            for (case, answer) in cases.iter().zip(&actual) {
                let result = &answer["value"];
                if super::number(result).is_none() {
                    continue;
                }
                if case.args[0].as_str().is_some_and(|s| s.contains("~?") || s.contains("~*")) {
                    escaped = true;
                }
                if function != "MATCH" && case.args.last() == Some(&hex_f64(-1.0)) {
                    let mut forward = case.clone();
                    *forward.args.last_mut().unwrap() = hex_f64(1.0);
                    let other = &excel::ours(&[forward], &excel::usual_settings())[0]["value"];
                    reverse |= super::number(other).is_some() && result != other;
                }
                if escaped && (function == "MATCH" || reverse) {
                    break;
                }
            }
            assert!(escaped, "{function} missed literal wildcard characters");
            assert!(function == "MATCH" || reverse, "{function} did not distinguish the two records");
        }
    }

    #[test]
    fn a_table_can_be_read_at_both_ends_or_by_whole_rows_and_columns() {
        use crate::fuzz::smart::excel;
        for function in ["INDEX", "TAKE", "DROP", "CHOOSECOLS", "CHOOSEROWS"] {
            let cases: Vec<_> = everyday_cases(function, 71)
                .into_iter()
                .filter(|c| c.args.len() >= 3 && c.args[0]["range"].as_array().is_some_and(|rows| rows.len() <= 10))
                .take(16)
                .collect();
            let answers = excel::ours(&cases, &excel::usual_settings());
            let mut reached = [false; 2];
            for (case, answer) in cases.iter().zip(&answers) {
                let Some(input) = case.args[0]["range"].as_array() else { continue };
                let Some(spill) = answer["spill"].as_array() else { continue };
                let (h, w) = (input.len(), input[0].as_array().unwrap().len());
                if h < 2 || w < 2 {
                    continue;
                }
                let (r, c) = (spill.len(), spill[0].as_array().unwrap().len());
                let positions: Vec<_> = case.args[1..].iter().filter_map(super::number).collect();
                match function {
                    "INDEX" => {
                        reached[0] |= r == h && c == 1;
                        reached[1] |= c == w && r == 1;
                    }
                    "TAKE" | "DROP" if r < h && c < w && positions.len() == 2 => {
                        reached[0] |= positions[0] < 0.0;
                        reached[1] |= positions[1] < 0.0;
                    }
                    "CHOOSECOLS" | "CHOOSEROWS" => {
                        reached[0] |= positions.iter().any(|&n| n < 0.0);
                        reached[1] |= positions.iter().any(|&n| n > 0.0);
                    }
                    _ => {}
                }
            }
            assert_eq!(reached, [true, true], "{function}");
        }
    }

    #[test]
    fn a_list_of_ranks_returns_values_across_and_down() {
        use crate::fuzz::smart::excel;
        for function in ["LARGE", "SMALL", "QUARTILE.EXC", "PERCENTILE.INC"] {
            let cases = everyday_cases(function, 17);
            let lists: Vec<_> = cases.into_iter().filter(|c| super::rows(&c.args[1]).is_some()).collect();
            let answers = excel::ours(&lists, &excel::usual_settings());
            let mut directions = [false; 2];
            for answer in answers {
                if let Some(spill) = answer["spill"].as_array()
                    && spill.iter().flat_map(|r| r.as_array().unwrap()).all(|v| super::number(v).is_some())
                {
                    let (r, c) = (spill.len(), spill[0].as_array().unwrap().len());
                    directions[0] |= r == 1 && c == 3;
                    directions[1] |= r == 3 && c == 1;
                }
            }
            assert_eq!(directions, [true, true], "{function}");
        }
    }

    #[test]
    fn february_is_reached_from_longer_months_in_both_directions() {
        use crate::fuzz::smart::excel;
        let february = |day: f64| (90..=135).any(|year| day == month_start(year * 12 + 2) - 1.0);
        for function in ["EDATE", "EOMONTH", "DATEDIF", "YEARFRAC", "DAYS360"] {
            let cases = everyday_cases(function, 29);
            let mut reached = [false; 2];
            let answers = excel::ours(&cases, &excel::usual_settings());
            for (case, answer) in cases.iter().zip(&answers) {
                let Some(first) = super::number(&case.args[0]) else { continue };
                let Some(second) = super::number(&case.args[1]) else { continue };
                let Some(value) = super::number(&answer["value"]) else { continue };
                if matches!(function, "EDATE" | "EOMONTH") {
                    if february(value) && second != 0.0 {
                        reached[usize::from(second > 0.0)] = true;
                    }
                } else if first < second {
                    reached[0] |= february(first);
                    reached[1] |= february(second);
                }
            }
            assert_eq!(reached, [true, true], "{function}");
        }
    }

    #[test]
    fn paired_series_have_gaps_at_different_positions() {
        use crate::fuzz::smart::excel;
        for function in ["SUMXMY2", "COVARIANCE.S", "SLOPE"] {
            let cases: Vec<_> = everyday_cases(function, 71)
                .into_iter()
                .filter(|case| {
                    let Some(a) = super::rows(&case.args[0]) else { return false };
                    let Some(b) = super::rows(&case.args[1]) else { return false };
                    let paired: Vec<_> = a.iter().flatten().zip(b.iter().flatten())
                        .map(|(x, y)| (super::number(x).is_some(), super::number(y).is_some()))
                        .collect();
                    paired.contains(&(true, false)) && paired.contains(&(false, true))
                        && paired.iter().filter(|&&p| p == (true, true)).count() >= 4
                })
                .take(16)
                .collect();
            let answers = excel::ours(&cases, &excel::usual_settings());
            let mut reached = [false; 2];
            for (case, answer) in cases.iter().zip(answers) {
                if super::number(&answer["value"]).is_some() {
                    let rows = |i: usize| super::rows(&case.args[i]).unwrap().len();
                    reached[usize::from(rows(0) != rows(1))] = true;
                }
            }
            assert_eq!(reached, [true, true], "{function}");
        }
    }

    #[test]
    fn join_uses_multiple_separators_and_skips_gaps() {
        use crate::fuzz::smart::excel;
        let cases = everyday_cases("TEXTJOIN", 29);
        let settings = excel::usual_settings();
        let mut tried = [false; 2];
        for mut case in cases {
            let Some(ignore) = case.args[1].as_bool() else { continue };
            let Some(separators) = super::rows(&case.args[0]) else { continue };
            let markers: Vec<_> = separators.iter().flatten().filter_map(|v| v.as_str()).collect();
            if markers.len() < 2 || markers[0] == markers[1] {
                continue;
            }
            let original = case.clone();
            case.args[1] = (!ignore).into();
            let answers = excel::ours(&[original, case], &settings);
            let text = |i: usize| answers[i]["value"].as_str().unwrap_or_default();
            if text(0) != text(1) && [0, 1].iter().all(|&i| text(i).starts_with("text:") && markers.iter().all(|s| text(i).contains(*s))) {
                tried[usize::from(ignore)] = true;
            }
            if tried == [true, true] {
                break;
            }
        }
        assert_eq!(tried, [true, true]);
    }

    #[test]
    fn lookup_reads_prices_between_breaks_in_both_table_directions() {
        use crate::fuzz::smart::excel;
        let cases = everyday_cases("LOOKUP", 23);
        let mut reached = [false; 4];
        let answers = excel::ours(&cases[..48], &excel::usual_settings());
        for (case, answer) in cases.iter().zip(&answers) {
            let Some(key) = super::number(&case.args[0]) else { continue };
            let Some(grid) = super::rows(&case.args[1]) else { continue };
            let horizontal = grid[0].len() > grid.len();
            let (keys, prices, form) = if let Some(result) = case.args.get(2) {
                let Some(prices) = super::rows(result) else { continue };
                let form = if grid.len() == prices.len() { 2 } else { 3 };
                (grid.concat(), prices.concat(), form)
            } else if grid.len().min(grid[0].len()) < 2 {
                continue;
            } else if horizontal {
                (grid[0].clone(), grid.last().unwrap().clone(), 0)
            } else {
                let column = |col: usize| grid.iter().map(|row| row[col].clone()).collect::<Vec<_>>();
                (column(0), column(grid[0].len() - 1), 1)
            };
            let limits: Vec<_> = keys.iter().filter_map(super::number).collect();
            if limits.len() == keys.len() && limits.len() == prices.len() && limits.is_sorted()
                && let Some(i) = limits.windows(2).position(|p| p[0] < key && key < p[1])
                && prices[i] != prices[i + 1] && super::number(&prices[i]).is_some()
            {
                reached[form] |= answer["value"] == prices[i];
            }
        }
        assert_eq!(reached, [true; 4]);
    }

    /// Before the arguments were fitted to each other, nine in ten of these calls only gave an error.
    #[test]
    fn months_begin_where_the_calendar_has_them() {
        // January 1900, March 1900, January 2024, February 2024, March 2024, December 2025.
        assert_eq!([0, 2, 1488, 1489, 1490, 1511].map(month_start), [1.0, 61.0, 45_292.0, 45_323.0, 45_352.0, 45_992.0]);
    }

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
                .map(|_| Case { function: function.to_owned(), args: ordinary::arguments(&spec.merged, &mut rng), typed: 0, edge: false })
                .filter(|case| explore::look(case, &context).answer.starts_with("error:"))
                .count();
            assert!(errors < 110, "{function}: {errors} of 200 calls give an error");
        }
    }
}
