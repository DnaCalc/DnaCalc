//! Text kernels ported from OxFunc (crates/oxfunc_core/src/functions/ at 6fca3518):
//! number_regex_translate_family.rs (NUMBERVALUE), text_delim_family.rs (TEXTBEFORE, TEXTAFTER)
//! and array_text_split_family.rs (TEXTSPLIT, ARRAYTOTEXT), with the OxFunc surface layer removed.
//! The REGEX functions' pattern engine is [`crate::ported::regex`].

pub(crate) use crate::ported::regex::{
    PatternError, RegexMatch, RegexMatches, RegexPattern, parse_regex_pattern, parse_replacement, regex_matches,
    regex_matches_up_to, substitute,
};
use crate::value::{ExcelText, WorksheetErrorCode};

// --- NUMBERVALUE (number_regex_translate_family.rs) ---------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumberValueError {
    Syntax,
    Range,
}

/// The characters NUMBERVALUE skips wherever they stand, separators or not: space, tab, line feed
/// and carriage return (Excel 16.0.20625.20206, lane fxo4 2026-12-12: "12" & c & "34" is 1234 for
/// these four, with c also the decimal separator, and #VALUE! for VT, FF and the other spaces).
pub(crate) fn numbervalue_ignores(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\n' | '\r')
}

pub(crate) fn numbervalue(
    text: &ExcelText,
    decimal_separator: Option<char>,
    group_separator: Option<char>,
) -> Result<f64, NumberValueError> {
    if decimal_separator.is_some() && decimal_separator == group_separator {
        return Err(NumberValueError::Syntax);
    }
    let mut raw: String = text
        .to_string_lossy()
        .chars()
        .filter(|&ch| !numbervalue_ignores(ch))
        .collect();
    if raw.is_empty() {
        // NUMBERVALUE("") is 0 (Microsoft's NUMBERVALUE page).
        return Ok(0.0);
    }
    let mut percent_count = 0u32;
    while raw.ends_with('%')
        && decimal_separator != Some('%')
        && group_separator != Some('%')
    {
        raw.pop();
        percent_count += 1;
    }
    // Percent signs alone are 0 too (Excel 16.0.20625.20206, lane fxo4 2026-12-12: "%", "%%",
    // "%%%", " %" and "% " are 0 with any separators).
    if raw.is_empty() {
        return Ok(0.0);
    }
    let mut chars = raw.chars().peekable();
    let mut sign = 1.0;
    let mut sign_taken = false;
    let mut group_removed = false;
    // Excel 20625 (dc-3k5n): a single prefix percent can fall on
    // either side of the sign. As with the sign, an explicit separator
    // takes priority. This numeric form needs no host date grammar.
    let mut prefix_percent = false;
    while let Some(ch) = chars.peek().copied() {
        if decimal_separator == Some(ch) {
            break;
        }
        match ch {
            _ if group_separator == Some(ch) => group_removed = true,
            '+' | '-' if !sign_taken => {
                sign = if ch == '-' { -1.0 } else { 1.0 };
                sign_taken = true;
            }
            '%' if !prefix_percent => prefix_percent = true,
            _ => break,
        }
        chars.next();
    }
    let mut normalized = String::new();
    let mut seen_digit = false;
    let mut seen_decimal = false;
    let mut seen_explicit_decimal = false;
    let mut seen_exponent = false;
    for ch in chars {
        if decimal_separator == Some(ch) {
            if seen_decimal || seen_exponent {
                return Err(NumberValueError::Syntax);
            }
            normalized.push('.');
            seen_decimal = true;
            seen_explicit_decimal = true;
            continue;
        }
        if group_separator == Some(ch) && !seen_explicit_decimal {
            group_removed = true;
            continue;
        }
        // The explicit decimal character is translated to the parser's dot;
        // a dot already present remains valid unless selected as the group.
        if ch == '.' {
            if seen_decimal || seen_exponent || group_separator == Some(ch) {
                return Err(NumberValueError::Syntax);
            }
            normalized.push('.');
            seen_decimal = true;
            continue;
        }
        if ch.is_ascii_digit() {
            normalized.push(ch);
            seen_digit = true;
            continue;
        }
        if matches!(ch, 'e' | 'E') && seen_digit && !seen_exponent {
            normalized.push('e');
            seen_exponent = true;
            continue;
        }
        if matches!(ch, '+' | '-') && normalized.ends_with('e') {
            normalized.push(ch);
            continue;
        }
        return Err(NumberValueError::Syntax);
    }
    // Text made only of group separators empties to 0 like "" (Excel fuzz row
    // fuzz-NUMBERVALUE-r01-000138, a digit group separator on the text "0", dc-j9k.730).
    if normalized.is_empty() && group_removed && !sign_taken {
        return Ok(0.0);
    }
    if !seen_digit {
        return Err(NumberValueError::Syntax);
    }
    let (mantissa, exponent) = if let Some((mantissa, exponent)) = normalized.split_once('e') {
        if matches!(exponent, "" | "+" | "-") {
            return Err(NumberValueError::Syntax);
        }
        (
            mantissa,
            exponent
                .parse::<i64>()
                .map_err(|_| NumberValueError::Range)?,
        )
    } else {
        (normalized.as_str(), 0)
    };
    let fraction_digits = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let digits = mantissa.replace('.', "");
    // The leading percent moves the decimal point before the range
    // check ("%2e309" is 2e307). Trailing percents scale after storage.
    let scale = exponent
        .checked_sub(fraction_digits as i64 + if prefix_percent { 2 } else { 0 })
        .ok_or(NumberValueError::Range)?;
    let position = scale
        .checked_add(digits.trim_start_matches('0').len() as i64)
        .ok_or(NumberValueError::Range)?;
    // NUMBERVALUE checks this range even for an all-zero coefficient and before
    // applying trailing percents (fn12's explicit-separator Excel controls).
    if !(-308..=308).contains(&position) {
        return Err(NumberValueError::Range);
    }
    let mut value = crate::value_text::decimal(&digits, scale).ok_or(NumberValueError::Range)?;
    value *= sign;
    Ok(numbervalue_percent(value, percent_count))
}

