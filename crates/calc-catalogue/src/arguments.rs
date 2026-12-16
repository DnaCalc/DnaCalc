//! Which functions take a value as it is, and which are the Analysis ToolPak's: the two facts
//! about a function that decide what a LAMBDA, an omitted argument and a reference of several
//! areas become before its kernel runs (calc-func's `call` module applies them).

/// Whether `spelling` reads its arguments as the Analysis ToolPak's functions do (they, and
/// NETWORKDAYS.INTL and WORKDAY.INTL): an argument left out at a required position is #N/A, read
/// as that argument's value in the function's own order, where every other function reads it as
/// 0, as an operator would; and a reference of several areas is #VALUE! (`=IMSUM((A1:A2,B1:B3),"4-i")`,
/// `=MULTINOMIAL(2,(A1:A2,B1:B3),1)` and `=XIRR((A1:A2,B1:B3),C2:C3)` are #VALUE! in the grid
/// of sweep280, where SUM reads every area).
///
/// Excel 16.0.20625 (Touchstone, en-ZA, lane cf-stats, 2026-12-16; `stats/args.txt` and
/// `stats/toolpak.txt`, 112 calls): PRICE, COUPDAYS, IMSUM, IMSUB, MULTINOMIAL, CONVERT,
/// SERIESSUM, XNPV, EOMONTH, EDATE, WORKDAY, NETWORKDAYS, YEARFRAC, DEC2HEX, BESSELJ, ERF, GCD,
/// LCM, QUOTIENT, MROUND, RANDBETWEEN, DELTA, GESTEP, COMPLEX, NOMINAL, EFFECT, DOLLARDE,
/// ACCRINTM, DISC, TBILLEQ, ACCRINT, AMORDEGRC, AMORLINC, the other Bessel and radix functions,
/// the COUP functions, CUMIPMT, CUMPRINC, DOLLARFR, FVSCHEDULE, IMDIV, IMPOWER, IMPRODUCT,
/// INTRATE, MDURATION, DURATION, the ODD functions, PRICEDISC, PRICEMAT, RECEIVED, the TBILL
/// functions, WEEKNUM, XIRR, the YIELD functions, NETWORKDAYS.INTL and WORKDAY.INTL with their
/// first argument left out are #N/A; `=PRICE(,#DIV/0!,...)`, `=COMPLEX(,#DIV/0!)` and
/// `=EOMONTH(,TRUE)` are #N/A, `=PRICE(#DIV/0!,,...)` and `=EOMONTH(TRUE,)` are #DIV/0! and
/// #VALUE!. ROUND, MOD, POWER, DATE, NPV, PMT, CEILING, FLOOR, ATAN2, COMBIN, LOG, BASE,
/// DECIMAL, BITAND, DAYS, DB, NORM.DIST, BINOM.DIST, DAYS360, LEFT, TEXT, DOLLAR and STANDARDIZE
/// read it as 0. An optional argument left out takes its default (`=PRICE(...,2,)` is 100,
/// `=DEC2HEX(10,)` is A), and one left out in a list after the first is passed over
/// ([`omitted_list_argument_is_skipped`]).
pub fn toolpak(spelling: &str) -> bool {
    TOOLPAK.binary_search(&spelling).is_ok()
}

/// Whether `spelling`, a function of the Analysis ToolPak, takes text of at most 255 UTF-16 code
/// units where it reads a value: longer text a formula computed, an array's element included, is
/// #VALUE! as that argument's value, while the same text read from a cell is taken whole. The
/// functions that take a list there (IMSUM, IMPRODUCT) have no such bound.
///
/// Excel 16.0.20625 (2026-12-16, sweep280, 114 calls; A1 holds 255 zeros and a 1):
/// `=IMABS(A1&"")`, `=LET(x,A1&"",IMABS(x))`, `=IMSUB(A1&"",1)`, `=HEX2DEC(A1&"")` and
/// `=CONVERT(1,REPT("m",256),#N/A)` are #VALUE!, `=IMSUB(#DIV/0!,A1&"")` #DIV/0!, and
/// `=IMABS(HSTACK(A1,1))` #VALUE! | 1; `=IMABS(A1)`, `=IMABS(INDEX(A1:A2,1))`, `=LET(x,A1,IMABS(x))`
/// and `=IMSUM(A1&"")` are 1.
pub fn bounds_computed_text(spelling: &str) -> bool {
    toolpak(spelling) || TOOLPAK_UNARY.binary_search(&spelling).is_ok()
}

/// Whether an argument left out at position `index`, past the required ones, of a ToolPak function
/// ([`toolpak`]) is passed over: a position in
/// the repeated list of IMSUM, IMPRODUCT, GCD, LCM and MULTINOMIAL (Excel 16.0.20625, lane
/// cf-stats: `=IMPRODUCT("1+i",)` is 1+i, `=IMSUM("4-i",)` 4-i, `=GCD(4,)` 4, `=MULTINOMIAL(2,)`
/// 1).
pub fn omitted_list_argument_is_skipped(spelling: &str, index: usize, min: usize, parameters: usize, max: usize) -> bool {
    toolpak(spelling) && index >= min && max > parameters && index + 1 >= parameters
}

