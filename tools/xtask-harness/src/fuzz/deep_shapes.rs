//! Designed range and array cases for `cargo xtask fuzz deep --shapes <family>` (dc-gp8ef,
//! smart-fuzzer-plan section 12): the most used functions take ranges, and their bugs sit in the
//! cells: mixed kinds (numbers, numeric text, logicals, blanks, errors), numbers as a person types
//! them, sorted tables with duplicates, keys that hit, fall between or miss, and criteria text.
//!
//! Every range keeps within Touchstone's `rRxC` bound (32 x 32, at most 128 cells). A family is a
//! way of building arguments; the function decides which arguments it takes.

use super::rng::{Rng, hex_f64};
use serde_json::{Value, json};

/// The families and the functions each one builds cases for.
pub const FAMILIES: &[(&str, &[&str])] = &[
    (
        "typed-text",
        &["VALUE", "DATEVALUE", "TIMEVALUE", "NUMBERVALUE"],
    ),
    (
        "aggregate",
        &[
            "SUM",
            "AVERAGE",
            "MAX",
            "MIN",
            "COUNT",
            "COUNTA",
            "COUNTBLANK",
            "PRODUCT",
            "SUMSQ",
            "AND",
            "OR",
            "XOR",
            "MEDIAN",
            "STDEV.S",
            "STDEV.P",
            "VAR.S",
            "VAR.P",
            "STDEV",
            "VAR",
            "AVERAGEA",
            "MAXA",
            "MINA",
            "LARGE",
            "SMALL",
            "RANK.EQ",
            "RANK",
            "SUMPRODUCT",
            "MODE.SNGL",
            "GEOMEAN",
            "HARMEAN",
            "AVEDEV",
            "DEVSQ",
            "SUBTOTAL",
            "AGGREGATE",
            "CONCAT",
            "TEXTJOIN",
            // Lessons dc-l5o5m (TRIMMEAN) and dc-ym7jm (PERCENTILE): the trimmed and interpolated
            // order statistics.
            "TRIMMEAN",
            "PERCENTILE.INC",
            "PERCENTILE.EXC",
            "QUARTILE.INC",
            "QUARTILE.EXC",
            "PERCENTRANK.INC",
            "PERCENTRANK.EXC",
        ],
    ),
    (
        "lookup",
        &[
            "VLOOKUP", "HLOOKUP", "MATCH", "XLOOKUP", "XMATCH", "LOOKUP", "INDEX",
        ],
    ),
    (
        "criteria",
        &[
            "SUMIF",
            "COUNTIF",
            "AVERAGEIF",
            "SUMIFS",
            "COUNTIFS",
            "AVERAGEIFS",
            "MAXIFS",
            "MINIFS",
        ],
    ),
];

pub fn family_has(family: &str, function: &str) -> bool {
    FAMILIES
        .iter()
        .any(|(name, functions)| *name == family && functions.contains(&function))
}

fn range(grid: Vec<Vec<Value>>) -> Value {
    json!({ "range": grid })
}

/// A number as a person types it, or one at an edge.
fn typed_number(rng: &mut Rng) -> f64 {
    match rng.gen_range(10) {
        0..=2 => {
            // one to three decimals, small magnitude: 0.1, 2.35, -7.125
            let places = 1 + rng.gen_range(3) as i32;
            let scale = 10f64.powi(places);
            let n = rng.gen_i64_inclusive(-2_000, 2_000) as f64;
            n / scale
        }
        3 => *rng.pick(&[
            0.1, 0.2, 0.3, -0.1, -0.2, -0.3, 0.7, 1.1, 2.2, 3.3, 1.005, 2.675, 0.15, 1e-15,
        ]),
        4 => rng.gen_i64_inclusive(-100, 100) as f64,
        5 => *rng.pick(&[
            0.0,
            1.0,
            -1.0,
            1e15,
            -1e15,
            9_007_199_254_740_992.0,
            9_007_199_254_740_993.0,
            1e308,
            -1e308,
            1e-307,
            2.225_073_858_507_201_4e-308,
            123_456_789.123,
        ]),
        6 => rng.log_uniform(-20, 20, true),
        7 => {
            // money: cents
            rng.gen_i64_inclusive(-1_000_000, 1_000_000) as f64 / 100.0
        }
        8 => (rng.gen_i64_inclusive(0, 73_050) as f64) + *rng.pick(&[0.0, 0.25, 0.5, 0.75]),
        _ => rng.uniform(-1000.0, 1000.0),
    }
}

