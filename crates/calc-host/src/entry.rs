//! Adapts the shared typed entry parser to the authored workbook model.

use calc_doc_model::{CellInput, CellText, FiniteNumber, FormulaText};
use calc_fml::{CalcEnvironment, EntryFormat};
use calc_formula_kernel::entry::{self, Entry};

pub use calc_formula_kernel::entry::EntryRefusal;
pub(crate) use calc_formula_kernel::entry::is_plain_number;

pub fn interpret_entry(text: &str) -> Result<Option<CellInput>, EntryRefusal> {
    interpret_entry_in(text, None)
}

/// Reads text under the workbook's Excel locale and date system.
pub fn interpret_entry_in(
    text: &str,
    environment: Option<&CalcEnvironment>,
) -> Result<Option<CellInput>, EntryRefusal> {
    Ok(entry::interpret_entry_in(text, environment)?.map(|entry| input(entry, text)))
}

/// [`interpret_entry_in`] for an entry typed in the cell `at` of `model`: a formula that does not
/// read in A1 notation is read in R1C1 notation at `at`, as Excel's entry reads it, and refused
/// only when that fails too ([`calc_engine::read_entry_in_r1c1`]; sweep280 money r18, Excel
/// 16.0.20625: `=LET(B2,5,R1C1)` is 3, `=R[1]C[-28]` in AC1 is A2's value).
pub fn interpret_entry_at(
    text: &str,
    environment: Option<&CalcEnvironment>,
    model: &calc_doc_model::ModelRoot,
    at: calc_doc_model::value::CellKey,
) -> Result<Option<CellInput>, EntryRefusal> {
    match interpret_entry_in(text, environment) {
        Err(refusal) => in_r1c1(text, model, at, refusal),
        read => read,
    }
}

/// [`interpret_entry_at`], with the number format the text asks of the cell (`General` for a formula).
pub(crate) fn read_entry_at(
    text: &str,
    environment: &CalcEnvironment,
    model: &calc_doc_model::ModelRoot,
    at: calc_doc_model::value::CellKey,
) -> Result<(Option<CellInput>, EntryFormat), EntryRefusal> {
    match entry::read_entry_in(text, Some(environment)) {
        Ok(read) => Ok(with_format(read, text)),
        Err(refusal) => Ok((in_r1c1(text, model, at, refusal)?, EntryFormat::General)),
    }
}

/// [`read_entry_at`] for a person's typing or pasting: a text that starts with `+` or `-` and is no number is a
/// formula ([`calc_formula_kernel::entry::signed_formula`]).
pub(crate) fn person_entry_at(
    text: &str,
    environment: &CalcEnvironment,
    model: &calc_doc_model::ModelRoot,
    at: calc_doc_model::value::CellKey,
) -> Result<(Option<CellInput>, EntryFormat), EntryRefusal> {
    match read_entry_at(text, environment, model, at) {
        Err(refusal @ EntryRefusal::Signed { .. }) => {
            if let Some(number) = trailing_minus(text, environment) {
                return Ok((Some(number), EntryFormat::General));
            }
            let formula = entry::signed_formula(text)?.ok_or(refusal)?;
            read_entry_at(&formula, environment, model, at)
        }
        Ok((Some(CellInput::Text(_)), _)) if text.starts_with('@') => {
            entry::signed_formula(text)?;
            read_entry_at(text, environment, model, at)
        }
        Ok((Some(CellInput::Text(_)), _)) if entry::newer_error(text).is_some() => {
            Ok((entry::newer_error(text).map(CellInput::Error), EntryFormat::General))
        }
        read => read,
    }
}

/// A typed formula with the closing parentheses it lacks at its end: `=SUM(A1:A2` is `=SUM(A1:A2)`. `None` when
/// nothing is missing, or something else is wrong too.
pub(crate) fn closed(formula: &str) -> Option<String> {
    let mut text = formula.to_owned();
    let mut problems = calc_fml::syntax::parse_formula(&text).diagnostics().len();
    let whole = problems > 0;
    // Each `)` that is missing at the end takes one problem away.
    while problems > 0 {
        text.push(')');
        let left = calc_fml::syntax::parse_formula(&text).diagnostics().len();
        if left >= problems {
            return None;
        }
        problems = left;
    }
    whole.then_some(text)
}

