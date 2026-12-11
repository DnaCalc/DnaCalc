//! Sheet cases for `cargo xtask fuzz deep --sheet` (dc-hxemv): range and array functions asked
//! hundreds at a time over one laid-out sheet. Touchstone's sheet case (`_CASE`, token `L`) lays
//! out the constants once per batch, enters up to 256 probe formulas, calculates once and reads
//! them; our side lays out the same sheet through the application's host (`cell_context`) and
//! reads the same probes. One layout per visit; every probe of a case calls the visit's function.
//!
//! The data sheet holds blocks where range functions go wrong: ascending numbers with runs of
//! duplicates, descending numbers, mixed kinds (numbers, text, logicals, blanks, errors), sorted
//! text keys, typed decimals and money, neighbouring doubles at edges, date serials, sparse
//! columns, wildcard and numeric text, small integers; a second sheet holds a horizontal table.

use super::rng::Rng;
use serde_json::{Map, Value, json};

/// Functions asked by sheet cases, most used first (dc-hxemv's list and the statistics that take
/// a range).
pub const FUNCTIONS: &[&str] = &[
    "SUM",
    "VLOOKUP",
    "AVERAGE",
    "MATCH",
    "MAX",
    "MIN",
    "SUMIF",
    "COUNTIF",
    "INDEX",
    "COUNT",
    "COUNTA",
    "SUMPRODUCT",
    "SUMIFS",
    "COUNTIFS",
    "XLOOKUP",
    "HLOOKUP",
    "LOOKUP",
    "AVERAGEIF",
    "AVERAGEIFS",
    "MAXIFS",
    "MINIFS",
    "XMATCH",
    "SUBTOTAL",
    "AGGREGATE",
    "COUNTBLANK",
    "MEDIAN",
    "LARGE",
    "SMALL",
    "RANK.EQ",
    "STDEV.S",
    "VAR.S",
    "PRODUCT",
    "SUMSQ",
    "PERCENTILE.INC",
    "QUARTILE.INC",
    "MODE.SNGL",
    "CORREL",
    "SLOPE",
    "INTERCEPT",
    "AND",
    "OR",
];

pub const PROBES_PER_CASE: usize = 256;
const ROWS: usize = 200;
const HCOLS: usize = 60;
pub const DATA: &str = "Data";
pub const HORIZ: &str = "Horiz";
pub const PROBE: &str = "Probe";
/// Rows between two probes, so a spill of up to this many rows never meets the next probe.
const PROBE_STRIDE: usize = 40;

#[derive(Clone, Debug)]
enum Cell {
    Num(f64),
    Text(String),
    Bool(bool),
    /// The worksheet error by variant name (`NA`, `Div0`, ...).
    Err(&'static str),
    Blank,
}

fn spelling(variant: &str) -> &'static str {
    match variant {
        "Null" => "#NULL!",
        "Div0" => "#DIV/0!",
        "Value" => "#VALUE!",
        "Ref" => "#REF!",
        "Name" => "#NAME?",
        "Num" => "#NUM!",
        _ => "#N/A",
    }
}

impl Cell {
    /// Touchstone's typed cell; `None` for a blank (left out of the layout).
    fn touchstone(&self) -> Option<Value> {
        Some(match self {
            Cell::Num(x) => json!({"type": "number", "bits": format!("{:016x}", x.to_bits())}),
            Cell::Text(s) => json!({"type": "text", "value": s}),
            Cell::Bool(b) => json!({"type": "boolean", "value": b}),
            Cell::Err(e) => json!({"type": "error", "code": spelling(e)}),
            Cell::Blank => return None,
        })
    }

    /// `cell_context`'s form; `None` for a blank.
    fn ours(&self) -> Option<Value> {
        Some(match self {
            Cell::Num(x) => json!(format!("0x{:016x}", x.to_bits())),
            Cell::Text(s) => json!(format!("text:{s}")),
            Cell::Bool(b) => json!(format!("logical:{b}")),
            Cell::Err(e) => json!(format!("error:{e}")),
            Cell::Blank => return None,
        })
    }
}