/// One cell of a mixed range: mostly typed numbers, then blanks, numeric and other text,
/// logicals and errors.
fn mixed_cell(rng: &mut Rng, mix: u8) -> Value {
    let r = rng.next_f64();
    let numeric_share = match mix {
        0 => 1.0,
        1 => 0.8,
        _ => 0.55,
    };
    if r < numeric_share {
        return hex_f64(typed_number(rng));
    }
    match rng.gen_range(9) {
        0 | 1 => Value::Null,
        2 => json!(
            rng.pick(&["1", "2.5", " 3", "-4", "1e3", "0.1", "1,5", "$5", "50%"])
                .to_string()
        ),
        // Never "": a cell given empty text is read back as blank and the row is unread.
        3 => json!(
            rng.pick(&["a", "abc", "TRUE", "FALSE", "#N/A", "x y", "Z", "-", "é"])
                .to_string()
        ),
        4 | 5 => Value::Bool(rng.chance(0.5)),
        6 => json!({"error": rng.pick(&["NA", "Div0", "Value", "Num", "Ref", "Name", "Null"])}),
        _ => hex_f64(typed_number(rng)),
    }
}

fn shape(rng: &mut Rng) -> (usize, usize) {
    match rng.gen_range(4) {
        0 => (1 + rng.gen_range(24), 1),
        1 => (1, 1 + rng.gen_range(24)),
        2 => {
            let rows = 1 + rng.gen_range(8);
            (rows, 1 + rng.gen_range((128 / rows).min(16)))
        }
        _ => (1 + rng.gen_range(3), 1 + rng.gen_range(3)),
    }
}

fn mixed_range(rng: &mut Rng, rows: usize, cols: usize, mix: u8) -> Value {
    range(
        (0..rows)
            .map(|_| (0..cols).map(|_| mixed_cell(rng, mix)).collect())
            .collect(),
    )
}

/// An argument for an aggregate: a range (most often), an array literal, or a scalar.
fn aggregate_arg(rng: &mut Rng, mix: u8) -> Value {
    match rng.gen_range(10) {
        0..=6 => {
            let (rows, cols) = shape(rng);
            mixed_range(rng, rows, cols, mix)
        }
        7 => {
            let (rows, cols) = (1 + rng.gen_range(3), 1 + rng.gen_range(4));
            Value::Array(
                (0..rows)
                    .map(|_| Value::Array((0..cols).map(|_| hex_f64(typed_number(rng))).collect()))
                    .collect(),
            )
        }
        _ => mixed_cell(rng, mix),
    }
}

