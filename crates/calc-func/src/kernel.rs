//! What the kernels share: how a kernel stops (with a worksheet error, which is a computed result,
//! or with a fault, which is not), the arithmetic sites, which round under the call's
//! [`NumericMode`], and the rule for publishing a number result.

use crate::call::{EvalServices, FunctionFault};
use crate::catalogue::FunctionId;
use crate::coerce::{self, Numeric, Stop};
use crate::decimal::ExactDecimal;
use crate::locale::CalcEnvironment;
use crate::ported::excel_numeric;
use crate::value::{CalcValue, CoreRef, NumericMode, WorksheetErrorCode};
use crate::value_text;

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
}

impl<'m> Site<'m> {
    pub(crate) fn new(id: FunctionId, services: &EvalServices<'m>) -> Self {
        Site {
            id,
            mode: services.numeric_mode(),
            environment: services.environment(),
            number_separators: services.number_separators(),
        }
    }

    pub(crate) fn id(&self) -> FunctionId {
        self.id
    }

    /// The call's environment, when the caller supplied one.
    pub(crate) fn environment(&self) -> Option<&CalcEnvironment> {
        self.environment.as_ref()
    }

    pub(crate) fn number_separators(&self) -> Option<(&str, &str)> {
        self.environment()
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
        coerced.map_err(|stop| self.stop(stop, Some(index)))
    }

    /// Argument `index` read through worksheet number coercion. Text that reads as a number is
    /// converted to its nearest binary64 here, an arithmetic site: the conversion rounds.
    ///
    /// Text that coercion's plain decimal form does not decide (a date, a time, a fraction, a
    /// currency amount, grouped digits, a percentage) is read as
    /// VALUE reads it ([`crate::value_text`]) when the call's environment holds a locale profile,
    /// and refused as not modelled when it does not.
    pub(crate) fn number_argument(&self, index: usize, value: &CalcValue) -> Step<f64> {
        let numeric = match coerce::number(value) {
            Err(Stop::NotModelled) => {
                return match self.coerced_text(index, value)? {
                    Some(n) => Ok(n),
                    None => Err(self.not_modelled(Some(index))),
                };
            }
            other => self.argument(index, other)?,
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
            Some(decimal) => {
                self.rounding()?;
                self.argument(index, decimal.nearest())
            }
            None => self.number_argument(index, value),
        }
    }

    /// Text read as worksheet number coercion reads it (an operator, a number argument, an
    /// aggregate's value): as VALUE does, except that date or time text after a leading space is
    /// #VALUE! (Excel 16.0.20625.20142, dc-h8xb0: " 1/3"+0, ABS(" 12:30") and SUM(" 1/3") are
    /// #VALUE! and COUNT(" 1/3") is 0, while VALUE(" 1/3") is 46025; " 1 1/2", " 1%" and " R1"
    /// still read, and of dates only a day and a month name, [`value_text::spaced_date`]).
    pub(crate) fn coerced_text(&self, index: usize, value: &CalcValue) -> Step<Option<f64>> {
        let spaced = match value.core_ref() {
            CoreRef::Text(text) if text.utf16_code_units().first() == Some(&u16::from(b' ')) => {
                Some(value_text::spaced_date(&text.to_string_lossy()))
            }
            _ => None,
        };
        if spaced == Some(value_text::SpacedDate::NotModelled) {
            let Some(environment) = self.environment.as_ref() else {
                return Err(self.not_modelled(Some(index)));
            };
            let CoreRef::Text(text) = value.core_ref() else {
                return Err(self.not_modelled(Some(index)));
            };
            self.rounding()?;
            let text = text.to_string_lossy();
            return match value_text::shifted_spaced_date(&text, environment.date_system, environment.now) {
                Ok(number) => Ok(Some(number)),
                Err(value_text::Unread::Rejected) => Err(Exit::Error(WorksheetErrorCode::Value)),
                Err(value_text::Unread::NotModelled) => Err(self.not_modelled(Some(index))),
            };
        }
        match self.reading(index, value)? {
            Some(value_text::Reading::DateTime(_))
                if spaced.is_some_and(|spaced| spaced != value_text::SpacedDate::Reads) =>
            {
                Err(Exit::Error(WorksheetErrorCode::Value))
            }
            reading => Ok(reading.map(value_text::Reading::value)),
        }
    }

    /// Text read as VALUE reads it under the call's locale profile: `Some` number, #VALUE! when
    /// the grammar does not read it, `None` when the call has no profile, and the refusal of text
    /// whose reading is not modelled. Reading rounds once to binary64, an arithmetic site.
    pub(crate) fn read_text(&self, index: usize, value: &CalcValue) -> Step<Option<f64>> {
        Ok(self.reading(index, value)?.map(value_text::Reading::value))
    }

    /// [`Site::read_text`] keeping whether the text read as a number or as a date or time.
    fn reading(&self, index: usize, value: &CalcValue) -> Step<Option<value_text::Reading>> {
        let CoreRef::Text(text) = value.core_ref() else {
            return Ok(None);
        };
        if self.environment.as_ref().and_then(|env| env.profile.as_ref()).is_none()
            && self.number_separators().is_some_and(|(decimal, group)| {
                value_text::rejected_comma_number(text.utf16_code_units(), decimal, group)
                    || value_text::rejected_comparison_number(text.utf16_code_units(), decimal, group)
            })
        {
            return Err(Exit::Error(WorksheetErrorCode::Value));
        }
        let Some(environment) = self.environment.as_ref() else {
            return Ok(None);
        };
        let Some(profile) = environment.profile.as_ref() else {
            return Ok(None);
        };
        self.rounding()?;
        let context = value_text::ReadContext {
            profile,
            date_system: environment.date_system,
            now: environment.now,
        };
        match value_text::read(text.utf16_code_units(), &context) {
            Ok(reading) => Ok(Some(reading)),
            Err(value_text::Unread::Rejected) => Err(Exit::Error(WorksheetErrorCode::Value)),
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
        match self.mode {
            NumericMode::Fast => Ok(()),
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