/// The number of `-5-` (-5) and `+5-` (5): a minus sign behind a signed number is dropped when it is typed. Pasted it
/// is text, and so is `5-` either way (Excel 16.0.20625, docs/research/formula-bar-2026-12-23).
pub(crate) fn trailing_minus(text: &str, environment: &CalcEnvironment) -> Option<CellInput> {
    let number = text.strip_suffix('-').filter(|number| {
        number.starts_with(['+', '-']) && number.ends_with(|c: char| c.is_ascii_digit())
    })?;
    match interpret_entry_in(number, Some(environment)) {
        Ok(input @ Some(CellInput::Number(_))) => input,
        _ => None,
    }
}

/// What a program's text is in a cell: a text such as `+abc` or `--5` stays text
/// ([`calc_formula_kernel::entry::program_entry_in`]).
pub(crate) fn program_entry(
    text: &str,
    environment: &CalcEnvironment,
) -> Result<(Option<CellInput>, EntryFormat), EntryRefusal> {
    Ok(with_format(entry::program_entry_in(text, Some(environment))?, text))
}

/// The environment Range.Formula and Range.Value read `text` in: US English whatever the user's region, with the
/// region's date system and clock. A euro amount reads as in the region: `€5` is 5 where the region is South
/// Africa (docs/research/ww35-2026-12-05/typed-entry.tsv).
pub(crate) fn us_english(text: &str, mut environment: CalcEnvironment) -> CalcEnvironment {
    if environment.profile.is_some() && !text.contains('€') {
        environment.profile = Some(calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs));
    }
    environment
}

fn with_format(read: Option<(Entry, EntryFormat)>, text: &str) -> (Option<CellInput>, EntryFormat) {
    read.map_or((None, EntryFormat::General), |(entry, format)| (Some(input(entry, text)), format))
}

/// Whether a formula was turned away because it doesn't read in A1 notation.
fn not_a1(refusal: &EntryRefusal) -> bool {
    matches!(refusal, EntryRefusal::Rejected { rule: calc_fml::Rejection::Grammar(calc_fml::GrammarRule::A1Reading), .. })
}

/// Whether the formula `text`, with its `=`, reads in R1C1 notation only.
pub(crate) fn reads_in_r1c1_only(text: &str) -> bool {
    text.starts_with('=') && interpret_entry(text).is_err_and(|refusal| not_a1(&refusal))
}

/// The input of a formula that A1 `refusal` turned away, read in R1C1 notation at `at`.
pub(crate) fn in_r1c1(
    text: &str,
    model: &calc_doc_model::ModelRoot,
    at: calc_doc_model::value::CellKey,
    refusal: EntryRefusal,
) -> Result<Option<CellInput>, EntryRefusal> {
    if !not_a1(&refusal) {
        return Err(refusal);
    }
    let typed = text.strip_prefix('=').expect("a refused formula starts with =");
    let read = calc_engine::read_entry_in_r1c1(model, typed, at).ok_or(refusal)?;
    let read = format!("={read}");
    Ok(Some(input(entry::read_formula_entry(&read), &read)))
}

