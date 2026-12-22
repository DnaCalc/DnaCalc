//! Excel's floating-point status (Excel 16.0.20625, sweep280 lookup r9 DBX1-DBX6, r10 S1-S5, SC,
//! P1, P2, F1, F2 and r11 C1, C2, T1-T6, R1: about 1,900 answers).
//!
//! A formula's evaluation has a status, and so does each D function's call, whose criteria work
//! in it. Each starts clear: a formula's status reaches no other formula, and a D function's call
//! starts clear in a formula whose status is raised. Testing whether a value holds raises it when
//! the value is Excel's number past the largest ([`CalcValue::is_excel_overflow`]): IF's and IFS's
//! test of a condition, LINEST's, LOGEST's, TREND's and GROWTH's test of const and stats, and in a
//! D function's call its test of each criterion's result; so do the
//! negation of that number and its text by `&` (`-x`, `x&""`). Comparing it, reading it, and
//! arithmetic on it do not raise it.
//!
//! Every operation then meets the status in one of three ways, each a fact of the operation and of
//! the place: it is passed over; the operation clears it as it starts, before a LAMBDA it calls
//! runs, and again as it ends; or the operation is checked after it works, and a raised status
//! makes its result #NUM! (an error it gives stays that error) and is lowered. The two places do
//! not meet it alike, and Excel shows the place, not what runs between the operations, decides: in
//! one record's criterion, raised and met in the same formula, the criterion's table holds
//! (r11 C1), and in a formula the formula's table holds within a LAMBDA, MAP, LET, SUMPRODUCT, an
//! array IF or a lifted call (r11 C2, T6). In a criterion the numeric functions are checked
//! (`SIGN`, `DEGREES`, the distributions, the financial functions, MAX, AVERAGE), most text and
//! lookup functions clear it, and the IS functions pass it over; in a formula the list statistics
//! (MAX, MIN, AVERAGE, STDEV, SUMIF ...) and the IS functions clear it, and the distributions, the
//! financial functions and most text and lookup functions pass it over. In a criterion MOD clears
//! it only when it divides, its number's size above the divisor's (`MOD(5,3)` clears it,
//! `MOD(2,3)` and `MOD(3,3)` are checked); in a formula MOD passes it over. A formula's status
//! still raised at its end changes nothing (`=IF($Z$1,1,2)` is 2); a D function's call's makes
//! the result #NUM!, unless the result was decided before any arithmetic
//! ([`crate::catalogue::database`]). In a formula DSUM clears the formula's status and the other
//! D functions pass it over (r11 R1).
//!
//! So `=IF($Z$1,1,2)*0+ROUND(5,0)` is #NUM! where Z1 holds the number, `=IF($Z$1,1,2)*0+PI()*0+
//! ROUND(5,0)` is 5, and `=IF(A2>2,ROUND(8E+307*2,-308),TRUE)` as a criterion over four records
//! (K 1..4) raises the D call's status at record 3, whose ROUND gives the number, and record 4's
//! ROUND, worked out while it is raised, is #NUM! and lowers it: DSUM gives the sum of records 1
//! and 2; over three records it is #NUM!.
//!
//! An operation that was not measured in the place is refused while the status is raised there.

use crate::call::{EvalServices, FunctionFault};
use crate::catalogue::{CatalogueEntry, FunctionId};
use crate::kernel::{Exit, Step};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};
use std::cell::Cell;

/// Where a status belongs: one formula's evaluation, or one D function's call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Formula,
    Criterion,
}

/// A floating-point status: whether a test of Excel's number past the largest has raised it since
/// an operation last lowered it, and the place it belongs to.
#[derive(Debug)]
pub struct FloatStatus {
    raised: Cell<bool>,
    place: Place,
    /// The argument whose conversion to what the function takes there last stopped, with the
    /// error it stopped at ([`call`]).
    unconverted: Cell<Option<(usize, WorksheetErrorCode)>>,
}

impl Default for FloatStatus {
    fn default() -> Self {
        Self::formula()
    }
}

impl FloatStatus {
    /// A clear status, as a formula's evaluation starts.
    pub fn formula() -> Self {
        Self { raised: Cell::new(false), place: Place::Formula, unconverted: Cell::new(None) }
    }

    /// A clear status, as a D function's call starts; its criteria work in it.
    pub fn criterion() -> Self {
        Self { raised: Cell::new(false), place: Place::Criterion, unconverted: Cell::new(None) }
    }

    /// Raises the status.
    pub fn raise(&self) {
        self.raised.set(true);
    }

    /// Lowers the status and says whether it was raised.
    pub fn take(&self) -> bool {
        self.raised.replace(false)
    }

    /// Whether the status is raised.
    pub fn is_raised(&self) -> bool {
        self.raised.get()
    }

    /// Notes that converting argument `index` to the number, text or logical the function takes
    /// there stopped at `code` ([`call`]).
    pub(crate) fn conversion_stopped(&self, index: usize, code: WorksheetErrorCode) {
        self.unconverted.set(Some((index, code)));
    }

    /// The operations that pass it over, clear it and are checked, in its place.
    fn table(&self) -> [&'static [&'static str]; 3] {
        match self.place {
            Place::Formula => [FORMULA_PASSES, FORMULA_CLEARS, FORMULA_CHECKS],
            Place::Criterion => [CRITERION_PASSES, CRITERION_CLEARS, CRITERION_CHECKS],
        }
    }
}

/// Raises the status `services` work in when `value` is Excel's number past the largest: a test
/// of whether it holds, its negation or its text.
pub(crate) fn tested(services: &EvalServices<'_>, value: &CalcValue) {
    if value.is_excel_overflow()
        && let Some(status) = services.float_status()
    {
        status.raise();
    }
}

/// Lowers a D function's call's status, leaving a formula's: MOD's division there.
pub(crate) fn lowered_in_criterion(services: &EvalServices<'_>) {
    if let Some(status) = services.float_status().filter(|status| status.place == Place::Criterion) {
        status.take();
    }
}

/// `x^y` with the `exponent` it read (`None` when an operand stopped it) and its `result`: the
/// operator meets the status by its exponent, alike in a formula and in a criterion. An exponent
/// of 2 passes it over, a negative one has met it already ([`negative_power`]), and any other is
/// checked (Excel 16.0.20625, sweep280 lookup r11 P3, P4: while it is raised `3^2`, `0^2`,
/// `(-2)^2` and `2^(1+1)` pass it over, `2^1`, `2^3`, `3^0`, `1^5`, `4^0.5` and `2^2.0000001` are
/// #NUM!; inside a criterion `7^2` passes it and `2^4` is checked).
pub(crate) fn raised_to(
    services: &EvalServices<'_>,
    exponent: Option<f64>,
    result: Result<CalcValue, FunctionFault>,
) -> Result<CalcValue, FunctionFault> {
    match services.float_status().filter(|status| status.is_raised()) {
        Some(status) if !exponent.is_some_and(|y| y < 0.0 || y == 2.0) => checked(status, result),
        _ => result,
    }
}

/// A negative power `value` (`x^y` with `y` below 0; POWER's only in a criterion, where POWER is
/// numeric): while the status is raised it lowers it and the power is 0, the #DIV/0! of a power of
/// 0 too; the #NUM! of a negative base's fractional root stays (Excel 16.0.20625, sweep280 lookup
/// r11 P5-P7: while it is raised `3^-1`, `0.5^-1`, `2^-0.5`, `(-8)^-3`, `0^-1` and `1E-300^-2`
/// are 0, `(-0.5)^-0.5` #NUM!, `2^-1+2^-1` 0.5, `{2,4}^-1` {0,0.25}; inside a criterion
/// `POWER(2,-1)` and `POWER(0,-1)` are 0; in a formula `POWER(2,-1)` is 0.5 and passes it over).
pub(crate) fn negative_power(services: &EvalServices<'_>, operator: bool, value: Step<CalcValue>) -> Step<CalcValue> {
    let Some(status) = services
        .float_status()
        .filter(|status| status.is_raised() && (operator || status.place == Place::Criterion))
    else {
        return value;
    };
    status.take();
    match value {
        Err(Exit::Error(WorksheetErrorCode::Num)) => value,
        Err(Exit::Fault(fault)) => Err(Exit::Fault(fault)),
        _ => Ok(CalcValue::number(0.0)),
    }
}

/// A checked operation's `result` while `status` is raised: #NUM! unless it is an error already,
/// and the status lowered.
fn checked(status: &FloatStatus, result: Result<CalcValue, FunctionFault>) -> Result<CalcValue, FunctionFault> {
    status.take();
    result.map(|value| match value.core_ref() {
        CoreRef::Error(_) if value.callable_value().is_none() => value,
        _ => CalcValue::error(WorksheetErrorCode::Num),
    })
}

/// The call of the eager `entry` given `arguments`, `kernel` working it out, as it meets the
/// status ([`starting`], then [`met`]), unless the call hands an error on before it starts.
///
/// In a formula a function hands on, before it starts, the error it is given as the value of a
/// required argument or of any argument of its repeated list: it neither clears the status nor is
/// checked, and passes it over (Excel 16.0.20625, cfr2 fx-fn-avt-5, the formula
/// `=IF(J1,1,2)*0+IFERROR((f="")*0,10)+IFERROR(ROUND(5,0)*0,1)` with J1 past the largest and K1
/// #N/A: 11 with f `MAX(#N/A,1)` and, cfr2 B17-aggregate, `MAX(1,#N/A)`,
/// `LEFT(#N/A,1)`, `RIGHT(K1)`, `MID(#N/A,1,1)`, `LEN(#N/A)`, `UNICODE(#N/A)`, `EXACT(#N/A,"a")`,
/// `ROMAN(#N/A)`, `CONCAT(#N/A)`, `TEXTJOIN(",",TRUE,#N/A)`, `NOT(#N/A)`, `AND(#N/A)`,
/// `DATEVALUE(#N/A)`, `COT(#N/A)`, `REPT("a",#N/A)` and `REPT(K1,1)`, and with the checked
/// `ROUND(#N/A,0)` and `ABS(K1)`). An error it is given elsewhere it reads itself, and the call
/// meets the status as it always does (10): in an optional argument that does not repeat
/// (`LEFT("a",#N/A)`), in a
/// reference (`MAX(K1:K2)`, `CONCAT("a",K1:K2)`), or to a ToolPak function, which reads its
/// arguments in its own order ([`calc_catalogue::arguments::toolpak`]; `GCD(#N/A)`). Text given
/// there that does not convert to what the function takes is converted before it starts too, so
/// its #VALUE! is handed on alike (11 with f `REPT("a","x")`, fx-fn-avt-5), where text that
/// converts reaches the function (0 with `REPT("ab","3")`, fx-fn-avt-4) and a value it converts
/// but then refuses is its own answer (10 with `REPT("a",-1)`). A function
/// that reads an error as a value answers it and meets the status (0: `COUNT(#N/A)`,
/// `TYPE(#N/A)`, `ISERROR(#N/A)`, `ISNUMBER(K1)`), so the call hands the error on where the kernel's
/// answer is that error. Inside a D function's criterion the call meets it even so
/// (sweep280 lookup r10 F1: `ERROR.TYPE(ROUND(#N/A,0))` lowers it there).
pub(crate) fn call<'m>(
    entry: &CatalogueEntry,
    services: &mut EvalServices<'m>,
    arguments: &[CalcValue],
    kernel: impl FnOnce(&mut EvalServices<'m>) -> Result<CalcValue, FunctionFault>,
) -> Result<CalcValue, FunctionFault> {
    let begun = begin(entry, services, arguments);
    let result = kernel(services);
    end(entry, services, arguments, begun, result)
}