/// The existing NUMBERVALUE percent arithmetic, shared with its host reader.
pub(crate) fn numbervalue_percent(mut value: f64, percent_count: u32) -> f64 {
    for _ in 0..percent_count {
        value /= 100.0;
    }
    // Excel 20625 (dc-3k5n) publishes a subnormal scaled amount as
    // zero, just as it does when reading the decimal coefficient.
    if value.is_subnormal() { 0.0 } else { value }
}

// --- TEXTBEFORE and TEXTAFTER (text_delim_family.rs) -------------------------------------------

/// The code units TEXTBEFORE, TEXTAFTER and TEXTSPLIT match in: with match_mode 1, those of
/// LOWER of the whole text, so σ matches Σ inside a word and ς only a final Σ (Excel 16.0,
/// 2026-12-16, sweep280 text/casepairs.txt: 2,611 pairs of BMP characters related by case, every
/// one as LOWER of the text and of the delimiter compare; TEXTSPLIT of Σ splits at ς, TEXTBEFORE
/// of Σ followed by z at σ). LOWER keeps the length, so a match's place holds in the text.
fn matched_units(text: &ExcelText, case_insensitive: bool) -> Vec<u16> {
    if case_insensitive {
        super::text_kernels::lower(text).utf16_code_units().to_vec()
    } else {
        text.utf16_code_units().to_vec()
    }
}

/// Whether TEXTBEFORE or TEXTAFTER is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Before,
    After,
}

/// What a TEXTBEFORE or TEXTAFTER call finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Delimited {
    Text(ExcelText),
    /// The delimiter's instance is not found: #N/A, or the call's if_not_found.
    NotFound,
    /// The instance number is 0 or beyond the text's nonempty length: #VALUE!.
    BadInstance,
}

/// The length of the longest of `needles` found in `folded` at `at`.
fn longest_at(folded: &[u16], needles: &[Vec<u16>], at: usize) -> Option<usize> {
    needles
        .iter()
        .filter(|needle| at + needle.len() <= folded.len() && folded[at..at + needle.len()] == needle[..])
        .map(Vec::len)
        .max()
}