/// A number as a person types it: up to three decimals, below a million.
fn typed(rng: &mut Rng) -> f64 {
    let places = rng.gen_range(4) as i32;
    let n = rng.gen_i64_inclusive(-200_000, 200_000) as f64;
    let x = n / 10f64.powi(places);
    if x == 0.0 { 0.0 } else { x }
}

fn mixed(rng: &mut Rng) -> Cell {
    match rng.gen_range(10) {
        0..=4 => Cell::Num(typed(rng)),
        5 => Cell::Blank,
        6 => Cell::Text((*rng.pick(&["a", "abc", "B", "1", "2.5", "x y", "TRUE", "-"])).to_owned()),
        7 => Cell::Bool(rng.chance(0.5)),
        8 => Cell::Err(*rng.pick(&["NA", "Div0", "Value", "Num"])),
        _ => Cell::Num(rng.gen_i64_inclusive(-5, 5) as f64),
    }
}

/// The constant layout of a visit: column letter -> 200 cells on the data sheet, and the
/// horizontal table (6 rows x 60 columns).
pub struct Layout {
    columns: Vec<(char, Vec<Cell>)>,
    horiz: Vec<Vec<Cell>>,
}

pub fn layout(rng: &mut Rng) -> Layout {
    let mut asc: Vec<f64> = (0..ROWS).map(|_| typed(rng)).collect();
    for i in 1..ROWS {
        if rng.chance(0.15) {
            asc[i] = asc[i - 1];
        }
    }
    asc.sort_by(f64::total_cmp);
    let mut desc: Vec<f64> = (0..ROWS)
        .map(|_| (rng.gen_i64_inclusive(-5000, 5000) as f64) / 4.0)
        .collect();
    desc.sort_by(|a, b| b.total_cmp(a));
    let mut keys: Vec<String> = (0..ROWS)
        .map(|_| {
            let len = 1 + rng.gen_range(3);
            (0..len)
                .map(|_| (b'a' + rng.gen_range(6) as u8) as char)
                .collect()
        })
        .collect();
    keys.sort_by_key(|k| k.to_lowercase());
    let edges = [
        0.1,
        0.2,
        0.3,
        1.0,
        1e15,
        9_007_199_254_740_992.0,
        123.456,
        1e-10,
    ];
    let mut serial = rng.gen_i64_inclusive(1, 60_000) as f64;
    let columns = vec![
        ('A', asc.into_iter().map(Cell::Num).collect()),
        ('B', desc.into_iter().map(Cell::Num).collect()),
        ('C', (0..ROWS).map(|_| mixed(rng)).collect()),
        ('D', keys.into_iter().map(Cell::Text).collect()),
        ('E', (0..ROWS).map(|_| Cell::Num(typed(rng))).collect()),
        (
            'F',
            (0..ROWS)
                .map(|_| Cell::Num(rng.gen_i64_inclusive(-100_000, 100_000) as f64 / 100.0))
                .collect(),
        ),
        (
            'G',
            (0..ROWS)
                .map(|_| {
                    let c: f64 = *rng.pick(&edges);
                    let steps = rng.gen_i64_inclusive(-3, 3);
                    let mut bits = c.to_bits() as i64 + steps;
                    if bits < 0 {
                        bits = c.to_bits() as i64;
                    }
                    Cell::Num(f64::from_bits(bits as u64))
                })
                .collect(),
        ),
        (
            'H',
            (0..ROWS)
                .map(|_| match rng.gen_range(4) {
                    0 => Cell::Bool(true),
                    1 => Cell::Bool(false),
                    2 => Cell::Blank,
                    _ => Cell::Text("yes".to_owned()),
                })
                .collect(),
        ),
        (
            'I',
            (0..ROWS)
                .map(|_| {
                    serial += rng.gen_range(3) as f64;
                    Cell::Num(serial)
                })
                .collect(),
        ),
        (
            'J',
            (0..ROWS)
                .map(|_| {
                    if rng.chance(0.4) {
                        Cell::Num(typed(rng))
                    } else {
                        Cell::Blank
                    }
                })
                .collect(),
        ),
        (
            'K',
            (0..ROWS)
                .map(|_| {
                    Cell::Text(
                        (*rng.pick(&[
                            "a*", "?b", "~", "a~*", "10", "9", "1e3", "abc", "ABC", "a b",
                        ]))
                        .to_owned(),
                    )
                })
                .collect(),
        ),
        (
            'L',
            (0..ROWS)
                .map(|_| Cell::Num(rng.gen_range(10) as f64))
                .collect(),
        ),
    ];
    let mut head: Vec<f64> = (0..HCOLS).map(|_| typed(rng)).collect();
    head.sort_by(f64::total_cmp);
    let mut horiz = vec![head.into_iter().map(Cell::Num).collect::<Vec<_>>()];
    for _ in 1..6 {
        horiz.push((0..HCOLS).map(|_| mixed(rng)).collect());
    }
    Layout { columns, horiz }
}

