//! Which functions take a value as it is, and which are the Analysis ToolPak's: the two facts
//! about a function that decide what a LAMBDA, an omitted argument and a reference of several
//! areas become before its kernel runs (calc-func's `call` module applies them).

/// Whether `spelling` reads its arguments as the Analysis ToolPak's functions do (they, and
/// NETWORKDAYS.INTL, WORKDAY.INTL, ERF.PRECISE and ERFC.PRECISE): an argument left out at a required position is #N/A, read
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
/// `=DEC2HEX(10,)` is A), and one left out in the repeated list of IMSUM, IMPRODUCT, GCD, LCM and
/// MULTINOMIAL is passed over (`=IMPRODUCT("1+i",)` is 1+i, `=IMSUM("4-i",)` 4-i, `=GCD(4,)` 4,
/// `=MULTINOMIAL(2,)` 1). A function of one argument is written without it only through an
/// optional parameter: `=LAMBDA([x],IMABS(x))()` is #N/A, as ISEVEN, SQRTPI, ERFC, BIN2DEC and
/// FACTDOUBLE are there (sweep280 misc1). ERF.PRECISE and ERFC.PRECISE read their argument as ERF
/// and ERFC do: `=LAMBDA([x],ERF.PRECISE(x))()` and `=LAMBDA([x],ERFC.PRECISE(x))()` are #N/A, as
/// `=LAMBDA([x],ERF(x))()` is, and so is `=ERF.PRECISE(IF(TRUE,))`, while `=LAMBDA([x],ERF.PRECISE(x+0))()`
/// is 0 and GAMMALN.PRECISE, CEILING.PRECISE and FLOOR.PRECISE read it as 0; `=ERF.PRECISE((A1,A2))`
/// and `=ERF.PRECISE(TRUE)` are #VALUE!, and 256 characters computed #VALUE! where 255 are read
/// (sweep280 stats r7 precise1, money r10 L2 and L3, cfr2 N05).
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
    toolpak(spelling)
}

/// Whether `spelling`, worked out for each element of an array given as its first argument, takes text of at most 255
/// UTF-16 code units there: longer text among an element's arguments is read as #VALUE!. It holds wherever the text
/// comes from, a cell and a constant included, and also for an array of one element. A call for a single value has no
/// such bound, not even one whose replacement is an array, and neither have the other functions that take any value as
/// it is, but for ERROR.TYPE, which has it always.
///
/// Excel 16.0.20729 (27 December 2026, en-ZA, engine cases lifted-text-choose, -others, -arrays, -errors, -readers and
/// -fresh; A2 holds 256 characters, A3 `key`): `=CHOOSE({1;2},A2,"y")` is #VALUE!|y, `=CHOOSE(SEQUENCE(1),A2,"y")`
/// #VALUE!, `=IFERROR(A2:A3&"","e")` e|key, `=IFERROR({1;#N/A},A2)` and `=IFNA({1;#N/A},A2)` 1|#VALUE!, and
/// `=IFNA(A2:A3,"e")` #VALUE!|key. `=CHOOSE(1,A2,"y")`, `=IFERROR(A2,"e")`, `=IFERROR(A2,{"a";"b"})` and
/// `=IFERROR(1/0,A2:A3)` give the text whole, as do IF, IFS, SWITCH, `&`, T, INDEX, XLOOKUP, FILTER, MAP and the text
/// functions.
pub fn bounds_lifted_text(spelling: &str) -> bool {
    matches!(spelling, "CHOOSE" | "IFERROR" | "IFNA")
}