/// The cell input of an entry read from `text`.
fn input(entry: Entry, text: &str) -> CellInput {
    match entry {
        Entry::Number(number) => CellInput::Number(FiniteNumber::new(number).expect("finite entry")),
        Entry::Text(text) => CellInput::Text(CellText::new(text).expect("entry length was checked")),
        Entry::Formula(mut formula) => {
            let entered = text.strip_prefix('=').expect("formula entry starts with =");
            let limit = calc_doc::FORMULA_MAX_UTF16_CODE_UNITS;
            // Keep CalcDoc's existing length check on the entered source. If only the
            // rendered spelling exceeds the file limit, the compact source still calculates.
            if formula.utf16_code_units().len() > limit
                || (entered.len() > limit && entered.encode_utf16().count() > limit)
            {
                formula = calc_value::ExcelText::from_utf16_code_units(entered.encode_utf16().collect());
            }
            CellInput::Formula(FormulaText::new(formula).expect("nonempty entry"))
        }
        Entry::Logical(value) => CellInput::Logical(value),
        Entry::Error(error) => CellInput::Error(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_doc_model::value::{ExcelText, WorksheetErrorCode};

    fn number(value: f64) -> Option<CellInput> {
        Some(CellInput::Number(FiniteNumber::new(value).unwrap()))
    }

    fn text(value: &str) -> Option<CellInput> {
        Some(CellInput::Text(
            CellText::new(ExcelText::from_interop_assignment(value)).unwrap(),
        ))
    }

    // Ported from OxFml's authored_input_returns_calc_value_for_cell_entry_literals.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn entry_literals() {
        assert_eq!(interpret_entry(""), Ok(None));
        assert_eq!(interpret_entry("123.4"), Ok(number(123.4)));
        assert_eq!(interpret_entry("'123.4"), Ok(text("123.4")));
        assert_eq!(
            interpret_entry("#DIV/0!"),
            Ok(Some(CellInput::Error(WorksheetErrorCode::Div0)))
        );
        assert_eq!(
            interpret_entry("#getting_data"),
            Ok(Some(CellInput::Error(WorksheetErrorCode::GettingData)))
        );
        assert_eq!(interpret_entry("#SPILL!"), Ok(text("#SPILL!")));
        assert_eq!(interpret_entry("true"), Ok(Some(CellInput::Logical(true))));
        assert_eq!(interpret_entry("-1.5e3"), Ok(number(-1500.0)));
        assert_eq!(interpret_entry(".5"), Ok(number(0.5)));
        assert_eq!(interpret_entry("Q1 2026"), Ok(text("Q1 2026")));
        assert_eq!(interpret_entry("abc"), Ok(text("abc")));
        assert_eq!(
            interpret_entry("123456789012345"),
            Ok(number(123456789012345.0))
        );
        assert_eq!(interpret_entry("1.50000000000000000"), Ok(number(1.5)));
    }

    /// dc-itgfz: Excel's entry reader cuts a typed number to 15 significant digits (cut, not
    /// rounded), keeps 1e308 or more in size as text, reads what is below the smallest normal
    /// number down to 1e-309 as 0 and keeps what is smaller still as text (Excel 16.0.20625.20108,
    /// engine cases edit-number-limits and edit-types, and the bisected edges).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn typed_numbers_follow_excels_limits() {
        let bits = |hex: u64| number(f64::from_bits(hex));
        for typed in ["9.99999999999999e307", "999999999999999e293", "9.999999999999995e307"] {
            assert_eq!(interpret_entry(typed), Ok(bits(0x7fe1ccf385ebc89b)), "{typed}");
        }
        assert_eq!(interpret_entry("-9.99999999999999e307"), Ok(bits(0xffe1ccf385ebc89b)));
        for typed in [
            "1e308",
            "1.0e308",
            "-1e308",
            "0.1e309",
            "10e307",
            "1000000000000000e293",
            "1.79769313486231e308",
            "1e309",
            "1e99999",
            "9.99999999999999e-310",
            "5e-310",
            "1e-310",
            "1e-320",
            "4.9e-324",
            "0.5e-309",
            "12345e-314",
            "1e-99999",
        ] {
            assert_eq!(interpret_entry(typed), Ok(text(typed)), "{typed}");
        }
        for typed in [
            "1e-308",
            "-1e-308",
            "2.225e-308",
            "1e-309",
            "1.0e-309",
            "0.1e-308",
            "10e-310",
            "9.9999999999999e-309",
            "2.2250738585072e-308",
            "2.2250738585072014e-308",
            "2.2250738585072009e-308",
        ] {
            assert_eq!(interpret_entry(typed), Ok(number(0.0)), "{typed}");
        }
        assert_eq!(interpret_entry("2.3e-308"), Ok(number(2.3e-308)));
        assert_eq!(interpret_entry("2.22507385850721e-308"), Ok(number(2.22507385850721e-308)));
        assert_eq!(interpret_entry("9.99999999999999e-308"), Ok(number(9.99999999999999e-308)));
        assert_eq!(interpret_entry("123456789012345678"), Ok(number(1.23456789012345e17)));
        assert_eq!(interpret_entry("0.1234567890123456789"), Ok(number(0.123456789012345)));
        assert_eq!(interpret_entry("9.999999999999999e307"), Ok(number(9.99999999999999e307)));
        assert_eq!(interpret_entry("0"), Ok(number(0.0)));
        assert_eq!(interpret_entry("0e999"), Ok(number(0.0)));
    }

    /// dc-mx3x: the grid refuses a formula Excel's entry refuses, and stores nothing; a near
    /// neighbour Excel takes enters.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulas_excel_refuses_are_refused() {
        for refused in [
            "=IRR()",
            "=COUNTBLANK(2)",
            "=_xlfn.ANCHORARRAY(B1)",
            "=LET(xx,1,XX,2,xx)",
            "=LAMBDA(xx,XX,xx)(1,2)",
            "=IFERROR(#N/A,LAMBDA(xx,xx))(3)",
        ] {
            assert!(
                matches!(interpret_entry(refused), Err(EntryRefusal::Rejected { .. })),
                "{refused}"
            );
        }
        for taken in [
            "=IRR({-1,2})",
            "=COUNTBLANK(A1:A2)",
            "=LET(x,1,LET(x,2,x))",
            "=IF(TRUE,LAMBDA(x,x))(3)",
        ] {
            assert!(
                matches!(interpret_entry(taken), Ok(Some(CellInput::Formula(_)))),
                "{taken}"
            );
        }
    }

    /// Cell entries under en-ZA (decimal point, space between thousands), against Excel
    /// 16.0.20430 through `Range.FormulaLocal` on 2026-10-25 (see [`interpret_entry_in`]): each
    /// text Excel held as a number reads as that number, each it held as text is text.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn entries_read_under_a_locale() {
        let profile = calc_fml::FormatProfile::for_culture("en-ZA")
            .and_then(|profile| profile.with_separators(".", " "))
            .unwrap();
        let environment = CalcEnvironment {
            compatibility_version: 1,
            excel_version: calc_func::ExcelVersion::NEWEST,
            date_system: calc_fml::DateSystem::System1900,
            profile: Some(profile),
            now: None,
        };
        let entry = |text: &str| interpret_entry_in(text, Some(&environment));
        for (typed, value) in [
            ("5%", 0.05),
            ("-5%", -0.05),
            ("5 %", 0.05),
            ("(5)", -5.0),
            ("(5%)", -0.05),
            ("1e3", 1000.0),
            ("1E-2", 0.01),
            ("1.5e+3", 1500.0),
            ("+5", 5.0),
            ("-5", -5.0),
            (" 5", 5.0),
            ("5 ", 5.0),
            ("5.", 5.0),
            ("1 1/2", 1.5),
            ("1 000", 1000.0),
            ("R5", 5.0),
            ("2020-01-02", 43832.0),
            ("2020/1/2", 43832.0),
            ("2-Jan-2020", 43832.0),
            ("2 Jan 2020", 43832.0),
            ("January 2020", 43831.0),
            ("1/2/20", 36942.0),
            ("12:30", 0.5208333333333334),
            ("12:30:45", 0.5213541666666667),
            ("12:30 PM", 0.5208333333333334),
            ("1:30 am", 0.0625),
            ("25:00", 1.0416666666666667),
            ("10:", 0.4166666666666667),
            ("0:00:01.5", 1.736111111111111e-05),
        ] {
            assert_eq!(entry(typed), Ok(number(value)), "{typed:?}");
        }
        for typed in [
            "1,000",
            "1,000.5",
            "1,00",
            "12,34,567",
            "$5",
            "($5)",
            "$1,234.50",
            "3/4/2020",
            "Jan 2, 2020",
            "3/4/2020 12:30",
            "1/2/30",
            "13/2/2020",
            "2/30/2020",
            "1.2.2020",
            "$",
            "%",
            "1,2",
            "1'000",
            "0x10",
            "1d",
            "5%%",
            "$5%",
            ",5",
            "1..2",
            "£5",
            ":10",
            "1:2:3:4",
            "1/0",
            "5e",
            "5-",
            "5+",
            // dc-itgfz: Excel 16.0.20625.20108 held a lone "-" typed into a cell as the text "-".
            "-",
        ] {
            assert_eq!(entry(typed), Ok(text(typed)), "{typed:?}");
        }
        // Not modelled: a date without a year with no clock, and a text Excel's entry may take
        // for a formula.
        assert!(matches!(entry("1/2"), Err(EntryRefusal::NumberShaped { .. })));
        for typed in ["--5", "-1:30"] {
            assert!(matches!(entry(typed), Err(EntryRefusal::Signed { .. })), "{typed:?}");
        }
        assert_eq!(entry("TRUE"), Ok(Some(CellInput::Logical(true))));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn entry_formulas_and_refusals() {
        let Ok(Some(CellInput::Formula(formula))) = interpret_entry("=SUM(1,2)") else {
            panic!("a formula");
        };
        assert_eq!(formula.text().to_string_lossy(), "SUM(1,2)");
        assert_eq!(interpret_entry("="), Err(EntryRefusal::EmptyFormula));
        for shaped in [
            "12%",
            "1,000",
            "$5",
            "2026-10-23",
            "10:30",
            "1/2",
            " 12",
            "+A1",
            "-x",
        ] {
            assert!(
                matches!(
                    interpret_entry(shaped),
                    Err(EntryRefusal::NumberShaped { .. })
                ),
                "{shaped}"
            );
        }
    }
}