/// The distributions with a cumulative argument, and its place: its test raises the status when it
/// is Excel's number past the largest, whatever the other arguments are, an error or text before it
/// too (Excel 16.0.20625.20232, dc-51lkt, A1 past the largest, A3 #N/A, A5 text: `=POISSON.DIST(1,2,A1)*0+
/// IFERROR(ROUND(5,0)*0,1)` is 1, as is `=IFERROR(f*0,0)+IFERROR(ROUND(5,0)*0,1)` with f
/// `POISSON.DIST(-1,2,A1)`, `POISSON.DIST(A3,2,A1)` or `NORM.DIST(A5,2,3,A1)`; 80 calls of the 20
/// functions and 20 that fail). In a D function's criterion the call is then checked: over three
/// records `POISSON.DIST(K,2,A1)>0` holds for none and `ISERROR(NORM.DIST(K,2,3,A1))` for each.
const CUMULATIVE: &[(&str, usize)] = &[
    ("BETA.DIST", 3), ("BINOM.DIST", 3), ("BINOMDIST", 3), ("CHISQ.DIST", 2), ("EXPON.DIST", 2),
    ("EXPONDIST", 2), ("F.DIST", 3), ("GAMMA.DIST", 3), ("GAMMADIST", 3), ("HYPGEOM.DIST", 4),
    ("LOGNORM.DIST", 3), ("NEGBINOM.DIST", 3), ("NORM.DIST", 3), ("NORM.S.DIST", 1), ("NORMDIST", 3),
    ("POISSON", 2), ("POISSON.DIST", 2), ("T.DIST", 2), ("WEIBULL", 3), ("WEIBULL.DIST", 3),
];

/// How the call of `entry` met the status as it started ([`begin`]), kept until it ends
/// ([`end`]): the error it handed on, or whether it met the status raised in a formula.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Begun {
    handed_on: Option<WorksheetErrorCode>,
    raised: bool,
}

/// The call of `entry` given `arguments` as it starts ([`call`]): it hands on the error it was
/// given, or it starts ([`starting`]). An eager call and a resumable one (GROUPBY, MAP, SEQUENCE
/// ...), which works out its answer over several slices, start alike.
pub(crate) fn begin(entry: &CatalogueEntry, services: &EvalServices<'_>, arguments: &[CalcValue]) -> Begun {
    let handed_on = handed_on(entry, services, arguments);
    let mut raised = false;
    if handed_on.is_none() {
        if let Some(status) = services
            .float_status()
            .filter(|status| status.is_raised() && status.place == Place::Formula)
        {
            status.unconverted.set(None);
            raised = true;
        }
        starting(entry.spelling, services);
    }
    if let Ok(at) = CUMULATIVE.binary_search_by(|(name, _)| (*name).cmp(entry.spelling))
        && let Some(cumulative) = arguments.get(CUMULATIVE[at].1)
    {
        tested(services, cumulative);
    }
    Begun { handed_on, raised }
}

/// The call of `entry` given `arguments`, begun as `begun`, as it ends with `result` ([`call`]):
/// a call that handed an error on passes the status over when its answer is that error, and every
/// other call meets it ([`met`]), unless it handed on the error of a conversion ([`unconverted`]).
pub(crate) fn end(
    entry: &CatalogueEntry,
    services: &EvalServices<'_>,
    arguments: &[CalcValue],
    begun: Begun,
    result: Result<CalcValue, FunctionFault>,
) -> Result<CalcValue, FunctionFault> {
    if let Some(code) = begun.handed_on {
        return match &result {
            Ok(value) if value.callable_value().is_some() || value.as_error() != Some(code) => {
                met(entry.id, entry.spelling, services, result)
            }
            _ => result,
        };
    }
    if begun.raised
        && let Some(status) = services.float_status()
        && unconverted(entry, status, arguments, &result)
    {
        status.raise();
        return result;
    }
    met(entry.id, entry.spelling, services, result)
}

/// The error the call of `entry` given `arguments` hands on before it starts in a formula whose
/// status is raised: the first error given as the value of an argument it reads before it starts
/// ([`read_first`], [`call`]).
fn handed_on(entry: &CatalogueEntry, services: &EvalServices<'_>, arguments: &[CalcValue]) -> Option<WorksheetErrorCode> {
    services
        .float_status()
        .filter(|status| status.is_raised() && status.place == Place::Formula)?;
    arguments.iter().enumerate().find_map(|(index, value)| match value.core_ref() {
        CoreRef::Error(code) if value.callable_value().is_none() && read_first(entry, index) => Some(code),
        _ => None,
    })
}

/// Whether the call of `entry`, which gave `result`, handed on before it starts the error it met
/// converting text given as an argument ([`call`]): the conversion `status` noted stopped at an
/// argument the call reads first ([`read_first`]), given as text, and its error is the result.
fn unconverted(
    entry: &CatalogueEntry,
    status: &FloatStatus,
    arguments: &[CalcValue],
    result: &Result<CalcValue, FunctionFault>,
) -> bool {
    let Some((index, code)) = status.unconverted.take() else {
        return false;
    };
    read_first(entry, index)
        && arguments.get(index).is_some_and(|value| value.as_text().is_some())
        && matches!(result, Ok(value) if value.callable_value().is_none() && value.as_error() == Some(code))
}

/// Whether `entry` reads argument `index` before it starts: a required argument, or one of the
/// repeated list ([`CatalogueEntry::repeats`]), of a function that is not the ToolPak's ([`call`]).
fn read_first(entry: &CatalogueEntry, index: usize) -> bool {
    !calc_catalogue::arguments::toolpak(entry.spelling) && (index < entry.arity.min || entry.repeats(index))
}

/// The call of `spelling` as it starts: an operation that clears the status clears it before it
/// works, so a LAMBDA it calls meets a clear status (sweep280 lookup r10 F1:
/// `ISERROR(MAP(4,LAMBDA(v,SQRT(v))))` is FALSE while a criterion's is raised; r11 T6:
/// `=IF($Z$1,1,2)*0+SUM(MAP({1},LAMBDA(v,IFERROR(ROUND(5,0)*0,1))))` is 0).
///
/// GROUPBY and PIVOTBY clear it before each LAMBDA they call instead ([`calling_lambda`]), and the
/// reciprocal functions as they take their reciprocal ([`reciprocal_is_zero`]).
pub(crate) fn starting(spelling: &str, services: &EvalServices<'_>) {
    if let Some(status) = services.float_status().filter(|status| status.is_raised())
        && status.table()[1].binary_search(&spelling).is_ok()
        && CLEARED_PER_LAMBDA.binary_search(&spelling).is_err()
        && RECIPROCAL_FORMS.binary_search(&spelling).is_err()
    {
        status.take();
    }
}

/// The functions worked out through one reciprocal: COT of TAN, CSC of SIN, SEC of COS, CSCH of
/// SINH, SECH of COSH, COTH of TANH, and TANH as SINH/COSH of |x| given x's sign, both
/// e^|x| -+ e^-|x| with e^-|x| the reciprocal, so that with it 0 TANH is sign(x) (the kernel,
/// `tanh_kernel` in ported/tanh.rs, is that ratio). TANH's reciprocal comes first and lowers the
/// status, so COTH is then 1/sign(x).
/// They clear the status in both places, not as they start but as they take that reciprocal
/// ([`reciprocal_is_zero`]), and again as they end.
const RECIPROCAL_FORMS: &[&str] = &["COT", "COTH", "CSC", "CSCH", "SEC", "SECH", "TANH"];

/// A reciprocal function's reciprocal ([`RECIPROCAL_FORMS`]), taken once its argument is read and,
/// for the circular three, inside their argument limit: whether it is 0 because the status is
/// raised, which it lowers. So, as a negative power is 0 while it is raised ([`negative_power`]),
/// the function is its form with that reciprocal 0, in a formula and in a criterion alike: COT, CSC,
/// SEC, CSCH and SECH are 0, COTH the sign of its argument (1 for 0, 0 for Excel's overflow number,
/// a subnormal's sign too) and TANH the sign of its argument (1 for 0), also where the
/// divisor is 0 (Excel 16.0.20625, cfr2 fx-fn-99s-2, J1 past the largest: `=IF(J1,1,2)*0+COT(0)` is 0, alike `COT(1)`, `COT(-1)`,
/// `CSC(0)`, `CSC(1)`, `SEC(0)`, `SEC(1)`, `CSCH(0)`, `CSCH(1)` and `SECH(1)`, `COTH(0)`,
/// `COTH(1)`, `TANH(0)`, `TANH(0.5)` and `TANH(1)` are 1, in fx-fn-nfx7-1 and fx-fn-99s-3
/// `TANH(-0.5)`, `TANH(-1)` and `TANH(-30)` -1, in fx-fn-99s-3 and fx-fn-nfx7-3 `COTH(-0.5)`,
/// `COTH(-1)`, `COTH(-30)` and `COTH(-1E-300)` -1 and `COTH(J1)` 0, `COT(1)+COT(1)` is COT(1), `COT({0,1})`
/// {0,COT(1)}; with f `COT(0)`, `CSC(0)`, `CSCH(0)` or `COTH(0)`, and in fx-fn-avt-5 `COT(0)`, the formula
/// `=IF(J1,1,2)*0+IFERROR((f="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 0, and with `COT(134217728)`,
/// `COT(J1)` or `COT(1E+300)`, #NUM! by the limit, 10; in a criterion raised by an earlier record
/// `COT(0)=0`, `COT(1)=0` and `CSC(1)=0` hold, and `ISERROR(CSC(0))` does not). `COT(PI()/4)` is 1
/// because PI clears it first.
pub(crate) fn reciprocal_is_zero(services: &EvalServices<'_>) -> bool {
    services.float_status().is_some_and(FloatStatus::take)
}

/// The operations that clear the status before each LAMBDA they call, not as they start, and
/// again as they end: a function they are given by its name meets the status as its own call does
/// (Excel 16.0.20625, cfr2 fx-fn-d2z-8, while a formula's status is raised:
/// `GROUPBY(E2:E7,I2:I7,SUM,0,0)` over East 10, 20, 30 and West 40, 50, 60 is #NUM!;150, the first
/// SUM checked, where with `LAMBDA(x,SUM(x))` or `LAMBDA(x,ROUND(SUM(x),0))` it is 60;150 and
/// PIVOTBY's every cell is its sum; with `LAMBDA(x,5)`, which calls no function, and with a GROUPBY
/// or PIVOTBY that is #VALUE! before it calls one, the status is clear after it).
const CLEARED_PER_LAMBDA: &[&str] = &["GROUPBY", "PIVOTBY"];

