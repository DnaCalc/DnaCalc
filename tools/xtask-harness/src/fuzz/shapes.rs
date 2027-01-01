//! Designed range and array cases for `cargo xtask fuzz deep --shapes <family>` (dc-gp8ef,
//! smart-fuzzer-plan section 12): the most used functions take ranges, and their bugs sit in the
//! cells: mixed kinds (numbers, numeric text, logicals, blanks, errors), numbers as a person types
//! them, sorted tables with duplicates, keys that hit, fall between or miss, and criteria text.
//!
//! Every range keeps within Touchstone's `rRxC` bound (32 x 32, at most 128 cells). A family is a
//! way of building arguments; the function decides which arguments it takes.

use super::rng::{Rng, hex_f64};
use serde_json::{Value, json};

/// The aggregates: one or more ranges, arrays or scalars reduced to one value.
const AGGREGATES: &[&str] = &[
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
    // Lesson dc-tj4vd (Z.TEST, DEVSQ: AVERAGE's mean with the final addition adjusted): every
    // other function that sums the cells, the moments and the tests among them.
    "STDEVA",
    "STDEVPA",
    "STDEVP",
    "VARA",
    "VARPA",
    "VARP",
    "SKEW",
    "SKEW.P",
    "KURT",
    "Z.TEST",
    "ZTEST",
    "NPV",
    // The legacy twins of functions above, and the other order statistics.
    "MODE",
    "MODE.MULT",
    "PERCENTILE",
    "QUARTILE",
    "PERCENTRANK",
    "RANK.AVG",
];

/// The conditional aggregates: criteria ranges with criteria, and a value range.
const CRITERIA: &[&str] = &[
    "SUMIF",
    "COUNTIF",
    "AVERAGEIF",
    "SUMIFS",
    "COUNTIFS",
    "AVERAGEIFS",
    "MAXIFS",
    "MINIFS",
];

/// Two paired ranges (x and y) reduced to one value: the regression and moment functions.
const PAIRED: &[&str] = &[
    "SLOPE",
    "INTERCEPT",
    "RSQ",
    "PEARSON",
    "CORREL",
    "COVAR",
    "COVARIANCE.P",
    "COVARIANCE.S",
    "STEYX",
    "FORECAST",
    "FORECAST.LINEAR",
    "SUMX2MY2",
    "SUMX2PY2",
    "SUMXMY2",
    // Lesson dc-tj4vd: the two-sample tests sum and centre both ranges.
    "T.TEST",
    "TTEST",
    "F.TEST",
    "FTEST",
    "CHISQ.TEST",
    "CHITEST",
    "PERCENTOF",
];

/// Cash flows as a person types them (an outlay then returns, in money), with dates and guesses:
/// the solvers and discounting of section 12's XIRR row, and their siblings.
const CASHFLOW: &[&str] = &[
    "IRR",
    "XIRR",
    "NPV",
    "XNPV",
    "MIRR",
    "FVSCHEDULE",
    "SERIESSUM",
    "PROB",
];

/// The database functions: a table with a header row, a field (name, number or neither) and a
/// criteria table with headers (AND across a row, OR down the rows).
const DATABASE: &[&str] = &[
    "DSUM", "DAVERAGE", "DCOUNT", "DCOUNTA", "DGET", "DMAX", "DMIN", "DPRODUCT", "DSTDEV", "DSTDEVP",
    "DVAR", "DVARP",
];

/// Least squares over one to three x columns, and FREQUENCY's bins: the array-returning
/// regression functions beside LINEST (dc-qajso).
const REGRESSION: &[&str] = &["LINEST", "LOGEST", "TREND", "GROWTH", "FREQUENCY"];

/// The dynamic-array shapers: one source range and counts or indexes at their edges.
const ARRAYS: &[&str] = &[
    "TAKE", "DROP", "CHOOSEROWS", "CHOOSECOLS", "EXPAND", "WRAPROWS", "WRAPCOLS", "TOCOL",
    "TOROW", "HSTACK", "VSTACK", "SORTBY", "SORT", "UNIQUE", "FILTER", "TRANSPOSE", "ROWS",
    "COLUMNS", "ARRAYTOTEXT",
];

/// Small matrices: integer, typed-decimal, singular and nearly singular, at magnitudes far apart.
const MATRIX: &[&str] = &["MDETERM", "MINVERSE", "MMULT"];

