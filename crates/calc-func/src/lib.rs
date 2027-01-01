//! The package for CalcFunc: the worksheet function catalogue and semantic kernels.
//!
//! Dependency rule: it never depends on calc-fml, calc-engine or calc-host; formatting is to reach it through a lower-level service contract.
//!
//! Its value API is the calc-value package, exposed as the module [`value`]: identities, checked
//! grid coordinates, worksheet values and the numeric policy.
//!
//! The catalogue ([`catalogue()`]) is generated at compile time from per-family fragments, each
//! entry with an explicit stable [`FunctionId`]. A caller resolves an ID or a surface to a
//! [`FunctionCallTarget`], reads its metadata (arity, parameter classes, [`ArgumentDemand`],
//! signature help, oracle formula, the [`FilePrefix`] a file writes before a named function) and
//! runs it with [`invoke`], supplying the arguments through
//! [`PreparedArguments`] and owning the [`EvalServices`] (the numeric mode and a [`CellReader`]
//! for reference arguments) and the [`FunctionCallScratch`].
//!
//! ## Invoke a worksheet function
//!
//! Use the catalogue to resolve a named call. The argument provider returns values on demand,
//! so hosts can keep lazy arguments unevaluated until a function reads them.
//!
//! ```
//! use calc_func::value::{CalcValue, NumericMode};
//! use calc_func::{EvalServices, FunctionCallScratch, Notation, PreparedArguments, catalogue, invoke};
//!
//! struct ScalarArgument(CalcValue);
//!
//! impl PreparedArguments for ScalarArgument {
//!     fn count(&self) -> usize {
//!         1
//!     }
//!     fn argument(&mut self, index: usize) -> CalcValue {
//!         assert_eq!(index, 0);
//!         self.0.clone()
//!     }
//! }
//!
//! let target = catalogue().resolve_surface(Notation::Call, "ABS").unwrap();
//! let mut args = ScalarArgument(CalcValue::number(-42.0));
//! let mut services = EvalServices::new(&NumericMode::Fast);
//! let mut scratch = FunctionCallScratch::default();
//! let result = invoke(target, &mut args, &mut services, &mut scratch).unwrap();
//! assert_eq!(result.as_number(), Some(42.0));
//! ```
//!
//! Worked examples and preview status are also in the [engine guide](https://dnacalc.com/developers/engine/).
//!
//! See the [crate contract](https://github.com/DnaCalc/DnaCalc/blob/master/crates/calc-func/CONTRACT.md).

#![warn(missing_docs)]

pub use calc_value as value;

mod call;
mod udf;
pub use udf::{
    BeyondArguments, CallPurpose, exploring_function, is_exploring_function,
    ADDIN_STREAM_PROVIDER, MAX_TOPIC_STRINGS, RTD_CONNECT_FAILED, RTD_PROVIDER, ReferenceHandleError, ReferenceHandles,
    ReferenceRead, RtdCallRead, RtdConnection, RtdConnector, RtdCut, RtdEntry, RtdLease, RtdRead,
    RtdTopicRead, new_async_request, StoredReference, TopicKey, UserCallableIdentity, UserFunction,
    UserFunctionContext, UserFunctionInvocation, UserFunctionStep, UserInvocationFrame,
    UserReevaluationReason, UserView, AppSettings, read_rtd_call,
};
mod catalogue;
mod coerce;
mod cube;
mod decimal;
mod declared;
pub use declared::Running;
mod excel_version;
pub use excel_version::ExcelVersion;
mod fetch;
mod file_prefix;
mod fill_line;
mod float_status;
pub use float_status::FloatStatus;
mod format;
/// One-line function descriptions for signature help and function help.
pub mod help;
mod import;
mod kernel;
pub mod locale;
mod number_text;
mod number_words;
mod ported;
pub use ported::address::{after_leading_axis, name_character, sheet_name_needs_quotes};
pub use value_text::with_ascii_digits;
pub use fill_line::{FillAsk, FillLine, FillShown, FillValue};
pub use ported::regression_forecast_family::FillTrend;
mod processor;
pub use processor::{Processor, ProcessorUnavailable};
pub mod trace;
mod value_text;

