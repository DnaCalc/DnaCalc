//! How each function reads its arguments, against Excel's answers: which of several bad arguments
//! decides, and when a number past the double range is judged.

mod f1_support;

use calc_func::ParameterClass;
use calc_func::locale::{CalcEnvironment, DateSystem, FormatProfile};
use calc_func::value::{CalcArray, CalcValue, CoreRef, WorksheetErrorCode as W};
use calc_func::{Notation, catalogue};
use f1_support::*;

const ANSWERS: &str = include_str!("fixtures/argument-reading.txt");
const DISTRIBUTIONS: &str = include_str!("fixtures/distribution-answers.txt");

/// The sheet the questions were asked on: A1 =ROUND(8E+307*2,-308), A2 =ROUND(-8E+307*2,-308),
/// A3 =NA(), A4 =1/0, and H1:H3 holding 1, =NA(), 3 beside G1:G3 1, 2, 3; and for the
/// distributions A5:A11 (A9 blank), B1:B10, C1:C9 and D1:D6, as their fixture lists them.
fn sheet() -> Sheet {
    let past = |x: f64| call("ROUND", vec![n(x), n(-308.0)]).unwrap();
    let mut sheet = Sheet::new();
    sheet.column(1, 1, vec![past(8e307 * 2.0), past(-8e307 * 2.0), e(W::NA), e(W::Div0)]);
    sheet.column(5, 1, vec![t("abc"), t("0.5"), b(true), b(false)]);
    sheet.column(10, 1, vec![t(""), t("3")]);
    let subnormal = |units: u64| n(f64::from_bits(units));
    let b_cells = vec![
        n(f64::MIN_POSITIVE),
        subnormal(1),
        subnormal(1 << 48),
        subnormal(1 << 49),
        subnormal(1 << 47),
        n(-f64::from_bits(1 << 49)),
        subnormal((1 << 52) - 1),
        n(1.0 - f64::EPSILON / 2.0),
        n(1.0 + f64::EPSILON),
        n(0.9999 + f64::EPSILON / 2.0),
    ];
    sheet.column(1, 2, b_cells);
    // 2^-1022 (1 + f) - 2^-1022 for a stored 1 + f: its fraction as units of 2^-1074.
    let fraction = |stored: f64| subnormal(stored.to_bits() & ((1 << 52) - 1));
    let fifth = 1.0 + 1.0 / 5.0;
    let c_cells = [
        1.0 + 3.0 / 16.0,
        1.0 + 1.0 / 3.0,
        fifth,
        fifth + 2.0 * f64::EPSILON,
        fifth - 2.0 * f64::EPSILON,
        1.5,
        1.0 + 1.0 / 7.0,
        1.0 + 1.0 / 64.0 + 1.0 / 16.0,
        1.0 + 1.0 / 10.0,
    ];
    sheet.column(1, 3, c_cells.into_iter().map(fraction).collect());
    let below = |units: u64| n(-f64::from_bits(units));
    let d_cells = vec![below(1), below(1 << 47), below(1 << 48), below((1 << 48) - 1), below(1 << 32), subnormal(1 << 32)];
    sheet.column(1, 4, d_cells);
    sheet.column(1, 7, vec![n(1.0), n(2.0), n(3.0)]);
    sheet.column(1, 8, vec![n(1.0), e(W::NA), n(3.0)]);
    sheet
}

