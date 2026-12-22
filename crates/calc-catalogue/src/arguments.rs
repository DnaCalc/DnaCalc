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
/// FALSE and TYPE of it 128, while a LAMBDA as the link location is #VALUE!).
pub fn takes_value_as_is(spelling: &str, index: usize) -> bool {
    AS_IS.binary_search(&spelling).is_ok()
        || matches!(
            (spelling, index),
            ("WRAPROWS" | "WRAPCOLS" | "REDUCE" | "SCAN", 2)
                | ("BYROW" | "BYCOL" | "HYPERLINK", 1)
                | ("TEXTSPLIT", 5)
        )
}

/// Whether `spelling` returns an array: given one value of an array that stands for a whole one
/// (TRANSPOSE or FILTER's fallback of an array taken out of a GROUPBY cell), its call is worked out
/// twice, over the whole array, which is what spills and what an operator or a function that runs
/// once per element takes, and over the one value, which is what a function reading the result
/// sees; every other function is worked out over both too, but shows the one value's answer and
/// carries the whole's for the calls given it (calc-value `CalcValue::with_whole`; Excel 16.0.20625,
/// sweep280 whole r15 tj1, tj2: `=SUM(t)` is 4 and `=VSTACK(SUM(t),0)` spills 20;0 for t standing
/// for 4;9;2;5, `=SEQUENCE(1,ROWS(t))` spills 1|2|3|4).
///
/// Excel 16.0.20625 (sweep280 stats r9 grp1, grp2; t = TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},
/// LAMBDA(x,{1,2,3}),0,0),1,2)), one value standing for {1;2;3}): `=MMULT(t,{1,1,1})` spills
/// three rows while `=ROWS(..)` of it is 1 and `=COLUMNS(..)` 3, `=MMULT({1,1,1},t)` is 6,
/// `=SORT(t,,-1)` spills 3;2;1 while `=INDEX(SORT(t,,-1),1,1)` is 1, `=XLOOKUP(2,t,{7;8;9})` is 8
/// and `=TYPE(..)` of it 16 (the #N/A a function sees), `=VSTACK(t,9)` spills 1;2;3;9 and
/// `=ROWS(..)` of it is 2, `=SUM(MMULT(u,u))` is 1 where `=SUM(MMULT(u,u)*1)` is 54; and so for
/// every name below. `=XMATCH(2,t)`, `=MATCH(2,t,0)` and `=VLOOKUP(2,t,1,0)` are #N/A, `=INDEX(t,2,1)`
/// #REF!, `=LOOKUP(2,t)` 1, `=MDETERM(u)` 1 and `=SUMPRODUCT(t,{1;1;1})` #VALUE!: they show the one
/// value's answer. MAP, BYROW, BYCOL, SCAN and REDUCE are not on the list ([`reads_one_value_whole`]).
pub fn returns_array(spelling: &str) -> bool {
    ARRAY_RESULTS.binary_search(&spelling).is_ok()
}

/// Whether `spelling` reads one value standing for a whole array as the whole array, as it is:
/// MAP, BYROW, BYCOL, SCAN and REDUCE, which run their LAMBDA over the elements, rows or columns
/// of an array. What they give is given on as one value too unless the LAMBDA worked it out
/// element by element (calc-func lambda_helpers; Excel 16.0.20625, sweep280 stats r9 grp3:
/// `=SUM(REDUCE(1,s,LAMBDA(a,v,a*v)))` is 20 and `=ROWS(MAP(s,LAMBDA(v,v+1)))` 3 with s standing
/// for {5;1;4}; money r11 OV2: `=ROWS(MAP(t,LAMBDA(v,v)))` is 1; whole r10 fr3, t standing for
/// 6;2;9;4: `=ROWS(MAP({1;2;3;4},t,LAMBDA(a,b,a+b)))` is 4 and `=REDUCE(t,{1;2},LAMBDA(a,v,a))`
/// spills 6;2;9;4).
pub fn reads_one_value_whole(spelling: &str) -> bool {
    matches!(spelling, "BYCOL" | "BYROW" | "MAP" | "REDUCE" | "SCAN")
}

/// Whether a formula that calls `spelling` shows its answer over the whole array wherever it was
/// worked out over one value standing for one (calc-value `CalcValue::with_whole`), its own call's
/// and every other's: CELL. Excel 16.0.20625 (cfr2 fx-fn-ff0-2, U standing for 3;1;4, so COUNT(U)
/// is 1 over the one value and 3 over the whole, A1:A5 holding 10..50 and B1:B5 1..5):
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
