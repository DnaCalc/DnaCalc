//! Excel's floating-point status inside a D function's call (Excel 16.0.20625, sweep280 lookup r9
//! DBX1-DBX6 and r10 S1-S5, SC, P1, P2: about 900 answers).
//!
//! A D function's call starts with its status clear. Testing whether a value holds raises it when
//! the value is Excel's number past the largest ([`CalcValue::is_excel_overflow`]): the D
//! function's test of each criterion's result, IF's and IFS's test of a condition; so do the
//! negation of that number and its text (`-x`, `x&""`). Every operation worked out in a criterion
//! then meets the status in one of three ways, each a fact of the operation: it is passed over (the
//! operators but `/` and `^`, IF, IFS, CHOOSE, SWITCH, IFERROR, IFNA, the IS functions but ISEVEN
//! and ISODD, CELL, INFO, ERROR.TYPE, INDIRECT, HYPERLINK, a LAMBDA's or LET's own call); the
//! operation clears it as it works and gives its own result (most text, lookup, reference and
//! logical functions, and some numeric ones: COUNT, GCD, COT, TANH, F.INV, DB, ...); or the
//! operation is checked after it works, and a raised status makes its result #NUM! and is lowered
//! (ROUND, `/`, `^`, SUM, SQRT and most numeric functions); an error it gives stays that error.
//! MOD clears it only when it divides, its number's size above the divisor's: `MOD(5,3)` clears
//! it, `MOD(2,3)` and `MOD(3,3)` are checked. An operation that clears it clears it as it starts,
//! before a LAMBDA it calls runs, and again as it ends. At the end
//! of the call a raised status makes the D function's result #NUM!, unless the result was decided
//! before any arithmetic ([`crate::catalogue::database`]).
//!
//! So `=IF(A2>2,ROUND(8E+307*2,-308),TRUE)` over four records (K 1..4) raises the status at
//! record 3, whose ROUND gives the number, and record 4's ROUND, worked out while it is raised, is
//! #NUM! and lowers it: DSUM gives the sum of records 1 and 2; over three records it is #NUM!.
//!
//! Outside a D function's call the status is not modelled: Excel's IF test raises it there too,
//! but the operations meet it otherwise (PI and ISERROR clear it, `MOD(1,3)` and N pass it over;
//! ELSEWHERE-10). An operation not measured inside a criterion is refused while the status is
//! raised.

use crate::call::{EvalServices, FunctionFault};
use crate::catalogue::FunctionId;
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};
use std::cell::Cell;

/// A D function's floating-point status: whether a test of Excel's number past the largest has
/// raised it since an operation last lowered it.
#[derive(Debug, Default)]
pub struct FloatStatus(Cell<bool>);

impl FloatStatus {
    /// A clear status, as a D function's call starts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Raises the status.
    pub fn raise(&self) {
        self.0.set(true);
    }

    /// Lowers the status and says whether it was raised.
    pub fn take(&self) -> bool {
        self.0.replace(false)
    }

    /// Whether the status is raised.
    pub fn is_raised(&self) -> bool {
        self.0.get()
    }
}

/// Raises the status of the D function whose criterion `services` work in, when `value` is Excel's
/// number past the largest: a test of whether it holds, its negation or its text.
pub(crate) fn tested(services: &EvalServices<'_>, value: &CalcValue) {
    if value.is_excel_overflow()
        && let Some(status) = services.float_status()
    {
        status.raise();
    }
}

/// Lowers the status of the D function whose criterion `services` work in (MOD's division).
pub(crate) fn clear(services: &EvalServices<'_>) {
    if let Some(status) = services.float_status() {
        status.take();
    }
}

/// The call of `spelling` as it starts: an operation that clears the status clears it before it
/// works, so a LAMBDA it calls meets a clear status (sweep280 lookup r10 F1:
/// `ISERROR(MAP(4,LAMBDA(v,SQRT(v))))` is FALSE while it is raised).
pub(crate) fn starting(spelling: &str, services: &EvalServices<'_>) {
    if let Some(status) = services.float_status()
        && CLEARS.binary_search(&spelling).is_ok()
    {
        status.take();
    }
}