fn aggregate(function: &str, rng: &mut Rng) -> Vec<Value> {
    let mix = rng.gen_range(3) as u8;
    match function {
        "LARGE" | "SMALL" => {
            let (rows, cols) = shape(rng);
            let k = 1 + rng.gen_range((rows * cols).max(1) + 1);
            vec![mixed_range(rng, rows, cols, mix), hex_f64(k as f64)]
        }
        "RANK.EQ" | "RANK" => {
            let (rows, cols) = shape(rng);
            let grid = mixed_range(rng, rows, cols, mix);
            let x = grid["range"][rng.gen_range(rows)][rng.gen_range(cols)].clone();
            let x = if x.is_string() && super::rng::parse_hex_bits(&x).is_some() {
                x
            } else {
                hex_f64(typed_number(rng))
            };
            let mut args = vec![x, grid];
            if rng.chance(0.5) {
                args.push(hex_f64(rng.gen_range(2) as f64));
            }
            args
        }
        "SUMPRODUCT" => {
            let (rows, cols) = shape(rng);
            let n = 1 + rng.gen_range(3);
            (0..n).map(|_| mixed_range(rng, rows, cols, mix)).collect()
        }
        "SUBTOTAL" => {
            let code = *rng.pick(&[
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 101.0, 109.0,
            ]);
            let (rows, cols) = shape(rng);
            vec![hex_f64(code), mixed_range(rng, rows, cols, mix)]
        }
        "AGGREGATE" => {
            let code = 1 + rng.gen_range(13);
            let option = rng.gen_range(8);
            let (rows, cols) = shape(rng);
            vec![
                hex_f64(code as f64),
                hex_f64(option as f64),
                mixed_range(rng, rows, cols, mix),
            ]
        }
        "TEXTJOIN" => {
            let delim = json!(rng.pick(&[",", ";", " ", "--"]).to_string());
            let mut args = vec![delim, Value::Bool(rng.chance(0.5))];
            for _ in 0..1 + rng.gen_range(3) {
                args.push(aggregate_arg(rng, mix));
            }
            args
        }
        "TRIMMEAN" | "PERCENTILE.INC" | "PERCENTILE.EXC" | "QUARTILE.INC" | "QUARTILE.EXC" => {
            let (rows, cols) = shape(rng);
            let second = match function {
                "QUARTILE.INC" | "QUARTILE.EXC" => rng.gen_range(5) as f64,
                _ => {
                    let any = rng.next_f64();
                    *rng.pick(&[
                        0.0, 0.1, 0.2, 0.25, 0.3, 0.333, 0.5, 0.75, 0.9, 0.95, 0.99, 1.0, any,
                    ])
                }
            };
            vec![mixed_range(rng, rows, cols, mix), hex_f64(second)]
        }
        "PERCENTRANK.INC" | "PERCENTRANK.EXC" => {
            let (rows, cols) = shape(rng);
            let mut args = vec![
                mixed_range(rng, rows, cols, mix),
                hex_f64(typed_number(rng)),
            ];
            if rng.chance(0.5) {
                args.push(hex_f64((1 + rng.gen_range(6)) as f64));
            }
            args
        }
        "COUNTBLANK" => {
            let (rows, cols) = shape(rng);
            vec![mixed_range(rng, rows, cols, 2)]
        }
        _ => (0..1 + rng.gen_range(3))
            .map(|_| aggregate_arg(rng, mix))
            .collect(),
    }
}

