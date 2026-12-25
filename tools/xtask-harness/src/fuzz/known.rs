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

/// The number Excel takes from an argument: a number, a logical, or a text that spells one.
fn number_of(value: &Value) -> Option<f64> {
    let typed = || value.as_str().and_then(|text| text.trim().parse::<f64>().ok());
    let logical = || value.as_bool().map(|flag| f64::from(u8::from(flag)));
    parse_hex_bits(value).map(f64::from_bits).or_else(typed).or_else(logical)
}

/// POISSON and POISSON.DIST cumulative with a negative mean (lane fzb1, 2026-12-12, Excel
/// 16.0.20625): Excel sums the series without the mean check, quickly for small terms
/// (POISSON.DIST(0.1, -0.125, TRUE) is 1.133 in 0.2 s) and past the worker's deadline for
/// (230.0000000000001, -2^53, TRUE) and (1.9e302, -3.2e-9, TRUE); a negative x is #NUM! at once.
/// Provisional bound: such a row with x past 1,000 or a mean below -1,000 is held.
fn poisson_hang_risk(function: &str, args: &[Value]) -> bool {
    if !matches!(function, "POISSON" | "POISSON.DIST") {
        return false;
    }
    let number = |i: usize| args.get(i).and_then(number_of);
    let cumulative = match args.get(2) {
        Some(Value::String(text)) if text.eq_ignore_ascii_case("true") => true,
        Some(v) => number_of(v).is_some_and(|number| number != 0.0),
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
/// The function fuzzer met two more, both with such a shape: 1.48e125 (2026-12-23: x 1.08e-12, scale 1.08e137) and
/// 1.87e26 (2026-12-24, GAMMADIST: x 1.43e-6, scale 4.16e119). So a cumulative row is held when its shape is one of
/// those from 1e26 on and x / beta is below 1.1; other shapes below the 1e250 cut are asked.
fn gamma_hang_risk(function: &str, args: &[Value]) -> bool {
    if !matches!(function, "GAMMA.DIST" | "GAMMADIST") {
        return false;
    }
    let number = |i: usize| args.get(i).and_then(number_of);
    let cumulative = match args.get(3) {
        Some(Value::String(text)) if text.eq_ignore_ascii_case("true") => true,
        Some(v) => number_of(v).is_some_and(|number| number != 0.0),
        None => false,
    };
    match (number(0), number(1), number(2)) {
        (Some(x), Some(shape), Some(scale)) => {
            cumulative && shape >= 1e26 && shape * (1.0 / shape) < 1.0 && scale > 0.0 && x >= 0.0 && x / scale < 1.1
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

/// SORTBY of more than 12 rows by several keys, two of which hold errors or one of which holds numbers that differ
/// only past the 15th digit (dc-s51c9, 2026-12-23, Excel 16.0.20625): no answer for one of 24 rows with three keys
/// that has both, and which of them it takes is not known.
fn sortby_hang_risk(function: &str, args: &[Value]) -> bool {
    let cells = |key: &Value| -> Vec<Value> {
        let rows = key.get("range").unwrap_or(key).as_array().cloned().unwrap_or_default();
        rows.into_iter().flat_map(|row| row.as_array().cloned().unwrap_or(vec![row])).collect()
    };
    let keys: Vec<Vec<Value>> = args.iter().skip(1).step_by(2).map(cells).collect();
    let errors = keys.iter().filter(|key| key.iter().any(|cell| cell.get("error").is_some())).count();
    let close = |key: &Vec<Value>| {
        let mut numbers: Vec<f64> = key.iter().filter_map(parse_hex_bits).map(f64::from_bits).collect();
        numbers.sort_by(f64::total_cmp);
        numbers.windows(2).any(|pair| pair[0] != pair[1] && (pair[1] - pair[0]).abs() <= 1e-14 * pair[1].abs())
    };
    function == "SORTBY" && keys.len() > 1 && keys[0].len() > 12 && (errors > 1 || keys.iter().any(close))
}

/// FORECAST.ETS of a target before 0 over a timeline of months (dc-mdn6p.12, 2026-12-24, Excel 16.0.20625): no answer
/// within 230 s for the targets -1 and -24 and none within 60 s for -0.5, over 20 dates 30 or 31 days apart. Targets
/// from 0 on are answered at once, and so is -24 over timelines of equal steps: 1 to 20, -5 to 14, days and weeks.
/// Longer calendar steps, as quarters and years, have not been asked.
fn forecast_hang_risk(function: &str, args: &[Value]) -> bool {
    fn numbers(value: &Value, out: &mut Vec<f64>) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| numbers(item, out)),
            Value::Object(map) => map.values().for_each(|item| numbers(item, out)),
            _ => out.extend(number_of(value)),
        }
    }
    let of = |i: usize| {
        let mut out = Vec::new();
        args.get(i).into_iter().for_each(|arg| numbers(arg, &mut out));
        out.sort_by(f64::total_cmp);
        out.dedup();
        out
    };
    if function != "FORECAST.ETS" || of(0).first().is_none_or(|target| *target >= 0.0) {
        return false;
    }
    let steps: Vec<f64> = of(2).windows(2).map(|pair| pair[1] - pair[0]).collect();
    steps.iter().all(|step| (28.0..=31.0).contains(step)) && steps.windows(2).any(|pair| pair[0] != pair[1])
}

/// How a call stands to the week start that Excel's last WEEKNUM leaves behind (`WeekState` in CalcFunc): a return
/// type below 1 or from 22 on takes it, every other leaves one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeekStart {
    /// Leaves one, or has nothing to do with it.
    Free,
    /// Takes it, so its answer depends on the WEEKNUM calculated before it.
    Takes,
    /// Some of an array of types take it, so its answer depends on its own parts.
    Mixed,
}

pub fn week_start(function: &str, args: &[Value]) -> WeekStart {
    fn takes(arg: &Value, out: &mut Vec<bool>) {
        match arg.get("range").unwrap_or(arg) {
            Value::Array(items) => items.iter().for_each(|item| takes(item, out)),
            Value::Null => out.push(false),
            value => out.push(number_of(value).is_some_and(|number| !(1.0..22.0).contains(&number))),
        }
    }
    let mut found = Vec::new();
    if let ("WEEKNUM", Some(kind)) = (function, args.get(1)) {
        takes(kind, &mut found);
    }
    match (found.contains(&true), found.contains(&false)) {
        (false, _) => WeekStart::Free,
        (true, false) => WeekStart::Takes,
        (true, true) => WeekStart::Mixed,
    }
}

/// Whether Excel is known to hang on this call (dc-4pn60): such rows are held, not sent.
pub fn excel_hang_risk(function: &str, args: &[Value]) -> bool {
    let patterns = [poisson_hang_risk, gamma_hang_risk, unique_hang_risk, sortby_hang_risk, forecast_hang_risk];
    if patterns.iter().any(|risk| risk(function, args)) {
        return true;
    }
    fn big(value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().any(big),
            Value::Object(map) => map.values().any(big),
            _ => number_of(value).is_some_and(|number| number.abs() >= EXCEL_HANG_MAGNITUDE),
        }
    }
    let looped = EXCEL_LOOP_BOUNDS.iter().any(|&(name, index, bound)| {
        name == function
            && args
                .get(index)
                .and_then(number_of)
                .is_some_and(|number| number.abs() >= bound)
    });
    looped || (EXCEL_HANG_PRONE.contains(&function) && args.iter().any(big))
}