/// The call of `spelling` (the entry `id`) that gave `result`, after it meets the status. An
/// operation that clears it clears it again as it ends (its own work may have raised it:
/// `LEN($Z$1)` leaves it clear where `$Z$1&""` raises it). A checked one lowers it, and its result
/// is #NUM! unless it is an error already (F1: `ERROR.TYPE(ROUND(#N/A,0))` is 7 and
/// `ERROR.TYPE(1/0)` 2 while it is raised, and it is lowered after either).
pub(crate) fn met(
    id: FunctionId,
    spelling: &str,
    services: &EvalServices<'_>,
    result: Result<CalcValue, FunctionFault>,
) -> Result<CalcValue, FunctionFault> {
    let Some(status) = services.float_status().filter(|status| status.is_raised()) else {
        return result;
    };
    let known = |names: &[&str]| names.binary_search(&spelling).is_ok();
    if known(PASSES) {
        result
    } else if known(CLEARS) {
        status.take();
        result
    } else if known(CHECKS) {
        status.take();
        result.map(|value| match value.core_ref() {
            CoreRef::Error(_) if value.callable_value().is_none() => value,
            _ => CalcValue::error(WorksheetErrorCode::Num),
        })
    } else {
        Err(FunctionFault::NotImplemented { id, argument: None })
    }
}

// Each operation as Excel showed it inside a criterion, given after record 1's criterion raised the
// status: `=IF(A2=1,ROUND(8E+307*2,-308),IF(A2=2,ISERROR(f),ISERROR(ROUND(1,0))))` over three
// records is 3 when f is checked, 0 when it clears, 5 when it is passed over (sweep280 lookup r10
// S1-S5, kept as lookup-r10-s1 .. -s5).
const PASSES: &[&str] = &[
    "%", "&", "*", "+", "-", "<", "<=", "<>", "=", ">", ">=", "CELL", "CHOOSE", "ERROR.TYPE",
    "HYPERLINK", "IF", "IFERROR", "IFNA", "IFS", "INDIRECT", "INFO", "ISBLANK", "ISERR", "ISERROR",
    "ISLOGICAL", "ISNA", "ISNONTEXT", "ISNUMBER", "ISREF", "ISTEXT", "SWITCH",
];

const CLEARS: &[&str] = &[
    "ACCRINTM", "ADDRESS", "AND", "ARABIC", "AREAS", "ARRAYTOTEXT", "ASC", "BAHTTEXT", "BETA.INV",
    "BETAINV", "BITAND", "BITLSHIFT", "BITOR", "BITRSHIFT", "BITXOR", "BYCOL", "BYROW", "CHAR",
    "CHOOSECOLS", "CHOOSEROWS", "CLEAN", "CODE", "COLUMN", "COLUMNS", "COMPLEX", "CONCAT",
    "CONCATENATE", "CONFIDENCE.T", "CONVERT", "COT", "COTH", "COUNT", "COUNTA", "COUPDAYBS",
    "COUPDAYS", "COUPDAYSNC", "COUPNCD", "COUPPCD", "CSC", "CSCH", "DATEVALUE", "DAYS", "DB",
    "DBCS", "DELTA", "DOLLAR", "DROP", "DURATION", "ENCODEURL", "EXACT", "F.INV", "F.INV.RT",
    "FALSE", "FILTER", "FILTERXML", "FIND", "FINDB", "FINV", "FIXED", "FORECAST.ETS",
    "FORECAST.ETS.CONFINT", "FORECAST.ETS.SEASONALITY", "FORECAST.ETS.STAT", "FORMULATEXT",
    "FVSCHEDULE", "GCD", "GESTEP", "HLOOKUP", "HSTACK", "IMABS", "IMAGINARY", "IMCONJUGATE",
    "IMEXP", "IMREAL", "IMSUB", "INDEX", "ISEVEN", "ISFORMULA", "ISODD", "ISOMITTED", "LEFT",
    "LEFTB", "LEN", "LENB", "LINEST", "LOOKUP", "LOWER", "MAP", "MATCH", "MDURATION", "MID", "MIDB",
    "N", "NETWORKDAYS", "NETWORKDAYS.INTL", "NOT", "NUMBERVALUE", "OFFSET", "OR", "PERCENTOF",
    "PROPER", "RAND", "REDUCE", "REGEXEXTRACT", "REGEXREPLACE", "REGEXTEST", "REPLACE", "REPLACEB",
    "REPT", "RIGHT", "RIGHTB", "ROMAN", "ROW", "ROWS", "SCAN", "SEARCH", "SEARCHB", "SEC", "SECH",
    "SHEET", "SHEETS", "SORT", "SORTBY", "SUBSTITUTE", "T", "T.INV.2T", "TAKE", "TANH", "TEXT",
    "TEXTAFTER", "TEXTBEFORE", "TEXTJOIN", "TEXTSPLIT", "TIMEVALUE", "TINV", "TOCOL", "TOROW",
    "TRANSPOSE", "TREND", "TRIM", "TRIMRANGE", "TRUE", "TYPE", "UNICHAR", "UNICODE", "UNIQUE",
    "UPPER", "USDOLLAR", "VALUE", "VALUETOTEXT", "VLOOKUP", "VSTACK", "WORKDAY", "WORKDAY.INTL",
    "WRAPCOLS", "XLOOKUP", "XMATCH", "XOR",
];