/// Lookup tables: sorted keys with duplicates (ascending or descending), sorted text, or an
/// unsorted mix; a key that hits, falls between two keys, falls outside, or differs in kind.
fn lookup(function: &str, rng: &mut Rng) -> Vec<Value> {
    let rows = 1 + rng.gen_range(20);
    let cols = 1 + rng.gen_range(4);
    let kind = rng.gen_range(4);
    let mut keys: Vec<Value> = match kind {
        0 | 1 => {
            let mut v: Vec<f64> = (0..rows)
                .map(|_| typed_number(rng).clamp(-1e6, 1e6))
                .collect();
            if rng.chance(0.4) && rows > 1 {
                let i = rng.gen_range(rows - 1);
                v[i + 1] = v[i];
            }
            v.sort_by(f64::total_cmp);
            if kind == 1 {
                v.reverse();
            }
            v.into_iter().map(hex_f64).collect()
        }
        2 => {
            let mut v: Vec<String> = (0..rows)
                .map(|_| {
                    (*rng.pick(&[
                        "a", "ab", "abc", "b", "B", "ba", "c", "x*", "y?z", "10", "9", "zz",
                    ]))
                    .to_string()
                })
                .collect();
            v.sort_by_key(|s| s.to_lowercase());
            v.into_iter().map(Value::String).collect()
        }
        _ => (0..rows).map(|_| mixed_cell(rng, 2)).collect(),
    };
    let key = match rng.gen_range(5) {
        0 | 1 => keys[rng.gen_range(rows)].clone(),
        2 => match keys[rng.gen_range(rows)].clone() {
            v if super::rng::parse_hex_bits(&v).is_some() => {
                let x = f64::from_bits(super::rng::parse_hex_bits(&v).unwrap_or(0));
                hex_f64(x + *rng.pick(&[0.5, -0.5, 1e-9, -1e-9, 0.05]))
            }
            Value::String(s) => json!(format!("{s}{}", rng.pick(&["*", "?", "a", "~*", ""]))),
            other => other,
        },
        3 => hex_f64(*rng.pick(&[-1e9, 1e9, 0.0])),
        _ => mixed_cell(rng, 2),
    };
    let table_cols = if matches!(function, "VLOOKUP" | "HLOOKUP" | "INDEX") {
        cols.max(2)
    } else {
        1
    };
    let mut grid: Vec<Vec<Value>> = keys
        .drain(..)
        .map(|k| {
            let mut row = vec![k];
            row.extend((1..table_cols).map(|_| mixed_cell(rng, 1)));
            row
        })
        .collect();
    let transpose = function == "HLOOKUP" || (function != "VLOOKUP" && rng.chance(0.3));
    if transpose {
        let (r, c) = (grid.len(), grid[0].len());
        grid = (0..c)
            .map(|j| (0..r).map(|i| grid[i][j].clone()).collect())
            .collect();
    }
    let table = range(grid);
    // A result vector of the lookup vector's length and orientation.
    let result_vector = |rng: &mut Rng| {
        if transpose {
            range(vec![(0..rows).map(|_| mixed_cell(rng, 1)).collect()])
        } else {
            range((0..rows).map(|_| vec![mixed_cell(rng, 1)]).collect())
        }
    };
    match function {
        "VLOOKUP" | "HLOOKUP" => {
            let index = *rng.pick(&[
                1.0,
                2.0,
                table_cols as f64,
                (table_cols + 1) as f64,
                0.0,
                1.5,
            ]);
            let mut args = vec![key, table, hex_f64(index)];
            match rng.gen_range(4) {
                0 => {}
                1 => args.push(Value::Bool(false)),
                2 => args.push(Value::Bool(true)),
                _ => args.push(hex_f64(*rng.pick(&[0.0, 1.0, -1.0, 2.0]))),
            }
            args
        }
        "MATCH" => {
            let mut args = vec![key, table];
            if rng.gen_range(4) != 0 {
                args.push(hex_f64(*rng.pick(&[0.0, 1.0, -1.0, 2.0, 0.5])));
            }
            args
        }
        "XMATCH" => {
            let mut args = vec![key, table];
            if rng.chance(0.7) {
                args.push(hex_f64(*rng.pick(&[0.0, -1.0, 1.0, 2.0])));
                if rng.chance(0.5) {
                    args.push(hex_f64(*rng.pick(&[1.0, -1.0, 2.0, -2.0])));
                }
            }
            args
        }
        "XLOOKUP" => {
            let ret = result_vector(rng);
            let mut args = vec![key, table, ret];
            if rng.chance(0.6) {
                args.push(if rng.chance(0.5) {
                    json!("none")
                } else {
                    Value::Null
                });
                args.push(hex_f64(*rng.pick(&[0.0, -1.0, 1.0, 2.0])));
                if rng.chance(0.5) {
                    args.push(hex_f64(*rng.pick(&[1.0, -1.0, 2.0, -2.0])));
                }
            }
            args
        }
        "LOOKUP" => {
            let mut args = vec![key, table];
            if rng.chance(0.5) {
                args.push(result_vector(rng));
            }
            args
        }
        _ => {
            // INDEX(range, row, [column]) with indices inside, at the edges and outside.
            let r = rng.gen_i64_inclusive(-1, rows as i64 + 1) as f64;
            let mut args = vec![table, hex_f64(r)];
            if rng.chance(0.7) {
                args.push(hex_f64(
                    rng.gen_i64_inclusive(0, table_cols as i64 + 1) as f64
                ));
            }
            args
        }
    }
}