/// A LAMBDA called by GROUPBY or PIVOTBY ([`CLEARED_PER_LAMBDA`]): the status is lowered before it
/// runs, in either place.
pub(crate) fn calling_lambda(services: &EvalServices<'_>) {
    if let Some(status) = services.float_status() {
        status.take();
    }
}

/// The call of `spelling` (the entry `id`) that gave `result`, after it meets the status. An
/// operation that clears it clears it again as it ends (its own work may have raised it:
/// `LEN($Z$1)` leaves it clear where `$Z$1&""` raises it). A checked one lowers it, and its result
/// is #NUM! unless it is an error already (r10 F1: `ERROR.TYPE(ROUND(#N/A,0))` is 7 and
/// `ERROR.TYPE(1/0)` 2 while a criterion's is raised, and it is lowered after either).
pub(crate) fn met(
    id: FunctionId,
    spelling: &str,
    services: &EvalServices<'_>,
    result: Result<CalcValue, FunctionFault>,
) -> Result<CalcValue, FunctionFault> {
    let Some(status) = services.float_status().filter(|status| status.is_raised()) else {
        return result;
    };
    let [passes, clears, checks] = status.table();
    let known = |names: &[&str]| names.binary_search(&spelling).is_ok();
    if known(passes) {
        result
    } else if known(clears) {
        status.take();
        result
    } else if known(checks) {
        checked(status, result)
    } else {
        Err(FunctionFault::NotImplemented { id, argument: None })
    }
}

// Each operation as Excel showed it inside a criterion, given after record 1's criterion raised the
// status: `=IF(A2=1,ROUND(8E+307*2,-308),IF(A2=2,ISERROR(f),ISERROR(ROUND(1,0))))` over three
// records is 3 when f is checked, 0 when it clears, 5 when it is passed over (sweep280 lookup r10
// S1-S5, kept as lookup-r10-s1 .. -s5). The CUBE functions over a connection the workbook does
// not hold are #N/A and lower it: with f `CUBEVALUE("bad","m")`, `CUBEMEMBER("bad","m")`,
// `CUBESET("bad","s")`, `CUBERANKEDMEMBER("bad","s",1)`, `CUBEMEMBERPROPERTY("bad","m","p")` or
// `CUBEKPIMEMBER("bad","k",1)` DSUM gives record 2's alone (cfr2 fx-fn-9zd-2 0002-0007), and
// CUBESETCOUNT does likewise (cfr2 fx-fn-ymf-1: `=DSUM(A1:B4,"V",D1:D2)` and `F1:F2`, both
// FunctionId(324.4), are 2); as in a formula, an error result cannot tell clearing from being
// checked, and they stand with the clearing lookup functions. MUNIT, EXPAND, WRAPROWS
// and WRAPCOLS clear it: with f `MUNIT(1)`, `MUNIT(2)`, `EXPAND({5},1,1)`, `WRAPROWS({5},1)` or
// `WRAPCOLS({5},1)` DSUM gives 0, and with f `MUNIT(0)`, #VALUE!, record 2's alone (cfr2
// fx-fn-i71-2, fx-fn-82e-3).
// SEQUENCE clears it as MUNIT does: with f `SEQUENCE(1,1)` or `SEQUENCE(2,2,1,1)` DSUM gives 0, and
// with f `SEQUENCE(0)`, #CALC!, or `SEQUENCE(1,1,#N/A)`, #N/A, record 2's alone: given an error it
// still lowers it (cfr2 fx-fn-s0q-4).
// GETPIVOTDATA lowers it: in a workbook with no pivot table, with f `GETPIVOTDATA("Sales",$Z$1)` or
// `GETPIVOTDATA($Z$1,"Sales")`, #REF!, DSUM gives record 2's alone (cfr2 fx-fn-ml6-2 0003, 0004);
// an error result cannot tell clearing from being checked, and it stands with the clearing lookup
// functions.
// GROUPBY and PIVOTBY clear it: with f `@GROUPBY({"a";"b"},{1;2},LAMBDA(x,5),0,0)` or
// `@PIVOTBY({"a";"b"},{"p";"q"},{1;2},LAMBDA(x,5),0,0,,0)` DSUM gives 0, and with f
// `@GROUPBY({"a";"b"},{1;2},LAMBDA(x,5),0,0,,{1;2;3})`, #VALUE!, record 2's alone, where ISERROR's
// f gives 4, LEN's 0 and SQRT's 2 (cfr2 fx-fn-d2z-7). LAMBDA(x,5) calls no function, so the answer
// is GROUPBY's own, the LAMBDA's call lowering it before it runs ([`CLEARED_PER_LAMBDA`]), and the
// #VALUE! GROUPBY gives before it calls one shows it clears it as it ends.
const CRITERION_PASSES: &[&str] = &[
    "%", "&", "*", "+", "-", "<", "<=", "<>", "=", ">", ">=", "CELL", "CHOOSE", "ERROR.TYPE",
    "HYPERLINK", "IF", "IFERROR", "IFNA", "IFS", "INDIRECT", "INFO", "ISBLANK", "ISERR", "ISERROR",
    "ISLOGICAL", "ISNA", "ISNONTEXT", "ISNUMBER", "ISREF", "ISTEXT", "SWITCH", "^",
];

const CRITERION_CLEARS: &[&str] = &[
    "ACCRINTM", "ADDRESS", "AND", "ARABIC", "AREAS", "ARRAYTOTEXT", "ASC", "BAHTTEXT", "BETA.INV",
    "BETAINV", "BITAND", "BITLSHIFT", "BITOR", "BITRSHIFT", "BITXOR", "BYCOL", "BYROW", "CHAR",
    "CHOOSECOLS", "CHOOSEROWS", "CLEAN", "CODE", "COLUMN", "COLUMNS", "COMPLEX", "CONCAT",
    "CONCATENATE", "CONFIDENCE.T", "CONVERT", "COT", "COTH", "COUNT", "COUNTA", "COUPDAYBS",
    "COUPDAYS", "COUPDAYSNC", "COUPNCD", "COUPPCD", "CSC", "CSCH", "CUBEKPIMEMBER",
    "CUBEMEMBER", "CUBEMEMBERPROPERTY", "CUBERANKEDMEMBER", "CUBESET", "CUBESETCOUNT", "CUBEVALUE", "DATEVALUE",
    "DAYS", "DB", "DBCS", "DELTA", "DOLLAR", "DROP", "DURATION", "ENCODEURL", "EXACT", "EXPAND",
    "F.INV", "F.INV.RT",
    "FALSE", "FILTER", "FILTERXML", "FIND", "FINDB", "FINV", "FIXED", "FORECAST.ETS",
    "FORECAST.ETS.CONFINT", "FORECAST.ETS.SEASONALITY", "FORECAST.ETS.STAT", "FORMULATEXT",
    "FVSCHEDULE", "GCD", "GESTEP", "GETPIVOTDATA", "GROUPBY", "HLOOKUP", "HSTACK", "IMABS", "IMAGINARY", "IMCONJUGATE",
    "IMEXP", "IMREAL", "IMSUB", "INDEX", "ISEVEN", "ISFORMULA", "ISODD", "ISOMITTED", "LEFT",
    "LEFTB", "LEN", "LENB", "LINEST", "LOOKUP", "LOWER", "MAP", "MATCH", "MDURATION", "MID", "MIDB", "MUNIT",
    "N", "NETWORKDAYS", "NETWORKDAYS.INTL", "NOT", "NUMBERVALUE", "OFFSET", "OR", "PERCENTOF",
    "PIVOTBY", "PROPER", "RAND", "REDUCE", "REGEXEXTRACT", "REGEXREPLACE", "REGEXTEST", "REPLACE", "REPLACEB",
    "REPT", "RIGHT", "RIGHTB", "ROMAN", "ROW", "ROWS", "SCAN", "SEARCH", "SEARCHB", "SEC", "SECH",
    "SEQUENCE", "SHEET", "SHEETS", "SORT", "SORTBY", "SUBSTITUTE", "T", "T.INV.2T", "TAKE", "TANH", "TEXT",
    "TEXTAFTER", "TEXTBEFORE", "TEXTJOIN", "TEXTSPLIT", "TIMEVALUE", "TINV", "TOCOL", "TOROW",
    "TRANSPOSE", "TREND", "TRIM", "TRIMRANGE", "TRUE", "TYPE", "UNICHAR", "UNICODE", "UNIQUE",
    "UPPER", "USDOLLAR", "VALUE", "VALUETOTEXT", "VLOOKUP", "VSTACK", "WORKDAY", "WORKDAY.INTL",
    "WRAPCOLS", "WRAPROWS", "XLOOKUP", "XMATCH", "XOR",
];

