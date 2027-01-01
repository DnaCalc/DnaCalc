//! Reads cell entry text into a neutral authored input or a typed refusal.
//!
//! Ported from OxFml (commit 15daac5) `crates/oxfml_core/src/consumer/runtime/mod.rs`
//! (`calc_value_from_cell_entry_text`, `worksheet_error_code_from_text`,
//! `source_text_is_formula_entry`), the entry verb DnaTreeCalc's grid skin used. The legacy reader
//! read every text Rust's `f64` parser did not as text; Excel reads many such texts as numbers,
//! dates, times, percentages or currency under the locale's number formats, so those are refused
//! here ([`EntryRefusal::NumberShaped`]) instead of being stored as text Excel would not hold.
//! The newer errors follow what Excel was measured to store for each typed error literal
//! (calc-doc's `tests/fixtures/d1/excel-errors.json`).

use calc_fml::{CalcEnvironment, EntryFormat, read_entry_text};
use calc_func::value::{EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, WorksheetErrorCode};
use std::fmt;

/// A typed authored entry, independent of the workbook document model.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Number(f64),
    Text(ExcelText),
    Logical(bool),
    Error(WorksheetErrorCode),
    Formula(ExcelText),
}

/// Why [`interpret_entry`] gives no input for a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryRefusal {
    /// The text is `=` alone: a formula entry with no formula.
    EmptyFormula,
    /// The text is longer than a cell's text can be.
    TooLong {
        /// Length of the entry in UTF-16 code units.
        units: usize,
    },
    /// Excel may read the text as a number, date, time, percentage or currency under the locale's
    /// number formats, or as a number rounded to 15 significant digits, or (a leading `+` or `-`)
    /// as a formula. That reading is not modelled (dc-r6b20): with no locale profile, or where the
    /// profile's reading is not modelled ([`interpret_entry_in`]).
    NumberShaped {
        /// Original entry text whose numeric interpretation is unavailable.
        text: String,
    },
    /// The text starts with `+` or `-` and is no number. A person's entry reads it as a formula
    /// ([`signed_formula`]); a program's keeps it as text ([`program_entry_in`]).
    Signed {
        /// Original entry text.
        text: String,
    },
    /// A person's `+1:30` or `+$5`, which Excel takes for no formula either.
    Malformed,
    /// A person's `@A1` or `@abc`: Excel's "That function isn't valid."
    UnknownFunction,
    /// Excel's formula entry refuses the formula by `rule` ([`calc_fml::check_entry`]), at `span`
    /// of the entered text: the grid shows Excel's "There's a problem with this
    /// formula" and stores nothing (dc-mx3x). The file loader and the corpus verdict ask the same
    /// check.
    Rejected {
        /// Span of the input identified by the formula entry check.
        span: calc_fml::syntax::TextSpan,
        /// Rule that rejected the formula entry.
        rule: calc_fml::Rejection,
    },
}

impl fmt::Display for EntryRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EntryRefusal::EmptyFormula => f.write_str("the entry is a formula with no text"),
            EntryRefusal::TooLong { units } => {
                write!(
                    f,
                    "the entry is {units} UTF-16 code units, longer than a cell holds"
                )
            }
            EntryRefusal::NumberShaped { text } => write!(
                f,
                "Excel may read {text:?} as a number, date, time or formula under its locale; that reading is not modelled (dc-r6b20)"
            ),
            EntryRefusal::Signed { text } => write!(
                f,
                "Excel may read {text:?} as a formula; start it with = for a formula or with ' for text"
            ),
            EntryRefusal::Malformed => f.write_str("there's a problem with this formula"),
            EntryRefusal::UnknownFunction => f.write_str("That function isn't valid."),
            EntryRefusal::Rejected { rule, .. } => {
                write!(f, "there's a problem with this formula: {rule}")
            }
        }
    }
}

impl std::error::Error for EntryRefusal {}

/// What a cell holds after `text` is entered into it: `None` for an empty text, which clears the
/// cell (Excel's empty commit), or the authored input.
///
/// - A text starting with `=` is a formula. Admitted numeric literals are stored in Excel's
///   canonical spelling (dc-7xppb). A formula Excel's
///   entry refuses by a measured rule ([`calc_fml::check_entry`]) is refused
///   ([`EntryRefusal::Rejected`]); the host determines the validity of other formulas.
/// - A text starting with `'` is the text after it.
/// - `TRUE` and `FALSE`, in any case, are logicals.
/// - A classic error literal (`#DIV/0!`, `#N/A` and the others, in any case) is that error;
///   the newer errors (`#SPILL!`, `#CALC!` and the others) are text, as a program's `Range.Formula`
///   leaves them (Excel 16.0.20729). Typed by a person they are errors: [`newer_error`].
/// - A plain decimal number (optional sign, digits, an optional point and exponent) is its value
///   cut to 15 significant digits; 1e308 or more in size, and what is below 1e-309, stays text,
///   and what is below the smallest normal number down to 1e-309 is 0 (dc-itgfz).
/// - A text that Excel may read as a number in another form is refused
///   ([`EntryRefusal::NumberShaped`]).
/// - Every other text is text.
pub fn interpret_entry(text: &str) -> Result<Option<Entry>, EntryRefusal> {
    interpret_entry_in(text, None)
}

