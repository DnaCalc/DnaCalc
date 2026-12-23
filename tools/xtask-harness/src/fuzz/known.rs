//! What earlier runs taught about asking Excel: the calls that hang it, and the functions whose answer depends on
//! more than their arguments. Also a designed batch's argument in the fuzzers' own form.

use super::rng::parse_hex_bits;
use serde_json::{Value, json};

/// dc-4pn60: functions on which Excel's worker has hung until the deadline killed it (the old
/// sweep: BETADIST 2,450 of 2,450 cases unread, GAMMA.DIST 91%, BETA.DIST 78%, ...). Measured on
/// 2026-12-11 with single calls: BETADIST(0.5, a, 2) answers in 0.2 s for a up to 1e200 and did not
/// answer in 120 s at a = 1e300; BETADIST(0.5, a, a) answers in 0.2 s up to a = 1e307. Our engine is
/// fast on all of them, so our time cannot flag these rows. Until the region is mapped, rows of
/// these functions with an argument of magnitude 1e250 or more are not sent, and are counted as held.
/// GAMMA.DIST and GAMMADIST also have a mapped rule (`gamma_hang_risk`), but taking them out of
/// this hold let a round-1 batch of seed 1212846 run past Excel's deadline (lane fxd1, 2026-12-12),
/// so a second hang among their large arguments is still unmapped.
const EXCEL_HANG_PRONE: &[&str] = &[
    "BETADIST",
    "BETA.DIST",
    "BETAINV",
    "BETA.INV",
    "GAMMADIST",
    "GAMMA.DIST",
    "GAMMAINV",
    "GAMMA.INV",
    "IRR",
    "MUNIT",
];
const EXCEL_HANG_MAGNITUDE: f64 = 1e250;
/// Loop counts Excel does not finish within the worker's deadline (lane fzb1, single calls with a
/// 120 s wait on 2026-12-11, each killed as excel-deadline): PERMUT(1.44e9, 1.03e9), VDB with an end
/// period of 1.16e23 and of 1e300, AMORDEGRC with a period of 5.18e10. PERMUT(1e5, 1e4) answered
/// #NUM! in 0.2 s. Our engine hangs on the same rows (dc-067ka, dc-y4ahp, dc-otqww). Provisional
/// bounds, far above any period or count a person types: an argument at the index at or past the
/// bound is held. (function, argument index, bound)
const EXCEL_LOOP_BOUNDS: &[(&str, usize, f64)] = &[
    ("PERMUT", 1, 1e6),
    ("PERMUTATIONA", 1, 1e6),
    ("VDB", 2, 1e7),
    ("VDB", 3, 1e7),
    ("VDB", 4, 1e7),
    ("AMORDEGRC", 4, 1e7),
    // MUNIT(n) spills n x n cells: past 64 x 64 Touchstone cannot read the answer back, and Excel
    // runs past the worker's deadline building it (MUNIT seed 1, 2026-12-12: a request
    // quarantined after two deadlines). Such rows could never be compared.
    ("MUNIT", 0, 65.0),
];

/// POISSON and POISSON.DIST cumulative with a negative mean (lane fzb1, 2026-12-12, Excel
/// 16.0.20625): Excel sums the series without the mean check, quickly for small terms
/// (POISSON.DIST(0.1, -0.125, TRUE) is 1.133 in 0.2 s) and past the worker's deadline for
/// (230.0000000000001, -2^53, TRUE) and (1.9e302, -3.2e-9, TRUE); a negative x is #NUM! at once.
/// Provisional bound: such a row with x past 1,000 or a mean below -1,000 is held.
fn poisson_hang_risk(function: &str, args: &[Value]) -> bool {
    if !matches!(function, "POISSON" | "POISSON.DIST") {
        return false;
    }
    let number = |i: usize| {
        args.get(i)
            .and_then(parse_hex_bits)
            .map(f64::from_bits)
    };
    let cumulative = match args.get(2) {
        Some(Value::Bool(b)) => *b,
        Some(v) => parse_hex_bits(v).is_some_and(|bits| f64::from_bits(bits) != 0.0),
        None => false,
    };
    match (number(0), number(1)) {
        (Some(x), Some(mean)) => {
            cumulative && mean < 0.0 && x >= 0.0 && (x > 1000.0 || mean < -1000.0)
        }
        _ => false,
    }
}

/// GAMMA.DIST and GAMMADIST cumulative at a huge shape and a small x / beta (lane fxd1, 2026-12-12,
/// Excel 16.0.20625.20174, single calls at bulk priority): the lower incomplete-gamma continued
/// fraction stops only at a step of exactly 1, and once the shape absorbs x / beta and the step count
/// each step is the shape times its stored reciprocal, which for some shapes is 1 - 2^-53. Excel then
/// loops past the worker's deadline: GAMMA.DIST(1.25e-49, a, 0.00207, TRUE) at a = 1e175 and
/// 7.86e186 (both a * st(1/a) = 1 - 2^-53), where a = 1e3 .. 1e160 answer at once (#NUM! from 1e20 to
/// 1e120, 0 at 1e140 and 1e160, as ours). The fuzzer's seed 1212721 met this at row 1,119 of round 0.
/// Provisional bound below the 1e250 cut: a cumulative row with shape at or above 1e130 and
/// x / beta below 1.1 is held.
fn gamma_hang_risk(function: &str, args: &[Value]) -> bool {
    if !matches!(function, "GAMMA.DIST" | "GAMMADIST") {
        return false;
    }
    let number = |i: usize| {
        args.get(i)
            .and_then(parse_hex_bits)
            .map(f64::from_bits)
    };
    let cumulative = match args.get(3) {
        Some(Value::Bool(b)) => *b,
        Some(v) => parse_hex_bits(v).is_some_and(|bits| f64::from_bits(bits) != 0.0),
        None => false,
    };
    match (number(0), number(1), number(2)) {
        (Some(x), Some(shape), Some(scale)) => {
            cumulative && shape >= 1e130 && scale > 0.0 && x >= 0.0 && x / scale < 1.1
        }
        _ => false,
    }
}