/// TEXTBEFORE or TEXTAFTER over any of `delimiters`.
///
/// The delimiters are found at their starts: at each start the longest that matches there is
/// taken. A positive instance counts them from the left, the scan moving on past each one found; a
/// negative instance counts them from the right, the scan stepping back from the last start by the
/// length found, so a delimiter found next may reach into the one found before it (Excel 16.0,
/// 2026-12-16, sweep280 text/overlap.txt: TEXTAFTER("abc",{"a","ab"},1) is c,
/// TEXTAFTER("abab",{"a","aba"},2) #N/A, TEXTBEFORE("abc",{"bc","c"},-1) ab, TEXTAFTER("xabab",
/// {"b","ab"},-2) empty, while TEXTBEFORE("aaa","aa",-2) is #N/A, dc-n59z1).
///
/// An empty delimiter, alone or among others, is found at once: at the start for a positive
/// instance and at the end for a negative one, at any instance; in a text of one code unit it is
/// found at the end for either (Excel 16.0, 2026-12-16, sweep280 text/textbefore.txt: "", {""} and
/// {"","-"} alike over a, abc, the empty text and an emoji at instances -2 to 2000000000;
/// Excel 16.0.20625, lt2 dc-6hlvj).
pub(crate) fn delimited(
    side: Side,
    text: &ExcelText,
    delimiters: &[ExcelText],
    instance: isize,
    case_insensitive: bool,
    match_end: bool,
) -> Delimited {
    let requested = instance.unsigned_abs();
    if instance == 0 {
        return Delimited::BadInstance;
    }
    if delimiters.iter().any(|d| d.utf16_code_units().is_empty()) {
        let at_end = instance < 0 || text.len_utf16_code_units() == 1;
        let whole = match (side, at_end) {
            (Side::Before, true) | (Side::After, false) => text.clone(),
            _ => ExcelText::from_utf16_code_units(Vec::new()),
        };
        return Delimited::Text(whole);
    }
    // The first search of empty text is still a valid search, with no delimiter to find.
    // Excel 16.0.20430: TEXTBEFORE("","-") and TEXTAFTER("","-") are #N/A (the
    // recorded typed Value2 cases w111typed-00274 and w111typed-00266, dc-zsn.7).
    if requested > text.len_utf16_code_units().max(1) {
        return Delimited::BadInstance;
    }
    let units = text.utf16_code_units();
    let folded = matched_units(text, case_insensitive);
    let needles: Vec<Vec<u16>> = delimiters.iter().map(|d| matched_units(d, case_insensitive)).collect();
    // The boundaries: (start, length) of each delimiter found, in the order of the scan.
    let mut boundaries = Vec::new();
    if instance < 0 {
        let mut at = units.len().checked_sub(1);
        while let Some(start) = at {
            at = match longest_at(&folded, &needles, start) {
                Some(length) => {
                    boundaries.push((start, length));
                    start.checked_sub(length)
                }
                None => start.checked_sub(1),
            };
        }
        if match_end {
            boundaries.push((0, 0));
        }
    } else {
        let mut at = 0usize;
        while at < units.len() {
            match longest_at(&folded, &needles, at) {
                Some(length) => {
                    boundaries.push((at, length));
                    at += length;
                }
                None => at += 1,
            }
        }
        if match_end {
            boundaries.push((units.len(), 0));
        }
    }
    match boundaries.get(requested - 1) {
        Some(&(start, length)) => Delimited::Text(ExcelText::from_utf16_code_units(match side {
            Side::Before => units[..start].to_vec(),
            Side::After => units[start + length..].to_vec(),
        })),
        None => Delimited::NotFound,
    }
}

// --- TEXTSPLIT (array_text_split_family.rs) -----------------------------------------------------

/// TEXTSPLIT's rows of cells: one left-to-right scan of `text`. At each position the column
/// delimiters are tried before the row delimiters, the longest of a set that matches there taken,
/// so a delimiter in both sets splits columns and a row delimiter inside a longer column delimiter
/// is never reached (Excel 20527, Touchstone 2026-11-26, dc-j9k.548 and .549; Excel 16.0,
/// 2026-12-16, sweep280 text/overlap.txt: TEXTSPLIT("xaby",{"a","ab"}) is x and y, as with
/// {"ab","a"}, while TEXTSPLIT("xaby","a","ab") is x and by). With `ignore_empty` an empty cell is dropped
/// and an empty row is dropped; a non-empty row of only delimiters still has one empty cell.
pub(crate) fn split_grid(
    text: &ExcelText,
    columns: Option<&[ExcelText]>,
    rows_by: Option<&[ExcelText]>,
    ignore_empty: bool,
    case_insensitive: bool,
) -> Vec<Vec<ExcelText>> {
    let units = text.utf16_code_units();
    let folded = matched_units(text, case_insensitive);
    let empty = || ExcelText::from_utf16_code_units(Vec::new());
    let fold_all = |delimiters: Option<&[ExcelText]>| -> Vec<Vec<u16>> {
        delimiters.unwrap_or(&[]).iter().map(|d| matched_units(d, case_insensitive)).collect()
    };
    let columns = fold_all(columns);
    let rows_by = fold_all(rows_by);
    let mut out: Vec<Vec<ExcelText>> = Vec::new();
    let mut cells: Vec<ExcelText> = Vec::new();
    let mut cell_start = 0usize;
    let mut at = 0usize;
    let find = |delimiters: &[Vec<u16>], at: usize| longest_at(&folded, delimiters, at);
    let end_row = |out: &mut Vec<Vec<ExcelText>>, cells: &mut Vec<ExcelText>| {
        // With ignore_empty a row left with no cell is dropped (Excel 16.0.20625, dc-j9k.545).
        if !cells.is_empty() || !ignore_empty {
            if cells.is_empty() {
                cells.push(empty());
            }
            out.push(std::mem::take(cells));
        } else {
            cells.clear();
        }
    };
    while at < units.len() {
        if let Some(length) = find(&columns, at) {
            if at > cell_start || !ignore_empty {
                cells.push(ExcelText::from_utf16_code_units(units[cell_start..at].to_vec()));
            }
            at += length;
            cell_start = at;
        } else if let Some(length) = find(&rows_by, at) {
            if at > cell_start || !ignore_empty {
                cells.push(ExcelText::from_utf16_code_units(units[cell_start..at].to_vec()));
            }
            end_row(&mut out, &mut cells);
            at += length;
            cell_start = at;
        } else {
            at += 1;
        }
    }
    if cell_start < units.len() || !ignore_empty {
        cells.push(ExcelText::from_utf16_code_units(units[cell_start..].to_vec()));
    }
    end_row(&mut out, &mut cells);
    // Nothing left after ignore_empty: the caller answers #CALC! (Excel 16.0.20625, dc-j9k.545).
    out
}