/// [`interpret_entry`] under the host's calculation environment: with a locale profile, a text
/// that is not a formula, a forced text, a logical or an error literal is read as VALUE reads it
/// under that profile, date system and clock ([`calc_fml::read_number_text`]), a number when it
/// reads as one and text when it does not (dc-10y). Excel 16.0.20430 (2026-10-25, en-ZA, each of 73
/// texts entered through `Range.FormulaLocal`, which reads an entry as the user's locale does) held
/// a number exactly where `VALUE` of the same text gave one, the same number, and the text where
/// `VALUE` gave #VALUE!: `1 000` 1000, `R5` 5, `5%` 0.05, `(5)` -5, `1 1/2` 1.5, `1/2/20` 36942
/// (2001-02-20), `12:30 PM` 0.5208..., while `1,000`, `$5` and `3/4/2020` stayed text. A reading
/// that is not modelled (a date without a year when the host has no clock, say) is refused, as is
/// a text starting with `+` or `-` that reads as no number, which Excel's entry may take for a
/// formula. A plain number is cut to 15 significant digits ([`typed_number`]). [`read_entry_in`]
/// also gives the number format Excel gives such a cell.
pub fn interpret_entry_in(
    text: &str,
    environment: Option<&CalcEnvironment>,
) -> Result<Option<Entry>, EntryRefusal> {
    Ok(read_entry_in(text, environment)?.map(|(entry, _)| entry))
}

/// [`interpret_entry_in`], with the number format Excel gives a General cell the text is entered into. A
/// formula's is General here: it follows from what the formula calls and reads (dc-lsljd).
pub fn read_entry_in(
    text: &str,
    environment: Option<&CalcEnvironment>,
) -> Result<Option<(Entry, EntryFormat)>, EntryRefusal> {
    if text.is_empty() {
        return Ok(None);
    }
    // `1.5` is no number where the region's decimal separator is another.
    let point = |environment: &CalcEnvironment| environment.profile.is_none_or(|profile| profile.decimal_separator == ".");
    if is_plain_number(text) && (!text.contains('.') || environment.is_none_or(point)) {
        // An exponent gives the scientific format, also where the number is out of range and the text
        // stays: 1.7976931348623157E+308 and 5E-324 (dc-ye8dd).
        let format = if text.contains(['e', 'E']) { EntryFormat::Code("0.00E+00") } else { EntryFormat::General };
        return match typed_number(text) {
            Some(number) => Ok(Some((Entry::Number(number), format))),
            None => Ok(Some((cell_text(text)?, format))),
        };
    }
    if let Some(entry) = unmarked_entry(text)? {
        return Ok(Some((entry, EntryFormat::General)));
    }
    if let Some(environment) = environment.filter(|environment| environment.profile.is_some()) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let refused = || EntryRefusal::NumberShaped {
            text: text.to_owned(),
        };
        return match read_entry_text(&units, environment) {
            Ok(Some((number, format))) if number.is_finite() => Ok(Some((Entry::Number(number), format))),
            Ok(Some(_)) | Err(()) => Err(refused()),
            Ok(None) if text.len() > 1 && text.starts_with(['+', '-']) => {
                Err(EntryRefusal::Signed { text: text.to_owned() })
            }
            Ok(None) => Ok(Some((cell_text(text)?, EntryFormat::General))),
        };
    }
    if number_shaped(text) {
        return Err(EntryRefusal::NumberShaped {
            text: text.to_owned(),
        });
    }
    Ok(Some((cell_text(text)?, EntryFormat::General)))
}

/// [`read_entry_in`] for a text a program puts in a cell (Range.Formula, Range.Value): `+abc`, `-A1`, `--5` and
/// `-1:30` stay text (Excel 16.0.20625, docs/research/entry-formats-2026-12-22/literals.tsv).
pub fn program_entry_in(
    text: &str,
    environment: Option<&CalcEnvironment>,
) -> Result<Option<(Entry, EntryFormat)>, EntryRefusal> {
    match read_entry_in(text, environment) {
        // `=` alone is a text too (Excel 16.0.20729).
        Err(EntryRefusal::Signed { .. } | EntryRefusal::EmptyFormula) => Ok(Some((cell_text(text)?, EntryFormat::General))),
        other => other,
    }
}

