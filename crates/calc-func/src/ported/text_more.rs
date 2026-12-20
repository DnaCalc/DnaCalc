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

/// The characters NUMBERVALUE skips wherever they stand, separators or not: space, tab, line feed
/// and carriage return (Excel 16.0.20625.20206, lane fxo4 2026-12-12: "12" & c & "34" is 1234 for
/// these four, with c also the decimal separator, and #VALUE! for VT, FF and the other spaces).
pub(crate) fn numbervalue_ignores(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\n' | '\r')
}

/// NUMBERVALUE's trailing percent signs, each dividing by 100 in turn, not once by 100 to their count
/// (Excel 16.0.20625, 2026-12-18, sweep280 text/r9 pct1.txt, kept as functions-text-percent-division:
/// 40 texts "x%%" whose x/10000 is another double, all (x/100)/100). A division by 100 gives the same
/// double in binary64 and through the x87 (1/25 puts no quotient on a midpoint; none of 10^6 random
/// doubles differs).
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
/// {"ab","a"}, while TEXTSPLIT("xaby","a","ab") is x and by). With `ignore_empty` an empty cell is dropped,
/// and so is a row left with no cell, a row of only column delimiters too (Excel 16.0.20625, sweep280
/// text s15: TEXTSPLIT("a;,;b",",",";",TRUE) is the two rows a and b).
pub(crate) fn split_grid(
    text: &ExcelText,
    columns: Option<&[ExcelText]>,
    rows_by: Option<&[ExcelText]>,
    ignore_empty: bool,
    case_insensitive: bool,
) -> Vec<Vec<ExcelText>> {
    let units = text.utf16_code_units();
    let folded = matched_units(text, case_insensitive);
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
    // Without ignore_empty every row has its last cell, empty or not; with it a row left with no
    // cell is dropped (Excel 16.0.20625, dc-j9k.545).
    let end_row = |out: &mut Vec<Vec<ExcelText>>, cells: &mut Vec<ExcelText>| {
        if !cells.is_empty() {
            out.push(std::mem::take(cells));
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
        // Excel 16.0.20625, sweep280 text s15: TEXTSPLIT("a;,;b",",",";",TRUE) is the rows a and b;
        // without ignore_empty the middle row is two empty cells.
        let (comma, semicolon) = ([t(",")], [t(";")]);
        assert_eq!(
            split_grid(&t("a;,;b"), Some(&comma), Some(&semicolon), true, false),
            vec![vec![t("a")], vec![t("b")]]
        );
        assert_eq!(
            split_grid(&t("a;,;b"), Some(&comma), Some(&semicolon), false, false),
            vec![vec![t("a")], vec![t(""), t("")], vec![t("b")]]
        );
    }
}