/// The arguments of `=NAME(a,b,..)`, split at the commas outside quotes, braces and calls.
fn split(formula: &str) -> (&str, Vec<&str>) {
    let (name, rest) = formula[1..].split_once('(').expect("a call");
    let rest = rest.strip_suffix(')').expect("one call");
    let (mut parts, mut start, mut quoted, mut depth) = (Vec::new(), 0, false, 0);
    for (at, c) in rest.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '{' | '(' if !quoted => depth += 1,
            '}' | ')' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                parts.push(&rest[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&rest[start..]);
    (name, parts)
}

fn constant(text: &str) -> CalcValue {
    match text {
        "" => missing(),
        "TRUE" => b(true),
        "FALSE" => b(false),
        "NA()" | "#N/A" => e(W::NA),
        "1/0" | "#DIV/0!" => e(W::Div0),
        "#REF!" => e(W::Ref),
        "#VALUE!" => e(W::Value),
        "#NUM!" => e(W::Num),
        _ => match text.strip_prefix('"') {
            Some(rest) => t(rest.strip_suffix('"').expect("a closed text")),
            None => n(text.parse().unwrap_or_else(|_| panic!("{text}: a number"))),
        },
    }
}

fn argument(sheet: &Sheet, text: &str, class: Option<ParameterClass>) -> CalcValue {
    if let Some(rows) = text.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
        let rows = rows.split(';').map(|row| row.split(',').map(constant).collect()).collect();
        return CalcValue::array(CalcArray::from_rows(rows).expect("a rectangle"));
    }
    // A value a formula computed, where the function may take only a reference.
    if let Some(computed) = text.strip_prefix("IF(TRUE,").and_then(|rest| rest.strip_suffix(')')) {
        return constant(computed);
    }
    let cell = |at: &str| -> Option<(u32, u32)> {
        let column = at.bytes().next().filter(u8::is_ascii_uppercase)?;
        Some((at[1..].parse().ok()?, u32::from(column - b'A') + 1))
    };
    if let Some((first, last)) = text.split_once(':').and_then(|(a, z)| Some((cell(a)?, cell(z)?))) {
        return sheet.area(first.0, first.1, last.0, last.1);
    }
    match cell(text) {
        // The call reads a cell given to a value parameter before the function starts.
        Some(at) if class == Some(ParameterClass::Value) => {
            sheet.cells.get(&at).cloned().unwrap_or_else(CalcValue::empty)
        }
        Some((row, column)) => sheet.area(row, column, row, column),
        None => constant(text),
    }
}

/// The value a cell shows for `answer`: that of the first cell of a reference or an array.
fn held(sheet: &Sheet, answer: &CalcValue) -> CalcValue {
    if let Some(reference) = answer.as_reference() {
        let area = reference.areas()[0];
        let first = area.first();
        return sheet.cells[&(first.row(), first.column())].clone();
    }
    match answer.as_array() {
        Some(array) => array.iter_row_major().next().expect("a cell").clone(),
        None => answer.clone(),
    }
}

/// A value as the fixture writes it: an error's name, a number's bits, or `text:` and the text.
fn shown(value: &CalcValue) -> String {
    match value.core_ref() {
        CoreRef::Error(code) => code.excel_spelling().to_owned(),
        CoreRef::Number(number) => format!("0x{:016x}", number.to_bits()),
        CoreRef::Text(text) => format!("text:{}", text.to_string_lossy()),
        _ => format!("{:?}", value.core()),
    }
}

/// Every formula of `answers` gives Excel's answer; every line that differs is reported.
fn answers_are_excels(answers: &str, at_least: usize) {
    let profile = FormatProfile::for_culture("en-ZA").unwrap().with_separators(".", " ").unwrap();
    let environment = CalcEnvironment {
        profile: Some(profile),
        now: Some(46_372.5),
        ..CalcEnvironment::dates(DateSystem::System1900)
    };
    let (mut sheet, mut asked, mut wrong) = (sheet(), 0, Vec::new());
    for line in answers.lines().filter(|line| line.starts_with('=')) {
        let (formula, expected) = line.split_once('\t').expect("a formula and its answer");
        let (name, parts) = split(formula);
        let target = catalogue().resolve_surface(Notation::Call, name).expect("a declared function");
        let arguments = parts
            .iter()
            .enumerate()
            .map(|(index, text)| argument(&sheet, text, target.parameter_class(index)))
            .collect();
        let answer = call_in(&environment, Some(&mut sheet), None, name, arguments);
        let answer = match &answer {
            Ok(value) => shown(&held(&sheet, value)),
            Err(fault) => format!("{fault:?}"),
        };
        asked += 1;
        if answer != expected {
            wrong.push(format!("{formula} is {expected}, not {answer}"));
        }
    }
    assert!(asked > at_least, "{asked} answers");
    assert!(wrong.is_empty(), "{} of {asked}:\n{}", wrong.len(), wrong.join("\n"));
}

/// Excel, December 2026 (dc-6tn5f): every formula of the fixture, which says how they were chosen.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_argument_that_decides_is_excels() {
    answers_are_excels(ANSWERS, 1000);
}

/// Excel, December 2026 (dc-51lkt): the distribution and error functions over their whole argument
/// domain, to the bit; the fixture says how the formulas were chosen.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_distributions_give_excels_answers() {
    answers_are_excels(DISTRIBUTIONS, 14_600);
}
