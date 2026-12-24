//! What the kernels share: how a kernel stops (with a worksheet error, which is a computed result,
//! or with a fault, which is not), the arithmetic sites, which round under the call's
//! [`NumericMode`], and the rule for publishing a number result.

use crate::call::{EvalServices, FunctionFault};
use crate::catalogue::FunctionId;
use crate::coerce::{self, Numeric, Stop};
use crate::decimal::ExactDecimal;
use crate::declared::uses;
use crate::locale::{CalcEnvironment, DateSystem};
use crate::ported::excel_numeric;
use crate::value::{CalcValue, CoreRef, NumericMode, WorksheetErrorCode};
use crate::value_text;
use calc_catalogue::ContextFacility;

/// Why a kernel stopped before its value.
#[derive(Debug)]
pub(crate) enum Exit {
    /// The call's result is this worksheet error.
    Error(WorksheetErrorCode),
    /// The call ends in this fault.
    Fault(FunctionFault),
}

/// A kernel's step: a value, or the reason it stopped.
pub(crate) type Step<T> = Result<T, Exit>;

/// One call's kernel context: the entry's ID, which its faults name, and the numeric mode its
/// arithmetic sites round under.
pub(crate) struct Site<'m> {
    id: FunctionId,
    mode: &'m NumericMode,
    environment: Option<CalcEnvironment>,
    number_separators: Option<(&'m str, &'m str)>,
    float_status: Option<&'m crate::FloatStatus>,
}

impl<'m> Site<'m> {
    pub(crate) fn new(id: FunctionId, services: &EvalServices<'m>) -> Self {
        let (environment, number_separators) = services.locale_for_site();
        Site {
            id,
            mode: services.numeric_mode(),
            environment,
            number_separators,
            float_status: services.float_status(),
        }
    }

    pub(crate) fn id(&self) -> FunctionId {
        self.id
    }

    /// The call's environment, when the caller supplied one.
    pub(crate) fn environment(&self) -> Option<&CalcEnvironment> {
        uses(ContextFacility::Environment);
        self.environment.as_ref()
    }

    pub(crate) fn number_separators(&self) -> Option<(&str, &str)> {
        uses(ContextFacility::NumberSeparators);
        self.environment
            .as_ref()
            .and_then(|e| e.profile.as_ref())
            .map(|p| (p.decimal_separator, p.thousands_separator))
            .or(self.number_separators)
    }

    /// The call's result from a kernel's last step: a worksheet error that stopped it is the
    /// value it computed.
    pub(crate) fn finish(step: Step<CalcValue>) -> Result<CalcValue, FunctionFault> {
        match step {
            Ok(value) => Ok(value),
            Err(Exit::Error(code)) => Ok(CalcValue::error(code)),
            Err(Exit::Fault(fault)) => Err(fault),
        }
    }

    /// The refusal of a call whose Excel result is not modelled; `argument` names the argument
    /// responsible when one is.
    pub(crate) fn not_modelled(&self, argument: Option<usize>) -> Exit {
        Exit::Fault(FunctionFault::NotImplemented {
            id: self.id,
            argument,
        })
    }

    /// A coercion's stop, attributed to `argument`.
    pub(crate) fn stop(&self, stop: Stop, argument: Option<usize>) -> Exit {
        match stop {
            Stop::Error(code) => Exit::Error(code),
            Stop::NotModelled => self.not_modelled(argument),
        }
    }

    /// Argument `index` as a coercion read it.
    pub(crate) fn argument<T>(&self, index: usize, coerced: Result<T, Stop>) -> Step<T> {
        coerced.map_err(|stop| match stop {
            Stop::Error(code) => self.unconverted(index, code),
            Stop::NotModelled => self.not_modelled(Some(index)),
        })
    }