/// The families and the functions each one builds cases for. An `-edges` family builds the same
/// cases with numbers at the binary64 edges (`edge_number`): lesson dc-rdyv3 (AVERAGE publishes a
/// subnormal mean as +0), dc-tq3mr (SLOPE near DBL_MIN) and dc-qajso (LINEST at 2^1023), carried to
/// every function that sums, multiplies or divides cell values. A `-cancel` family fills each
/// range with numbers whose sum cancels (`cancel_values`): lesson dc-tj4vd and dc-l5o5m (Excel's
/// SUM and AVERAGE publish 0 where the final addition falls about 50 binary exponents below its
/// left operand; Z.TEST and DEVSQ centre on that mean; TRIMMEAN keeps the residual).
pub const FAMILIES: &[(&str, &[&str])] = &[
    (
        "typed-text",
        &["VALUE", "DATEVALUE", "TIMEVALUE", "NUMBERVALUE"],
    ),
    ("aggregate", AGGREGATES),
    (
        "rank-scales",
        &[
            "AGGREGATE",
            "MEDIAN",
            "LARGE",
            "SMALL",
            "PERCENTILE",
            "PERCENTILE.INC",
            "PERCENTILE.EXC",
            "QUARTILE",
            "QUARTILE.INC",
            "QUARTILE.EXC",
        ],
    ),
    ("aggregate-edges", AGGREGATES),
    (
        "lookup",
        &[
            "VLOOKUP", "HLOOKUP", "MATCH", "XLOOKUP", "XMATCH", "LOOKUP", "INDEX",
        ],
    ),
    ("criteria", CRITERIA),
    ("criteria-edges", CRITERIA),
    ("paired", PAIRED),
    ("paired-edges", PAIRED),
    ("cashflow", CASHFLOW),
    ("matrix", MATRIX),
    ("database", DATABASE),
    ("regression", REGRESSION),
    ("arrays", ARRAYS),
    ("aggregate-cancel", AGGREGATES),
    ("criteria-cancel", CRITERIA),
    ("criteria-text", CRITERIA),
    ("paired-cancel", PAIRED),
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

/// The bit of `mix` that draws a range's numbers from `edge_number` instead of `typed_number`.
const EDGES: u8 = 0x10;

/// A number at a binary64 edge, either sign: DBL_MIN and its small multiples (a mean or a
/// difference of them is subnormal), the square roots of DBL_MIN and DBL_MAX (a square or a
/// product leaves the range), DBL_MAX and its halves and thirds (a sum overflows), the edges of
/// exact integers, and typed numbers among them. Never a subnormal: a cell cannot hold one.
fn edge_number(rng: &mut Rng) -> f64 {
    let min = f64::MIN_POSITIVE;
    let v = match rng.gen_range(6) {
        0 => *rng.pick(&[
            min,
            min * 1.5,
            min * 2.0,
            min * 3.0,
            f64::from_bits(min.to_bits() + 1),
            min * 4.0,
            1e-307,
            1e-306,
            1e-305,
            3e-308,
            4e-308,
        ]),
        1 => *rng.pick(&[
            1e-154,
            1.5e-154,
            1.491_668_146_240_041_3e-154,
            1e-160,
            1e-155,
            1e154,
            1.340_780_792_994_259_6e154,
            1e155,
            2e154,
        ]),
        2 => *rng.pick(&[
            f64::MAX,
            f64::MAX / 2.0,
            f64::MAX / 3.0,
            8.988_465_674_311_579e307,
            1e308,
            1.7e308,
            9e307,
            6e307,
            4.5e307,
            1e307,
        ]),
        3 => *rng.pick(&[
            9_007_199_254_740_992.0,
            9_007_199_254_740_991.0,
            9_007_199_254_740_994.0,
            1e15,
            1e16,
            999_999_999_999_999.0,
            0.1,
            0.2,
            0.3,
            1.0 / 3.0,
        ]),
        4 => *rng.pick(&[0.0, 1.0]),
        _ => typed_number(rng),
    };
    if rng.chance(0.4) { -v } else { v }
}

/// The `edges` value of the criteria-text family (dc-dcyl4).
const TEXT_CRITERIA: u8 = 0x40;

/// The bit of `mix` that fills a range's numbers from `cancel_values`, in order.
const CANCEL: u8 = 0x20;

/// `n` numbers whose sum cancels, in an order where the cancelling addition is most often the
/// last: equal and neighbouring big values of both signs among small ones ({-1E10, -0.001, 1E-4,
/// 1E-15, 1E10, 2^53-1, -2^53}, dc-tj4vd), a value and its neighbour short by 2^-k of it (k from
/// 40 to 60, about Excel's 50-exponent rule), typed numbers closed by the negated rounded sum of
/// the others (give or take a few units in its last place), and typed decimals whose decimal sum
/// is 0 (0.1 + 0.2 - 0.3).
fn cancel_values(rng: &mut Rng, n: usize) -> Vec<f64> {
    let n = n.max(1);
    let small = |rng: &mut Rng| {
        *rng.pick(&[
            0.001, -0.001, 1e-4, 1e-15, 1e-10, 0.1, -0.3, 1e-300, 0.5, 2.0, -1.0, 3e-5,
        ])
    };
    let mut v: Vec<f64> = match rng.gen_range(4) {
        0 => {
            let big: [f64; 12] = [
                1e10,
                9_007_199_254_740_992.0,
                9_007_199_254_740_991.0,
                1e15,
                1e16,
                123_456_789.123,
                1e20,
                1e300,
                1.0,
                3.0,
                0.1,
                4503599627370496.0,
            ];
            let mut v = Vec::new();
            while v.len() < n {
                let b: f64 = *rng.pick(&big);
                let partner = match rng.gen_range(4) {
                    0 => f64::from_bits(b.to_bits() + 1),
                    1 => f64::from_bits(b.to_bits() - 1),
                    _ => b,
                };
                v.push(b);
                if v.len() < n {
                    v.push(-partner);
                }
                if v.len() < n && rng.chance(0.6) {
                    v.push(small(rng));
                }
            }
            v
        }
        1 => {
            let a = typed_number(rng);
            let a = if a == 0.0 || !a.is_finite() { 1.0 } else { a };
            let k = 40 + rng.gen_range(21) as i32;
            let b = a - a * 2f64.powi(-k);
            let mut v = Vec::new();
            // Pairs that cancel exactly come first; the near pair closes the sum.
            while v.len() + 2 < n {
                let x = typed_number(rng);
                v.push(x);
                v.push(-x);
            }
            if v.len() + 2 > n {
                v.truncate(n.saturating_sub(2));
            }
            v.push(a);
            v.push(-b);
            v
        }
        2 => {
            let mut v: Vec<f64> = (0..n.saturating_sub(1)).map(|_| typed_number(rng)).collect();
            let sum: f64 = v.iter().sum();
            let step = rng.gen_i64_inclusive(-3, 3);
            let close = if sum.is_finite() && sum != 0.0 {
                f64::from_bits((sum.abs().to_bits() as i64 + step) as u64).copysign(sum)
            } else {
                sum
            };
            v.push(if close.is_finite() { -close } else { 0.0 });
            v
        }
        _ => {
            let places = 1 + rng.gen_range(3) as i32;
            let scale = 10f64.powi(places);
            let mut ints: Vec<i64> = (0..n.saturating_sub(1))
                .map(|_| rng.gen_i64_inclusive(-5_000, 5_000))
                .collect();
            let total: i64 = ints.iter().sum();
            ints.push(-total);
            ints.into_iter().map(|i| i as f64 / scale).collect()
        }
    };
    v.truncate(n);
    // Mostly in the built order (the cancelling value last); sometimes shuffled.
    if rng.chance(0.3) {
        for i in (1..v.len()).rev() {
            let j = rng.gen_range(i + 1);
            v.swap(i, j);
        }
    }
    v.into_iter()
        .map(|x| if x.is_subnormal() { 0.0 } else { x })
        .collect()
}

/// A cell's number: typed, or at an edge when `mix` carries `EDGES`.
fn cell_number(rng: &mut Rng, mix: u8) -> f64 {
    if mix & EDGES != 0 {
        edge_number(rng)
    } else {
        typed_number(rng)
    }
}

/// One cell of a mixed range: mostly typed numbers, then blanks, numeric and other text,
/// logicals and errors.
fn mixed_cell(rng: &mut Rng, mix: u8) -> Value {
    let r = rng.next_f64();
    let numeric_share = match mix & !(EDGES | CANCEL) {
        0 => 1.0,
        1 => 0.8,
        _ => 0.55,
    };
    if r < numeric_share {
        return hex_f64(cell_number(rng, mix));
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
        _ => hex_f64(cell_number(rng, mix)),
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
    if mix & CANCEL != 0 {
        // The cells in reading order: other kinds where `mixed_cell` puts them, and the
        // cancelling numbers, in their order, in every numeric place.
        let mut cells: Vec<Value> = (0..rows * cols)
            .map(|_| mixed_cell(rng, mix & !CANCEL))
            .collect();
        let numeric: Vec<usize> = (0..cells.len())
            .filter(|&i| super::rng::parse_hex_bits(&cells[i]).is_some())
            .collect();
        for (i, x) in numeric.iter().zip(cancel_values(rng, numeric.len())) {
            cells[*i] = hex_f64(x);
        }
        let mut cells = cells.into_iter();
        return range(
            (0..rows)
                .map(|_| (0..cols).filter_map(|_| cells.next()).collect())
                .collect(),
        );
    }
    range(
        (0..rows)
            .map(|_| (0..cols).map(|_| mixed_cell(rng, mix)).collect())
            .collect(),
    )
}

/// A range of `n` cells (a column most often, else a row) holding `cancel_values` in order.
fn cancel_range(rng: &mut Rng, n: usize) -> Value {
    let cells: Vec<Value> = cancel_values(rng, n).into_iter().map(hex_f64).collect();
    if rng.chance(0.7) {
        range(cells.into_iter().map(|c| vec![c]).collect())
    } else {
        range(vec![cells])
    }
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
                    .map(|_| {
                        Value::Array((0..cols).map(|_| hex_f64(cell_number(rng, mix))).collect())
                    })
                    .collect(),
            )
        }
        _ => mixed_cell(rng, mix),
    }
}