/// UNIQUE by rows over a table with errors in its first two columns (dc-s51c9, 2026-12-23, Excel 16.0.20625): Excel
/// gives no answer for one of 24 rows and 4 columns that also mixes numbers, logicals, blanks and texts, and none
/// for 22 of its rows; rows 1 to 12 and 13 to 24 alone are quick. Such tables of more than 12 rows are held.
fn unique_hang_risk(function: &str, args: &[Value]) -> bool {
    let rows = args.first().and_then(|table| table.get("range").unwrap_or(table).as_array());
    let by_rows = match args.get(1) {
        None | Some(Value::Null | Value::Bool(false)) => true,
        Some(flag) => parse_hex_bits(flag).is_some_and(|bits| f64::from_bits(bits) == 0.0),
    };
    let errors = |rows: &[Value], column: usize| rows.iter().any(|row| row[column].get("error").is_some());
    function == "UNIQUE" && by_rows && rows.is_some_and(|rows| rows.len() > 12 && errors(rows, 0) && errors(rows, 1))
}

/// Whether Excel is known to hang on this call (dc-4pn60): such rows are held, not sent.
pub fn excel_hang_risk(function: &str, args: &[Value]) -> bool {
    if poisson_hang_risk(function, args) || gamma_hang_risk(function, args) || unique_hang_risk(function, args) {
        return true;
    }
    fn big(value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().any(big),
            Value::Object(map) => map.values().any(big),
            _ => parse_hex_bits(value)
                .is_some_and(|bits| f64::from_bits(bits).abs() >= EXCEL_HANG_MAGNITUDE),
        }
    }
    let looped = EXCEL_LOOP_BOUNDS.iter().any(|&(name, index, bound)| {
        name == function
            && args
                .get(index)
                .and_then(parse_hex_bits)
                .is_some_and(|bits| f64::from_bits(bits).abs() >= bound)
    });
    looped || (EXCEL_HANG_PRONE.contains(&function) && args.iter().any(big))
}

/// Functions whose answer is not a function of their arguments, or that read the sheet they sit
/// on: a grid answer cannot be compared with ours (dc-4pn60 (3); smart-fuzzer-plan 4.3).
pub fn skip_reason(function: &str) -> Option<&'static str> {
    match function {
        "RAND" | "RANDBETWEEN" | "RANDARRAY" | "NOW" | "TODAY" => Some("volatile"),
        // ROWS, COLUMNS, AREAS and ISREF read only the shape or kind of their argument.
        "OFFSET" | "ISFORMULA" | "FORMULATEXT" | "PHONETIC" | "EUROCONVERT" | "ROW" | "COLUMN"
        | "SHEET" | "SHEETS" | "INDIRECT" => Some("needs-sheet"),
        // The Euro Currency Tools add-in's function: the bulk workers run without add-ins (Excel
        // answers #NAME?) and our catalogue has no entry (NotCatalogued), so nothing is compared
        // (dc-4pn60 (3): listed as not covered, never counted as cases).
        "_EUROTOOL.EUROCONVERT" => Some("add-in-not-loaded"),
        _ => None,
    }
}

/// A recipe argument in the fuzzer's JSON argument form (`json_arg_to_touchstone`).
pub fn recipe_arg_to_json(arg: &calc_verdict::generator::Argument) -> Value {
    use calc_verdict::generator::Argument;
    match arg {
        Argument::Number(bits) => Value::String(format!("0x{bits:016x}")),
        Argument::Logical(b) => Value::Bool(*b),
        Argument::Text(text) => Value::String(text.to_string_lossy()),
        Argument::Error(code) => {
            let variant = match code.as_str() {
                "#NULL!" => "Null",
                "#DIV/0!" => "Div0",
                "#VALUE!" => "Value",
                "#REF!" => "Ref",
                "#NAME?" => "Name",
                "#NUM!" => "Num",
                "#N/A" => "NA",
                other => other,
            };
            json!({ "error": variant })
        }
        Argument::Blank => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_long_tables_with_errors_in_two_columns_are_kept_from_unique() {
        let table = |rows: usize, second: Value| {
            let row = |i: usize| if i == 3 { json!([{"error": "Num"}, second]) } else { json!([true, null]) };
            json!({"range": (0..rows).map(row).collect::<Vec<_>>()})
        };
        let error = json!({"error": "NA"});
        assert!(excel_hang_risk("UNIQUE", &[table(22, error.clone()), json!(false), json!(true)]));
        assert!(excel_hang_risk("UNIQUE", &[table(24, error.clone())]));
        assert!(!excel_hang_risk("UNIQUE", &[table(12, error.clone())]));
        assert!(!excel_hang_risk("UNIQUE", &[table(24, json!("a"))]));
        assert!(!excel_hang_risk("UNIQUE", &[table(24, error.clone()), json!(true)]));
        assert!(!excel_hang_risk("UNIQUE", &[json!([[error]])]));
        assert!(!excel_hang_risk("SORT", &[table(24, json!({"error": "NA"}))]));
    }
}