pub use call::{
    ApplicationFacts, CalculationMode, CallAbandoned, CallableInvoker, CellFormatFacts, LabelColumn, CellReader,
    ColumnWidth, EvalServices, FunctionCallScratch, FunctionFault, HorizontalAlignment, HostFacts,
    PivotLookup, PreparedArguments, RandomSource, ReferenceText, RunningSum, HeldCells, SubtotalExclusions, TextReference,
    Unreadable, WeekState, WorkbookFacts, WorkbookFile, area_cells, invoke, invoke_slice,
};
pub use catalogue::{
    ArgumentDemand, ArgumentGroups, Availability, BindingForm, Catalogue, Deferral, EntryClass,
    EntryKind, EntryRule, EntryTraits, FunctionCallTarget, FunctionId, HeldReferences,
    HelpParameter, HostRouteKind, Implementation, LegacyPlace, Notation, OperandForm, PairedResult,
    ParameterClass, RegistrationError, ResultForm, Selection, SignatureHelp, ThreeDPlace, WholeResultPolicy,
    ConditionalObserver, CriterionVerdict, ExactKey, Indexed, LineIndex, catalogue, records_meeting,
};
pub use cube::{
    CubeColumn, CubeFailure, CubeLookup, CubeMeasure, CubeMember, CubeModel, CubeRelationship, CubeTable,
};
pub use fetch::{
    FETCH_FUNCTIONS, FETCH_PROVIDER, FetchFunction, FetchKind, FetchReply, FetchRequest,
    FetchRoute, REDIRECT_LIMIT, RawResponse, decode_body, fetch_following, resolve_location,
    wire_url,
};
pub use calc_catalogue::file_call_name;
pub use file_prefix::FilePrefix;
pub use import::{TextFields, text_file_rows, windows_1252, windows_1252_text,
    IMPORT_FUNCTIONS, IMPORT_PROVIDER, ImportFunction, ImportKind, ImportRoute,
    local_comma_query_values,
};
pub use number_text::{
    NumberTextInspection, NumberTextRounding, RoundingPath, inspect as inspect_number_text,
};

/// The order of two texts (UTF-16 code units) as Excel's comparison operators give it under the
/// Windows locale en-ZA: Excel's pass over ASCII ignoring case, then Windows' collation ignoring
/// case (dc-zsn.1); `None` when the collation does not decide them (a text holding a code unit it
/// builds no sort key for). `cargo xtask collation verify` checks it against Windows.
pub fn text_order(a: &[u16], b: &[u16]) -> Option<std::cmp::Ordering> {
    catalogue::text_order(a, b)
}

/// The order of two numbers as Excel's comparison operators give it under `mode`: nearly equal ones are equal when their
/// first 15 digits are. `None` when it is not known.
pub fn number_order(a: f64, b: f64, mode: &value::NumericMode) -> Option<std::cmp::Ordering> {
    catalogue::number_order(a, b, mode)
}

/// The x87 backend this build of the crate was compiled with (docs/design/x87-in-calc-func.md,
/// "Backends"): `hard`, `hybrid-amd`, `hybrid-intel`, `soft-amd` or `soft-intel`. It answers under
/// the default numeric mode; [`Processor`] chooses another for a calculation. Witness and batch reports name it with the
/// platform class they were judged on (docs/design/function-test-portfolio.md, section 7).
pub fn x87_backend_name() -> &'static str {
    ported::excel_numeric::backend_name()
}

/// Whether the digits of a number literal written in a formula (no sign) are within the scale Excel
/// accepts, 1E-309 up to 9.99E+308: a literal below it makes the formula one Excel does not accept.
pub fn number_literal_scale_is_readable(text: &str) -> bool {
    coerce::literal_scale_is_readable(text)
}

/// The value of a number literal written in a formula (no sign): what VALUE reads the same digits
/// as, one below the normal range as 0; `None` for a literal Excel does not accept.
pub fn number_literal(text: &str) -> Option<f64> {
    coerce::number_literal(text)
}

/// A whole number read from `number` as Excel floors the modes of XMATCH and XLOOKUP and the parts
/// of DATE: the floor taken after adding 2^31 in extended precision, so a number a few ulps under a
/// whole number reads as that whole number.
pub fn whole_number_floor(number: f64) -> f64 {
    ported::text_kernels::date_integer_floor(number)
}

/// Excel's adjustment of a final addition or subtraction: a nonzero result becomes
/// positive zero when its biased binary64 exponent is at least 50 below the left
/// operand's. The left operand decides, rather than the larger operand or any
/// earlier partial sum. Apply this only at a measured final arithmetic site.
///
/// Infix probes (dc-b1l, Excel 16.0.20430) and SUM probes (dc-ss3b, Excel
/// 16.0.20527, `docs/research/sum-cancellation-2026-11-12.md`) agree: around 1,
/// `(1+k*2^-52)-1` becomes zero for k <= 7, and stands for k >= 8. Around
/// the binade boundary at 2, swapping operands changes that boundary. SUM applies
/// the adjustment once, after its last numeric addition; a trailing numeric zero
/// therefore preserves an earlier cancellation residual.
pub fn adjust_final_sum(left: f64, result: f64) -> f64 {
    let exponent = |x: f64| ((x.to_bits() >> 52) & 0x7ff) as i64;
    if result != 0.0 && exponent(left) - exponent(result) >= 50 {
        0.0
    } else {
        result
    }
}