fn aggregate(function: &str, rng: &mut Rng, edges: u8) -> Vec<Value> {
    let mix = rng.gen_range(3) as u8 | edges;
    if edges & CANCEL != 0 {
        if let Some(args) = aggregate_cancel(function, rng, mix) {
            return args;
        }
    }
    match function {
        "Z.TEST" | "ZTEST" => {
            let (rows, cols) = shape(rng);
            let mut args = vec![mixed_range(rng, rows, cols, mix), hex_f64(typed_number(rng))];
            if rng.chance(0.5) {
                args.push(hex_f64(typed_number(rng).abs()));
            }
            args
        }
        "NPV" => {
            let rate = *rng.pick(&[0.0, 0.05, 0.1, -0.5, 1e-10, 1.0]);
            let mut args = vec![hex_f64(rate)];
            for _ in 0..1 + rng.gen_range(3) {
                args.push(aggregate_arg(rng, mix));
            }
            args
        }
        "LARGE" | "SMALL" => {
            let (rows, cols) = shape(rng);
            let k = 1 + rng.gen_range((rows * cols).max(1) + 1);
            vec![mixed_range(rng, rows, cols, mix), hex_f64(k as f64)]
        }
        "RANK.EQ" | "RANK" | "RANK.AVG" => {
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
        "TRIMMEAN" | "PERCENTILE.INC" | "PERCENTILE.EXC" | "QUARTILE.INC" | "QUARTILE.EXC"
        | "PERCENTILE" | "QUARTILE" => {
            let (rows, cols) = shape(rng);
            let second = match function {
                "QUARTILE.INC" | "QUARTILE.EXC" | "QUARTILE" => rng.gen_range(5) as f64,
                _ => {
                    let any = rng.next_f64();
                    *rng.pick(&[
                        0.0, 0.1, 0.2, 0.25, 0.3, 0.333, 0.5, 0.75, 0.9, 0.95, 0.99, 1.0, any,
                    ])
                }
            };
            vec![mixed_range(rng, rows, cols, mix), hex_f64(second)]
        }
        "PERCENTRANK.INC" | "PERCENTRANK.EXC" | "PERCENTRANK" => {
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
            vec![mixed_range(rng, rows, cols, 2 | edges)]
        }
        _ => (0..1 + rng.gen_range(3))
            .map(|_| aggregate_arg(rng, mix))
            .collect(),
    }
}

/// The cancel family's cases where its cells must stay in one place for the sum to cancel: the
/// plain sums split one cancelling list over one to three arguments (a range, an array literal
/// or a scalar, in order), the tests and NPV take one cancelling range; the rest (order
/// statistics, criteria-free counts) take `mixed_range` with `CANCEL`.
fn aggregate_cancel(function: &str, rng: &mut Rng, mix: u8) -> Option<Vec<Value>> {
    let n = 2 + rng.gen_range(14);
    Some(match function {
        "Z.TEST" | "ZTEST" => {
            let mut args = vec![
                cancel_range(rng, n),
                hex_f64(*rng.pick(&[0.0, 1.0, -1.0, 1e-15, 0.1])),
            ];
            if rng.chance(0.5) {
                args.push(hex_f64(*rng.pick(&[1.0, 0.5, 1e-10, 1e10, 3.0])));
            }
            args
        }
        "NPV" => vec![
            hex_f64(*rng.pick(&[0.0, 1e-10, 0.05, -0.5])),
            cancel_range(rng, n),
        ],
        "SUM" | "AVERAGE" | "AVERAGEA" | "SUMSQ" | "STDEV.S" | "STDEV.P" | "VAR.S"
        | "VAR.P" | "STDEV" | "VAR" | "STDEVA" | "STDEVPA" | "STDEVP" | "VARA" | "VARPA"
        | "VARP" | "DEVSQ" | "AVEDEV" | "SKEW" | "SKEW.P" | "KURT" | "TRIMMEAN" => {
            let values = cancel_values(rng, n);
            let pieces = 1 + rng.gen_range(3).min(values.len() - 1);
            let mut cuts: Vec<usize> = (0..pieces - 1)
                .map(|_| 1 + rng.gen_range(values.len() - 1))
                .collect();
            cuts.sort_unstable();
            cuts.dedup();
            let mut args = Vec::new();
            let mut start = 0;
            for end in cuts.into_iter().chain(std::iter::once(values.len())) {
                let part = &values[start..end];
                start = end;
                if part.is_empty() {
                    continue;
                }
                args.push(match (part.len(), rng.gen_range(4)) {
                    (1, 0) => hex_f64(part[0]),
                    (_, 1) => Value::Array(vec![Value::Array(
                        part.iter().map(|&x| hex_f64(x)).collect(),
                    )]),
                    _ => range(part.iter().map(|&x| vec![hex_f64(x)]).collect()),
                });
            }
            if function == "TRIMMEAN" {
                // One range and a fraction to trim.
                let cells: Vec<Vec<Value>> = values.iter().map(|&x| vec![hex_f64(x)]).collect();
                return Some(vec![
                    range(cells),
                    hex_f64(*rng.pick(&[0.0, 0.1, 0.2, 0.25, 0.5, 0.9])),
                ]);
            }
            args
        }
        "SUMPRODUCT" => {
            let first = cancel_range(rng, n);
            let column = first["range"].as_array().is_some_and(|r| r.len() == n);
            let other = |rng: &mut Rng| {
                let cells: Vec<Value> = (0..n)
                    .map(|_| hex_f64(if rng.chance(0.7) { 1.0 } else { typed_number(rng) }))
                    .collect();
                if column {
                    range(cells.into_iter().map(|c| vec![c]).collect())
                } else {
                    range(vec![cells])
                }
            };
            let mut args = vec![first];
            for _ in 0..rng.gen_range(3) {
                args.push(other(rng));
            }
            args
        }
        "SUBTOTAL" | "AGGREGATE" => {
            let code = *rng.pick(&[1.0, 7.0, 8.0, 9.0, 10.0, 11.0, 101.0, 109.0]);
            let code = if function == "AGGREGATE" && code > 100.0 { code - 100.0 } else { code };
            let mut args = vec![hex_f64(code)];
            if function == "AGGREGATE" {
                args.push(hex_f64(rng.gen_range(8) as f64));
            }
            args.push(cancel_range(rng, n));
            args
        }
        _ => {
            let _ = mix;
            return None;
        }
    })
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

/// A criterion that splits numbers at an edge: by sign, at zero, at 1E-307 or 1E+308.
fn edge_criterion(rng: &mut Rng) -> Value {
    if rng.chance(0.5) {
        return criterion(rng);
    }
    json!(
        rng.pick(&[
            "<>0", ">0", "<0", "=0", ">=0", "<=0", ">1E-307", "<1E+308", "0", ">-1E-300",
        ])
        .to_string()
    )
}

/// Lesson dc-dcyl4 (criteria compare text of any length, and text spelling an error, as text; a
/// criterion string stays limited to 255 characters): cells of long text about the 255 limit,
/// error look-alike text, real errors, short text and numbers.
fn long_text_cell(rng: &mut Rng) -> Value {
    match rng.gen_range(10) {
        0..=2 => json!("x".repeat(*rng.pick(&[254, 255, 256, 300, 1000]))),
        3 => json!(format!("{}y", "x".repeat(*rng.pick(&[254, 255, 299])))),
        4 | 5 => json!(*rng.pick(&["#VALUE!", "#N/A", "#DIV/0!", "#REF!", "#NAME?", "#value!", " #N/A"])),
        6 => json!({"error": rng.pick(&["NA", "Div0", "Value", "Ref"])}),
        7 => json!(*rng.pick(&["x", "xx", "y", "X", "x*"])),
        8 => Value::Null,
        _ => hex_f64(rng.gen_i64_inclusive(-5, 5) as f64),
    }
}

/// The criteria of lesson dc-dcyl4: comparisons against long text, a criterion of 254, 255 and
/// 256 characters, patterns, and error criteria as text and as error values.
fn long_text_criterion(rng: &mut Rng) -> Value {
    match rng.gen_range(9) {
        0 => json!(format!(">{}", "x".repeat(254))),
        1 => json!(*rng.pick(&["<y", ">x", "x*", "*y", "<>x", "x?"])),
        2 => json!("x".repeat(*rng.pick(&[254, 255, 256]))),
        3 => json!(format!("={}", "x".repeat(*rng.pick(&[254, 255])))),
        4 => json!(*rng.pick(&["#VALUE!", "<>#VALUE!", "<#VALUE!", ">#VALUE!", "=#N/A", "#N/A", "<>#N/A"])),
        5 => json!({"error": rng.pick(&["NA", "Value", "Div0"])}),
        6 => json!(format!("{}*", "x".repeat(*rng.pick(&[200, 254])))),
        _ => criterion(rng),
    }
}

fn criteria(function: &str, rng: &mut Rng, edges: u8) -> Vec<Value> {
    if edges == TEXT_CRITERIA {
        return criteria_text(function, rng);
    }
    let (rows, cols) = shape(rng);
    let mix = (1 + rng.gen_range(2) as u8) | edges;
    let value = 1 | edges;
    let criterion = |rng: &mut Rng| {
        if edges != 0 {
            edge_criterion(rng)
        } else {
            criterion(rng)
        }
    };
    match function {
        "SUMIF" | "AVERAGEIF" => {
            let mut args = vec![mixed_range(rng, rows, cols, mix), criterion(rng)];
            if rng.chance(0.6) {
                args.push(mixed_range(rng, rows, cols, value));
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
            let mut args = vec![mixed_range(rng, rows, cols, value)];
            for _ in 0..pairs {
                args.push(mixed_range(rng, rows, cols, mix));
                args.push(criterion(rng));
            }
            args
        }
    }
}

fn criteria_text(function: &str, rng: &mut Rng) -> Vec<Value> {
    let rows = 1 + rng.gen_range(8);
    let cells = |rng: &mut Rng| -> Value {
        range((0..rows).map(|_| vec![long_text_cell(rng)]).collect())
    };
    let numbers = |rng: &mut Rng| -> Value {
        range(
            (0..rows)
                .map(|_| vec![hex_f64(rng.gen_i64_inclusive(1, 9) as f64)])
                .collect(),
        )
    };
    match function {
        "SUMIF" | "AVERAGEIF" => {
            let mut args = vec![cells(rng), long_text_criterion(rng)];
            if rng.chance(0.8) {
                args.push(numbers(rng));
            }
            args
        }
        "COUNTIF" => vec![cells(rng), long_text_criterion(rng)],
        "COUNTIFS" => {
            let mut args = Vec::new();
            for _ in 0..1 + rng.gen_range(2) {
                args.push(cells(rng));
                args.push(long_text_criterion(rng));
            }
            args
        }
        _ => {
            let mut args = vec![numbers(rng)];
            for _ in 0..1 + rng.gen_range(2) {
                args.push(cells(rng));
                args.push(long_text_criterion(rng));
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

/// Two ranges of one shape (most often; sometimes of different counts, which Excel refuses),
/// mostly numbers, for the paired functions; FORECAST takes an x before them.
fn paired(function: &str, rng: &mut Rng, edges: u8) -> Vec<Value> {
    let mix = rng.gen_range(2) as u8 | edges;
    let n = 1 + rng.gen_range(12);
    let column = rng.chance(0.7);
    let make = |rng: &mut Rng, n: usize| {
        let cells: Vec<Value> = (0..n).map(|_| mixed_cell(rng, mix)).collect();
        if column {
            range(cells.into_iter().map(|c| vec![c]).collect())
        } else {
            range(vec![cells])
        }
    };
    let y = make(rng, n);
    let m = if rng.chance(0.05) {
        1 + rng.gen_range(12)
    } else {
        n
    };
    let x = make(rng, m);
    let (y, x) = if edges & CANCEL != 0 && rng.chance(0.8) {
        // Both ranges cancel, in one orientation, of one count (most often).
        let cells = |rng: &mut Rng, n: usize| -> Value {
            let c: Vec<Value> = cancel_values(rng, n).into_iter().map(hex_f64).collect();
            if column {
                range(c.into_iter().map(|c| vec![c]).collect())
            } else {
                range(vec![c])
            }
        };
        let n = 2 + rng.gen_range(11);
        let m = if rng.chance(0.05) { 2 + rng.gen_range(11) } else { n };
        (cells(rng, n), cells(rng, m))
    } else {
        (y, x)
    };
    match function {
        "FORECAST" | "FORECAST.LINEAR" => vec![hex_f64(cell_number(rng, mix)), y, x],
        "T.TEST" | "TTEST" => vec![
            y,
            x,
            hex_f64(1.0 + rng.gen_range(2) as f64),
            hex_f64(1.0 + rng.gen_range(3) as f64),
        ],
        _ => vec![y, x],
    }
}

/// A column (most often) or a row of cells.
fn line(cells: Vec<Value>, column: bool) -> Value {
    if column {
        range(cells.into_iter().map(|c| vec![c]).collect())
    } else {
        range(vec![cells])
    }
}

/// Money as typed: whole amounts and cents, sometimes large or tiny.
fn money(rng: &mut Rng) -> f64 {
    match rng.gen_range(8) {
        0..=2 => rng.gen_i64_inclusive(1, 20_000) as f64,
        3 | 4 => rng.gen_i64_inclusive(1, 2_000_000) as f64 / 100.0,
        5 => *rng.pick(&[100.0, 1000.0, 2500.0, 10_000.0, 1e6, 0.01, 1e10, 1e-5, 1e15]),
        _ => rng.gen_i64_inclusive(1, 500) as f64 * 50.0,
    }
}

/// A typed rate: percent steps, tiny and huge ones, and the -1 and 0 edges.
fn typed_rate(rng: &mut Rng) -> f64 {
    match rng.gen_range(4) {
        0 | 1 => rng.gen_i64_inclusive(-50, 400) as f64 / 400.0,
        2 => rng.gen_i64_inclusive(1, 30) as f64 / 100.0,
        _ => *rng.pick(&[0.0, -1.0, -0.99, -0.5, 1.0, 10.0, 1e-10, -1e-10, 0.1, 1e3]),
    }
}

/// A cash-flow series: an outlay and returns; returns that hit an exact rate (-P, then
/// P(1+r)^k); one or several sign changes; all of one sign; and a blank, text or zero cell.
fn cash_flows(rng: &mut Rng, n: usize) -> Vec<f64> {
    let n = n.max(2);
    let mut v: Vec<f64> = match rng.gen_range(5) {
        0 | 1 => {
            let mut v = vec![-money(rng)];
            v.extend((1..n).map(|_| money(rng) / *rng.pick(&[1.0, 2.0, 5.0, 10.0])));
            v
        }
        2 => {
            // Exact rate r: -P now, P(1+r)^k at the k-th place, zeros between.
            let p = money(rng);
            let r: f64 = *rng.pick(&[0.05, 0.1, 0.25, 0.5, -0.5, 1.0, 0.0, 0.08, 1.0 / 3.0, 2.0]);
            let k = n - 1;
            let mut v = vec![-p];
            v.extend((1..k).map(|_| 0.0));
            v.push(p * (1.0 + r).powi(k as i32));
            v
        }
        3 => (0..n)
            .map(|_| if rng.chance(0.5) { money(rng) } else { -money(rng) })
            .collect(),
        _ => {
            let sign = if rng.chance(0.5) { 1.0 } else { -1.0 };
            (0..n).map(|_| sign * money(rng)).collect()
        }
    };
    if rng.chance(0.1) {
        v.reverse();
    }
    v
}

/// Dates for `n` flows: a typed start, then steps of a month, a quarter, a year, random days,
/// the same day, fractions of a day, or out of order.
fn flow_dates(rng: &mut Rng, n: usize) -> Vec<f64> {
    let start = *rng.pick(&[43_831.0, 45_292.0, 36_526.0, 1.0, 60.0, 61.0, 2_958_000.0, 39_448.0]);
    let kind = rng.gen_range(7);
    let mut d = start;
    let mut out = vec![start];
    for i in 1..n {
        d += match kind {
            0 => *rng.pick(&[28.0, 30.0, 31.0]),
            1 => *rng.pick(&[90.0, 91.0, 92.0]),
            2 => *rng.pick(&[365.0, 366.0]),
            3 => rng.gen_range(400) as f64,
            4 => (rng.gen_range(5000) as f64) / 4.0,
            5 => {
                if i == 1 {
                    0.0
                } else {
                    rng.gen_range(60) as f64
                }
            }
            _ => rng.gen_i64_inclusive(-30, 200) as f64,
        };
        out.push(d);
    }
    out
}

fn cashflow(function: &str, rng: &mut Rng) -> Vec<Value> {
    let n = 2 + rng.gen_range(14);
    let column = rng.chance(0.7);
    let flows = cash_flows(rng, n);
    let mut cells: Vec<Value> = flows.iter().map(|&x| hex_f64(x)).collect();
    if function != "XIRR" && function != "XNPV" && rng.chance(0.15) {
        // IRR, NPV and MIRR skip text and blank cells; a zero cell counts.
        let at = rng.gen_range(cells.len());
        cells[at] = rng.pick(&[Value::Null, json!("x"), hex_f64(0.0), Value::Bool(true)]).clone();
    }
    let values = line(cells, column);
    let guess = |rng: &mut Rng| hex_f64(*rng.pick(&[0.1, -0.9, 0.5, 10.0, -0.99, 1e-10, 0.0, 2.0, -0.5]));
    match function {
        "IRR" => {
            let mut args = vec![values];
            if rng.chance(0.4) {
                args.push(guess(rng));
            }
            args
        }
        "XIRR" | "XNPV" => {
            let mut dates: Vec<Value> = flow_dates(rng, n).into_iter().map(hex_f64).collect();
            if rng.chance(0.05) {
                dates.pop();
            }
            let dates = line(dates, column);
            if function == "XNPV" {
                vec![hex_f64(typed_rate(rng)), values, dates]
            } else {
                let mut args = vec![values, dates];
                if rng.chance(0.4) {
                    args.push(guess(rng));
                }
                args
            }
        }
        "NPV" => vec![hex_f64(typed_rate(rng)), values],
        "MIRR" => vec![values, hex_f64(typed_rate(rng)), hex_f64(typed_rate(rng))],
        "FVSCHEDULE" => {
            let rates: Vec<Value> = (0..n)
                .map(|_| match rng.gen_range(10) {
                    0 => Value::Null,
                    _ => hex_f64(typed_rate(rng)),
                })
                .collect();
            vec![hex_f64(money(rng)), line(rates, column)]
        }
        "SERIESSUM" => {
            let x = *rng.pick(&[0.5, 1.0, 2.0, -1.0, 0.0, 0.1, 1.5, 10.0, -0.5, 1e-3]);
            let first = rng.gen_i64_inclusive(-2, 4) as f64;
            let step = *rng.pick(&[1.0, 2.0, 0.5, 0.0, -1.0, 3.0]);
            let coefficients: Vec<Value> = (0..n)
                .map(|i| match rng.gen_range(3) {
                    0 => hex_f64(1.0 / (1..=i as u64 + 1).product::<u64>() as f64),
                    1 => hex_f64(if i % 2 == 0 { 1.0 } else { -1.0 }),
                    _ => hex_f64(typed_number(rng)),
                })
                .collect();
            vec![hex_f64(x), hex_f64(first), hex_f64(step), line(coefficients, column)]
        }
        _ => {
            // PROB: probabilities as typed (tenths, hundredths, thirds) summing to 1 in decimal,
            // or not; limits at, between and outside the x values.
            let k = 1 + rng.gen_range(8);
            let xs: Vec<f64> = (0..k).map(|i| i as f64 + *rng.pick(&[0.0, 0.5, 1.0])).collect();
            let places = *rng.pick(&[10i64, 100, 1000]);
            let mut ints: Vec<i64> = (0..k).map(|_| rng.gen_i64_inclusive(0, places / k as i64)).collect();
            let total: i64 = ints.iter().sum();
            if let Some(last) = ints.last_mut() {
                *last += places - total;
            }
            if rng.chance(0.15) {
                ints[0] += 1;
            }
            let ps: Vec<Value> = ints.iter().map(|&i| hex_f64(i as f64 / places as f64)).collect();
            let xs_cells: Vec<Value> = xs.iter().map(|&x| hex_f64(x)).collect();
            let lower = *rng.pick(&xs) + *rng.pick(&[0.0, -0.25, 0.25]);
            let mut args = vec![line(xs_cells, column), line(ps, column), hex_f64(lower)];
            if rng.chance(0.6) {
                args.push(hex_f64(lower + *rng.pick(&[0.0, 1.0, 2.5, -1.0, 100.0])));
            }
            args
        }
    }
}

/// One square or rectangular matrix of `rows` x `cols`: small integers (exact determinants),
/// typed decimals, a repeated or zero row (singular), a row nearly a multiple of another,
/// the Hilbert matrix as typed to 15 digits, or entries at magnitudes far apart.
fn matrix_cells(rng: &mut Rng, rows: usize, cols: usize) -> Vec<Vec<Value>> {
    let kind = rng.gen_range(7);
    let mut m: Vec<Vec<f64>> = (0..rows)
        .map(|i| {
            (0..cols)
                .map(|j| match kind {
                    0 | 1 => rng.gen_i64_inclusive(-3, 3) as f64,
                    2 => rng.gen_i64_inclusive(-999, 999) as f64 / 100.0,
                    3 => {
                        let h = 1.0 / (i + j + 1) as f64;
                        format!("{h:.15}").parse().unwrap_or(h)
                    }
                    4 => {
                        let e = *rng.pick(&[1e-10, 1e10, 1.0, 1e-300, 1e300, 1e150]);
                        rng.gen_i64_inclusive(-9, 9) as f64 * e
                    }
                    _ => typed_number(rng).clamp(-1e6, 1e6),
                })
                .collect()
        })
        .collect();
    if rows >= 2 && rng.chance(0.25) {
        let (a, b) = (rng.gen_range(rows), rng.gen_range(rows));
        let factor = *rng.pick(&[1.0, 0.0, 2.0, -1.0, 1.0 + 2f64.powi(-40), 3.0]);
        m[b] = m[a].iter().map(|x| x * factor).collect();
    }
    let mut out: Vec<Vec<Value>> = m
        .into_iter()
        .map(|r| r.into_iter().map(|x| hex_f64(if x.is_subnormal() { 0.0 } else { x })).collect())
        .collect();
    if rng.chance(0.03) {
        let (i, j) = (rng.gen_range(rows), rng.gen_range(cols));
        out[i][j] = rng.pick(&[Value::Null, json!("1"), Value::Bool(true)]).clone();
    }
    out
}

fn matrix(function: &str, rng: &mut Rng) -> Vec<Value> {
    match function {
        "MMULT" => {
            let (r, k, c) = (1 + rng.gen_range(5), 1 + rng.gen_range(5), 1 + rng.gen_range(5));
            let k2 = if rng.chance(0.05) { 1 + rng.gen_range(5) } else { k };
            vec![
                range(matrix_cells(rng, r, k)),
                range(matrix_cells(rng, k2, c)),
            ]
        }
        _ => {
            let n = 1 + rng.gen_range(6);
            let cols = if rng.chance(0.05) { 1 + rng.gen_range(6) } else { n };
            vec![range(matrix_cells(rng, n, cols))]
        }
    }
}

/// A database case: a table of two to five columns (text, typed numbers, dates or a mix) under
/// a header row, a field naming a column by its header (any case), its number, or neither, and a
/// criteria table of one to three columns (a repeated header makes an AND on one column) and one
/// to three rows of criteria (an empty criteria cell matches every row).
fn database(rng: &mut Rng) -> Vec<Value> {
    const NAMES: &[&str] = &["Tree", "Height", "Age", "Yield", "Profit", "Date", "Name", "Qty"];
    const WORDS: &[&str] = &["Apple", "Pear", "Cherry", "apple", "Apple pie", "A", "B", "Pear*", ""];
    let cols = 2 + rng.gen_range(4);
    let rows = 1 + rng.gen_range(12);
    let mut headers: Vec<&str> = Vec::new();
    while headers.len() < cols {
        let h = *rng.pick(NAMES);
        if !headers.contains(&h) {
            headers.push(h);
        }
    }
    let kinds: Vec<usize> = (0..cols).map(|_| rng.gen_range(5)).collect();
    let mut table = vec![headers.iter().map(|h| json!(h)).collect::<Vec<Value>>()];
    for _ in 0..rows {
        table.push(
            kinds
                .iter()
                .map(|kind| match kind {
                    0 => {
                        let w = *rng.pick(WORDS);
                        if w.is_empty() { Value::Null } else { json!(w) }
                    }
                    1 => hex_f64(rng.gen_i64_inclusive(0, 20) as f64),
                    2 => hex_f64(rng.gen_i64_inclusive(-100_000, 1_000_000) as f64 / 100.0),
                    3 => hex_f64((45_000 + rng.gen_range(800)) as f64),
                    _ => mixed_cell(rng, 2),
                })
                .collect(),
        );
    }
    let field = match rng.gen_range(10) {
        0..=4 => json!(*rng.pick(&headers)),
        5 => json!(rng.pick(&headers).to_lowercase()),
        6..=8 => hex_f64((1 + rng.gen_range(cols)) as f64),
        _ => rng
            .pick(&[hex_f64(0.0), hex_f64((cols + 1) as f64), json!("Nope"), hex_f64(1.5)])
            .clone(),
    };
    let criterion = |rng: &mut Rng, kind: usize| -> Value {
        match rng.gen_range(10) {
            0 => Value::Null,
            1..=4 if kind == 0 => json!(*rng.pick(&["Apple", "=Apple", "A*", "<>Pear", "?", "=", "<>", "apple", ">B", "*pie"])),
            1..=4 => {
                let op = *rng.pick(&[">", ">=", "<", "<=", "=", "<>", ""]);
                let x = match kind {
                    1 => rng.gen_i64_inclusive(0, 20) as f64,
                    3 => (45_000 + rng.gen_range(800)) as f64,
                    _ => rng.gen_i64_inclusive(-1000, 10_000) as f64 / 10.0,
                };
                json!(format!("{op}{x}"))
            }
            5 => hex_f64(rng.gen_i64_inclusive(0, 20) as f64),
            _ => criterion(rng),
        }
    };
    let ccols = 1 + rng.gen_range(3);
    let crows = 1 + rng.gen_range(3);
    let picks: Vec<usize> = (0..ccols).map(|_| rng.gen_range(cols)).collect();
    let mut criteria = vec![
        picks
            .iter()
            .map(|&c| {
                if rng.chance(0.05) {
                    json!("Other")
                } else {
                    json!(headers[c])
                }
            })
            .collect::<Vec<Value>>(),
    ];
    for _ in 0..crows {
        criteria.push(picks.iter().map(|&c| criterion(rng, kinds[c])).collect());
    }
    vec![range(table), field, range(criteria)]
}

/// A regression case: y of n points (typed, exactly linear or exponential in x, constant, or
/// with a zero or negative value LOGEST and GROWTH refuse), x as one to three columns (typed,
/// 1..n, collinear, constant) or left out, new x for TREND and GROWTH, the constant and stats
/// flags; FREQUENCY takes data and bins (sorted, unsorted, repeated, empty).
fn regression(function: &str, rng: &mut Rng) -> Vec<Value> {
    let n = 2 + rng.gen_range(11);
    let k = if rng.chance(0.7) { 1 } else { 2 + rng.gen_range(2) };
    let column = |cells: Vec<f64>| -> Value {
        range(cells.into_iter().map(|c| vec![hex_f64(c)]).collect())
    };
    if function == "FREQUENCY" {
        let data: Vec<Value> = (0..n)
            .map(|_| match rng.gen_range(8) {
                0 => Value::Null,
                1 => json!("x"),
                _ => hex_f64(typed_number(rng).clamp(-1e4, 1e4)),
            })
            .collect();
        let b = rng.gen_range(6);
        let mut bins: Vec<f64> = (0..b).map(|_| rng.gen_i64_inclusive(-20, 100) as f64 / 2.0).collect();
        if rng.chance(0.6) {
            bins.sort_by(f64::total_cmp);
        }
        let bins = if bins.is_empty() {
            json!({"range": [[Value::Null]]})
        } else {
            column(bins)
        };
        return vec![range(data.into_iter().map(|c| vec![c]).collect()), bins];
    }
    let xs: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            (0..k)
                .map(|j| match rng.gen_range(5) {
                    0 | 1 => (i + 1) as f64 * (j + 1) as f64,
                    2 => rng.gen_i64_inclusive(-50, 50) as f64 / 10.0,
                    3 => typed_number(rng).clamp(-1e6, 1e6),
                    _ => (i + 1) as f64 + (j as f64) * 0.5,
                })
                .collect()
        })
        .collect();
    let (a, b) = (
        *rng.pick(&[0.0, 1.0, -2.5, 0.1, 100.0, 1e-10]),
        *rng.pick(&[1.0, 2.0, 0.5, -1.0, 1.1, 0.0]),
    );
    let ys: Vec<f64> = xs
        .iter()
        .map(|x| match rng.gen_range(6) {
            0 | 1 => typed_number(rng).clamp(-1e6, 1e6),
            2 => a + b * x[0],
            3 => (a.abs() + 1.0) * b.abs().max(0.5).powi(x[0].clamp(-60.0, 60.0) as i32),
            4 => 7.0,
            _ => rng.gen_i64_inclusive(1, 1000) as f64 / 10.0,
        })
        .collect();
    let mut args = vec![column(ys)];
    // Without x the call is y alone: a Null argument would travel as a blank cell, not as an
    // omitted argument.
    if rng.chance(0.15) {
        return args;
    }
    args.push(range(
        xs.iter()
            .map(|row| row.iter().map(|&v| hex_f64(v)).collect())
            .collect(),
    ));
    match function {
        "TREND" | "GROWTH" => {
            let m = 1 + rng.gen_range(4);
            args.push(range(
                (0..m)
                    .map(|_| {
                        (0..k)
                            .map(|_| hex_f64(rng.gen_i64_inclusive(-10, 30) as f64 / 2.0))
                            .collect()
                    })
                    .collect(),
            ));
            if rng.chance(0.5) {
                args.push(Value::Bool(rng.chance(0.7)));
            }
        }
        _ => {
            if rng.chance(0.6) {
                args.push(Value::Bool(rng.chance(0.7)));
                if rng.chance(0.6) {
                    args.push(Value::Bool(rng.chance(0.5)));
                }
            }
        }
    }
    args
}

/// A count or index at the edges of `size`: 0, 1, the last, one past it, their negatives,
/// fractions, a huge one, and text or a logical where Excel coerces.
fn edge_index(rng: &mut Rng, size: usize) -> Value {
    let n = size as f64;
    match rng.gen_range(12) {
        0 => hex_f64(0.0),
        1 => hex_f64(1.0),
        2 => hex_f64(n),
        3 => hex_f64(n + 1.0),
        4 => hex_f64(-1.0),
        5 => hex_f64(-n),
        6 => hex_f64(-n - 1.0),
        7 => hex_f64(*rng.pick(&[1.5, -1.5, 0.5, 2.9999999999999996, n - 0.5])),
        8 => hex_f64(*rng.pick(&[1e6, 1048577.0, -1e6, 1e308])),
        9 => rng.pick(&[json!("2"), Value::Bool(true), json!("x")]).clone(),
        _ => hex_f64((1 + rng.gen_range(size.max(1))) as f64),
    }
}

fn arrays(function: &str, rng: &mut Rng) -> Vec<Value> {
    let (rows, cols) = (1 + rng.gen_range(6), 1 + rng.gen_range(6));
    let mix = rng.gen_range(3) as u8;
    let source = mixed_range(rng, rows, cols, mix);
    let flag = |rng: &mut Rng| -> Value {
        rng.pick(&[
            Value::Bool(false),
            Value::Bool(true),
            hex_f64(0.0),
            hex_f64(1.0),
            hex_f64(2.0),
            hex_f64(3.0),
            hex_f64(-1.0),
        ])
        .clone()
    };
    match function {
        "TAKE" | "DROP" => {
            let mut args = vec![source, edge_index(rng, rows)];
            if rng.chance(0.6) {
                args.push(edge_index(rng, cols));
            }
            args
        }
        "CHOOSEROWS" | "CHOOSECOLS" => {
            let size = if function == "CHOOSEROWS" { rows } else { cols };
            let mut args = vec![source];
            for _ in 0..1 + rng.gen_range(3) {
                args.push(edge_index(rng, size));
            }
            args
        }
        "EXPAND" => {
            // Never a million rows or columns that fit the sheet: that answer cannot be read back.
            let fit = |v: Value, past: f64| {
                if v == hex_f64(1e6) { hex_f64(past) } else { v }
            };
            let r = edge_index(rng, rows + 2);
            let mut args = vec![source, fit(r, 1_048_577.0)];
            if rng.chance(0.7) {
                let c = edge_index(rng, cols + 2);
                args.push(fit(c, 16_385.0));
                if rng.chance(0.5) {
                    args.push(mixed_cell(rng, 2));
                }
            }
            args
        }
        "WRAPROWS" | "WRAPCOLS" => {
            let length = 1 + rng.gen_range(12);
            let (r, c) = if rng.chance(0.5) { (1, length) } else { (length, 1) };
            let line_range = mixed_range(rng, r, c, mix);
            let mut args = vec![line_range, edge_index(rng, length)];
            if rng.chance(0.4) {
                args.push(mixed_cell(rng, 2));
            }
            args
        }
        "TOCOL" | "TOROW" => {
            let mut args = vec![source];
            if rng.chance(0.7) {
                args.push(flag(rng));
                if rng.chance(0.5) {
                    args.push(Value::Bool(rng.chance(0.5)));
                }
            }
            args
        }
        "HSTACK" | "VSTACK" => {
            let mut args = vec![source];
            for _ in 0..1 + rng.gen_range(3) {
                let (r, c) = (1 + rng.gen_range(5), 1 + rng.gen_range(5));
                args.push(if rng.chance(0.15) {
                    mixed_cell(rng, mix)
                } else {
                    mixed_range(rng, r, c, mix)
                });
            }
            args
        }
        "SORTBY" => {
            let by_rows = rng.chance(0.7);
            let mut args = vec![source];
            let pairs = 1 + rng.gen_range(2);
            for pair in 0..pairs {
                let len = if rng.chance(0.9) {
                    if by_rows { rows } else { cols }
                } else {
                    1 + rng.gen_range(6)
                };
                args.push(if by_rows {
                    mixed_range(rng, len, 1, mix)
                } else {
                    mixed_range(rng, 1, len, mix)
                });
                // An order between two by arrays (a range in its place only now and then), and
                // after the last one whenever there are two: SORTBY takes 2, 3, 5 or 7 arguments,
                // and Touchstone refuses a request holding a 4-argument call.
                if (pair + 1 < pairs && rng.chance(0.95)) || pairs > 1 || rng.chance(0.6) {
                    args.push(hex_f64(*rng.pick(&[1.0, -1.0, 0.0, 2.0])));
                }
            }
            args
        }
        "SORT" => {
            let mut args = vec![source];
            if rng.chance(0.8) {
                args.push(edge_index(rng, cols));
                if rng.chance(0.7) {
                    args.push(hex_f64(*rng.pick(&[1.0, -1.0, 0.0, 2.0])));
                    if rng.chance(0.5) {
                        args.push(Value::Bool(rng.chance(0.5)));
                    }
                }
            }
            args
        }
        "UNIQUE" => {
            // Repeated rows make UNIQUE's choices matter: draw from a few values.
            let grid: Vec<Vec<Value>> = (0..rows)
                .map(|_| {
                    (0..cols)
                        .map(|_| {
                            rng.pick(&[
                                hex_f64(1.0),
                                hex_f64(2.0),
                                json!("a"),
                                json!("A"),
                                Value::Null,
                                Value::Bool(true),
                            ])
                            .clone()
                        })
                        .collect()
                })
                .collect();
            let mut args = vec![range(grid)];
            if rng.chance(0.7) {
                args.push(Value::Bool(rng.chance(0.3)));
                if rng.chance(0.6) {
                    args.push(Value::Bool(rng.chance(0.5)));
                }
            }
            args
        }
        "FILTER" => {
            let include: Vec<Vec<Value>> = (0..rows)
                .map(|_| {
                    vec![rng
                        .pick(&[
                            Value::Bool(true),
                            Value::Bool(false),
                            hex_f64(0.0),
                            hex_f64(2.0),
                            Value::Null,
                            json!("x"),
                            json!({"error": "NA"}),
                        ])
                        .clone()]
                })
                .collect();
            let mut args = vec![source, range(include)];
            if rng.chance(0.5) {
                args.push(mixed_cell(rng, 2));
            }
            args
        }
        "ARRAYTOTEXT" => {
            let mut args = vec![source];
            if rng.chance(0.7) {
                args.push(flag(rng));
            }
            args
        }
        _ => vec![source],
    }
}

/// Mix ordinary numbers, a largest finite number and the spacing just below it.
/// Request interior places too. The two ends alone don't exercise interpolation.
fn rank_scales(function: &str, rng: &mut Rng) -> Vec<Value> {
    let n = 5 + 2 * rng.gen_range(4);
    let numbers = (0..n)
        .map(|_| {
            hex_f64(match rng.gen_range(4) {
                0 => f64::MAX,
                1 => f64::MAX - f64::MAX.next_down(),
                2 => rng.uniform(1.0, 200_000.0),
                _ => rng.uniform(-1.0, 1.0) * 1e308,
            })
        })
        .collect();
    let data = line(numbers, rng.chance(0.5));
    // AGGREGATE's array form takes one rank. A range there may intersect
    // the formula's row or column, losing the place we wanted to test.
    let mut args = Vec::new();
    let ranked = if function == "AGGREGATE" {
        let &(code, name) = rng.pick(&[
            (12, "MEDIAN"),
            (14, "LARGE"),
            (15, "SMALL"),
            (16, "PERCENTILE.INC"),
            (17, "QUARTILE.INC"),
            (18, "PERCENTILE.EXC"),
            (19, "QUARTILE.EXC"),
        ]);
        args.extend([hex_f64(code as f64), hex_f64(rng.gen_range(8) as f64)]);
        name
    } else {
        function
    };
    args.push(data);
    let positions = match ranked {
        "MEDIAN" => return args,
        "LARGE" | "SMALL" => [1.0, n.div_ceil(2) as f64, (n - 1) as f64],
        "QUARTILE" | "QUARTILE.INC" | "QUARTILE.EXC" => [1.0, 2.0, 3.0],
        _ => [0.25, 0.5, 0.75],
    };
    args.push(if function == "AGGREGATE" {
        hex_f64(positions[1])
    } else {
        line(positions.map(hex_f64).to_vec(), rng.chance(0.5))
    });
    args
}

/// One case of `family` for `function`.
pub fn generate(family: &str, function: &str, rng: &mut Rng) -> Vec<Value> {
    let edges = if family.ends_with("-edges") {
        EDGES
    } else if family.ends_with("-cancel") {
        CANCEL
    } else if family == "criteria-text" {
        TEXT_CRITERIA
    } else {
        0
    };
    let base = if family == "criteria-text" {
        "criteria"
    } else {
        family.trim_end_matches("-edges").trim_end_matches("-cancel")
    };
    match base {
        "rank-scales" => rank_scales(function, rng),
        "typed-text" => typed_text(function, rng),
        "lookup" => lookup(function, rng),
        "criteria" => criteria(function, rng, edges),
        "paired" => paired(function, rng, edges),
        "cashflow" => cashflow(function, rng),
        "matrix" => matrix(function, rng),
        "database" => database(rng),
        "regression" => regression(function, rng),
        "arrays" => arrays(function, rng),
        _ => aggregate(function, rng, edges),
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
    fn rank_ranges_mix_extreme_and_ordinary_values_and_request_the_middle() {
        let mut rng = Rng::from_seed(71);
        let family = FAMILIES
            .iter()
            .find(|(name, _)| *name == "rank-scales")
            .unwrap();
        for &function in family.1 {
            let mut mixed = 0;
            for _ in 0..48 {
                let args = generate(family.0, function, &mut rng);
                let values = |arg: &Value| {
                    arg["range"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .flat_map(|row| row.as_array().unwrap())
                        .map(|n| f64::from_bits(super::super::rng::parse_hex_bits(n).unwrap()))
                        .collect::<Vec<_>>()
                };
                let data = values(&args[if function == "AGGREGATE" { 2 } else { 0 }]);
                assert!(data.iter().all(|v| v.is_finite() && !v.is_subnormal()));
                if data.contains(&f64::MAX)
                    && data.contains(&(f64::MAX - f64::MAX.next_down()))
                    && data.iter().any(|n| n.abs() < 1e6)
                {
                    mixed += 1;
                }
                match function {
                    "AGGREGATE" if args[0] == hex_f64(12.0) => assert_eq!(args.len(), 3),
                    "AGGREGATE" => assert!(super::super::rng::parse_hex_bits(&args[3]).is_some()),
                    "MEDIAN" => assert_eq!(args.len(), 1),
                    "LARGE" | "SMALL" => {
                        assert_eq!(values(&args[1])[1], data.len().div_ceil(2) as f64)
                    }
                    f if f.starts_with("QUARTILE") => assert_eq!(values(&args[1])[1], 2.0),
                    _ => assert_eq!(values(&args[1])[1], 0.5),
                }
            }
            assert!(mixed > 8, "{function} mixed scales only {mixed} times");
        }
    }

    /// The edge families put DBL_MIN, DBL_MAX and their neighbours in the cells, never a
    /// subnormal; the paired family gives FORECAST an x and two ranges.
    #[test]
    fn edge_families_reach_the_binary64_edges_without_subnormals() {
        let mut seen_min = false;
        let mut seen_max = false;
        for family in ["aggregate-edges", "criteria-edges", "paired-edges"] {
            for function in ["SUM", "AVERAGE", "SUMIFS", "SLOPE", "FORECAST"] {
                if !family_has(family, function) {
                    continue;
                }
                let mut rng = Rng::from_seed_and_tag(9, function);
                for _ in 0..400 {
                    let args = generate(family, function, &mut rng);
                    if function == "FORECAST" {
                        assert_eq!(args.len(), 3);
                    }
                    let text = serde_json::to_string(&args).unwrap();
                    for word in text.split('"') {
                        if let Some(bits) = word
                            .strip_prefix("0x")
                            .and_then(|h| u64::from_str_radix(h, 16).ok())
                        {
                            let v = f64::from_bits(bits);
                            assert!(!v.is_subnormal(), "{family} {function} {v:e}");
                            seen_min |= v.abs() == f64::MIN_POSITIVE;
                            seen_max |= v.abs() == f64::MAX;
                        }
                    }
                }
            }
        }
        assert!(seen_min && seen_max);
        assert!(family_has("paired", "STEYX") && !family_has("paired", "SUM"));
    }

    /// The cancel family's sums cancel: in most SUM cases the cells, added in reading order,
    /// leave less than 2^-40 of the largest of them; and every value is a finite non-subnormal.
    #[test]
    fn cancel_family_sums_cancel() {
        let mut rng = Rng::from_seed_and_tag(11, "SUM");
        let (mut cancelled, mut total) = (0, 0);
        for _ in 0..1000 {
            let args = generate("aggregate-cancel", "SUM", &mut rng);
            let text = serde_json::to_string(&args).unwrap();
            let values: Vec<f64> = text
                .split('"')
                .filter_map(|w| w.strip_prefix("0x"))
                .filter_map(|h| u64::from_str_radix(h, 16).ok())
                .map(f64::from_bits)
                .collect();
            assert!(values.len() >= 2, "{text}");
            assert!(values.iter().all(|v| v.is_finite() && !v.is_subnormal()), "{text}");
            let largest = values.iter().fold(0f64, |m, v| m.max(v.abs()));
            let sum: f64 = values.iter().sum();
            total += 1;
            if sum.abs() <= largest * 2f64.powi(-40) {
                cancelled += 1;
            }
        }
        assert!(cancelled * 2 > total, "{cancelled} of {total}");
        assert!(family_has("paired-cancel", "T.TEST") && family_has("aggregate-cancel", "Z.TEST"));
        // The criteria-text family builds criteria cases, and typed-text stays its own family.
        let mut rng = Rng::from_seed_and_tag(3, "COUNTIF");
        let args = generate("criteria-text", "COUNTIF", &mut rng);
        assert!(args.len() == 2 && args[0].get("range").is_some());
        let mut rng = Rng::from_seed_and_tag(3, "VALUE");
        assert!(generate("typed-text", "VALUE", &mut rng)[0].is_string());
        // SORTBY never gets 4 or 6 arguments.
        let mut rng = Rng::from_seed_and_tag(4, "SORTBY");
        for _ in 0..2000 {
            let n = generate("arrays", "SORTBY", &mut rng).len();
            assert!(matches!(n, 2 | 3 | 5 | 7), "{n}");
        }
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