    /// Argument `index` as the text an operator or a function reads: a number is written with the
    /// calculation's decimal separator, 1.5&"" being "1,5" where that is a comma (Excel 16.0.20625,
    /// docs/research/locale-regions-2026-12-23).
    pub(crate) fn text<'v>(&self, index: usize, value: &'v CalcValue) -> Step<std::borrow::Cow<'v, [u16]>> {
        let mut units = self.argument(index, crate::coerce::text(value))?;
        if matches!(value.core_ref(), CoreRef::Number(_)) {
            self.write_decimal(units.to_mut());
        }
        Ok(units)
    }

    /// A number's text, its point as the calculation's decimal separator.
    pub(crate) fn write_decimal(&self, units: &mut Vec<u16>) {
        let mark = self.number_separators().map_or(".", |(decimal, _)| decimal);
        if mark != "."
            && let Some(at) = units.iter().position(|&unit| unit == u16::from(b'.'))
        {
            units.splice(at..=at, mark.encode_utf16());
        }
    }

    /// What stands between arguments and, in an array constant, between columns: the region's list
    /// separator and a comma, or `;` and `\` where the comma is the decimal separator, whatever the list
    /// separator is (separators.tsv there; Switzerland's are `;` and `,`).
    pub(crate) fn list_marks(&self) -> (&str, &str) {
        if self.number_separators().is_some_and(|(decimal, _)| decimal == ",") {
            return (";", "\\");
        }
        let list = self.environment().and_then(|e| e.profile.as_ref()).map_or(",", |profile| profile.list_separator);
        (list, ",")
    }

    /// The stop of argument `index`'s conversion to what the function takes there, at `code`:
    /// Excel converts an argument before the function starts, so the call hands it on as an
    /// error it was given ([`crate::float_status::call`]).
    fn unconverted(&self, index: usize, code: WorksheetErrorCode) -> Exit {
        if let Some(status) = self.float_status {
            status.conversion_stopped(index, code);
        }
        Exit::Error(code)
    }

    /// Argument `index` read through worksheet number coercion. Text that reads as a number is
    /// converted to its nearest binary64 here, an arithmetic site: the conversion rounds.
    ///
    /// Text that coercion's plain decimal form does not decide (a date, a time, a fraction, a
    /// currency amount, grouped digits, a percentage), and plain decimal text whose point is not
    /// the host's decimal point ([`Self::point_is_decimal`]), is read as VALUE reads it
    /// ([`crate::value_text`]) under the call's locale profile, or under the host's separators
    /// alone when it has none, and refused as not modelled when it knows neither.
    pub(crate) fn number_argument(&self, index: usize, value: &CalcValue) -> Step<f64> {
        self.numeric_argument(index, value, self.plain_number(value))
    }

    /// Argument `index` read as [`Self::number_argument`] reads it, except that a number past
    /// Excel's largest converts, to its stored form (a NaN): Excel judges it only after it has
    /// read every argument, so an error or text in a later one decides the call.
    pub(crate) fn number_as_stored(&self, index: usize, value: &CalcValue) -> Step<f64> {
        match value.as_number() {
            Some(n) if value.is_excel_overflow() => Ok(n),
            _ => self.number_argument(index, value),
        }
    }

    /// Argument `index` read where a whole number is wanted: as [`Self::number_argument`] reads
    /// it, except that a number past Excel's largest is the most negative whole number
    /// ([`coerce::whole_number`]).
    pub(crate) fn whole_number_argument(&self, index: usize, value: &CalcValue) -> Step<f64> {
        self.numeric_argument(index, value, self.read_by_point(value, coerce::whole_number(value)))
    }

    /// The value as [`coerce::number`] reads it, under the call's decimal separator: the plain
    /// decimal form reads its `.` as the decimal point, which it is only where the separator is
    /// the point. Under another separator (de-DE's `,`, whose group mark is `.`) text holding a
    /// `.` is the locale reader's to decide (a group mark, a date's separator, or no number), so
    /// it is left to it as text the plain form does not decide ([`Stop::NotModelled`]). Text
    /// without a `.` (digits, a sign, an exponent) reads the same under every separator.
    pub(crate) fn plain_number(&self, value: &CalcValue) -> Result<Numeric, Stop> {
        self.read_by_point(value, coerce::number(value))
    }

    fn read_by_point(&self, value: &CalcValue, read: Result<Numeric, Stop>) -> Result<Numeric, Stop> {
        match (&read, value.core_ref()) {
            (Ok(Numeric::Decimal(_)), CoreRef::Text(text))
                if self.number_separators().is_some_and(|(decimal, _)| decimal != ".")
                    && text.utf16_code_units().contains(&u16::from(b'.')) =>
            {
                Err(Stop::NotModelled)
            }
            _ => read,
        }
    }

    fn numeric_argument(&self, index: usize, value: &CalcValue, read: Result<Numeric, Stop>) -> Step<f64> {
        let numeric = match read {
            // Text coercion's plain form does not decide, and plain decimal text whose point is
            // not the host's decimal point: both are read by the host's grammar.
            Err(Stop::NotModelled) => None,
            Ok(Numeric::Decimal(_)) if !self.point_is_decimal(value) => None,
            other => Some(self.argument(index, other)?),
        };
        let Some(numeric) = numeric else {
            return match self.coerced_text(index, value)? {
                Some(n) => Ok(n),
                None => Err(self.not_modelled(Some(index))),
            };
        };
        match numeric {
            Numeric::Number(n) => Ok(n),
            Numeric::Decimal(decimal) => {
                self.rounding()?;
                self.argument(index, decimal.nearest())
            }
        }
    }

    /// Argument `index` read as [`Self::number_argument`] reads it, except that plain decimal text
    /// longer than 255 UTF-16 units is read too ([`coerce::long_plain_decimal`]): a database
    /// function's criteria cell (dc-lglmn).
    pub(crate) fn unbounded_number_argument(&self, index: usize, value: &CalcValue) -> Step<f64> {
        match coerce::long_plain_decimal(value) {
            Some(decimal) if self.point_is_decimal(value) => {
                self.rounding()?;
                self.argument(index, decimal.nearest())
            }
            _ => self.number_argument(index, value),
        }
    }

    /// Whether plain decimal text reads as coercion's decimal form takes it ([`coerce::number`]):
    /// text without a point reads so under every setting, and a point is the decimal point where
    /// the host's decimal separator is one, or where the call knows no separators. Under a ","
    /// decimal, "1.234" is read by the host's grammar ([`Self::coerced_text`]): 1234 where "." is
    /// the group, #VALUE! where it is no separator.
    pub(crate) fn point_is_decimal(&self, value: &CalcValue) -> bool {
        let CoreRef::Text(text) = value.core_ref() else {
            return true;
        };
        !text.utf16_code_units().contains(&u16::from(b'.'))
            || self.number_separators().is_none_or(|(decimal, _)| decimal == ".")
    }

    /// Text read as worksheet number coercion reads it (an operator, a number argument, an
    /// aggregate's value): as VALUE does, except that a leading blank is a field of a date or a
    /// time ([`value_text::read_argument`]). VALUE(" 1/3") is 46025, " 1/3"+0 #VALUE!.
    pub(crate) fn coerced_text(&self, index: usize, value: &CalcValue) -> Step<Option<f64>> {
        Ok(self.reading(index, value)?.map(value_text::Reading::value))
    }

    /// Text read as an argument under the call's locale profile, or where it has none under the
    /// host's separators alone: `Some` number, #VALUE! when the grammar does not read it, `None`
    /// when the call knows neither, and the refusal of text whose reading is not modelled. Reading
    /// rounds once to binary64, an arithmetic site.
    fn reading(&self, index: usize, value: &CalcValue) -> Step<Option<value_text::Reading>> {
        let CoreRef::Text(text) = value.core_ref() else {
            return Ok(None);
        };
        // Without a profile no date is read, so no date system is needed.
        let (date_system, now) = self
            .environment()
            .map_or((DateSystem::System1900, None), |environment| (environment.date_system, environment.now));
        let context = match self.environment().and_then(|environment| environment.profile.as_ref()) {
            Some(profile) => value_text::ReadContext::new(profile, date_system, now),
            None => match self
                .number_separators
                .and_then(|(decimal, group)| value_text::ReadContext::separators(decimal, group, date_system, now))
            {
                Some(context) => context,
                None => return Ok(None),
            },
        };
        self.rounding()?;
        match value_text::read_argument(text.utf16_code_units(), &context) {
            Ok(reading) => Ok(Some(reading)),
            Err(value_text::Unread::Rejected) => Err(self.unconverted(index, WorksheetErrorCode::Value)),
            Err(value_text::Unread::NotModelled) => Err(self.not_modelled(Some(index))),
        }
    }

    /// Refuses the first array operand of an operator, or the first array argument of a function
    /// whose parameters take single values: either applied to an array lifts over its elements,
    /// which is not modelled. This comes before any operand's error, since a lifted result is an
    /// array even when an operand is an error.
    pub(crate) fn scalar_operands(&self, operands: &[CalcValue]) -> Step<()> {
        match operands
            .iter()
            .position(|operand| matches!(operand.core_ref(), CoreRef::Array(_)))
        {
            Some(index) => Err(self.not_modelled(Some(index))),
            None => Ok(()),
        }
    }

    /// Every arithmetic site rounds under the call's mode. Fast is Excel's arithmetic: binary64,
    /// round-to-nearest-even, and for the four basic operations the x87 double rounding Excel
    /// computes them with (the exact result rounded to a 64-bit significand, then to binary64;
    /// see [`Site::add`]). Exact has no implementation, so a site under it is refused.
    fn rounding(&self) -> Step<()> {
        uses(ContextFacility::NumericMode);
        match self.mode {
            NumericMode::Fast | NumericMode::Model(_) => Ok(()),
            NumericMode::Exact(_) => {
                Err(Exit::Fault(FunctionFault::ExactUnavailable { id: self.id }))
            }
        }
    }

    /// The arithmetic site of a kernel that computes in binary64 as a whole (the ported numeric
    /// kernels): it rounds under Fast and is refused under Exact, like every other site.
    pub(crate) fn binary64(&self) -> Step<()> {
        self.rounding()
    }

    /// `a + b` as Excel computes it: on the x87 unit at 64-bit precision, then stored to binary64,
    /// so a result within 1/4096 of a unit in the last place of a midpoint rounds to the even
    /// neighbour (dc-6qki). The four basic operations of the worksheet operators and of the
    /// aggregates that use these sites (SUM, PRODUCT, AVERAGE, SUMSQ and the others) round so;
    /// the catalogue oracle's sheet dc6qki_arith holds Excel's readings, each of which a single
    /// rounding misses.
    pub(crate) fn add(&self, a: f64, b: f64) -> Step<f64> {
        self.rounding()?;
        Ok(excel_numeric::excel_x87_add(a, b))
    }

    /// `a - b`, double rounded as [`Site::add`] is.
    pub(crate) fn subtract(&self, a: f64, b: f64) -> Step<f64> {
        self.rounding()?;
        Ok(excel_numeric::excel_x87_sub(a, b))
    }

    /// `a * b`, double rounded as [`Site::add`] is.
    pub(crate) fn multiply(&self, a: f64, b: f64) -> Step<f64> {
        self.rounding()?;
        Ok(excel_numeric::excel_x87_mul(a, b))
    }

    /// The binary64 nearest a decimal that a kernel computed exactly. The conversion rounds once;
    /// a decimal beyond binary64's range converts to an infinity, which the number rule publishes
    /// as #NUM!. A decimal that is not zero but lies at or below half the smallest subnormal
    /// would round to a zero: it is refused, as a subnormal result is, because Excel's handling of
    /// a result below the normal range is not modelled.
    pub(crate) fn nearest(&self, decimal: &ExactDecimal) -> Step<f64> {
        self.rounding()?;
        let nearest: f64 = decimal
            .text()
            .parse()
            .expect("an exact decimal reads as a binary64");
        if nearest == 0.0 && !decimal.coefficient.is_zero() {
            return Err(self.not_modelled(None));
        }
        Ok(nearest)
    }

    /// `a / b`, double rounded as [`Site::add`] is; #DIV/0! when `b` is 0, which needs no
    /// rounding.
    pub(crate) fn divide(&self, a: f64, b: f64) -> Step<f64> {
        if b == 0.0 {
            return Err(Exit::Error(WorksheetErrorCode::Div0));
        }
        self.rounding()?;
        Ok(excel_numeric::excel_x87_div(a, b))
    }

    /// A number result as the worksheet holds it. A result that is not finite (an overflow) is
    /// #NUM!. Zero is +0 whatever its sign: a worksheet number carries no negative zero. A
    /// subnormal result is refused, because Excel's handling of one is not modelled.
    pub(crate) fn number(&self, x: f64) -> Step<CalcValue> {
        if !x.is_finite() {
            Err(Exit::Error(WorksheetErrorCode::Num))
        } else if x == 0.0 {
            Ok(CalcValue::number(0.0))
        } else if x.is_subnormal() {
            Err(self.not_modelled(None))
        } else {
            Ok(CalcValue::number(x))
        }
    }
}