fn column_letters(mut c: usize) -> String {
    let mut s = String::new();
    c += 1;
    while c > 0 {
        let r = (c - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        c = (c - 1) / 26;
    }
    s
}

impl Layout {
    fn cells(&self, render: fn(&Cell) -> Option<Value>) -> Value {
        let mut data = Map::new();
        for (col, cells) in &self.columns {
            for (r, cell) in cells.iter().enumerate() {
                if let Some(v) = render(cell) {
                    data.insert(format!("{col}{}", r + 1), v);
                }
            }
        }
        let mut horiz = Map::new();
        for (r, row) in self.horiz.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if let Some(v) = render(cell) {
                    horiz.insert(format!("{}{}", column_letters(c), r + 1), v);
                }
            }
        }
        json!([
            {"name": DATA, "cells": data},
            {"name": HORIZ, "cells": horiz},
            {"name": PROBE, "cells": {}},
        ])
    }

    /// The sheets as Touchstone's sheet case writes them.
    pub fn touchstone_sheets(&self) -> Value {
        self.cells(Cell::touchstone)
    }

    /// The sheets as `cell_context::lay_out` reads them.
    pub fn our_sheets(&self) -> Value {
        self.cells(Cell::ours)
    }

    fn value(&self, col: char, row: usize) -> &Cell {
        &self
            .columns
            .iter()
            .find(|(c, _)| *c == col)
            .expect("column")
            .1[row - 1]
    }
}

pub fn probe_at(i: usize) -> String {
    format!("{PROBE}!A{}", 1 + i * PROBE_STRIDE)
}