const CRITERION_CHECKS: &[&str] = &[
    "/", "ABS", "ACCRINT", "ACOS", "ACOSH", "ACOT", "ACOTH", "AGGREGATE", "AMORDEGRC", "AMORLINC",
    "ASIN", "ASINH", "ATAN", "ATAN2", "ATANH", "AVEDEV", "AVERAGE", "AVERAGEA", "AVERAGEIF",
    "AVERAGEIFS", "BASE", "BESSELI", "BESSELJ", "BESSELK", "BESSELY", "BETA.DIST", "BETADIST",
    "BIN2DEC", "BIN2HEX", "BIN2OCT", "BINOM.DIST", "BINOM.DIST.RANGE", "BINOM.INV", "BINOMDIST",
    "CEILING", "CEILING.MATH", "CEILING.PRECISE", "CHIDIST", "CHIINV", "CHISQ.DIST",
    "CHISQ.DIST.RT", "CHISQ.INV", "CHISQ.INV.RT", "CHISQ.TEST", "CHITEST", "COMBIN", "COMBINA",
    "CONFIDENCE", "CONFIDENCE.NORM", "CORREL", "COS", "COSH", "COUNTBLANK", "COUNTIF", "COUNTIFS",
    "COUPNUM", "COVAR", "COVARIANCE.P", "COVARIANCE.S", "CRITBINOM", "CUMIPMT", "CUMPRINC", "DATE",
    "DATEDIF", "DAY", "DAYS360", "DDB", "DEC2BIN", "DEC2HEX", "DEC2OCT", "DECIMAL", "DEGREES",
    "DEVSQ", "DISC", "DOLLARDE", "DOLLARFR", "ECMA.CEILING", "EDATE", "EFFECT", "EOMONTH", "ERF",
    "ERF.PRECISE", "ERFC", "ERFC.PRECISE", "EVEN", "EXP", "EXPON.DIST", "EXPONDIST", "F.DIST",
    "F.DIST.RT", "F.TEST", "FACT", "FACTDOUBLE", "FDIST", "FISHER", "FISHERINV", "FLOOR",
    "FLOOR.MATH", "FLOOR.PRECISE", "FORECAST", "FORECAST.LINEAR", "FREQUENCY", "FTEST", "FV",
    "GAMMA", "GAMMA.DIST", "GAMMA.INV", "GAMMADIST", "GAMMAINV", "GAMMALN", "GAMMALN.PRECISE",
    "GAUSS", "GEOMEAN", "GROWTH", "HARMEAN", "HEX2BIN", "HEX2DEC", "HEX2OCT", "HOUR",
    "HYPGEOM.DIST", "HYPGEOMDIST", "IMARGUMENT", "IMCOS", "IMCOSH", "IMCOT", "IMCSC", "IMCSCH",
    "IMDIV", "IMLN", "IMLOG10", "IMLOG2", "IMPOWER", "IMPRODUCT", "IMSEC", "IMSECH", "IMSIN",
    "IMSINH", "IMSQRT", "IMSUM", "IMTAN", "INT", "INTERCEPT", "INTRATE", "IPMT", "IRR",
    "ISO.CEILING", "ISOWEEKNUM", "ISPMT", "KURT", "LARGE", "LCM", "LN", "LOG", "LOG10", "LOGEST",
    "LOGINV", "LOGNORM.DIST", "LOGNORM.INV", "LOGNORMDIST", "MAX", "MAXA", "MAXIFS", "MDETERM",
    "MEDIAN", "MIN", "MINA", "MINIFS", "MINUTE", "MINVERSE", "MIRR", "MMULT", "MOD", "MODE",
    "MODE.MULT", "MODE.SNGL", "MONTH", "MROUND", "MULTINOMIAL", "NEGBINOM.DIST", "NEGBINOMDIST",
    "NOMINAL", "NORM.DIST", "NORM.INV", "NORM.S.DIST", "NORM.S.INV", "NORMDIST", "NORMINV",
    "NORMSDIST", "NORMSINV", "NOW", "NPER", "NPV", "OCT2BIN", "OCT2DEC", "OCT2HEX", "ODD",
    "ODDFPRICE", "ODDFYIELD", "ODDLPRICE", "ODDLYIELD", "PDURATION", "PEARSON", "PERCENTILE",
    "PERCENTILE.EXC", "PERCENTILE.INC", "PERCENTRANK", "PERCENTRANK.EXC", "PERCENTRANK.INC",
    "PERMUT", "PERMUTATIONA", "PHI", "PHONETIC", "PI", "PMT", "POISSON", "POISSON.DIST", "POWER",
    "PPMT", "PRICE", "PRICEDISC", "PRICEMAT", "PROB", "PRODUCT", "PV", "QUARTILE", "QUARTILE.EXC",
    "QUARTILE.INC", "QUOTIENT", "RADIANS", "RANDBETWEEN", "RANK", "RANK.AVG", "RANK.EQ", "RATE",
    "RECEIVED", "ROUND", "ROUNDDOWN", "ROUNDUP", "RRI", "RSQ", "SECOND", "SERIESSUM", "SIGN", "SIN",
    "SINH", "SKEW", "SKEW.P", "SLN", "SLOPE", "SMALL", "SQRT", "SQRTPI", "STANDARDIZE", "STDEV",
    "STDEV.P", "STDEV.S", "STDEVA", "STDEVP", "STDEVPA", "STEYX", "SUBTOTAL", "SUM", "SUMIF",
    "SUMIFS", "SUMPRODUCT", "SUMSQ", "SUMX2MY2", "SUMX2PY2", "SUMXMY2", "SYD", "T.DIST",
    "T.DIST.2T", "T.DIST.RT", "T.INV", "T.TEST", "TAN", "TBILLEQ", "TBILLPRICE", "TBILLYIELD",
    "TDIST", "TIME", "TODAY", "TRIMMEAN", "TRUNC", "TTEST", "VAR", "VAR.P", "VAR.S", "VARA", "VARP",
    "VARPA", "VDB", "WEEKDAY", "WEEKNUM", "WEIBULL", "WEIBULL.DIST", "XIRR", "XNPV", "YEAR",
    "YEARFRAC", "YIELD", "YIELDDISC", "YIELDMAT", "Z.TEST", "ZTEST",
];

// Each operation as Excel showed it in a formula, after IF's test raised the status:
// `=IF(ROUND(8E+307*2,-308),1,2)*0+IFERROR((f="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 10 when f is
// checked, 0 when it clears, 1 when it is passed over (sweep280 lookup r11 T1-T6, the D functions
// R1, the operators and lazy functions C1 and P2; kept as lookup-r11-t1 .. -t6, -r1, -c1, -c2).
// An f that is an error gives 10 more: PHONETIC($A$1), #N/A, gives 11, so it passes it over
// (lookup-r11-t5 0016).
// The CUBE functions lower it: over a connection the workbook does not hold, each is #N/A and
// `=IF(I4,1,2)*0+IFERROR(CUBEVALUE("bad","m")*0,0)+IFERROR(ROUND(5,0)*0,1)` is 0, alike for
// CUBEMEMBER, CUBESET, CUBERANKEDMEMBER, CUBEMEMBERPROPERTY and CUBEKPIMEMBER (cfr2 B02), and for
// CUBESETCOUNT of text, #N/A (cfr2 fx-fn-9zd-2 0008: `=IF(N1,1,2)*0+IFERROR(CUBESETCOUNT("s")*0,0)+
// IFERROR(ROUND(5,0)*0,1)` is 0). An error result cannot tell clearing from being checked; they
// stand with the lookup functions that clear.
// BETA.DIST passes it over, `=IF($A$1,1,2)*0+IFERROR((BETA.DIST(0.5,2,3,TRUE)="")*0,10)+
// IFERROR(ROUND(5,0)*0,1)` is 1 (dc-51lkt), and BETADIST stands with it.
// F.DIST, F.DIST.RT and FDIST pass it over: with I4 = ROUND(8E+307*2,-308),
// `=IF(I4,1,2)*0+IFERROR((F.DIST(2,3,4,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 1, alike for
// F.DIST(2,3,4,FALSE), F.DIST.RT(2,3,4) and FDIST(2,3,4) (cfr2 flag-8).
// MUNIT clears it: with f `MUNIT(1)` the formula is 0, with `MUNIT(0)`, #VALUE!, 10, and
// `=IF(N1,1,2)*0+IFERROR(SUM(MUNIT(2))*0,10)+IFERROR(ROUND(5,0)*0,1)` is 0 (cfr2 fx-fn-i71-2).
// EXPAND, WRAPROWS and WRAPCOLS clear it, as TAKE, DROP, TOCOL and TOROW do: with C2 =
// ROUND(8E+307*2,-308), `=IF(C2,1,2)*0+IFERROR(SUM(EXPAND({1},2,2,0))*0,10)+IFERROR(ROUND(5,0)*0,1)`
// is 0, alike with WRAPROWS({1,2,3},2,0) and WRAPCOLS({1,2,3},2,0) (cfr2 flag-300), SUM checking
// what they hand on; with TAKE({1,2,3},1) it is 0 and with HSTACK({1},2) 10, HSTACK passing it over
// (fx-fn-82e-8). In a criterion EXPAND and WRAPROWS stand with every array-shaping function
// measured there, WRAPCOLS among them, which all clear it.
// ACCRINTM clears it: `=IF(K1,1,2)*0+IFERROR((ACCRINTM(45000,45180,0.05,1000,0)="")*0,10)+
// IFERROR(ROUND(5,0)*0,1)` is 0 (cfr2 B09-bonds).
// AMORLINC and AMORDEGRC clear it: `=IF(K1,1,2)*0+IFERROR((AMORLINC(1000,40000,40180,100,0,0.15,0)
// ="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 0, alike with AMORDEGRC (cfr2 B09-bonds 0066, 0068).
// GETPIVOTDATA passes it over: `=IF(N1,1,2)*0+IFERROR(GETPIVOTDATA("Sales",Z1)*0,0)+
// IFERROR(ROUND(5,0)*0,1)` is 1, alike with (Z1,"Sales") and ("Sales",Z1,"Region","East"), as
// INDEX does (cfr2 fx-fn-ml6-2 0005-0008).
// REPT clears it: with f `REPT("a",0)`, `REPT("",2)`, `REPT("ab",1.5)` or `REPT("ab","3")` the
// formula is 0, with `REPT("a",-1)`, #VALUE!, 10, and `=IF(J1,1,2)*0+LEN(REPT("a",2))` is 2 (cfr2
// fx-fn-avt-4, flag-30). Given an error it hands it on before it starts, and passes it over: with f
// `REPT(#N/A,2)` it is 11 (fx-fn-avt-4 0010), as every function given an error in a required
// argument does ([`call`]), and so with `REPT("a","x")`, whose count does not convert (fx-fn-avt-5).
// BETA.INV and BETAINV pass it over: with f `BETA.INV(0.5,2,3)` or `(0.5,2,3,0,10)`, and alike
// with BETAINV, the formula is 1, and with `BETA.INV(0,2,3)`, #NUM!, or `BETA.INV(#N/A,2,3)`, 11
// (cfr2 flag-89), as BETA.DIST and the inverse distributions measured here do.
// T.INV.2T and TINV pass it over: with f `T.INV.2T(0.5,1)`, `(0.3,1)`, `(0.5,2)`, `(0.95,5)`,
// `(0.05,10)`, `(1,5)`, `(1.5,5)` or `(1.1,5)`, and alike with TINV, the formula is 1, and with
// `T.INV.2T(0,1)`, #NUM!, 11 (cfr2 flag-66), as T.DIST.2T and TDIST do.
// SEQUENCE passes it over: with f `SEQUENCE(1,1)` the formula is 1, with `SEQUENCE(0)`,
// `SEQUENCE(-1)` or `SEQUENCE(1,1,1,"x")`, errors, 11, and with f `SUM(SEQUENCE(2,2,1,1))` it is
// 10, SUM checking it after, while with `ROWS(SEQUENCE(P1))` it is 0, ROWS clearing it (cfr2
// flag-88). In a criterion it clears it, as MUNIT does.
// DB is not checked: `=IF($Z$1,1,2)*0+DB(1000,100,5,1,12)` is 369 (cfr2 flag-101); that answer
// cannot tell passing over from clearing, and DB stands with DDB, SLN and SYD, the depreciation
// functions measured here, which pass it over.
// GROUPBY and PIVOTBY clear it as they end: with f `INDEX(GROUPBY(E2:E7,I2:I7,LAMBDA(x,5),0,0),1,2)`,
// with a total row, or the PIVOTBY alike, the formula is 0, and with a GROUPBY or PIVOTBY whose
// values are a row short, #VALUE!, 10 (cfr2 fx-fn-d2z-8 P1-P6); they clear it before each LAMBDA
// they call, not as they start ([`CLEARED_PER_LAMBDA`]).
// The coupon and bond functions pass it over: with f `COUPDAYS(45000,45365,2,1)`,
// `COUPDAYS(45000,46000,2,0)` or `(45000,46000,2,1)`, and alike COUPDAYBS, COUPDAYSNC, COUPNCD,
// COUPPCD, DURATION(45000,46000,0.05,0.06,2,1), MDURATION and PRICE(45000,46000,0.05,0.06,100,2,1),
// the formula is 1, and with a settlement after maturity, #NUM!, 11; and
// `=IF(C1,1,2)*0+COUPDAYS(45000,46000,2,1)` is 182 (cfr2 flag-122, flag-143).
// YIELD passes it over too: with f `YIELD(45000,46000,0.05,95,100,2,1)` or `(...,97,...)` the
// formula is 1, and `=IF(C1,1,2)*0+YIELD(45000,46000,0.05,95,100,2,1)` is 0.07036322150603196
// (cfr2 flag-264, flag-265, flag-274).
// RATE and XIRR pass it over: with f `RATE(10,-100,1000)`, `RATE(2.5,-100,200)` or
// `XIRR({-100,110},{45000,45365})` the formula is 1, with `RATE(10,100,1000)`, #NUM!,
// `RATE(10,-100,1000,0,0,-2)`, #VALUE!, or `RATE(10,-100,1000,K1)`, K1 an error, 11, and
// `=IF(J1,1,2)*0+RATE(10,-100,1000)` is -1.963351707292562E-10 (cfr2 flag-324, flag-352, flag-400).
// COUPNUM lowers it, unlike its siblings: with f `COUPNUM(46000,45000,2,1)`, #NUM!,
// `COUPNUM(#N/A,46000,2,1)` or `COUPNUM("x",46000,2,1)` the formula is 10 (cfr2 flag-143,
// flag-281), a ToolPak function reading its own arguments. Inside a criterion it is checked, and
// it stands with the ToolPak functions checked in both places (ERF, MROUND, the IM and base
// functions). A valid COUPNUM while it is raised gave Excel no answer at all (flag-281: the four
// calls `COUPNUM(45000,46000,2,1)`, `(...,2,0)`, `(...,2)` and the bare `+COUPNUM(...)` each lost
// the connection to Excel), so its #NUM! here is the checked rule's, not a recorded answer.
// CHIINV and CHISQ.INV.RT pass it over: with K1 past the largest,
// `=IF(K1,1,2)*0+IFERROR((CHIINV(0.5,3)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` and the same with
// `CHISQ.INV.RT(0.5,2)` are 1 (cfr2 B09-bonds).
// GAMMA.INV and GAMMAINV pass it over: with K1 past the largest,
// `=IF(K1,1,2)*0+IFERROR((GAMMA.INV(0.5,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` and the same with
// `GAMMAINV(0.5,2,1)` are 1 (cfr2 B09-bonds).
// ACCRINT stays unmeasured.
// BINOM.DIST, BINOMDIST, CHISQ.DIST, CHISQ.INV, F.INV, GAMMA.DIST, GAMMADIST, HYPGEOM.DIST,
// NEGBINOM.DIST, NEGBINOMDIST, POISSON and POISSON.DIST pass it over: with f a valid call of each the
// formula is 1, and with an argument that makes it #NUM! 11 (dc-51lkt, two calls each).
const FORMULA_PASSES: &[&str] = &[
    "%", "&", "*", "+", "-", "<", "<=", "<>", "=", ">", ">=", "ADDRESS", "ASC", "AVEDEV", "BESSELI", "BESSELJ",
    "BESSELK", "BESSELY", "BETA.DIST", "BETA.INV", "BETADIST", "BETAINV", "BINOM.DIST", "BINOM.DIST.RANGE",
    "BINOMDIST", "BITAND", "BITLSHIFT", "BITOR", "BITRSHIFT", "BITXOR", "CELL", "CHAR", "CHIINV", "CHISQ.DIST",
    "CHISQ.INV", "CHISQ.INV.RT", "CHOOSE", "CHOOSECOLS", "CHOOSEROWS", "CLEAN", "CODE", "CONFIDENCE",
    "CONFIDENCE.NORM", "CONFIDENCE.T", "COUPDAYBS", "COUPDAYS", "COUPDAYSNC", "COUPNCD", "COUPPCD", "DATEDIF",
    "DAVERAGE", "DAYS", "DB", "DBCS", "DCOUNT", "DCOUNTA", "DDB", "DEGREES", "DELTA", "DEVSQ", "DGET", "DISC",
    "DMAX", "DMIN", "DOLLAR", "DOLLARDE", "DOLLARFR", "DPRODUCT", "DSTDEV", "DSTDEVP", "DURATION", "DVAR", "DVARP",
    "EDATE", "EFFECT", "ENCODEURL", "EOMONTH", "ERF.PRECISE", "ERFC", "ERFC.PRECISE", "ERROR.TYPE", "EXPON.DIST",
    "EXPONDIST", "F.DIST", "F.DIST.RT", "F.INV", "F.TEST", "FDIST", "FILTER", "FILTERXML", "FIND", "FINDB",
    "FISHER", "FISHERINV", "FIXED", "FORMULATEXT", "FREQUENCY", "FTEST", "FV", "GAMMA.DIST", "GAMMA.INV",
    "GAMMADIST", "GAMMAINV", "GAUSS", "GEOMEAN", "GESTEP", "GETPIVOTDATA", "GROWTH", "HARMEAN", "HLOOKUP", "HSTACK",
    "HYPERLINK", "HYPGEOM.DIST", "IF", "IFERROR", "IFNA", "IFS", "IMPRODUCT", "IMSUM", "INDEX", "INDIRECT", "INFO",
    "INTRATE", "IPMT", "ISEVEN", "ISFORMULA", "ISODD", "ISOWEEKNUM", "ISPMT", "KURT", "LENB", "LINEST", "LOGEST",
    "LOGINV", "LOGNORM.DIST", "LOGNORM.INV", "LOGNORMDIST", "LOOKUP", "LOWER", "MATCH", "MDURATION", "MIDB", "MIRR",
    "MOD", "N", "NEGBINOM.DIST", "NEGBINOMDIST", "NOMINAL", "NORM.DIST", "NORM.INV", "NORM.S.DIST", "NORM.S.INV",
    "NORMDIST", "NORMINV", "NORMSDIST", "NORMSINV", "NPV", "NUMBERVALUE", "OFFSET", "PDURATION", "PERCENTRANK",
    "PERCENTRANK.EXC", "PERCENTRANK.INC", "PHI", "PHONETIC", "PMT", "POISSON", "POISSON.DIST", "POWER", "PPMT",
    "PRICE", "PRICEDISC", "PRICEMAT", "PROPER", "PV", "QUOTIENT", "RADIANS", "RANK", "RANK.AVG", "RANK.EQ",
    "RATE", "RECEIVED", "REPLACE", "REPLACEB", "RRI", "SEARCH", "SEARCHB", "SEQUENCE", "SIGN", "SKEW", "SKEW.P", "SLN",
    "SORT", "SORTBY", "SQRTPI", "STANDARDIZE", "SUBSTITUTE", "SUMSQ", "SWITCH", "SYD", "T", "T.DIST", "T.DIST.2T",
    "T.DIST.RT", "T.INV.2T", "T.TEST", "TDIST", "TEXT", "TEXTSPLIT", "TINV", "TRANSPOSE", "TREND", "TTEST",
    "UNIQUE", "UPPER", "USDOLLAR", "VALUE", "VLOOKUP", "VSTACK", "WEEKNUM", "WEIBULL", "WEIBULL.DIST", "XIRR",
    "XLOOKUP", "XMATCH", "XNPV", "YEARFRAC", "YIELD", "YIELDDISC", "YIELDMAT", "Z.TEST", "ZTEST", "^",
];