/// What `text` (UTF-16 code units) reads as under `environment`'s locale profile, date system and
/// clock, by the grammar VALUE reads text with: the number, date or time it is; `Ok(None)` when the
/// grammar does not read it (VALUE's #VALUE!); `Err(())` when the reading is not modelled (no
/// locale profile, a date without a year and no clock, and the other cases `value_text` lists).
/// Excel reads a cell entry typed under a locale the same way (dc-10y).
pub fn read_number_text(
    text: &[u16],
    environment: &locale::CalcEnvironment,
) -> Result<Option<f64>, ()> {
    read_entry_text(text, environment).map(|read| read.map(|(value, _)| value))
}

/// [`read_number_text`], with the number format Excel gives a General cell the text is typed into.
pub fn read_entry_text(
    text: &[u16],
    environment: &locale::CalcEnvironment,
) -> Result<Option<(f64, EntryFormat)>, ()> {
    let profile = environment.profile.as_ref().ok_or(())?;
    let context = value_text::ReadContext::new(profile, environment.date_system, environment.now);
    match value_text::read_entry(text, &context) {
        Ok(read) => Ok(Some(read)),
        Err(value_text::Unread::Rejected) => Ok(None),
        Err(value_text::Unread::NotModelled) => Err(()),
    }
}

pub use value_text::{EntryFormat, takes_percent_sign};

/// Whether a cell of number format `code` reads a typed `1/2` as a half: its first section shows digits. Under
/// General, a date or a time, or a section of literals alone, the text is a day and a month (Excel 16.0.20625,
/// docs/research/entry-formats-2026-12-22/existing2.tsv).
pub fn reads_fractions(code: &str) -> bool {
    use format::datetime::{DateTimeFormat, classify_datetime_format};
    let sections = format::format_sections(code);
    let first = sections.first().map_or("", String::as_str);
    let mut characters = first.chars();
    let mut placeholder = false;
    while let Some(character) = characters.next() {
        match character {
            '"' => while characters.next().is_some_and(|c| c != '"') {},
            '[' => while characters.next().is_some_and(|c| c != ']') {},
            '\\' | '_' | '*' => {
                characters.next();
            }
            '0' | '#' | '?' => placeholder = true,
            _ => {}
        }
    }
    placeholder && matches!(classify_datetime_format(first, '.'), DateTimeFormat::Other)
}

/// What a cell's number is when its entry is edited: a percentage, or a date or a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditedNumber {
    /// The number itself.
    Plain,
    /// The number times 100 with a percent sign.
    Percent,
    /// A date, a time or both, as the format shows them.
    DateTime { date: bool, time: bool },
}

/// How a number is edited in a cell of number format `code`: by the section that shows `number`, or the first one
/// where none is given.
pub fn edited_number(code: &str, number: Option<f64>) -> EditedNumber {
    use format::datetime::{DateTimeFormat, classify_datetime_format, shown_parts};
    let sections = format::format_sections(code);
    let shown_by = number.and_then(|number| cell_section(code, &crate::value::CalcValue::number(number)));
    let section = sections.get(shown_by.unwrap_or(0)).map_or("", String::as_str);
    // `[$-409]` names the language, `[$-F800]` and `[$-F400]` the region's long date and time.
    let section = match section.strip_prefix("[$-").and_then(|rest| rest.split_once(']')) {
        Some((_, rest)) => rest,
        None => section,
    };
    let mut characters = section.chars();
    let mut unquoted = String::new();
    while let Some(character) = characters.next() {
        match character {
            '"' => while characters.next().is_some_and(|c| c != '"') {},
            '[' => while characters.next().is_some_and(|c| c != ']') {},
            '\\' | '_' | '*' => {
                characters.next();
            }
            _ => unquoted.push(character),
        }
    }
    // `General%` is edited as a plain number, and so is a percent sign in quotes (Excel 16.0.20625).
    if unquoted.to_ascii_lowercase().contains("general") {
        return EditedNumber::Plain;
    }
    if matches!(classify_datetime_format(section, '.'), DateTimeFormat::DateTime | DateTimeFormat::NamedDateTime) {
        let (date, time) = shown_parts(section);
        return EditedNumber::DateTime { date, time };
    }
    // So is one in a fraction or a scientific format.
    if unquoted.contains('%') && !unquoted.contains(['/', 'E', 'e']) { EditedNumber::Percent } else { EditedNumber::Plain }
}

/// A number in Excel's General format under a locale profile, as a cell shows it.
pub use format::general as general_format;
pub use format::round_displayed_precision;

/// A cell's value as the cell shows it under a number format code, by TEXT's renderer (dc-09v).
pub use format::{
    CellFormatError, DEFAULT_PALETTE, FormatColor, cell_color, cell_section, cell_text, cell_text_localized, format_sections,
};