/// A literal as typed in a formula: a typed decimal (at most three places, below a million).
fn literal(x: f64) -> String {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// A row span inside the data block, sometimes the whole block or a single cell.
fn span(rng: &mut Rng) -> (usize, usize) {
    match rng.gen_range(6) {
        0 => (1, ROWS),
        1 => {
            let r = 1 + rng.gen_range(ROWS);
            (r, r)
        }
        _ => {
            let a = 1 + rng.gen_range(ROWS);
            let b = 1 + rng.gen_range(ROWS);
            (a.min(b), a.max(b))
        }
    }
}

fn col_range(col: char, (a, b): (usize, usize)) -> String {
    format!("{DATA}!{col}{a}:{col}{b}")
}

fn any_col(rng: &mut Rng) -> char {
    *rng.pick(&['A', 'B', 'C', 'E', 'F', 'G', 'H', 'I', 'J', 'L'])
}

fn criterion(lay: &Layout, rng: &mut Rng) -> String {
    let x = match lay.value('A', 1 + rng.gen_range(ROWS)) {
        Cell::Num(x) => *x,
        _ => 0.0,
    };
    match rng.gen_range(9) {
        0 => quote(&format!(
            "{}{}",
            rng.pick(&[">", ">=", "<", "<=", "<>", "="]),
            literal(x)
        )),
        1 => literal(x),
        2 => format!("{DATA}!L{}", 1 + rng.gen_range(ROWS)),
        3 => quote(*rng.pick(&["a*", "?b", "~*", "a~*", "*", "<>", "=", "abc", "<>a*", ">b"])),
        4 => quote(&format!("{}", rng.gen_range(10))),
        5 => rng.pick(&["TRUE", "FALSE"]).to_string(),
        6 => quote(*rng.pick(&["#N/A", "<>#N/A", "=#DIV/0!", "yes", "<>yes"])),
        7 => format!("{DATA}!D{}", 1 + rng.gen_range(ROWS)),
        _ => quote(&format!(">{}", literal(x))),
    }
}

/// A lookup key: a cell of the lookup column (a hit), a typed value between two, a value outside,
/// a text key with or without wildcards, or another kind.
fn key(lay: &Layout, col: char, rng: &mut Rng) -> String {
    match rng.gen_range(6) {
        0 | 1 => format!("{DATA}!{col}{}", 1 + rng.gen_range(ROWS)),
        2 => match lay.value(col, 1 + rng.gen_range(ROWS)) {
            Cell::Num(x) => literal(x + *rng.pick(&[0.0005, -0.0005, 0.5, -0.5])),
            Cell::Text(t) => quote(&format!("{t}{}", rng.pick(&["*", "?", "a", ""]))),
            _ => "0".to_owned(),
        },
        3 => literal(*rng.pick(&[-1e6, 1e6, 0.0])),
        4 => quote(*rng.pick(&["a", "b*", "?", "zz", "c"])),
        _ => rng.pick(&["TRUE", "\"\"", "1"]).to_string(),
    }
}

/// One probe formula calling `function` over the layout.
pub fn formula(function: &str, lay: &Layout, rng: &mut Rng) -> String {
    let r = |rng: &mut Rng| col_range(any_col(rng), span(rng));
    match function {
        "SUM" | "AVERAGE" | "MAX" | "MIN" | "COUNT" | "COUNTA" | "MEDIAN" | "STDEV.S" | "VAR.S"
        | "PRODUCT" | "SUMSQ" | "MODE.SNGL" | "AND" | "OR" => {
            let n = 1 + rng.gen_range(3);
            let args: Vec<String> = (0..n)
                .map(|_| {
                    if rng.chance(0.85) {
                        r(rng)
                    } else {
                        literal(typed(rng))
                    }
                })
                .collect();
            format!("={function}({})", args.join(","))
        }
        "COUNTBLANK" => format!("=COUNTBLANK({})", r(rng)),
        "LARGE" | "SMALL" => {
            let (a, b) = span(rng);
            let k = 1 + rng.gen_range(b - a + 2);
            format!("={function}({},{k})", col_range(any_col(rng), (a, b)))
        }
        "PERCENTILE.INC" | "QUARTILE.INC" => {
            let q = if function == "QUARTILE.INC" {
                format!("{}", rng.gen_range(5))
            } else {
                literal(*rng.pick(&[0.0, 0.1, 0.25, 0.5, 0.333, 0.9, 1.0]))
            };
            format!("={function}({},{q})", r(rng))
        }
        "RANK.EQ" => {
            let (a, b) = span(rng);
            let col = *rng.pick(&['A', 'B', 'E', 'G']);
            let x = format!("{DATA}!{col}{}", a + rng.gen_range(b - a + 1));
            let order = if rng.chance(0.5) {
                format!(",{}", rng.gen_range(2))
            } else {
                String::new()
            };
            format!("=RANK.EQ({x},{}{order})", col_range(col, (a, b)))
        }
        "SUMPRODUCT" | "CORREL" | "SLOPE" | "INTERCEPT" => {
            let (a, b) = span(rng);
            let n = if function == "SUMPRODUCT" {
                1 + rng.gen_range(3)
            } else {
                2
            };
            let args: Vec<String> = (0..n).map(|_| col_range(any_col(rng), (a, b))).collect();
            format!("={function}({})", args.join(","))
        }
        "SUBTOTAL" => format!(
            "=SUBTOTAL({},{})",
            rng.pick(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 101, 109]),
            r(rng)
        ),
        "AGGREGATE" => format!(
            "=AGGREGATE({},{},{})",
            1 + rng.gen_range(13),
            rng.gen_range(8),
            r(rng)
        ),
        "SUMIF" | "AVERAGEIF" => {
            let (a, b) = span(rng);
            let crit = criterion(lay, rng);
            if rng.chance(0.6) {
                format!(
                    "={function}({},{crit},{})",
                    col_range(any_col(rng), (a, b)),
                    col_range(*rng.pick(&['E', 'F', 'G', 'C']), (a, b))
                )
            } else {
                format!("={function}({},{crit})", col_range(any_col(rng), (a, b)))
            }
        }
        "COUNTIF" => format!("=COUNTIF({},{})", r(rng), criterion(lay, rng)),
        "COUNTIFS" | "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => {
            let (a, b) = span(rng);
            let pairs = 1 + rng.gen_range(3);
            let mut args = Vec::new();
            if function != "COUNTIFS" {
                args.push(col_range(*rng.pick(&['E', 'F', 'G', 'C']), (a, b)));
            }
            for _ in 0..pairs {
                args.push(col_range(
                    *rng.pick(&['A', 'C', 'D', 'H', 'K', 'L']),
                    (a, b),
                ));
                args.push(criterion(lay, rng));
            }
            format!("={function}({})", args.join(","))
        }
        "VLOOKUP" => {
            let (a, b) = span(rng);
            let col = *rng.pick(&['A', 'B', 'D', 'C']);
            let last = *rng.pick(&['F', 'G', 'L']);
            let width = (last as u8 - col as u8 + 1) as usize;
            let index = *rng.pick(&[1, 2, width, width + 1, 0]);
            let mode = *rng.pick(&["", ",TRUE", ",FALSE", ",0", ",1"]);
            format!(
                "=VLOOKUP({},{DATA}!{col}{a}:{last}{b},{index}{mode})",
                key(lay, col, rng)
            )
        }
        "HLOOKUP" => {
            let a = 1 + rng.gen_range(HCOLS);
            let b = 1 + rng.gen_range(HCOLS);
            let (a, b) = (a.min(b), a.max(b));
            let index = *rng.pick(&[1, 2, 6, 7, 0]);
            let mode = *rng.pick(&["", ",TRUE", ",FALSE"]);
            let k = format!("{HORIZ}!{}1", column_letters(rng.gen_range(HCOLS)));
            let k = if rng.chance(0.3) {
                literal(typed(rng))
            } else {
                k
            };
            format!(
                "=HLOOKUP({k},{HORIZ}!{}1:{}6,{index}{mode})",
                column_letters(a - 1),
                column_letters(b - 1)
            )
        }
        "MATCH" | "XMATCH" => {
            let (a, b) = span(rng);
            let col = *rng.pick(&['A', 'B', 'D', 'C', 'K']);
            let mode = if function == "MATCH" {
                rng.pick(&["", ",0", ",1", ",-1"]).to_string()
            } else {
                rng.pick(&["", ",0", ",-1", ",1", ",2", ",0,-1", ",1,2", ",-1,-2"])
                    .to_string()
            };
            format!(
                "={function}({},{}{mode})",
                key(lay, col, rng),
                col_range(col, (a, b))
            )
        }
        "XLOOKUP" => {
            let (a, b) = span(rng);
            let col = *rng.pick(&['A', 'B', 'D', 'C']);
            let ret = *rng.pick(&['E', 'F', 'C', 'H']);
            let tail = rng
                .pick(&[
                    "",
                    ",\"none\"",
                    ",,0",
                    ",,-1",
                    ",,1",
                    ",,2",
                    ",\"-\",0,-1",
                    ",,1,2",
                ])
                .to_string();
            format!(
                "=XLOOKUP({},{},{}{tail})",
                key(lay, col, rng),
                col_range(col, (a, b)),
                col_range(ret, (a, b))
            )
        }
        "LOOKUP" => {
            let (a, b) = span(rng);
            let col = *rng.pick(&['A', 'D', 'B']);
            if rng.chance(0.5) {
                format!("=LOOKUP({},{})", key(lay, col, rng), col_range(col, (a, b)))
            } else {
                format!(
                    "=LOOKUP({},{},{})",
                    key(lay, col, rng),
                    col_range(col, (a, b)),
                    col_range(*rng.pick(&['E', 'C']), (a, b))
                )
            }
        }
        _ => {
            // INDEX(range, row, [column]) inside, at the edges and outside, and the 0 forms
            // that return a whole row or column.
            let (a, b) = span(rng);
            let rows = (b - a + 1) as i64;
            let row = rng.gen_i64_inclusive(0, rows + 1);
            if rng.chance(0.5) {
                let col = rng.gen_i64_inclusive(0, 4);
                format!("=INDEX({DATA}!A{a}:C{b},{row},{col})")
            } else {
                format!("=INDEX({},{row})", col_range(any_col(rng), (a, b)))
            }
        }
    }
}