const FORMULA_CLEARS: &[&str] = &[
    "ACCRINTM", "AGGREGATE", "AMORDEGRC", "AMORLINC", "AND", "ARABIC", "AREAS", "ARRAYTOTEXT",
    "AVERAGE", "AVERAGEA", "AVERAGEIF", "AVERAGEIFS", "BAHTTEXT", "BYCOL", "BYROW", "COLUMN", "COLUMNS", "COMPLEX", "CONCAT",
    "CONCATENATE", "CONVERT", "CORREL", "COT", "COTH", "COUNT", "COUNTA", "COUNTBLANK", "COUNTIF",
    "COUNTIFS", "COVAR", "COVARIANCE.P", "COVARIANCE.S", "CSC", "CSCH", "CUBEKPIMEMBER",
    "CUBEMEMBER", "CUBEMEMBERPROPERTY", "CUBERANKEDMEMBER", "CUBESET", "CUBESETCOUNT", "CUBEVALUE",
    "DATEVALUE", "DROP", "DSUM", "EXACT", "EXPAND", "FALSE", "FORECAST", "FORECAST.ETS",
    "FORECAST.ETS.CONFINT",
    "FORECAST.ETS.SEASONALITY", "FORECAST.ETS.STAT", "FORECAST.LINEAR", "FVSCHEDULE", "GCD",
    "GROUPBY", "IMABS", "IMAGINARY", "IMCONJUGATE", "IMEXP", "IMREAL", "IMSUB", "INTERCEPT", "ISBLANK",
    "ISERR", "ISERROR", "ISLOGICAL", "ISNA", "ISNONTEXT", "ISNUMBER", "ISOMITTED", "ISREF",
    "ISTEXT", "LARGE", "LCM", "LEFT", "LEFTB", "LEN", "MAP", "MAX", "MAXA", "MAXIFS", "MEDIAN",
    "MID", "MIN", "MINA", "MINIFS", "MODE", "MODE.MULT", "MODE.SNGL", "MUNIT", "NOT", "OR", "PEARSON",
    "PERCENTILE", "PERCENTILE.EXC", "PERCENTILE.INC", "PI", "PIVOTBY", "PROB", "PRODUCT", "QUARTILE",
    "QUARTILE.EXC", "QUARTILE.INC", "RAND", "REDUCE", "REPT", "RIGHT", "RIGHTB", "ROMAN", "ROW",
    "ROWS", "RSQ", "SCAN", "SEC", "SECH", "SHEET", "SHEETS", "SLOPE", "SMALL", "STDEV", "STDEV.P",
    "STDEV.S", "STDEVA", "STDEVP", "STDEVPA", "STEYX", "SUBTOTAL", "SUMIF", "SUMIFS", "SUMX2MY2",
    "SUMX2PY2", "SUMXMY2", "TAKE", "TANH", "TEXTJOIN", "TIMEVALUE", "TOCOL", "TOROW", "TRIM",
    "TRIMMEAN", "TRIMRANGE", "TRUE", "TYPE", "UNICHAR", "UNICODE", "VALUETOTEXT", "VAR", "VAR.P",
    "VAR.S", "VARA", "VARP", "VARPA", "WRAPCOLS", "WRAPROWS", "XOR",
];