const CHECKS: &[&str] = &[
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
    "MEDIAN", "MIN", "MINA", "MINIFS", "MINUTE", "MINVERSE", "MIRR", "MMULT", "MOD", "MODE", "MODE.MULT",
    "MODE.SNGL", "MONTH", "MROUND", "MULTINOMIAL", "NEGBINOM.DIST", "NEGBINOMDIST", "NOMINAL",
    "NORM.DIST", "NORM.INV", "NORM.S.DIST", "NORM.S.INV", "NORMDIST", "NORMINV", "NORMSDIST",
    "NORMSINV", "NOW", "NPER", "NPV", "OCT2BIN", "OCT2DEC", "OCT2HEX", "ODD", "ODDFPRICE",
    "ODDFYIELD", "ODDLPRICE", "ODDLYIELD", "PDURATION", "PEARSON", "PERCENTILE", "PERCENTILE.EXC",
    "PERCENTILE.INC", "PERCENTRANK", "PERCENTRANK.EXC", "PERCENTRANK.INC", "PERMUT", "PERMUTATIONA",
    "PHI", "PHONETIC", "PI", "PMT", "POISSON", "POISSON.DIST", "POWER", "PPMT", "PRICE",
    "PRICEDISC", "PRICEMAT", "PROB", "PRODUCT", "PV", "QUARTILE", "QUARTILE.EXC", "QUARTILE.INC",
    "QUOTIENT", "RADIANS", "RANDBETWEEN", "RANK", "RANK.AVG", "RANK.EQ", "RATE", "RECEIVED",
    "ROUND", "ROUNDDOWN", "ROUNDUP", "RRI", "RSQ", "SECOND", "SERIESSUM", "SIGN", "SIN", "SINH",
    "SKEW", "SKEW.P", "SLN", "SLOPE", "SMALL", "SQRT", "SQRTPI", "STANDARDIZE", "STDEV", "STDEV.P",
    "STDEV.S", "STDEVA", "STDEVP", "STDEVPA", "STEYX", "SUBTOTAL", "SUM", "SUMIF", "SUMIFS",
    "SUMPRODUCT", "SUMSQ", "SUMX2MY2", "SUMX2PY2", "SUMXMY2", "SYD", "T.DIST", "T.DIST.2T",
    "T.DIST.RT", "T.INV", "T.TEST", "TAN", "TBILLEQ", "TBILLPRICE", "TBILLYIELD", "TDIST", "TIME",
    "TODAY", "TRIMMEAN", "TRUNC", "TTEST", "VAR", "VAR.P", "VAR.S", "VARA", "VARP", "VARPA", "VDB",
    "WEEKDAY", "WEEKNUM", "WEIBULL", "WEIBULL.DIST", "XIRR", "XNPV", "YEAR", "YEARFRAC", "YIELD",
    "YIELDDISC", "YIELDMAT", "Z.TEST", "ZTEST", "^",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_tables_are_sorted_and_apart() {
        for names in [PASSES, CLEARS, CHECKS] {
            assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
        }
        for name in PASSES.iter().chain(CLEARS) {
            assert!(CHECKS.binary_search(name).is_err(), "{name}");
        }
        for name in PASSES {
            assert!(CLEARS.binary_search(name).is_err(), "{name}");
        }
    }
}