/// Whether an argument left out at the required position `index` of a ToolPak function reaches it
/// as left out, to take its default, instead of #N/A ([`toolpak`]): the par of ACCRINT and
/// ACCRINTM, which Microsoft documents as 1,000 when omitted, though both need it written in its
/// place (Excel 16.0.20625, sweep280 money/ACCR-PAR: `=ACCRINT(45000,45180,45100,0.05,,2,0)` is
/// 13.61111111111111, `=ACCRINTM(45000,45180,0.05,)` 24.444444444444443, `=ACCRINTM(45000,45180,
/// 0.05)` is refused at entry, and `=ACCRINT(45000,45180,45100,0.05,,#DIV/0!,0)` is #DIV/0!).
pub fn omitted_takes_default(spelling: &str, index: usize) -> bool {
    matches!((spelling, index), ("ACCRINT", 4) | ("ACCRINTM", 3))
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
/// `=IMABS(..)` and `=CONVERT(..,"ft","in")` are #VALUE!). The value that WRAPROWS, WRAPCOLS and
/// TEXTSPLIT pad with is passed on too (sweep280 misc1: `=WRAPROWS({1,2,3},2,LAMBDA(x,x))` shows
/// #CALC! in the last place). BYROW, BYCOL, REDUCE and SCAN call the function they are given, and
/// an array of functions one after the other, each result at its first value (sweep280 callit2:
/// `=BYROW({1;2},VSTACK(SUM,MAX))` is 1;1 and `=BYROW({1,2;3,4},INDEX(HSTACK(SUM,MAX),{1;2}))` 3;2);
/// MAP and MAKEARRAY give #VALUE! for an array there. HYPERLINK gives its friendly name back as it
/// is (sweep280 money r5 HYPL: `=HYPERLINK("http://x",LAMBDA(x,x))` shows #CALC!, ISERROR of it is
/// FALSE and TYPE of it 128, while a LAMBDA as the link location is #VALUE!). FIELDVALUE of one is
/// #FIELD!, while one as the field name is #VALUE! (Excel 16.0.20729, functions-after-the-update).
pub fn takes_value_as_is(spelling: &str, index: usize) -> bool {
    AS_IS.binary_search(&spelling).is_ok()
        || matches!(
            (spelling, index),
            ("WRAPROWS" | "WRAPCOLS" | "REDUCE" | "SCAN", 2)
                | ("BYROW" | "BYCOL" | "HYPERLINK", 1)
                | ("TEXTSPLIT", 5)
                | ("FIELDVALUE", 0)
        )
}

/// Whether argument `index` of `spelling` takes, in an ordinary formula, one value of what IF or CHOOSE gives there, as
/// it takes one cell of a range: a delimiter and what TEXTSPLIT fills with. `=TEXTBEFORE(A1,@IF(A2,{"-",":"},":"))` and
/// `=TEXTAFTER(A1,@CHOOSE({1,2},"-",":"))` use the first delimiter, `=TEXTBEFORE(A1,{"-",":"})` both. A name
/// of `={"-",":"}` gives the first one too, `=TEXTBEFORE(A1,@SepHere)` (Excel 16.0.20729, engine cases ms-delimgrid-*).
pub fn takes_one_choice(spelling: &str, index: usize) -> bool {
    matches!((spelling, index), ("TEXTBEFORE" | "TEXTAFTER", 1) | ("TEXTSPLIT", 1 | 2 | 5))
}

/// Whether argument `index` of the `count` arguments of a call of `spelling` is a list or block that a blank value
/// can't be: the call is #VALUE! then. Such a value is what IFERROR, IFNA or a plus sign gives for a blank cell, no
/// reference to it: `=FREQUENCY({0;2},IFERROR(B1,0))`, `=VSTACK(+A1,3)` and `=MAP(IFNA(B1,0),LAMBDA(x,1))` are #VALUE!
/// while B1 and A1 are blank, `=VSTACK(B1,3)` and `=VSTACK(B1+0,3)` are not. An error in an argument before it comes
/// first. SORT, UNIQUE, TRANSPOSE and EXPAND take the blank as 0 (Excel 16.0.20729, engine cases ms-histedit-* and
/// ms-countgrid-*).
pub fn refuses_a_blank_value(spelling: &str, index: usize, count: usize) -> bool {
    match spelling {
        "VSTACK" | "HSTACK" => true,
        "MAP" => index + 1 < count,
        "TOROW" | "TOCOL" | "CHOOSECOLS" | "CHOOSEROWS" | "TAKE" | "DROP" | "FILTER" | "WRAPROWS" | "WRAPCOLS" | "BYROW"
        | "BYCOL" => index == 0,
        "REDUCE" | "SCAN" => index == 1,
        "FORECAST" | "FORECAST.LINEAR" => index == 1 || index == 2,
        "FREQUENCY" => index < 2,
        _ => index < 2 && compares_two_lists(spelling),
    }
}

/// Whether `spelling` works on two lists side by side. Given a blank value it can't take
/// ([`refuses_a_blank_value`]), such a function is the error of a cell given before it, where there is one:
/// `=SUMXMY2(A1,IFERROR(B1,0))` and `=CORREL(A1,+B1)` are #N/A while A1 is #N/A and B1 blank. A range of two cells
/// says nothing: `=CORREL(A1:A2,+B1)` is #VALUE! (Excel 16.0.20729, docs/reviews/smart-fuzzer/earlier-error.md).
/// FREQUENCY is #VALUE! in both (engine case ms-histedit-priority).
pub fn compares_two_lists(spelling: &str) -> bool {
    matches!(
        spelling,
        "PROB" | "CORREL" | "PEARSON" | "COVAR" | "COVARIANCE.P" | "COVARIANCE.S" | "SLOPE" | "INTERCEPT"
            | "RSQ" | "STEYX" | "SUMX2MY2" | "SUMX2PY2" | "SUMXMY2" | "TTEST" | "T.TEST" | "FTEST" | "F.TEST"
            | "CHITEST" | "CHISQ.TEST" | "FORECAST" | "FORECAST.LINEAR"
    )
}

/// Whether `spelling` returns an array: such a call reads what an operator worked out over an array
/// taken out of a group's cell as the whole array, where any other that aggregates reads its first
/// element (calc-value `CalcArray::value_boxed`; Excel 16.0.20625, sweep280 whole r14 op1, op2, B
/// the box {8;3}: `=SUM(B+0)` is 8, `=SUM(TAKE(B+0,2))` and `=SUM(VSTACK(B+0))` 11).
pub fn returns_array(spelling: &str) -> bool {
    ARRAY_RESULTS.binary_search(&spelling).is_ok()
}

/// Whether every part of a formula that calls `spelling` reads an array held in a group's cell as
/// the array it is, though Excel stores the formula as an ordinary one: CELL. Excel 16.0.20625
/// (cfr2 fx-fn-ff0-2, U standing for 3;1;4 taken out of a group's cell by TRANSPOSE, so COUNT(U) is
/// 1 in an ordinary formula and 3 in an array formula, A1:A5 holding 10..50 and B1:B5 1..5):
/// `=CELL("row",XLOOKUP(COUNT(U),B1:B5,A1:A5))` 3, `=CELL("row",OFFSET(A1,COUNT(U),0))` 4,
/// `=CELL("contents",CHOOSE(COUNT(U),A1,A2,A3))` 30, `=CELL("address",A1)&COUNT(U)` $A$13 and
/// `=CELL(IF(COUNT(U)=3,"row","col"),C1)` 1, while without CELL `=ROW(XLOOKUP(..))` is 1,
/// `=ROW(OFFSET(A1,COUNT(U),0))` 2 and `=CHOOSE(COUNT(U),A1,A2,A3)` 10, also with `+0*NOW()` or
/// `+0*RAND()` added: it is not CELL's volatility.
pub fn shows_answer_over_whole(spelling: &str) -> bool {
    spelling == "CELL"
}

/// Sorted for [`returns_array`].
const ARRAY_RESULTS: &[&str] = &[
    "CHOOSECOLS", "CHOOSEROWS", "DROP", "EXPAND", "FILTER", "FREQUENCY", "GROUPBY", "GROWTH",
    "HSTACK", "LINEST", "LOGEST", "MAKEARRAY", "MINVERSE", "MMULT", "MODE.MULT", "MUNIT", "PIVOTBY",
    "RANDARRAY", "SEQUENCE", "SORT", "SORTBY", "TAKE", "TEXTSPLIT", "TOCOL", "TOROW", "TRANSPOSE",
    "TREND", "TRIMRANGE", "UNIQUE", "VSTACK", "WRAPCOLS", "WRAPROWS", "XLOOKUP",
];

/// Sorted for [`toolpak`].
const TOOLPAK: &[&str] = &[
    "ACCRINT", "ACCRINTM", "AMORDEGRC", "AMORLINC", "BESSELI", "BESSELJ", "BESSELK", "BESSELY",
    "BIN2DEC", "BIN2HEX", "BIN2OCT", "COMPLEX", "CONVERT", "COUPDAYBS", "COUPDAYS", "COUPDAYSNC",
    "COUPNCD", "COUPNUM", "COUPPCD", "CUMIPMT", "CUMPRINC", "DEC2BIN", "DEC2HEX", "DEC2OCT",
    "DELTA", "DISC", "DOLLARDE", "DOLLARFR", "DURATION", "EDATE", "EFFECT", "EOMONTH", "ERF",
    "ERF.PRECISE", "ERFC", "ERFC.PRECISE", "FACTDOUBLE", "FVSCHEDULE", "GCD", "GESTEP", "HEX2BIN",
    "HEX2DEC", "HEX2OCT", "IMABS",
    "IMAGINARY", "IMARGUMENT", "IMCONJUGATE", "IMCOS", "IMCOSH", "IMCOT", "IMCSC", "IMCSCH",
    "IMDIV", "IMEXP", "IMLN", "IMLOG10", "IMLOG2", "IMPOWER", "IMPRODUCT", "IMREAL", "IMSEC",
    "IMSECH", "IMSIN", "IMSINH", "IMSQRT", "IMSUB", "IMSUM", "IMTAN", "INTRATE", "ISEVEN", "ISODD",
    "LCM", "MDURATION", "MROUND", "MULTINOMIAL", "NETWORKDAYS", "NETWORKDAYS.INTL", "NOMINAL",
    "OCT2BIN", "OCT2DEC", "OCT2HEX", "ODDFPRICE", "ODDFYIELD", "ODDLPRICE", "ODDLYIELD", "PRICE",
    "PRICEDISC", "PRICEMAT", "QUOTIENT", "RANDBETWEEN", "RECEIVED", "SERIESSUM", "SQRTPI",
    "TBILLEQ", "TBILLPRICE", "TBILLYIELD", "WEEKNUM", "WORKDAY", "WORKDAY.INTL", "XIRR", "XNPV",
    "YEARFRAC", "YIELD", "YIELDDISC", "YIELDMAT",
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
        for list in [TOOLPAK, AS_IS, ARRAY_RESULTS] {
            assert!(list.windows(2).all(|pair| pair[0] < pair[1]), "{list:?}");
            for name in list {
                assert!(crate::named(name).is_some(), "{name}");
            }
        }
        assert!(toolpak("PRICE") && !toolpak("ROUND"));
        assert!(takes_value_as_is("ISERROR", 0) && !takes_value_as_is("VALUE", 0));
    }
}

/// Whether argument `index` of `spelling` is asked only which cells it is, so that what they hold
/// never reaches the answer: `=ROW(D1)` in D1 is 4 and no circular reference, and OFFSET starts
/// from its first argument without reading it. CELL and SHEET take other questions and are not here.
pub fn asks_only_which_cells(spelling: &str, index: usize) -> bool {
    index == 0 && matches!(spelling, "ROW" | "COLUMN" | "ROWS" | "COLUMNS" | "AREAS" | "ISREF" | "OFFSET")
}