const FORMULA_CHECKS: &[&str] = &[
    "/", "ABS", "ACOS", "ACOSH", "ACOT", "ACOTH", "ASIN", "ASINH", "ATAN", "ATAN2", "ATANH",
    "BIN2DEC", "BIN2HEX", "BIN2OCT", "CEILING", "CEILING.MATH", "CEILING.PRECISE", "COS", "COSH",
    "COUPNUM", "DATE", "DAY", "DAYS360", "DEC2BIN", "DEC2HEX", "DEC2OCT", "ECMA.CEILING", "ERF", "EVEN", "EXP",
    "FLOOR", "FLOOR.MATH", "FLOOR.PRECISE", "HEX2BIN", "HEX2DEC", "HEX2OCT", "HOUR", "IMARGUMENT",
    "IMCOS", "IMCOSH", "IMCOT", "IMCSC", "IMCSCH", "IMDIV", "IMLN", "IMLOG10", "IMLOG2", "IMPOWER",
    "IMSEC", "IMSECH", "IMSIN", "IMSINH", "IMSQRT", "IMTAN", "INT", "ISO.CEILING", "LN", "LOG",
    "LOG10", "MDETERM", "MINUTE", "MINVERSE", "MMULT", "MONTH", "MROUND", "NOW", "OCT2BIN",
    "OCT2DEC", "OCT2HEX", "PERCENTOF", "PERMUT", "PERMUTATIONA", "RANDBETWEEN", "ROUND",
    "ROUNDDOWN", "ROUNDUP", "SECOND", "SIN", "SINH", "SQRT", "SUM", "SUMPRODUCT", "TAN", "TIME",
    "TODAY", "TRUNC", "WEEKDAY", "YEAR",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_tables_are_sorted_and_apart() {
        assert!(CUMULATIVE.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for [passes, clears, checks] in [FloatStatus::formula().table(), FloatStatus::criterion().table()] {
            for names in [passes, clears, checks] {
                assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
            }
            for name in passes.iter().chain(clears) {
                assert!(checks.binary_search(name).is_err(), "{name}");
            }
            for name in passes {
                assert!(clears.binary_search(name).is_err(), "{name}");
            }
        }
    }

    /// A lazy kernel runs outside [`starting`] and [`met`] (call.rs wraps only the eager and the
    /// resumable kernels), so it can only pass the status over: each one stands in both places'
    /// tables of operations that pass it over. A lazy kernel that clears or is checked in either
    /// place, or was not measured there, has to be wired through them first.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_lazy_kernel_passes_the_status_over_in_both_places() {
        let lazy: Vec<&str> = crate::catalogue::catalogue()
            .entries()
            .filter(|target| matches!(target.entry.kernel, crate::catalogue::Kernel::Lazy(_)))
            .map(|target| target.entry.spelling)
            .collect();
        assert!(!lazy.is_empty());
        for status in [FloatStatus::formula(), FloatStatus::criterion()] {
            let passes = status.table()[0];
            for name in &lazy {
                assert!(passes.binary_search(name).is_ok(), "{name} is lazy and does not pass the status over in {:?}", status.place);
            }
        }
    }

    /// Excel 16.0.20625 (cfr2 B09-bonds):
    /// `=IF(K1,1,2)*0+IFERROR((CHIINV(0.5,3)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` and the same with
    /// `CHISQ.INV.RT(0.5,2)` are 1, so CHIINV and CHISQ.INV.RT pass a formula's raised status over
    /// (while in a criterion they are checked).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn chiinv_and_chisq_inv_rt_pass_a_formula_status_over() {
        let [passes, clears, checks] = FloatStatus::formula().table();
        let [_, _, criterion_checks] = FloatStatus::criterion().table();
        for (name, p, df) in [("CHIINV", 0.5, 3.0), ("CHISQ.INV.RT", 0.5, 2.0)] {
            assert!(passes.binary_search(&name).is_ok(), "{name}");
            assert!(clears.binary_search(&name).is_err(), "{name}");
            assert!(checks.binary_search(&name).is_err(), "{name}");
            assert!(criterion_checks.binary_search(&name).is_ok(), "{name}");

            let entry = crate::catalogue::catalogue()
                .entries()
                .find(|target| target.entry.spelling == name)
                .expect("declared")
                .entry;
            let crate::catalogue::Kernel::Eager(kernel) = entry.kernel else {
                panic!("{name} is eager");
            };
            let status = FloatStatus::formula();
            let numeric = crate::value::NumericMode::Fast;
            let mut services = EvalServices::new(&numeric).with_float_status(&status);
            status.raise();
            let arguments = [CalcValue::number(p), CalcValue::number(df)];
            let result = call(entry, &mut services, &arguments, |services| {
                kernel(&arguments, services)
            });
            assert!(result.is_ok(), "{name}");
            assert!(status.is_raised(), "{name}");
        }
    }

    /// Excel 16.0.20625 (cfr2 B09-bonds):
    /// `=IF(K1,1,2)*0+IFERROR((GAMMA.INV(0.5,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` and the same
    /// with `GAMMAINV(0.5,2,1)` are 1, so GAMMA.INV and GAMMAINV pass a formula's raised status
    /// over (while in a criterion they are checked).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gamma_inv_and_gammainv_pass_a_formula_status_over() {
        let [passes, clears, checks] = FloatStatus::formula().table();
        let [_, _, criterion_checks] = FloatStatus::criterion().table();
        for name in ["GAMMA.INV", "GAMMAINV"] {
            assert!(passes.binary_search(&name).is_ok(), "{name}");
            assert!(clears.binary_search(&name).is_err(), "{name}");
            assert!(checks.binary_search(&name).is_err(), "{name}");
            assert!(criterion_checks.binary_search(&name).is_ok(), "{name}");

            let entry = crate::catalogue::catalogue()
                .entries()
                .find(|target| target.entry.spelling == name)
                .expect("declared")
                .entry;
            let crate::catalogue::Kernel::Eager(kernel) = entry.kernel else {
                panic!("{name} is eager");
            };
            let status = FloatStatus::formula();
            let numeric = crate::value::NumericMode::Fast;
            let mut services = EvalServices::new(&numeric).with_float_status(&status);
            status.raise();
            let arguments = [
                CalcValue::number(0.5),
                CalcValue::number(2.0),
                CalcValue::number(1.0),
            ];
            let result = call(entry, &mut services, &arguments, |services| {
                kernel(&arguments, services)
            });
            assert!(result.is_ok(), "{name}");
            assert!(status.is_raised(), "{name}");
        }
    }

    /// Excel 16.0.20625 (cfr2 B09-bonds):
    /// `=IF(K1,1,2)*0+IFERROR((ACCRINTM(45000,45180,0.05,1000,0)="")*0,10)+IFERROR(ROUND(5,0)*0,1)`
    /// is 0, so ACCRINTM clears a formula's raised status as well as a criterion's.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn accrintm_clears_the_status_in_both_places() {
        for status in [FloatStatus::formula(), FloatStatus::criterion()] {
            let [passes, clears, checks] = status.table();
            assert!(clears.binary_search(&"ACCRINTM").is_ok());
            assert!(passes.binary_search(&"ACCRINTM").is_err());
            assert!(checks.binary_search(&"ACCRINTM").is_err());
        }
    }

    /// Excel 16.0.20625 (cfr2 flag-143, flag-281): with C1 past the largest,
    /// `=IF(C1,1,2)*0+IFERROR((COUPNUM(46000,45000,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 10,
    /// alike with `COUPNUM(#N/A,46000,2,1)` and `COUPNUM("x",46000,2,1)`: COUPNUM lowers a formula's
    /// raised status, as it does a criterion's, where it is checked.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn coupnum_is_checked_in_both_places() {
        for status in [FloatStatus::formula(), FloatStatus::criterion()] {
            let [passes, clears, checks] = status.table();
            assert!(checks.binary_search(&"COUPNUM").is_ok());
            assert!(passes.binary_search(&"COUPNUM").is_err());
            assert!(clears.binary_search(&"COUPNUM").is_err());
        }
    }

    /// Excel (cfr2 fx-fn-9zd-2, fx-fn-ymf-1): CUBESETCOUNT lowers a raised status both in a
    /// formula (0, not #NUM! from ROUND(5,0)) and in a D-function criterion (DSUM gives 2, record
    /// 2 alone). Without a Data Model its result is an error, which cannot separate clearing from
    /// being checked, so it stands with the other six CUBE functions in both clearing tables.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cubesetcount_clears_the_status_in_both_places() {
        for status in [FloatStatus::formula(), FloatStatus::criterion()] {
            let [passes, clears, checks] = status.table();
            assert!(clears.binary_search(&"CUBESETCOUNT").is_ok());
            assert!(passes.binary_search(&"CUBESETCOUNT").is_err());
            assert!(checks.binary_search(&"CUBESETCOUNT").is_err());
        }
    }

    /// Excel (cfr2 fx-fn-i71-2): MUNIT clears a raised floating-point status both in a formula
    /// (`MUNIT(1)`, `SUM(MUNIT(2))`, `ROWS(MUNIT(P1))` give 0, `MUNIT(0)` gives 10) and in a
    /// D-function criterion (`MUNIT(1)` and `MUNIT(2)` give DSUM 0, `MUNIT(0)` gives 2).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn munit_clears_the_status_in_both_places() {
        for status in [FloatStatus::formula(), FloatStatus::criterion()] {
            let [passes, clears, checks] = status.table();
            assert!(clears.binary_search(&"MUNIT").is_ok());
            assert!(passes.binary_search(&"MUNIT").is_err());
            assert!(checks.binary_search(&"MUNIT").is_err());
        }
    }

    /// Excel (cfr2 fx-fn-s0q-4): inside a D-function criterion SEQUENCE clears a raised status as
    /// MUNIT does: `SEQUENCE(1,1)` and `SEQUENCE(2,2,1,1)` give DSUM 0, `SEQUENCE(0)` and
    /// `SEQUENCE(1,1,#N/A)` give 2. In a formula it passes it over (cfr2 flag-88:
    /// `=IF(N1,1,2)*0+IFERROR((SEQUENCE(1,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 1,
    /// `..SUM(SEQUENCE(2,2,1,1))..` 10 and `..ROWS(SEQUENCE(P1))..` 0).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sequence_clears_a_criterion_status_and_passes_a_formula_status_over() {
        let [passes, clears, checks] = FloatStatus::criterion().table();
        assert!(clears.binary_search(&"SEQUENCE").is_ok());
        assert!(passes.binary_search(&"SEQUENCE").is_err());
        assert!(checks.binary_search(&"SEQUENCE").is_err());
        let [passes, clears, checks] = FloatStatus::formula().table();
        assert!(passes.binary_search(&"SEQUENCE").is_ok());
        assert!(clears.binary_search(&"SEQUENCE").is_err());
        assert!(checks.binary_search(&"SEQUENCE").is_err());
    }

    /// Excel (cfr2 fx-fn-d2z-7): inside a D-function criterion GROUPBY and PIVOTBY clear a raised
    /// status: `@GROUPBY({"a";"b"},{1;2},LAMBDA(x,5),0,0)` and `@PIVOTBY({"a";"b"},{"p";"q"},{1;2},
    /// LAMBDA(x,5),0,0,,0)` give DSUM 0, a GROUPBY whose filter is too long (#VALUE!) 2. In a
    /// formula (cfr2 fx-fn-d2z-8 P1-P6) they clear it alike: the probe is 0, and 10 for #VALUE!.
    /// They clear it before each LAMBDA they call, not as they start.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn groupby_and_pivotby_clear_a_status_in_both_places() {
        for status in [FloatStatus::criterion(), FloatStatus::formula()] {
            let [passes, clears, checks] = status.table();
            for name in ["GROUPBY", "PIVOTBY"] {
                assert!(clears.binary_search(&name).is_ok(), "{name}");
                assert!(passes.binary_search(&name).is_err(), "{name}");
                assert!(checks.binary_search(&name).is_err(), "{name}");
            }
        }
        assert!(CLEARED_PER_LAMBDA.windows(2).all(|pair| pair[0] < pair[1]));
    }

    /// Excel (cfr2 B09-bonds 0066, 0068): `=IF(K1,1,2)*0+IFERROR((AMORLINC(1000,40000,40180,100,0,
    /// 0.15,0)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 0, alike with AMORDEGRC: in a formula both clear
    /// the raised status, where in a criterion they are checked.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn amorlinc_and_amordegrc_clear_a_formula_status() {
        let [_, clears, _] = FloatStatus::formula().table();
        let [_, _, checks] = FloatStatus::criterion().table();
        for name in ["AMORDEGRC", "AMORLINC"] {
            assert!(clears.binary_search(&name).is_ok(), "{name}");
            assert!(checks.binary_search(&name).is_ok(), "{name}");
        }
    }

    /// Excel (cfr2 flag-101): `=IF($Z$1,1,2)*0+DB(1000,100,5,1,12)` is 369 with Z1 past the
    /// largest, so DB is not checked in a formula; it stands with DDB, SLN and SYD, which pass it
    /// over there, and in a criterion it clears it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn db_is_not_checked_in_a_formula() {
        let [passes, clears, checks] = FloatStatus::formula().table();
        for name in ["DB", "DDB", "SLN", "SYD"] {
            assert!(passes.binary_search(&name).is_ok(), "{name}");
            assert!(clears.binary_search(&name).is_err(), "{name}");
            assert!(checks.binary_search(&name).is_err(), "{name}");
        }
        let [_, clears, _] = FloatStatus::criterion().table();
        assert!(clears.binary_search(&"DB").is_ok());
    }

    /// Excel (cfr2 flag-122, flag-143), a formula's status raised:
    /// `=IF(C1,1,2)*0+IFERROR((COUPDAYS(45000,46000,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 1,
    /// with settlement and maturity swapped 11, and `=IF(C1,1,2)*0+COUPDAYS(45000,46000,2,1)` 182:
    /// COUPDAYS passes the status over, alike COUPDAYBS, COUPDAYSNC, COUPNCD, COUPPCD, DURATION,
    /// MDURATION and PRICE.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_coupon_functions_pass_a_formula_status_over() {
        let entry = |name: &str| {
            crate::catalogue::catalogue()
                .entries()
                .find(|target| target.entry.spelling == name)
                .expect("declared")
                .entry
        };
        let names = [
            "COUPDAYBS",
            "COUPDAYS",
            "COUPDAYSNC",
            "COUPNCD",
            "COUPPCD",
            "DURATION",
            "MDURATION",
            "PRICE",
        ];
        for name in names {
            for answer in [CalcValue::number(182.0), CalcValue::error(WorksheetErrorCode::Num)] {
                let status = FloatStatus::formula();
                let numeric = crate::value::NumericMode::Fast;
                let mut services = EvalServices::new(&numeric).with_float_status(&status);
                status.raise();
                let arguments = [CalcValue::number(45000.0), CalcValue::number(46000.0)];
                let result = call(entry(name), &mut services, &arguments, |_| Ok(answer.clone()));
                assert_eq!(result.ok(), Some(answer), "{name}");
                assert!(status.is_raised(), "{name}");
            }
        }
    }

    /// Excel (cfr2 flag-264, flag-265, flag-274), a formula's status raised:
    /// `=IF(C1,1,2)*0+IFERROR((YIELD(45000,46000,0.05,95,100,2,1)="")*0,10)+IFERROR(ROUND(5,0)*0,1)`
    /// is 1 (and alike at price 97), and `=IF(C1,1,2)*0+YIELD(45000,46000,0.05,95,100,2,1)` is
    /// 0.07036322150603196: YIELD passes the raised status over.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn yield_passes_a_formula_status_over() {
        let entry = crate::catalogue::catalogue()
            .entries()
            .find(|target| target.entry.spelling == "YIELD")
            .expect("declared")
            .entry;
        let status = FloatStatus::formula();
        let numeric = crate::value::NumericMode::Fast;
        let env = crate::locale::CalcEnvironment::dates(crate::locale::DateSystem::System1900);
        let mut services = EvalServices::new(&numeric)
            .with_environment(&env)
            .with_float_status(&status);
        let crate::catalogue::Kernel::Eager(kernel) = entry.kernel else {
            panic!("YIELD is eager");
        };
        status.raise();
        let arguments = [
            CalcValue::number(45000.0),
            CalcValue::number(46000.0),
            CalcValue::number(0.05),
            CalcValue::number(95.0),
            CalcValue::number(100.0),
            CalcValue::number(2.0),
            CalcValue::number(1.0),
        ];
        let result = call(entry, &mut services, &arguments, |services| {
            kernel(&arguments, services)
        });
        assert_eq!(result.ok(), Some(CalcValue::number(0.07036322150603196)));
        assert!(status.is_raised());
    }

    /// Excel (cfr2 flag-324, flag-352, flag-400), a formula's status raised:
    /// `=IF(J1,1,2)*0+IFERROR((RATE(10,-100,1000)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 1, alike with
    /// `XIRR({-100,110},{45000,45365})`, and 11 with `RATE(10,100,1000)` or a guess of -2: RATE and
    /// XIRR give the answer they give with the status clear, an error too, and pass it over. In a
    /// criterion they are checked.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rate_and_xirr_pass_a_formula_status_over() {
        let n = CalcValue::number;
        let error = CalcValue::error;
        let row = |cells: [f64; 2]| {
            CalcValue::array(crate::value::CalcArray::from_rows(vec![cells.map(n).to_vec()]).expect("a row"))
        };
        let calls = [
            ("RATE", vec![n(10.0), n(-100.0), n(1000.0)], Some(n(-1.963351707292562e-10))),
            ("RATE", vec![n(10.0), n(100.0), n(1000.0)], Some(error(WorksheetErrorCode::Num))),
            (
                "RATE",
                vec![n(10.0), n(-100.0), n(1000.0), n(0.0), n(0.0), n(-2.0)],
                Some(error(WorksheetErrorCode::Value)),
            ),
            ("XIRR", vec![row([-100.0, 110.0]), row([45000.0, 45365.0])], None),
        ];
        for (name, arguments, recorded) in calls {
            let entry = crate::catalogue::catalogue()
                .entries()
                .find(|target| target.entry.spelling == name)
                .expect("declared")
                .entry;
            let crate::catalogue::Kernel::Eager(kernel) = entry.kernel else {
                panic!("{name} is eager");
            };
            let worked = |status: &FloatStatus| {
                let numeric = crate::value::NumericMode::Fast;
                let mut services = EvalServices::new(&numeric).with_float_status(status);
                call(entry, &mut services, &arguments, |services| kernel(&arguments, services)).expect("worked out")
            };
            let status = FloatStatus::formula();
            let clear = worked(&status);
            match recorded {
                Some(answer) => assert_eq!(clear, answer, "{name}"),
                None => assert!(clear.as_error().is_none(), "{name}"),
            }
            assert!(!status.is_raised(), "{name}");
            status.raise();
            assert_eq!(worked(&status), clear, "{name}");
            assert!(status.is_raised(), "{name}");

            let status = FloatStatus::criterion();
            status.raise();
            let in_criterion = clear.as_error().unwrap_or(WorksheetErrorCode::Num);
            assert_eq!(worked(&status), error(in_criterion), "{name}");
            assert!(!status.is_raised(), "{name}");
        }
    }

    /// Excel (cfr2 fx-fn-avt-5, a formula's status raised): MAX given #N/A in its list hands it on
    /// and passes the status over (`MAX(#N/A,1)` gives 11, and cfr2 B17-aggregate
    /// `=IF(B3,1,2)*0+IFERROR((MAX(1,#N/A)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` gives 11), while
    /// LEFT given #N/A as its optional num_chars reads it itself and clears it
    /// (`LEFT("a",#N/A)` gives 10), as COUNT reading #N/A does (`COUNT(#N/A)` gives 0). Inside a
    /// D function's criterion the call meets it even so.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_required_error_is_handed_on_before_the_call_starts() {
        let entry = |name: &str| {
            crate::catalogue::catalogue()
                .entries()
                .find(|target| target.entry.spelling == name)
                .expect("declared")
                .entry
        };
        let na = || CalcValue::error(WorksheetErrorCode::NA);
        let left = |status: &FloatStatus, name: &str, arguments: &[CalcValue], answer: CalcValue| {
            let numeric = crate::value::NumericMode::Fast;
            let mut services = EvalServices::new(&numeric).with_float_status(status);
            status.raise();
            let result = call(entry(name), &mut services, arguments, |_| Ok(answer));
            assert!(result.is_ok());
            status.is_raised()
        };
        let formula = FloatStatus::formula();
        assert!(left(&formula, "MAX", &[na(), CalcValue::number(1.0)], na()));
        assert!(left(&formula, "MAX", &[CalcValue::number(1.0), na()], na()));
        let a = CalcValue::text(crate::value::ExcelText::from_interop_assignment("a"));
        assert!(!left(&formula, "LEFT", &[a, na()], na()));
        assert!(!left(&formula, "COUNT", &[na()], CalcValue::number(0.0)));
        assert!(!left(&FloatStatus::criterion(), "LEFT", &[na()], na()));
    }

    /// A resumable call (GROUPBY, which works out its answer over slices) starts and ends as an
    /// eager one does ([`begin`], [`end`]): given #N/A as a required argument it hands it on and
    /// passes the status over when its answer is that #N/A, and an answer of its own, such as the
    /// #VALUE! of rows that do not match, meets it, so GROUPBY clears it (cfr2 fx-fn-d2z-8 P5, P6).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_resumable_call_hands_an_error_on_as_an_eager_one_does() {
        let entry = crate::catalogue::catalogue()
            .entries()
            .find(|target| target.entry.spelling == "GROUPBY")
            .expect("declared")
            .entry;
        let na = || CalcValue::error(WorksheetErrorCode::NA);
        let left = |arguments: &[CalcValue], answer: CalcValue| {
            let status = FloatStatus::formula();
            let numeric = crate::value::NumericMode::Fast;
            let services = EvalServices::new(&numeric).with_float_status(&status);
            status.raise();
            let begun = begin(entry, &services, arguments);
            assert!(end(entry, &services, arguments, begun, Ok(answer)).is_ok());
            status.is_raised()
        };
        let one = || CalcValue::number(1.0);
        assert!(left(&[na(), one(), one()], na()));
        assert!(!left(&[na(), one(), one()], CalcValue::error(WorksheetErrorCode::Value)));
        assert!(!left(&[one(), one(), one()], na()));
    }

    /// Excel 16.0.20625.20232 (dc-51lkt), a formula's status raised:
    /// `=IF($A$1,1,2)*0+IFERROR((BINOM.DIST(1,3,0.5,TRUE)="")*0,10)+IFERROR(ROUND(5,0)*0,1)` is 1, and 11
    /// with -1 successes: BINOM.DIST passes the status over, alike each function here.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_distributions_pass_a_formula_status_over() {
        let names = CUMULATIVE.iter().map(|&(name, _)| name);
        for name in names.chain(["CHISQ.INV", "F.INV", "NEGBINOMDIST"]) {
            let entry = crate::catalogue::catalogue()
                .entries()
                .find(|target| target.entry.spelling == name)
                .expect("declared")
                .entry;
            for answer in [CalcValue::number(0.5), CalcValue::error(WorksheetErrorCode::Num)] {
                let status = FloatStatus::formula();
                let numeric = crate::value::NumericMode::Fast;
                let mut services = EvalServices::new(&numeric).with_float_status(&status);
                status.raise();
                let result = call(entry, &mut services, &[CalcValue::number(1.0)], |_| Ok(answer.clone()));
                assert_eq!(result.ok(), Some(answer), "{name}");
                assert!(status.is_raised(), "{name}");
            }
        }
    }

    /// Excel 16.0.20625.20232 (dc-51lkt): a distribution's test of its cumulative argument raises the
    /// status when that is the number past the largest, of either sign, and the call leaves it raised:
    /// `=POISSON.DIST(1,2,A1)*0+IFERROR(ROUND(5,0)*0,1)` with A1 = ROUND(8E+307*2,-308) is 1, and 0
    /// with TRUE or 1 there; alike for each function here (80 calls).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_distribution_testing_its_cumulative_argument_raises_the_status() {
        let measured: &[(&str, &[f64])] = &[
            ("BETA.DIST", &[0.5, 2.0, 3.0]),
            ("BINOM.DIST", &[1.0, 3.0, 0.5]),
            ("BINOMDIST", &[1.0, 3.0, 0.5]),
            ("CHISQ.DIST", &[1.0, 2.0]),
            ("EXPON.DIST", &[1.0, 2.0]),
            ("EXPONDIST", &[1.0, 2.0]),
            ("F.DIST", &[1.0, 2.0, 3.0]),
            ("GAMMA.DIST", &[1.0, 2.0, 3.0]),
            ("GAMMADIST", &[1.0, 2.0, 3.0]),
            ("HYPGEOM.DIST", &[1.0, 2.0, 3.0, 6.0]),
            ("LOGNORM.DIST", &[1.0, 2.0, 3.0]),
            ("NEGBINOM.DIST", &[1.0, 2.0, 0.5]),
            ("NORM.DIST", &[1.0, 2.0, 3.0]),
            ("NORM.S.DIST", &[1.0]),
            ("NORMDIST", &[1.0, 2.0, 3.0]),
            ("POISSON", &[1.0, 2.0]),
            ("POISSON.DIST", &[1.0, 2.0]),
            ("T.DIST", &[1.0, 2.0]),
            ("WEIBULL", &[1.0, 2.0, 3.0]),
            ("WEIBULL.DIST", &[1.0, 2.0, 3.0]),
        ];
        for &(name, numbers) in measured {
            let entry = crate::catalogue::catalogue()
                .entries()
                .find(|target| target.entry.spelling == name)
                .expect("declared")
                .entry;
            let crate::catalogue::Kernel::Eager(kernel) = entry.kernel else {
                panic!("{name} is eager");
            };
            for (cumulative, raises) in [
                (CalcValue::excel_overflow_number(f64::NAN).unwrap(), true),
                (CalcValue::excel_overflow_number(-f64::NAN).unwrap(), true),
                (CalcValue::logical(true), false),
                (CalcValue::number(1.0), false),
            ] {
                let status = FloatStatus::formula();
                let numeric = crate::value::NumericMode::Fast;
                let mut services = EvalServices::new(&numeric).with_float_status(&status);
                let mut arguments: Vec<CalcValue> = numbers.iter().map(|&x| CalcValue::number(x)).collect();
                arguments.push(cumulative);
                let result = call(entry, &mut services, &arguments, |services| kernel(&arguments, services));
                assert!(result.expect("worked out").as_error().is_none(), "{name}");
                assert_eq!(status.is_raised(), raises, "{name}");
                // In a criterion the raised status ends the call: ISERROR(NORM.DIST(K,2,3,A1)) holds for
                // every record, and POISSON.DIST(K,2,A1)>0 for none.
                if ["BINOM.DIST", "NORM.DIST", "POISSON.DIST", "T.DIST"].contains(&name) {
                    let status = FloatStatus::criterion();
                    let mut services = EvalServices::new(&numeric).with_float_status(&status);
                    let result = call(entry, &mut services, &arguments, |services| kernel(&arguments, services));
                    let error = raises.then_some(WorksheetErrorCode::Num);
                    assert_eq!(result.expect("worked out").as_error(), error, "{name}");
                    assert!(!status.is_raised(), "{name}");
                }
            }
        }
    }

    /// Excel (cfr2 fx-fn-99s-2, fx-fn-99s-3, fx-fn-nfx7-3, the status raised): COT, CSC, SEC,
    /// CSCH and SECH are 0, COTH and TANH are 1 with their argument's sign, a subnormal's too, and 1
    /// at 0 (Excel 16.0.20625.20232, dc-51lkt: 68 calls), COTH is 0 at Excel's overflow number, also
    /// COT(0), CSC(0) and COTH(0), whose divisor is 0, and the status is lowered; COT(134217728) is
    /// #NUM! by its limit and lowers it as well; with the status clear COT(1) is its value and
    /// COT(0) and COTH(subnormal) are #DIV/0!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_reciprocal_function_is_its_form_with_the_reciprocal_zero_while_the_status_is_raised() {
        let worked_value = |status: &FloatStatus, raised: bool, name: &str, argument: CalcValue| {
            let entry = crate::catalogue::catalogue()
                .entries()
                .find(|target| target.entry.spelling == name)
                .expect("declared")
                .entry;
            let crate::catalogue::Kernel::Eager(kernel) = entry.kernel else {
                panic!("{name} is eager");
            };
            let numeric = crate::value::NumericMode::Fast;
            let mut services = EvalServices::new(&numeric).with_float_status(status);
            if raised {
                status.raise();
            }
            let arguments = [argument];
            let result = call(entry, &mut services, &arguments, |services| kernel(&arguments, services));
            assert!(!status.is_raised(), "{name} lowers it");
            result.expect("worked out")
        };
        let worked = |status: &FloatStatus, raised: bool, name: &str, x: f64| {
            worked_value(status, raised, name, CalcValue::number(x))
        };
        const POS_SUBNORMAL: f64 = f64::from_bits(0x0002_0000_0000_0000); // 2^-1025
        const NEG_SUBNORMAL: f64 = f64::from_bits(0x8002_0000_0000_0000); // -2^-1025
        let formula: &[(&str, &[f64], f64)] = &[
            ("COT", &[0.0, 1.0, -1.0], 0.0),
            ("CSC", &[0.0, 1.0], 0.0),
            ("SEC", &[0.0, 1.0], 0.0),
            ("CSCH", &[0.0, 1.0], 0.0),
            ("SECH", &[1.0], 0.0),
            ("COTH", &[0.0, 1.0, POS_SUBNORMAL], 1.0),
            ("COTH", &[-0.5, -1.0, -30.0, -1e-300, NEG_SUBNORMAL], -1.0),
            ("TANH", &[0.0, 1.0, POS_SUBNORMAL], 1.0),
            ("TANH", &[-0.5, -1e-300, NEG_SUBNORMAL], -1.0),
        ];
        let criterion: &[(&str, &[f64], f64)] = &[("COT", &[0.0, 1.0], 0.0), ("CSC", &[0.0, 1.0], 0.0)];
        for (status, measured) in [(FloatStatus::formula(), formula), (FloatStatus::criterion(), criterion)] {
            for &(name, inputs, with_zero) in measured {
                for &x in inputs {
                    assert_eq!(worked(&status, true, name, x), CalcValue::number(with_zero), "{name}({x})");
                }
            }
            assert_eq!(worked(&status, true, "COT", 134_217_728.0), CalcValue::error(WorksheetErrorCode::Num));
            assert_eq!(worked(&status, false, "COT", 0.0), CalcValue::error(WorksheetErrorCode::Div0));
            assert_ne!(worked(&status, false, "COT", 1.0), CalcValue::number(0.0));
        }
        let round = crate::catalogue::catalogue()
            .entries()
            .find(|target| target.entry.spelling == "ROUND")
            .expect("declared")
            .entry;
        let crate::catalogue::Kernel::Eager(round_kernel) = round.kernel else {
            panic!("ROUND is eager");
        };
        let numeric = crate::value::NumericMode::Fast;
        let mut round_services = EvalServices::new(&numeric);
        let pos_overflow = round_kernel(
            &[CalcValue::number(8e307 * 2.0), CalcValue::number(-308.0)],
            &mut round_services,
        )
        .expect("ROUND overflow");
        assert!(pos_overflow.is_excel_overflow());
        let neg_overflow = round_kernel(
            &[CalcValue::number(-8e307 * 2.0), CalcValue::number(-308.0)],
            &mut round_services,
        )
        .expect("ROUND negative overflow");
        assert!(neg_overflow.is_excel_overflow());
        let formula_status = FloatStatus::formula();
        assert_eq!(worked_value(&formula_status, true, "COTH", pos_overflow), CalcValue::number(0.0));
        assert_eq!(worked_value(&formula_status, true, "COTH", neg_overflow), CalcValue::number(0.0));
        assert_eq!(
            worked(&formula_status, false, "COTH", POS_SUBNORMAL),
            CalcValue::error(WorksheetErrorCode::Div0)
        );
        assert_eq!(
            worked(&formula_status, false, "COTH", NEG_SUBNORMAL),
            CalcValue::error(WorksheetErrorCode::Div0)
        );
    }

    /// Excel (cfr2 fx-fn-avt-5 and fx-fn-avt-4, a formula's status raised): REPT given text for
    /// its count that does not convert to a number hands the #VALUE! on before it starts and
    /// passes the status over (`REPT("a","x")` gives 11), while a count that converts reaches it
    /// and it clears the status, also where it then refuses the count (`REPT("ab","3")` gives 0,
    /// `REPT("a",-1)` 10).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_required_argument_that_does_not_convert_is_handed_on_before_the_call_starts() {
        let rept = crate::catalogue::catalogue()
            .entries()
            .find(|target| target.entry.spelling == "REPT")
            .expect("declared")
            .entry;
        let text = |t: &str| CalcValue::text(crate::value::ExcelText::from_interop_assignment(t));
        let left = |count: CalcValue, refused: bool| {
            let status = FloatStatus::formula();
            let numeric = crate::value::NumericMode::Fast;
            let mut services = EvalServices::new(&numeric).with_float_status(&status);
            status.raise();
            let arguments = [text("a"), count];
            let result = call(rept, &mut services, &arguments, |services| {
                let site = crate::kernel::Site::new(rept.id, services);
                let count = site.number_argument(1, &arguments[1]).and_then(|n| {
                    if refused { Err(Exit::Error(WorksheetErrorCode::Value)) } else { Ok(n) }
                });
                crate::kernel::Site::finish(count.map(|_| text("a")))
            });
            assert!(result.is_ok());
            status.is_raised()
        };
        assert!(left(text("x"), false));
        assert!(!left(text("3"), false));
        assert!(!left(CalcValue::number(-1.0), true));
    }
}