/// One sheet case: the layout's sheets and `count` probes of `function`, for Touchstone and ours.
pub fn case(
    function: &str,
    lay: &Layout,
    count: usize,
    rng: &mut Rng,
) -> (Value, Value, Vec<String>) {
    let formulas: Vec<String> = (0..count).map(|_| formula(function, lay, rng)).collect();
    let probes: Vec<Value> = formulas
        .iter()
        .enumerate()
        .map(|(i, f)| json!({"at": probe_at(i), "formula": f}))
        .collect();
    (
        json!({"sheets": lay.touchstone_sheets(), "names": {}, "probes": probes}),
        json!({"sheets": lay.our_sheets(), "names": {}, "probes": probes}),
        formulas,
    )
}

/// A case of one probe, at the first probe cell, over the same layout (a confirmation).
pub fn single(lay: &Layout, formula: &str) -> (Value, Value) {
    let probes = json!([{"at": probe_at(0), "formula": formula}]);
    (
        json!({"sheets": lay.touchstone_sheets(), "names": {}, "probes": probes}),
        json!({"sheets": lay.our_sheets(), "names": {}, "probes": probes}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_function_writes_probes_and_the_layout_fits_a_sheet_case() {
        let mut rng = Rng::from_seed_and_tag(3, "sheet");
        let lay = layout(&mut rng);
        let cells: usize = lay
            .touchstone_sheets()
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["cells"].as_object().unwrap().len())
            .sum();
        assert!(cells > 1000 && cells <= 10_000, "{cells}");
        for function in FUNCTIONS {
            let (excel, ours, formulas) = case(function, &lay, 32, &mut rng);
            assert_eq!(formulas.len(), 32);
            assert!(
                formulas
                    .iter()
                    .all(|f| f.starts_with(&format!("={function}("))),
                "{function}"
            );
            assert_eq!(excel["probes"], ours["probes"]);
        }
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(26), "AA");
        assert_eq!(literal(-0.0), "0");
        assert_eq!(literal(12.35), "12.35");
    }

    #[test]
    #[ignore = "timing probe for dc-hxemv, run by hand"]
    fn timing_of_our_side() {
        use std::time::Instant;
        let mut rng = Rng::from_seed_and_tag(4, "sheet");
        let lay = layout(&mut rng);
        let (_, ours, _) = case("SUM", &lay, 64, &mut rng);
        let t = Instant::now();
        let mut laid = crate::cell_context::lay_out(&ours, None, None).unwrap();
        let layout_s = t.elapsed().as_secs_f64();
        let t = Instant::now();
        for (i, probe) in ours["probes"].as_array().unwrap().iter().enumerate() {
            laid.enter(&probe_at(i), probe["formula"].as_str().unwrap()).unwrap();
        }
        let enter_s = t.elapsed().as_secs_f64();
        let t = Instant::now();
        for i in 0..64 {
            laid.read(&probe_at(i)).unwrap();
        }
        eprintln!("layout {layout_s:.2}s enter64 {enter_s:.2}s read64 {:.2}s", t.elapsed().as_secs_f64());
    }

    #[test]
    fn our_side_reads_every_probe_of_a_small_case() {
        let mut rng = Rng::from_seed_and_tag(4, "sheet");
        let lay = layout(&mut rng);
        let (_, ours, formulas) = case("SUM", &lay, 8, &mut rng);
        let answers = crate::cell_context::evaluate_probes(&ours, None, None).expect("evaluate");
        assert_eq!(answers.len(), formulas.len());
        for answer in answers {
            let value = answer["value"].as_str().unwrap();
            assert!(
                value.starts_with("0x") || value.starts_with("error:"),
                "{value}"
            );
        }
    }
}