/// The formula, with its `=`, that Excel makes of a person's `text` when it starts with `+` or `-` and is no
/// number: `+A1` is `=+A1`, `--5` is `=--5`. `+1:30`, `+$5`, `@A1` and `@abc` are refused; another text is `None`
/// (Excel 16.0.20625, docs/research/entry-formats-2026-12-22/typed-signs.tsv).
pub fn signed_formula(text: &str) -> Result<Option<String>, EntryRefusal> {
    if text.strip_prefix('@').is_some_and(|name| name.starts_with(char::is_alphabetic)) {
        return Err(EntryRefusal::UnknownFunction);
    }
    let rest = text.trim_start_matches(['+', '-']);
    if rest.len() == text.len() || rest.is_empty() {
        return Ok(None);
    }
    // `+1` was read as a number, which cannot start a range of rows; `-1:30` is minus the rows 1 to 30.
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let rows = after.len() < rest.len() && after.starts_with(':') && text[..text.len() - rest.len()].ends_with('+');
    let dollars = rest.strip_prefix('$').is_some_and(|row| {
        row.starts_with(|c: char| c.is_ascii_digit()) && !row.contains(':')
    });
    if rows || dollars {
        return Err(EntryRefusal::Malformed);
    }
    Ok(Some(format!("={text}")))
}

/// The entry of a text that no locale reads differently: a formula, a forced text, a logical or an error
/// literal.
fn unmarked_entry(text: &str) -> Result<Option<Entry>, EntryRefusal> {
    if let Some(formula) = text.strip_prefix('=') {
        if formula.is_empty() {
            return Err(EntryRefusal::EmptyFormula);
        }
        // A parser diagnostic may be syntax this parser does not hold. The compiler reports it.
        let tree = calc_fml::parse_formula(text);
        return match calc_fml::check_entry(&tree, false) {
            Ok(()) => Ok(Some(read_formula(&tree, formula))),
            Err(rejection) if rejection.rule.is_measured() => Err(EntryRefusal::Rejected {
                span: rejection.span,
                rule: rejection.rule,
            }),
            Err(_) => Ok(Some(formula_entry(formula))),
        };
    }
    if let Some(forced) = text.strip_prefix('\'') {
        return cell_text(forced).map(Some);
    }
    if text.eq_ignore_ascii_case("TRUE") {
        return Ok(Some(Entry::Logical(true)));
    }
    if text.eq_ignore_ascii_case("FALSE") {
        return Ok(Some(Entry::Logical(false)));
    }
    Ok(error_literal(text))
}

/// The entry of a formula `text` (with its `=`) that Excel's entry has read: as typed in A1
/// notation, or the A1 text of its R1C1 reading at its cell
/// ([`calc_fml::reference::read_entry_in_r1c1`]).
pub fn read_formula_entry(text: &str) -> Entry {
    let formula = text.strip_prefix('=').unwrap_or(text);
    read_formula(&calc_fml::parse_formula(text), formula)
}

/// The entry of the formula `formula` (without its `=`), whose tree `tree` entry takes: its
/// numbers as Excel stores them, then [`formula_entry`].
fn read_formula(tree: &calc_fml::syntax::SyntaxTree, formula: &str) -> Entry {
    let canonical = calc_fml::eval::canonicalize_entry_numbers(tree);
    formula_entry(canonical.as_deref().and_then(|source| source.strip_prefix('=')).unwrap_or(formula))
}

/// The entry of the formula `formula` (without its `=`). A typed `_xludf.X(...)` is a literal
/// name, not the user function X (dc-snz.10).
fn formula_entry(formula: &str) -> Entry {
    let literal = calc_fml::eval::literal_forced_calls(&format!("={formula}"));
    let formula = literal
        .as_deref()
        .and_then(|source| source.strip_prefix('='))
        .unwrap_or(formula);
    Entry::Formula(ExcelText::from_utf16_code_units(formula.encode_utf16().collect()))
}

fn cell_text(text: &str) -> Result<Entry, EntryRefusal> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let count = units.len();
    if count > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
        return Err(EntryRefusal::TooLong { units: count });
    }
    Ok(Entry::Text(ExcelText::from_utf16_code_units(units)))
}

/// The input an error literal is stored as when typed into a cell (measured,
/// `tests/fixtures/d1/excel-errors.json` of calc-doc).
fn error_literal(text: &str) -> Option<Entry> {
    use WorksheetErrorCode::*;
    let code = match text.to_ascii_uppercase().as_str() {
        "#NULL!" => Null,
        "#DIV/0!" => Div0,
        "#VALUE!" => Value,
        "#REF!" => Ref,
        "#NAME?" => Name,
        "#NUM!" => Num,
        "#N/A" => NA,
        "#GETTING_DATA" => GettingData,
        _ => return None,
    };
    Some(Entry::Error(code))
}