/// Criteria as a person writes them: comparisons on numbers and text, wildcards, escapes, empty
/// and not-equal, numbers, logicals and numeric text.
fn criterion(rng: &mut Rng) -> Value {
    match rng.gen_range(8) {
        0 => {
            let op = *rng.pick(&[">", ">=", "<", "<=", "=", "<>", ""]);
            let x = typed_number(rng).clamp(-1e6, 1e6);
            json!(format!("{op}{x}"))
        }
        1 => json!(
            rng.pick(&[
                "a*", "*b", "?", "??", "a?c", "~*", "~?", "*", "<>a", "=a", "A", "abc"
            ])
            .to_string()
        ),
        2 => json!(
            rng.pick(&[
                "=", "<>", ">", "<", "=TRUE", "TRUE", "FALSE", "#N/A", "=#N/A", "<>#N/A"
            ])
            .to_string()
        ),
        3 => Value::Bool(rng.chance(0.5)),
        4 => json!(
            rng.pick(&["1", "0.1", ">0.1", "<=0.3", "1e3", "> 5", "=0.1", "<>0"])
                .to_string()
        ),
        _ => hex_f64(typed_number(rng)),
    }
}

fn criteria(function: &str, rng: &mut Rng) -> Vec<Value> {
    let (rows, cols) = shape(rng);
    let mix = 1 + rng.gen_range(2) as u8;
    match function {
        "SUMIF" | "AVERAGEIF" => {
            let mut args = vec![mixed_range(rng, rows, cols, mix), criterion(rng)];
            if rng.chance(0.6) {
                args.push(mixed_range(rng, rows, cols, 1));
            }
            args
        }
        "COUNTIF" => vec![mixed_range(rng, rows, cols, mix), criterion(rng)],
        "COUNTIFS" => {
            let pairs = 1 + rng.gen_range(3);
            let mut args = Vec::new();
            for _ in 0..pairs {
                args.push(mixed_range(rng, rows, cols, mix));
                args.push(criterion(rng));
            }
            args
        }
        _ => {
            // SUMIFS, AVERAGEIFS, MAXIFS, MINIFS: value range first, then pairs.
            let pairs = 1 + rng.gen_range(3);
            let mut args = vec![mixed_range(rng, rows, cols, 1)];
            for _ in 0..pairs {
                args.push(mixed_range(rng, rows, cols, mix));
                args.push(criterion(rng));
            }
            args
        }
    }
}

/// Numbers, dates and times as people type them, with the separators of this Excel (decimal ".",
/// thousands " ") and of others, signs, brackets, currency, percent, exponents, spaces, and the
/// partial and two-digit forms where the reading rules bite (VALUE "0-1" read as a date, dc-u0jfl).
fn typed_number_text(rng: &mut Rng) -> String {
    let int = rng.gen_i64_inclusive(0, 99_999);
    let frac = rng.gen_range(1000);
    let core = match rng.gen_range(8) {
        0 => format!("{int}"),
        1 => format!("{int}.{frac}"),
        2 => format!("{},{:03}.{}", int / 1000, int % 1000, frac % 100),
        3 => format!("{} {:03}", int / 1000, int % 1000),
        4 => format!("{int},{frac}"),
        5 => format!(".{frac}"),
        6 => format!("{}e{}", int % 100, rng.gen_i64_inclusive(-5, 5)),
        _ => format!("{int}.{frac:03}"),
    };
    let wrapped = match rng.gen_range(12) {
        0 => format!("-{core}"),
        1 => format!("+{core}"),
        2 => format!("({core})"),
        3 => format!("{core}%"),
        4 => format!("${core}"),
        5 => format!(" {core} "),
        6 => format!("{core}-"),
        7 => format!("R{core}"),
        _ => core,
    };
    wrapped
}