/// A worksheet error's literal, as ARRAYTOTEXT and VALUETOTEXT write it.
pub(crate) fn error_literal(code: WorksheetErrorCode) -> &'static str {
    match code {
        WorksheetErrorCode::Null => "#NULL!",
        WorksheetErrorCode::Div0 => "#DIV/0!",
        WorksheetErrorCode::Value => "#VALUE!",
        WorksheetErrorCode::Ref => "#REF!",
        WorksheetErrorCode::Name => "#NAME?",
        WorksheetErrorCode::Num => "#NUM!",
        WorksheetErrorCode::NA => "#N/A",
        WorksheetErrorCode::Busy => "#BUSY!",
        WorksheetErrorCode::GettingData => "#GETTING_DATA",
        WorksheetErrorCode::Spill => "#SPILL!",
        WorksheetErrorCode::Calc => "#CALC!",
        WorksheetErrorCode::Field => "#FIELD!",
        WorksheetErrorCode::Blocked => "#BLOCKED!",
        WorksheetErrorCode::Connect => "#CONNECT!",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> ExcelText {
        ExcelText::from_interop_assignment(s)
    }

    /// A negative instance searches from the end, so overlapping delimiters pair up from the right
    /// (Excel 16.0.20625, Touchstone 2026-11-30, GridCraft sweep dc-n59z1: TEXTBEFORE("aaa","aa",-1) is "a",
    /// TEXTAFTER("aaa","aa",-1) is "", TEXTBEFORE("AaA","aa",-1,1) is "A").
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_negative_instance_pairs_overlapping_delimiters_from_the_right() {
        let aa = [t("aa")];
        assert_eq!(delimited(Side::Before, &t("aaa"), &aa, -1, false, false), Delimited::Text(t("a")));
        assert_eq!(delimited(Side::After, &t("aaa"), &aa, -1, false, false), Delimited::Text(t("")));
        assert_eq!(delimited(Side::Before, &t("AaA"), &aa, -1, true, false), Delimited::Text(t("A")));
        assert_eq!(delimited(Side::Before, &t("aaa"), &aa, 1, false, false), Delimited::Text(t("")));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn delimiters_before_and_after() {
        let text = t("a-b-c");
        let dash = [t("-")];
        assert_eq!(
            delimited(Side::Before, &text, &dash, 1, false, false),
            Delimited::Text(t("a"))
        );
        assert_eq!(
            delimited(Side::After, &text, &dash, -1, false, false),
            Delimited::Text(t("c"))
        );
        assert_eq!(
            delimited(Side::Before, &text, &dash, 3, false, false),
            Delimited::NotFound
        );
        assert_eq!(
            delimited(Side::Before, &text, &dash, 3, false, true),
            Delimited::Text(t("a-b-c"))
        );
        assert_eq!(
            delimited(Side::Before, &text, &dash, 0, false, false),
            Delimited::BadInstance
        );
        assert_eq!(
            split_grid(&t("a,b,,c"), Some(&[t(",")]), None, true, false),
            vec![vec![t("a"), t("b"), t("c")]]
        );
        assert_eq!(split_grid(&t("a,b,,c"), Some(&[t(",")]), None, false, false)[0].len(), 4);
        assert_eq!(
            numbervalue(&t("2.500,27"), Some(','), Some('.')),
            Ok(2500.27)
        );
        assert_eq!(numbervalue(&t("3.5%"), Some('.'), Some(',')), Ok(0.035));
    }
}