/// The newer error that a person's `text` is, in any case of its letters (Excel 16.0.20729: `#CALC!`, `#calc!`, `#SPILL!`
/// and `#FIELD!`). `#BUSY!` is one in Excel too; it stays text, because how a file holds it is not known.
pub fn newer_error(text: &str) -> Option<WorksheetErrorCode> {
    use WorksheetErrorCode::*;
    [Calc, Spill, Field, Blocked, Connect].into_iter().find(|code| code.excel_spelling().eq_ignore_ascii_case(text))
}

/// Whether `text` is a plain decimal number: an optional sign, digits with at most one point
/// (at least one digit), and an optional exponent `e` or `E` with an optional sign and digits.
pub fn is_plain_number(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        at += 1;
    }
    let mut digits = 0;
    let mut point = false;
    while let Some(&b) = bytes.get(at) {
        match b {
            b'0'..=b'9' => digits += 1,
            b'.' if !point => point = true,
            _ => break,
        }
        at += 1;
    }
    if digits == 0 {
        return false;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        let start = at;
        while matches!(bytes.get(at), Some(b'0'..=b'9')) {
            at += 1;
        }
        if at == start {
            return false;
        }
    }
    at == bytes.len()
}

/// What Excel's entry reader makes of a plain number: its value after a cut (not a rounding) to
/// 15 significant digits, `None` where Excel keeps the typed text instead. A value of 1e308 or more
/// in size is text; one below the smallest normal number down to 1e-309 is 0 (Excel enters no
/// subnormal number); one smaller still is text (Excel 16.0.20625.20108, engine cases
/// edit-number-limits and edit-types, edges bisected on 2026-11-30; dc-itgfz).
fn typed_number(text: &str) -> Option<f64> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent),
        None => (text, "0"),
    };
    let negative = mantissa.starts_with('-');
    let mantissa = mantissa.trim_start_matches(['+', '-']);
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let all: String = whole.chars().chain(fraction.chars()).collect();
    let leading = all.len() - all.trim_start_matches('0').len();
    let digits = all.trim_start_matches('0');
    if digits.is_empty() {
        return Some(if negative { -0.0 } else { 0.0 });
    }
    // The exponent of the cut's last digit: the point sits after `whole` digits.
    let exponent: i64 = exponent.trim_start_matches('+').parse().unwrap_or_else(|_| {
        if exponent.starts_with('-') { i64::MIN / 4 } else { i64::MAX / 4 }
    });
    let kept = digits.len().min(15);
    let point = (i64::try_from(whole.len()).ok()? - i64::try_from(leading).ok()?).saturating_add(exponent);
    let last_digit = point.saturating_sub(i64::try_from(kept).ok()?);
    let value: f64 = format!("{}e{}", &digits[..kept], last_digit).parse().ok()?;
    let size = value.abs();
    let value = if size >= 1e308 {
        return None;
    } else if size >= f64::MIN_POSITIVE {
        value
    } else if size >= 1e-309 {
        return Some(0.0);
    } else {
        return None;
    };
    Some(if negative { -value } else { value })
}

/// Whether Excel may read `text` other than as text: it holds a digit and only characters that
/// Excel's number, date, time, percentage and currency readings use, or it starts with `+` or `-`
/// (which Excel reads as the start of a formula).
fn number_shaped(text: &str) -> bool {
    if text.len() > 1 && text.starts_with(['+', '-']) {
        return true;
    }
    text.chars().any(|c| c.is_ascii_digit())
        && text.chars().all(|c| {
            c.is_ascii_digit()
                || matches!(
                    c,
                    ' ' | '.'
                        | ','
                        | '%'
                        | '$'
                        | '/'
                        | ':'
                        | '('
                        | ')'
                        | '-'
                        | '+'
                        | 'e'
                        | 'E'
                        | 'a'
                        | 'A'
                        | 'p'
                        | 'P'
                        | 'm'
                        | 'M'
                        | '\u{a3}'
                        | '\u{20ac}'
                        | '\u{a5}'
                )
        })
}

#[cfg(test)]
mod tests {
    use super::typed_number;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_exponent_at_the_end_of_the_integers_is_read() {
        for text in ["1e9223372036854775807", "0.000001e-9223372036854775808", "100e9223372036854775807", "1e99999999999999999999"] {
            assert_eq!(typed_number(text), None, "{text}");
        }
        assert_eq!(typed_number("0e9223372036854775807"), Some(0.0));
    }
}