/// Whether `spelling` takes a value as it is, asking what kind of value it is, comparing it or
/// passing it on, and so is given a LAMBDA as itself; every other function reading a value
/// parameter is given #VALUE! for it (Excel 16.0.20625, lane cf-stats and the grid of sweep280:
/// `=ISERROR(LAMBDA(x,x))`, `=ISERR(..)` and `=ISNUMBER(..)` are FALSE, `=ERROR.TYPE(..)` is
/// #N/A, `=VALUETOTEXT(..)` is λ, `=MATCH(LAMBDA(x,x),{1;2;3},0)`, VLOOKUP, HLOOKUP, LOOKUP,
/// XLOOKUP and XMATCH of it are #N/A, `=SWITCH(2,2,LAMBDA(x,x),3)` is #CALC!, as is
/// `=TEXTBEFORE("a@b","x",1,0,0,LAMBDA(x,x))` (TEXTAFTER alike; their other arguments read it as
/// #VALUE!, sweep280 text/r3/gridrows.txt and order2.txt), and
/// `=SWITCH(2,LAMBDA(x,x),1,{1,2},3)` #N/A, while `=VALUE(..)`, `=ABS(..)`, `=TEXT(..,"0")`,
/// `=IMABS(..)` and `=CONVERT(..,"ft","in")` are #VALUE!).
pub fn takes_value_as_is(spelling: &str) -> bool {
    AS_IS.binary_search(&spelling).is_ok()
}

/// Sorted for [`toolpak`]. The functions of one argument (IMABS, ISEVEN, SQRTPI and the like) are
/// left out: Excel takes no call of one of them with its argument left out (`=IMABS(,)` is refused).
const TOOLPAK: &[&str] = &[
    "ACCRINT", "ACCRINTM", "AMORDEGRC", "AMORLINC", "BESSELI", "BESSELJ", "BESSELK", "BESSELY",
    "BIN2HEX", "BIN2OCT", "COMPLEX", "CONVERT", "COUPDAYBS", "COUPDAYS", "COUPDAYSNC", "COUPNCD",
    "COUPNUM", "COUPPCD", "CUMIPMT", "CUMPRINC", "DEC2BIN", "DEC2HEX", "DEC2OCT", "DELTA", "DISC",
    "DOLLARDE", "DOLLARFR", "DURATION", "EDATE", "EFFECT", "EOMONTH", "ERF", "FVSCHEDULE", "GCD",
    "GESTEP", "HEX2BIN", "HEX2OCT", "IMDIV", "IMPOWER", "IMPRODUCT", "IMSUB", "IMSUM", "INTRATE",
    "LCM", "MDURATION", "MROUND", "MULTINOMIAL", "NETWORKDAYS", "NETWORKDAYS.INTL", "NOMINAL",
    "OCT2BIN", "OCT2HEX", "ODDFPRICE", "ODDFYIELD", "ODDLPRICE", "ODDLYIELD", "PRICE", "PRICEDISC",
    "PRICEMAT", "QUOTIENT", "RANDBETWEEN", "RECEIVED", "SERIESSUM", "TBILLEQ", "TBILLPRICE",
    "TBILLYIELD", "WEEKNUM", "WORKDAY", "WORKDAY.INTL", "XIRR", "XNPV", "YEARFRAC", "YIELD",
    "YIELDDISC", "YIELDMAT",
];

/// The ToolPak's functions of one argument, for which leaving it out is no question. Sorted for
/// [`bounds_computed_text`].
const TOOLPAK_UNARY: &[&str] = &[
    "BIN2DEC", "ERFC", "FACTDOUBLE", "HEX2DEC", "IMABS", "IMAGINARY", "IMARGUMENT", "IMCONJUGATE",
    "IMCOS", "IMCOSH", "IMCOT", "IMCSC", "IMCSCH", "IMEXP", "IMLN", "IMLOG10", "IMLOG2", "IMREAL",
    "IMSEC", "IMSECH", "IMSIN", "IMSINH", "IMSQRT", "IMTAN", "ISEVEN", "ISODD", "OCT2DEC", "SQRTPI",
];

/// Sorted for [`takes_value_as_is`].
const AS_IS: &[&str] = &[
    "ERROR.TYPE", "HLOOKUP", "IFS", "ISBLANK", "ISERR", "ISERROR", "ISLOGICAL", "ISNA",
    "ISNONTEXT", "ISNUMBER", "ISTEXT", "LOOKUP", "MATCH", "SWITCH", "TEXTAFTER", "TEXTBEFORE",
    "VALUETOTEXT", "VLOOKUP", "XLOOKUP", "XMATCH",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_lists_are_sorted_declared_names() {
        for list in [TOOLPAK, TOOLPAK_UNARY, AS_IS] {
            assert!(list.windows(2).all(|pair| pair[0] < pair[1]), "{list:?}");
            for name in list {
                assert!(crate::named(name).is_some(), "{name}");
            }
        }
        assert!(toolpak("PRICE") && !toolpak("ROUND"));
        assert!(takes_value_as_is("ISERROR") && !takes_value_as_is("VALUE"));
    }
}