fn typed_date_text(rng: &mut Rng) -> String {
    let d = rng.gen_i64_inclusive(0, 32);
    let m = rng.gen_i64_inclusive(0, 13);
    let y = *rng.pick(&[
        0, 1, 9, 29, 30, 49, 50, 99, 100, 1899, 1900, 1904, 1999, 2000, 2024, 9999, 10000,
    ]);
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = months[rng.gen_range(12)];
    let sep = *rng.pick(&["/", "-", " ", "."]);
    match rng.gen_range(10) {
        0 => format!("{y}{sep}{m}{sep}{d}"),
        1 => format!("{d}{sep}{m}{sep}{y}"),
        2 => format!("{m}{sep}{d}{sep}{y}"),
        3 => format!("{d} {mon} {y}"),
        4 => format!("{mon} {d}, {y}"),
        5 => format!("{d}-{mon}"),
        6 => format!("{mon}-{y}"),
        7 => format!("{y}{sep}{m}"),
        8 => format!("{m}{sep}{y}"),
        _ => format!("{y}-{m:02}-{d:02}"),
    }
}

fn typed_time_text(rng: &mut Rng) -> String {
    let h = rng.gen_i64_inclusive(0, 25);
    let m = rng.gen_i64_inclusive(0, 61);
    let s = rng.gen_i64_inclusive(0, 61);
    let ampm = *rng.pick(&["", " AM", " PM", " am", "pm", " a", " p", "A"]);
    match rng.gen_range(6) {
        0 => format!("{h}:{m:02}{ampm}"),
        1 => format!("{h}:{m:02}:{s:02}{ampm}"),
        2 => format!("{h}:{m:02}:{s:02}.{}", rng.gen_range(1000)),
        3 => format!("{h}{ampm}"),
        4 => format!("{m}:{s:02}.{}", rng.gen_range(100)),
        _ => format!("{h}:{m}"),
    }
}

fn typed_text(function: &str, rng: &mut Rng) -> Vec<Value> {
    let text = match rng.gen_range(10) {
        0..=3 => typed_number_text(rng),
        4..=6 => typed_date_text(rng),
        7 | 8 => typed_time_text(rng),
        _ => format!("{} {}", typed_date_text(rng), typed_time_text(rng)),
    };
    let mut args = vec![json!(text)];
    if function == "NUMBERVALUE" && rng.chance(0.7) {
        args.push(json!(rng.pick(&[".", ",", " "]).to_string()));
        if rng.chance(0.6) {
            args.push(json!(rng.pick(&[",", ".", " ", "'"]).to_string()));
        }
    }
    args
}

/// One case of `family` for `function`.
pub fn generate(family: &str, function: &str, rng: &mut Rng) -> Vec<Value> {
    match family {
        "typed-text" => typed_text(function, rng),
        "lookup" => lookup(function, rng),
        "criteria" => criteria(function, rng),
        _ => aggregate(function, rng),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(value: &Value) -> usize {
        value["range"].as_array().map_or(0, |rows| {
            rows.iter().map(|r| r.as_array().map_or(0, Vec::len)).sum()
        })
    }

    #[test]
    fn every_family_function_builds_ranges_within_touchstone_bounds() {
        for (family, functions) in FAMILIES {
            for function in *functions {
                let mut rng = Rng::from_seed_and_tag(5, function);
                for _ in 0..300 {
                    let args = generate(family, function, &mut rng);
                    assert!(!args.is_empty(), "{function}");
                    for arg in &args {
                        if arg.get("range").is_some() {
                            assert!(cells(arg) >= 1 && cells(arg) <= 128, "{function} {arg}");
                            assert!(
                                super::super::oracle::json_arg_to_touchstone(arg).is_ok(),
                                "{function} {arg}"
                            );
                        }
                    }
                }
            }
        }
    }
}