/// TEXT with a language tag of more than four digits, which picks a calendar and numerals besides the language. Those
/// are asked as sets of their own, tag by tag (`functions-text-calendar-*`).
pub fn asked_as_sets(function: &str, args: &[Value]) -> bool {
    let format = args.get(1).map(Value::to_string).unwrap_or_default();
    function == "TEXT"
        && format.split("[$").skip(1).any(|tag| {
            let tag = tag.split(']').next().unwrap_or_default();
            tag.rsplit_once('-').is_some_and(|(_, language)| language.trim_start_matches('0').len() > 4)
        })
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
    fn a_text_format_that_picks_a_calendar_is_asked_elsewhere() {
        let apart = |format: Value| asked_as_sets("TEXT", &[json!(1), format]);
        assert!(apart(json!("[$-1070409]d")) && apart(json!({"range": [["d"], ["[$R-1041F]0"]]})));
        assert!(!apart(json!("[$-409]mmmm")) && !apart(json!("[$-0409]d;[$€-407]0")) && !apart(json!("0.00")));
    }

    #[test]
    fn sortby_by_two_keys_with_errors_or_close_numbers_is_held() {
        let column = |odd: Value| json!({"range": (0..24).map(|i| if i == 3 { json!([odd]) } else { json!([true]) }).collect::<Vec<_>>()});
        let (error, plain) = (column(json!({"error": "Num"})), column(json!("a")));
        let mut close = plain.clone();
        close["range"][5] = json!([crate::fuzz::rng::hex_f64(0.2)]);
        close["range"][6] = json!([crate::fuzz::rng::hex_f64(0.20000000000000007)]);
        let (up, held) = (json!(true), |args: &[Value]| excel_hang_risk("SORTBY", args));
        assert!(held(&[plain.clone(), error.clone(), up.clone(), error.clone()]));
        assert!(held(&[plain.clone(), close.clone(), up.clone(), plain.clone()]));
        assert!(!held(&[error.clone(), error.clone(), up.clone(), plain.clone()]));
        assert!(!held(&[plain.clone(), close]));
        assert!(!held(&[error, plain]));
    }

    #[test]
    fn a_weeknum_of_an_unusual_type_takes_the_week_start() {
        let of = |kind: Value| week_start("WEEKNUM", &[json!(true), kind]);
        let number = crate::fuzz::rng::hex_f64;
        assert_eq!(of(number(2.0)), WeekStart::Free);
        assert_eq!(of(number(21.5)), WeekStart::Free);
        assert_eq!(of(number(22.0)), WeekStart::Takes);
        assert_eq!(of(json!("0")), WeekStart::Takes);
        assert_eq!(of(json!({"range": [[number(1.0)], [number(-1.0)]]})), WeekStart::Mixed);
        assert_eq!(week_start("WEEKNUM", &[json!(true)]), WeekStart::Free);
        assert_eq!(week_start("WEEKDAY", &[json!(true), number(99.0)]), WeekStart::Free);
    }

    #[test]
    fn a_number_given_as_text_is_held_as_the_number_is() {
        let number = crate::fuzz::rng::hex_f64;
        for (x, mean) in [(number(1e10), number(-2e6)), (json!("1e10"), json!("-2000000"))] {
            assert!(excel_hang_risk("POISSON.DIST", &[x.clone(), mean.clone(), json!(true)]));
            assert!(excel_hang_risk("POISSON.DIST", &[x.clone(), mean.clone(), json!("TRUE")]));
            assert!(!excel_hang_risk("POISSON.DIST", &[x, mean, json!(false)]));
        }
        assert!(excel_hang_risk("VDB", &[number(1.0), number(0.0), json!("1e16")]));
    }

    #[test]
    fn a_gamma_shape_whose_step_never_reaches_1_is_held() {
        let number = crate::fuzz::rng::hex_f64;
        let held = |x, shape, scale, cumulative| excel_hang_risk("GAMMADIST", &[number(x), number(shape), number(scale), cumulative]);
        assert!(held(1.4285908008048414e-6, 1.8652898877678096e26, 4.158002820575454e119, number(1.2e76)));
        assert!(held(1.078280232873089e-12, 1.480056671110132e125, 1.075277394537204e137, number(-7.3e-64)));
        assert!(held(1.25e-49, 1e175, 0.00207, json!(true)));
        assert!(!held(1.25e-49, 1e160, 0.00207, json!(true)) && !held(1.25e-49, 1e175, 0.00207, json!(false)));
    }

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

    #[test]
    fn a_forecast_before_0_over_months_is_held() {
        let number = |x: f64| json!(format!("0x{:016x}", x.to_bits()));
        let column = |dates: &[f64]| json!({"range": dates.iter().map(|x| json!([number(*x)])).collect::<Vec<_>>()});
        let months = column(&[40062.0, 40092.0, 40122.0, 40153.0, 40183.0, 40214.0, 40244.0]);
        let held = |target: Value, dates: &Value| excel_hang_risk("FORECAST.ETS", &[target, dates.clone(), dates.clone()]);
        assert!(held(number(-24.0), &months) && held(number(-0.5), &months) && held(json!("-1"), &months));
        assert!(!held(number(0.0), &months) && !held(number(40700.0), &months));
        for step in [1.0, 7.0] {
            let even: Vec<f64> = (0..20).map(|i| 40062.0 + step * f64::from(i)).collect();
            assert!(!held(number(-24.0), &column(&even)));
        }
        assert!(!excel_hang_risk("FORECAST.ETS.STAT", &[number(-24.0), months.clone(), months]));
    }
}
