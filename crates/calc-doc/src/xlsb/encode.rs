//! Writing a formula's text as the parsed tokens of a binary workbook (dc-snz.14): the inverse of
//! [`super::formula::print`] for the formulas whose tokens Excel's own files show, refusing every
//! other (`None`). Tokens follow MS-XLSB 2.2.2 and 2.5.98 (Rgce, Ptg); where Excel's bytes and the
//! specification's wording differ (the offsets of PtgAttrIfError and PtgAttrChoose), the encoder
//! writes Excel's bytes. An operand's class (reference, value, array: the type bits of PtgRef,
//! PtgArea, PtgName, PtgFunc, PtgFuncVar) is what the operand's place asks for: a cell formula's
//! result and an operator's operand a value, a `ref` parameter a reference, a `ref / val`
//! parameter a reference when the operand is one (the parameter kinds of [`super::parameters`]).
//! A function is written only when its number is in [`VERIFIED`], the functions whose every
//! token, classes included, the encoder reproduced from formulas Excel wrote; and a token only in
//! a class those formulas showed for its kind (no function call as an array).

use super::formula::{Context, Layout, SupBook};
use calc_fml::syntax::{SyntaxChild, SyntaxKind, SyntaxNode, Token, TokenKind};

/// The functions (by number) whose formulas in Excel-written binary workbooks the encoder
/// reproduced token for token, with no formula of them written otherwise, and the parameter kinds
/// (`v`, `r`, `x`) in which those formulas held a reference, a name or a function call (whose
/// class the encoder chose and Excel's bytes confirmed). An argument of another kind holding one
/// is not written: its class is unverified (an array parameter writes array class, as
/// SUMPRODUCT's does). Oracle: 172,260 cell formulas of 291 binary workbooks Excel saved (the
/// fixtures and the corpus's dc5sr-ofgem, dc5sr-measure and dc5sr-run1 `.unchanged.xlsb` files), and
/// 113,570 formulas of 546 public workbooks (25 Dec 2026, `formulas_of_other_files_compared_with_excels`).
const VERIFIED: &[(u16, &str)] = &[
    (0, "x"), // COUNT
    (1, "xw"), // IF
    (2, "v"), // ISNA
    (3, "v"), // ISERROR
    (4, "x"), // SUM
    (5, "x"), // AVERAGE
    (6, "x"), // MIN
    (7, "x"), // MAX
    (8, "r"), // ROW
    (9, "r"), // COLUMN
    (10, ""), // NA
    (11, "vx"), // NPV
    (12, "x"), // STDEV
    (13, "v"), // DOLLAR
    (14, "v"), // FIXED
    (15, "v"), // SIN
    (16, "v"), // COS
    (17, "v"), // TAN
    (18, "v"), // ATAN
    (19, ""), // PI
    (20, "v"), // SQRT
    (21, "v"), // EXP
    (22, "v"), // LN
    (23, "v"), // LOG10
    (24, "v"), // ABS
    (25, "v"), // INT
    (26, "v"), // SIGN
    (27, "v"), // ROUND
    (28, "vy"), // LOOKUP
    (29, "ys"), // INDEX
    (30, "v"), // REPT
    (31, "v"), // MID
    (32, "v"), // LEN
    (33, "v"), // VALUE
    (34, ""), // TRUE
    (35, ""), // FALSE
    (36, "x"), // AND
    (37, "x"), // OR
    (38, "v"), // NOT
    (39, "v"), // MOD
    (40, "rq"), // DCOUNT
    (41, "rq"), // DSUM
    (42, "rq"), // DAVERAGE
    (43, "rq"), // DMIN
    (44, "rq"), // DMAX
    (45, "rq"), // DSTDEV
    (46, "x"), // VAR
    (47, "rq"), // DVAR
    (48, "v"), // TEXT
    (49, "qy"), // LINEST
    (50, "qy"), // TREND
    (51, "qy"), // LOGEST
    (52, "qy"), // GROWTH
    (55, "x"), // RETURN
    (56, "v"), // PV
    (57, "v"), // FV
    (58, "v"), // NPER
    (59, "v"), // PMT
    (60, "v"), // RATE
    (61, "vy"), // MIRR
    (62, "vy"), // IRR
    (63, ""), // RAND
    (64, "vxq"), // MATCH
    (65, "v"), // DATE
    (66, "v"), // TIME
    (67, "v"), // DAY
    (68, "v"), // MONTH
    (69, "v"), // YEAR
    (70, "v"), // WEEKDAY
    (71, "v"), // HOUR
    (72, "v"), // MINUTE
    (73, "v"), // SECOND
    (74, ""), // NOW
    (75, "r"), // AREAS
    (76, "y"), // ROWS
    (77, "y"), // COLUMNS
    (78, "vr"), // OFFSET
    (81, ""), // ARGUMENT
    (82, "v"), // SEARCH
    (83, "w"), // TRANSPOSE
    (86, "t"), // TYPE
    (97, "v"), // ATAN2
    (98, "v"), // ASIN
    (99, "v"), // ACOS
    (100, "xw"), // CHOOSE
    (101, "xs"), // HLOOKUP
    (102, "xs"), // VLOOKUP
    (105, "x"), // ISREF
    (109, "v"), // LOG
    (111, "v"), // CHAR
    (112, "v"), // LOWER
    (113, "v"), // UPPER
    (114, "v"), // PROPER
    (115, "v"), // LEFT
    (116, "v"), // RIGHT
    (117, "v"), // EXACT
    (118, "v"), // TRIM
    (119, "v"), // REPLACE
    (120, "v"), // SUBSTITUTE
    (121, "v"), // CODE
    (124, "v"), // FIND
    (125, "rs"), // CELL
    (126, "v"), // ISERR
    (127, "v"), // ISTEXT
    (128, "v"), // ISNUMBER
    (129, "v"), // ISBLANK
    (130, "q"), // T
    (131, "q"), // N
    (140, "v"), // DATEVALUE
    (141, "v"), // TIMEVALUE
    (142, "v"), // SLN
    (143, "v"), // SYD
    (144, "v"), // DDB
    (148, "v"), // INDIRECT
    (162, "v"), // CLEAN
    (163, "a"), // MDETERM
    (164, "a"), // MINVERSE
    (165, "a"), // MMULT
    (167, "v"), // IPMT
    (168, "v"), // PPMT
    (169, "x"), // COUNTA
    (183, "x"), // PRODUCT
    (184, "v"), // FACT
    (189, "rq"), // DPRODUCT
    (190, "v"), // ISNONTEXT
    (193, "x"), // STDEVP
    (194, "x"), // VARP
    (195, "rq"), // DSTDEVP
    (196, "rq"), // DVARP
    (197, "v"), // TRUNC
    (198, "v"), // ISLOGICAL
    (199, "rq"), // DCOUNTA
    (204, "v"), // USDOLLAR
    (205, "v"), // FINDB
    (206, "v"), // SEARCHB
    (207, "v"), // REPLACEB
    (208, "v"), // LEFTB
    (209, "v"), // RIGHTB
    (210, "v"), // MIDB
    (211, "v"), // LENB
    (212, "v"), // ROUNDUP
    (213, "v"), // ROUNDDOWN
    (214, "v"), // ASC
    (215, "v"), // DBCS
    (216, "vr"), // RANK
    (219, "v"), // ADDRESS
    (220, "v"), // DAYS360
    (221, ""), // TODAY
    (222, "v"), // VDB
    (227, "x"), // MEDIAN
    (228, "a"), // SUMPRODUCT
    (229, "v"), // SINH
    (230, "v"), // COSH
    (231, "v"), // TANH
    (232, "v"), // ASINH
    (233, "v"), // ACOSH
    (234, "v"), // ATANH
    (235, "rq"), // DGET
    (244, "v"), // INFO
    (247, "v"), // DB
    (252, "y"), // FREQUENCY
    (257, ""), // EVALUATE
    (261, "v"), // ERROR.TYPE
    (269, "x"), // AVEDEV
    (270, "v"), // BETADIST
    (271, "v"), // GAMMALN
    (272, "v"), // BETAINV
    (273, "v"), // BINOMDIST
    (274, "v"), // CHIDIST
    (275, "v"), // CHIINV
    (276, "v"), // COMBIN
    (277, "v"), // CONFIDENCE
    (278, "v"), // CRITBINOM
    (279, "v"), // EVEN
    (280, "v"), // EXPONDIST
    (281, "v"), // FDIST
    (282, "v"), // FINV
    (283, "v"), // FISHER
    (284, "v"), // FISHERINV
    (285, "v"), // FLOOR
    (286, "v"), // GAMMADIST
    (287, "v"), // GAMMAINV
    (288, "v"), // CEILING
    (289, "v"), // HYPGEOMDIST
    (290, "v"), // LOGNORMDIST
    (291, "v"), // LOGINV
    (292, "v"), // NEGBINOMDIST
    (293, "v"), // NORMDIST
    (294, "v"), // NORMSDIST
    (295, "v"), // NORMINV
    (296, "v"), // NORMSINV
    (297, "v"), // STANDARDIZE
    (298, "v"), // ODD
    (299, "v"), // PERMUT
    (300, "v"), // POISSON
    (301, "v"), // TDIST
    (302, "v"), // WEIBULL
    (303, "a"), // SUMXMY2
    (304, "a"), // SUMX2MY2
    (305, "a"), // SUMX2PY2
    (306, "a"), // CHITEST
    (307, "a"), // CORREL
    (308, "a"), // COVAR
    (309, "va"), // FORECAST
    (310, "a"), // FTEST
    (311, "a"), // INTERCEPT
    (312, "a"), // PEARSON
    (313, "a"), // RSQ
    (314, "a"), // STEYX
    (315, "a"), // SLOPE
    (316, "va"), // TTEST
    (317, "va"), // PROB
    (318, "x"), // DEVSQ
    (319, "x"), // GEOMEAN
    (320, "x"), // HARMEAN
    (321, "x"), // SUMSQ
    (322, "x"), // KURT
    (323, "x"), // SKEW
    (324, "vx"), // ZTEST
    (325, "vx"), // LARGE
    (326, "vx"), // SMALL
    (327, "vx"), // QUARTILE
    (328, "vx"), // PERCENTILE
    (329, "vx"), // PERCENTRANK
    (330, "a"), // MODE
    (331, "vx"), // TRIMMEAN
    (332, "v"), // TINV
    (336, "v"), // CONCATENATE
    (337, "v"), // POWER
    (342, "v"), // RADIANS
    (343, "v"), // DEGREES
    (344, "vr"), // SUBTOTAL
    (345, "rv"), // SUMIF
    (346, "vr"), // COUNTIF
    (347, "r"), // COUNTBLANK
    (350, "v"), // ISPMT
    (351, "v"), // DATEDIF
    (352, "v"), // DATESTRING
    (353, "v"), // NUMBERSTRING
    (354, "v"), // ROMAN
    (358, "x"), // GETPIVOTDATA
    (359, "ws"), // HYPERLINK
    (360, "r"), // PHONETIC
    (361, "x"), // AVERAGEA
    (362, "x"), // MAXA
    (363, "x"), // MINA
    (364, "x"), // STDEVPA
    (365, "x"), // VARPA
    (366, "x"), // STDEVA
    (367, "x"), // VARA
    (368, "v"), // BAHTTEXT
    (369, "v"), // THAIDAYOFWEEK
    (370, "v"), // THAIDIGIT
    (371, "v"), // THAIMONTHOFYEAR
    (372, "v"), // THAINUMSOUND
    (373, "v"), // THAINUMSTRING
    (374, "v"), // THAISTRINGLENGTH
    (375, "v"), // ISTHAIDIGIT
    (376, "v"), // ROUNDBAHTDOWN
    (377, "v"), // ROUNDBAHTUP
    (378, "v"), // THAIYEAR
    (379, ""), // RTD
    (384, "q"), // HEX2BIN
    (385, "q"), // HEX2DEC
    (386, "q"), // HEX2OCT
    (387, "q"), // DEC2BIN
    (388, "q"), // DEC2HEX
    (389, "q"), // DEC2OCT
    (390, "q"), // OCT2BIN
    (391, "q"), // OCT2HEX
    (392, "q"), // OCT2DEC
    (393, "q"), // BIN2DEC
    (394, "q"), // BIN2OCT
    (395, "q"), // BIN2HEX
    (396, "q"), // IMSUB
    (397, "q"), // IMDIV
    (398, "q"), // IMPOWER
    (399, "q"), // IMABS
    (400, "q"), // IMSQRT
    (401, "q"), // IMLN
    (402, "q"), // IMLOG2
    (403, "q"), // IMLOG10
    (404, "q"), // IMSIN
    (405, "q"), // IMCOS
    (406, "q"), // IMEXP
    (407, "q"), // IMARGUMENT
    (408, "q"), // IMCONJUGATE
    (409, "q"), // IMAGINARY
    (410, "q"), // IMREAL
    (411, "q"), // COMPLEX
    (412, "x"), // IMSUM
    (413, "x"), // IMPRODUCT
    (414, "xq"), // SERIESSUM
    (415, "q"), // FACTDOUBLE
    (416, "q"), // SQRTPI
    (417, "q"), // QUOTIENT
    (418, "q"), // DELTA
    (419, "q"), // GESTEP
    (420, "q"), // ISEVEN
    (421, "q"), // ISODD
    (422, "q"), // MROUND
    (423, "q"), // ERF
    (424, "q"), // ERFC
    (425, "q"), // BESSELJ
    (426, "q"), // BESSELK
    (427, "q"), // BESSELY
    (428, "q"), // BESSELI
    (429, "xq"), // XIRR
    (430, "xq"), // XNPV
    (431, "q"), // PRICEMAT
    (432, "q"), // YIELDMAT
    (433, "q"), // INTRATE
    (434, "q"), // RECEIVED
    (435, "q"), // DISC
    (436, "q"), // PRICEDISC
    (437, "q"), // YIELDDISC
    (438, "q"), // TBILLEQ
    (439, "q"), // TBILLPRICE
    (440, "q"), // TBILLYIELD
    (441, "q"), // PRICE
    (442, "q"), // YIELD
    (443, "q"), // DOLLARDE
    (444, "q"), // DOLLARFR
    (445, "q"), // NOMINAL
    (446, "q"), // EFFECT
    (447, "q"), // CUMPRINC
    (448, "q"), // CUMIPMT
    (449, "q"), // EDATE
    (450, "q"), // EOMONTH
    (451, "q"), // YEARFRAC
    (452, "q"), // COUPDAYBS
    (453, "q"), // COUPDAYS
    (454, "q"), // COUPDAYSNC
    (455, "q"), // COUPNCD
    (456, "q"), // COUPNUM
    (457, "q"), // COUPPCD
    (458, "q"), // DURATION
    (459, "q"), // MDURATION
    (460, "q"), // ODDLPRICE
    (461, "q"), // ODDLYIELD
    (462, "q"), // ODDFPRICE
    (463, "q"), // ODDFYIELD
    (464, "q"), // RANDBETWEEN
    (465, "q"), // WEEKNUM
    (466, "q"), // AMORDEGRC
    (467, "q"), // AMORLINC
    (469, "q"), // ACCRINT
    (470, "q"), // ACCRINTM
    (471, "xq"), // WORKDAY
    (472, "xq"), // NETWORKDAYS
    (473, "x"), // GCD
    (474, "x"), // MULTINOMIAL
    (475, "x"), // LCM
    (476, "xq"), // FVSCHEDULE
    (480, "xw"), // IFERROR
    (481, "vr"), // COUNTIFS
    (482, "rv"), // SUMIFS
    (483, "vr"), // AVERAGEIF
    (484, "vr"), // AVERAGEIFS
];

/// The future functions (by their file name) whose formulas in Excel-written binary workbooks the
/// encoder reproduced token for token, with no formula of them written otherwise, and the
/// parameter kinds in which those formulas held a reference, a name or a call (as [`VERIFIED`]).
/// Oracle: as [`VERIFIED`]; FORMULATEXT (whose leading PtgAttrSemi Excel writes with 5 in its
/// data), SHEET and SHEETS are not in it.
const VERIFIED_FUTURE: &[(&str, &str)] = &[
    ("_xlfn.ACOT", "v"),
    ("_xlfn.ACOTH", "v"),
    ("_xlfn.AGGREGATE", "vrqy"),
    ("_xlfn.ANCHORARRAY", "r"),
    ("_xlfn.ARABIC", "v"),
    ("_xlfn.BASE", "v"),
    ("_xlfn.BETA.DIST", "v"),
    ("_xlfn.BETA.INV", "v"),
    ("_xlfn.BINOM.DIST", "v"),
    ("_xlfn.BINOM.DIST.RANGE", "v"),
    ("_xlfn.BINOM.INV", "v"),
    ("_xlfn.BITAND", "v"),
    ("_xlfn.BITLSHIFT", "v"),
    ("_xlfn.BITOR", "v"),
    ("_xlfn.BITRSHIFT", "v"),
    ("_xlfn.BITXOR", "v"),
    ("_xlfn.BYROW", "x"),
    ("_xlfn.CEILING.MATH", "v"),
    ("_xlfn.CEILING.PRECISE", "v"),
    ("_xlfn.CHISQ.DIST", "v"),
    ("_xlfn.CHISQ.DIST.RT", "v"),
    ("_xlfn.CHISQ.INV", "v"),
    ("_xlfn.CHISQ.INV.RT", "v"),
    ("_xlfn.CHISQ.TEST", "a"),
    ("_xlfn.CHOOSECOLS", "yw"),
    ("_xlfn.CHOOSEROWS", "yw"),
    ("_xlfn.COMBINA", "v"),
    ("_xlfn.CONCAT", "x"),
    ("_xlfn.CONFIDENCE.NORM", "v"),
    ("_xlfn.CONFIDENCE.T", "v"),
    ("_xlfn.COT", "v"),
    ("_xlfn.COTH", "v"),
    ("_xlfn.COVARIANCE.P", "a"),
    ("_xlfn.COVARIANCE.S", "a"),
    ("_xlfn.CSC", "v"),
    ("_xlfn.CSCH", "v"),
    ("_xlfn.DAYS", "v"),
    ("_xlfn.DECIMAL", "v"),
    ("_xlfn.DROP", "ys"),
    ("_xlfn.ECMA.CEILING", "v"),
    ("_xlfn.ERF.PRECISE", "q"),
    ("_xlfn.ERFC.PRECISE", "q"),
    ("_xlfn.EXPAND", "as"),
    ("_xlfn.EXPON.DIST", "v"),
    ("_xlfn.F.DIST", "v"),
    ("_xlfn.F.DIST.RT", "v"),
    ("_xlfn.F.INV", "v"),
    ("_xlfn.F.INV.RT", "v"),
    ("_xlfn.FLOOR.MATH", "v"),
    ("_xlfn.FLOOR.PRECISE", "v"),
    ("_xlfn.FORECAST.ETS", "vx"),
    ("_xlfn.FORECAST.ETS.CONFINT", "vx"),
    ("_xlfn.FORECAST.ETS.SEASONALITY", "vy"),
    ("_xlfn.FORECAST.ETS.STAT", "vy"),
    ("_xlfn.FORECAST.LINEAR", "va"),
    ("_xlfn.FORMULATEXT", "r"),
    ("_xlfn.GAMMA", "v"),
    ("_xlfn.GAMMA.DIST", ""),
    ("_xlfn.GAMMA.INV", "v"),
    ("_xlfn.GAMMALN.PRECISE", "v"),
    ("_xlfn.GAUSS", "v"),
    ("_xlfn.HSTACK", "y"),
    ("_xlfn.HYPGEOM.DIST", "v"),
    ("_xlfn.IFNA", "xw"),
    ("_xlfn.IFS", "xw"),
    ("_xlfn.IMCOSH", "q"),
    ("_xlfn.IMCOT", "q"),
    ("_xlfn.IMCSC", "q"),
    ("_xlfn.IMCSCH", "q"),
    ("_xlfn.IMSEC", "q"),
    ("_xlfn.IMSECH", "q"),
    ("_xlfn.IMSINH", "q"),
    ("_xlfn.IMTAN", "q"),
    ("_xlfn.ISFORMULA", "r"),
    ("_xlfn.ISO.CEILING", "v"),
    ("_xlfn.ISOMITTED", ""),
    ("_xlfn.ISOWEEKNUM", "v"),
    ("_xlfn.LAMBDA", "x"),
    ("_xlfn.LET", "x"),
    ("_xlfn.LOGNORM.DIST", "v"),
    ("_xlfn.LOGNORM.INV", "v"),
    ("_xlfn.MAKEARRAY", "x"),
    ("_xlfn.MAP", "x"),
    ("_xlfn.MAXIFS", "vr"),
    ("_xlfn.MINIFS", "vr"),
    ("_xlfn.MODE.MULT", "a"),
    ("_xlfn.MODE.SNGL", "a"),
    ("_xlfn.MUNIT", "s"),
    ("_xlfn.NEGBINOM.DIST", "v"),
    ("_xlfn.NETWORKDAYS.INTL", "vxq"),
    ("_xlfn.NORM.DIST", "v"),
    ("_xlfn.NORM.INV", "v"),
    ("_xlfn.NORM.S.DIST", "v"),
    ("_xlfn.NORM.S.INV", "v"),
    ("_xlfn.NUMBERVALUE", "v"),
    ("_xlfn.PDURATION", "v"),
    ("_xlfn.PERCENTILE.EXC", "vx"),
    ("_xlfn.PERCENTILE.INC", "vx"),
    ("_xlfn.PERCENTRANK.EXC", "vx"),
    ("_xlfn.PERCENTRANK.INC", "vx"),
    ("_xlfn.PERMUTATIONA", "v"),
    ("_xlfn.PHI", "v"),
    ("_xlfn.POISSON.DIST", "v"),
    ("_xlfn.QUARTILE.EXC", "vx"),
    ("_xlfn.QUARTILE.INC", "vx"),
    ("_xlfn.RANDARRAY", "s"),
    ("_xlfn.RANK.AVG", "vr"),
    ("_xlfn.RANK.EQ", "vr"),
    ("_xlfn.REDUCE", "x"),
    ("_xlfn.RRI", "v"),
    ("_xlfn.SCAN", "x"),
    ("_xlfn.SEC", "v"),
    ("_xlfn.SECH", "v"),
    ("_xlfn.SEQUENCE", "s"),
    ("_xlfn.SHEET", "x"),
    ("_xlfn.SHEETS", "y"),
    ("_xlfn.SINGLE", "r"),
    ("_xlfn.SKEW.P", "x"),
    ("_xlfn.SORTBY", "as"),
    ("_xlfn.STDEV.P", "x"),
    ("_xlfn.STDEV.S", "x"),
    ("_xlfn.SWITCH", "xw"),
    ("_xlfn.T.DIST", "v"),
    ("_xlfn.T.DIST.2T", "v"),
    ("_xlfn.T.DIST.RT", "v"),
    ("_xlfn.T.INV", "v"),
    ("_xlfn.T.INV.2T", "v"),
    ("_xlfn.T.TEST", "va"),
    ("_xlfn.TAKE", "ys"),
    ("_xlfn.TEXTAFTER", "vt"),
    ("_xlfn.TEXTBEFORE", "vt"),
    ("_xlfn.TEXTJOIN", "vx"),
    ("_xlfn.TEXTSPLIT", "ws"),
    ("_xlfn.TOCOL", "ys"),
    ("_xlfn.TOROW", "ys"),
    ("_xlfn.UNICHAR", "v"),
    ("_xlfn.UNICODE", "v"),
    ("_xlfn.UNIQUE", "as"),
    ("_xlfn.VAR.P", "x"),
    ("_xlfn.VAR.S", "x"),
    ("_xlfn.VSTACK", "y"),
    ("_xlfn.WEIBULL.DIST", "v"),
    ("_xlfn.WORKDAY.INTL", "vxq"),
    ("_xlfn.WRAPCOLS", "as"),
    ("_xlfn.WRAPROWS", "as"),
    ("_xlfn.XLOOKUP", "xys"),
    ("_xlfn.XOR", "x"),
    ("_xlfn.Z.TEST", "vx"),
    ("_xlfn._xlws.FILTER", "yw"),
    ("_xlfn._xlws.SORT", "as"),
];

/// The functions whose result may be a reference (MS-XLSB 2.2.2: a PtgFunc or PtgFuncVar of
/// reference class): IF, INDEX, OFFSET, CHOOSE, INDIRECT.
const REFERENCE_RESULTS: &[u16] = &[1, 29, 78, 100, 148, 257];

/// The functions Excel marks volatile with a leading PtgAttrSemi.
const VOLATILE: &[u16] = &[63, 74, 78, 125, 148, 221, 244, 464];

/// The functions that give an array (LINEST, TREND, LOGEST, GROWTH, TRANSPOSE, MINVERSE, MMULT, FREQUENCY).
const ARRAY_RESULTS: &[u16] = &[49, 50, 51, 52, 83, 164, 165, 252];

/// The future functions whose result may be a reference.
const FUTURE_REFERENCE_RESULTS: &[&str] = &["_xlfn.ANCHORARRAY", "_xlfn.DROP", "_xlfn.IFS", "_xlfn.SWITCH", "_xlfn.TAKE", "_xlfn.XLOOKUP"];

/// The future functions that give an array.
const FUTURE_ARRAY_RESULTS: &[&str] = &[
    "_xlfn.CHOOSECOLS", "_xlfn.CHOOSEROWS", "_xlfn.EXPAND", "_xlfn.HSTACK", "_xlfn.MODE.MULT", "_xlfn.MUNIT", "_xlfn.RANDARRAY",
    "_xlfn.SEQUENCE", "_xlfn.SORTBY", "_xlfn.TEXTSPLIT", "_xlfn.TOCOL", "_xlfn.TOROW", "_xlfn.UNIQUE", "_xlfn.VSTACK",
    "_xlfn.WRAPCOLS", "_xlfn.WRAPROWS", "_xlfn._xlws.FILTER", "_xlfn._xlws.SORT",
];

/// What a formula says in its own way, stored as calls of future functions: `A1#`, `@A1:A5`, LET and LAMBDA. As in
/// [`super::parameters::FUTURE_PARAMETERS`].
const OPERATORS: &[(&str, &str, &str)] =
    &[("_xlfn.ANCHORARRAY", "r", ""), ("_xlfn.LAMBDA", "", "x"), ("_xlfn.LET", "", "x"), ("_xlfn.REDUCE", "xxx", ""),
        ("_xlfn.SCAN", "xxx", ""), ("_xlfn.SINGLE", "r", "")];

/// The future functions that a formula's text names without `_xlfn.`.
const FUTURE_UNMARKED: &[&str] =
    &["_xlfn.ECMA.CEILING", "_xlfn.ISO.CEILING", "_xlfn.NETWORKDAYS.INTL", "_xlfn.WORKDAY.INTL"];

/// The future functions Excel marks volatile with a leading PtgAttrSemi.
const FUTURE_VOLATILE: &[&str] = &["_xlfn.FORMULATEXT", "_xlfn.RANDARRAY", "_xlfn.SHEET", "_xlfn.SHEETS"];

fn among(names: &[&str], name: &str) -> bool {
    names.iter().any(|other| other.eq_ignore_ascii_case(name))
}

/// The size of PtgArray.
const ARRAY_TOKEN: usize = 15;

const IF: u16 = 1;
const SUM: u16 = 4;
const INDEX: u16 = 29;
const CHOOSE: u16 = 100;
const IFERROR: u16 = 480;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Reference,
    Value,
    Array,
}

impl Class {
    fn bits(self) -> u8 {
        match self {
            Class::Reference => 0x20,
            Class::Value => 0x40,
            Class::Array => 0x60,
        }
    }
}

/// What a formula is for, which decides the classes of its tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// A cell's formula, a shared one too: it gives one value.
    Cell,
    /// An array formula, a dynamic one too: what takes one value takes every value of an array.
    Array,
    /// A defined name.
    Name,
    /// The condition of a conditional format.
    Condition,
    /// The condition or limit of a validation.
    Rule,
    /// The source of a list of allowed entries, which gives cells.
    List,
}

impl Form {
    /// The class of the whole formula.
    fn class(self) -> Class {
        match self {
            Form::Cell | Form::Array | Form::Condition | Form::Rule => Class::Value,
            Form::Name | Form::List => Class::Reference,
        }
    }
}

/// The tokens (rgce) of `text`, a formula without its `=` as the converted workbook holds
/// it, on the sheet `context.sheet`; `None` when the formula holds anything the encoder does not
/// write, or needs extra data (rgcb).
pub(crate) fn encode(text: &str, context: &Context<'_>, form: Form) -> Option<Vec<u8>> {
    encode_whole(text, context, form).filter(|(_, extra)| extra.is_empty()).map(|(tokens, _)| tokens)
}

/// As [`encode`], with the extra data (rgcb) of array constants and joined cells.
pub(super) fn encode_whole(text: &str, context: &Context<'_>, form: Form) -> Option<(Vec<u8>, Vec<u8>)> {
    encode_noting(text, context, form, &std::cell::RefCell::default())
}

/// What the workbook part has to list before a formula can name it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Missing {
    /// A future function or an undefined name.
    Name(String),
    /// A function that isn't Excel's: a macro of the workbook, or one that nothing gives.
    Function(String),
    /// A sheet of this workbook that no formula names yet, or several in a row, by the tabs of the first and the last.
    Sheets(u32, u32),
}

/// What the first part of `text` that can't be written lacks in the workbook part.
pub(super) fn missing(text: &str, context: &Context<'_>, form: Form) -> Option<Missing> {
    let lacks = std::cell::RefCell::default();
    match encode_noting(text, context, form, &lacks) {
        Some(_) => None,
        None => lacks.into_inner(),
    }
}

fn encode_noting(
    text: &str,
    context: &Context<'_>,
    form: Form,
    missing: &std::cell::RefCell<Option<Missing>>,
) -> Option<(Vec<u8>, Vec<u8>)> {
    if context.layout != Layout::Xlsb {
        return None;
    }
    let parsed = calc_fml::parse_formula(&format!("={text}"));
    if !parsed.diagnostics().is_empty() || !spaces_admitted(&parsed) {
        return None;
    }
    let class = form.class();
    let mut encoder = Encoder {
        context,
        volatile: false,
        classed: 0,
        extra: Vec::new(),
        spaced: Vec::new(),
        form,
        arrays: form.class() == Class::Reference,
        around: false,
        missing,
    };
    let expression = parsed.expression()?;
    let mut body = encoder.lower(expression, class)?;
    if class == Class::Value && expression.kind() == SyntaxKind::ArrayLiteralExpr {
        // Alone, an array constant is a value.
        *body.last_chunk_mut::<ARRAY_TOKEN>()?.first_mut()? = class.bits();
    }
    if !encoder.spaces_written(&parsed) {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() + 4);
    if encoder.volatile {
        out.extend_from_slice(&[0x19, 0x01, 0, 0]);
    }
    out.extend(body);
    Some((out, encoder.extra))
}

/// The tokens of `text` when it is one call of a user function (a VBA procedure, or a function
/// the workbook defines a name for) with arguments that hold no reference, name or call, as
/// Excel writes such a call in its dynamic-array formula: PtgName (reference class) to the
/// function's name record, the arguments, and PtgFuncVar (value class) of the arguments and the
/// name, function number 255 (local.xlsb B1 `MyFunc(2)`, loaded-xml.xlsb B36 `NamedLambda(2)`).
/// `None` for anything else, for a function the workbook has no name record of, and for a
/// spelling with Excel's prefixes (`_xlfn.`, `_xludf.`, `_xll.`).
pub(crate) fn encode_user_call(text: &str, context: &Context<'_>) -> Option<Vec<u8>> {
    if context.layout != Layout::Xlsb {
        return None;
    }
    let parsed = calc_fml::parse_formula(&format!("={text}"));
    if !parsed.diagnostics().is_empty() || !spaces_admitted(&parsed) {
        return None;
    }
    let call = parsed.expression()?;
    let name = first_token(call)?;
    if call.kind() != SyntaxKind::CallExpr
        || name.kind() != TokenKind::Identifier
        || name.text().starts_with('_')
        || calc_catalogue::EXCEL_FUNCTION_IDS
            .iter()
            .any(|(_, spelling, _)| spelling.eq_ignore_ascii_case(name.text()))
    {
        return None;
    }
    let missing = std::cell::RefCell::default();
    let mut encoder = Encoder {
        context,
        volatile: false,
        classed: 0,
        extra: Vec::new(),
        spaced: Vec::new(),
        form: Form::Cell,
        arrays: false,
        around: false,
        missing: &missing,
    };
    let index = encoder.name_index(name.text())?;
    let arguments: Vec<&SyntaxNode> = call.child_nodes().next()?.child_nodes().collect();
    let mut out = vec![0x23];
    out.extend_from_slice(&index.to_le_bytes());
    for argument in &arguments {
        if argument.kind() == SyntaxKind::OmittedArgExpr {
            out.push(0x16);
        } else {
            out.extend(encoder.lower(argument, Class::Value)?);
        }
    }
    // Excel's files show no user call with a reference argument: its class is unverified.
    if encoder.classed != 0 || encoder.volatile || !encoder.extra.is_empty() || !encoder.spaces_written(&parsed) {
        return None;
    }
    out.extend_from_slice(&[0x42, u8::try_from(arguments.len() + 1).ok()?, 0xFF, 0x00]);
    Some(out)
}

struct Encoder<'a> {
    context: &'a Context<'a>,
    volatile: bool,
    /// How many tokens with a class (references, names, function calls) were written.
    classed: usize,
    /// The extra data of the tokens written so far (rgcb).
    extra: Vec<u8>,
    /// Where the tokens start whose leading spaces were written (PtgAttrSpace).
    spaced: Vec<usize>,
    form: Form,
    /// Whether values are arrays where the encoder is, in a formula that is not a cell's: they are in what a
    /// parameter that takes references holds, up to the values INDEX, OFFSET and INDIRECT take.
    arrays: bool,
    /// Whether the values that the function around takes are arrays.
    around: bool,
    /// What a formula that can't be written lacks.
    missing: &'a std::cell::RefCell<Option<Missing>>,
}

/// Whether the formula's whitespace is only spaces and line breaks the encoder may place: none at its end
/// (where Excel's place for them is unseen) and no intersection.
fn spaces_admitted(parsed: &calc_fml::syntax::SyntaxTree) -> bool {
    let tokens = parsed.tokens();
    tokens.iter().all(|token| token.kind() != TokenKind::Whitespace)
        && tokens
            .iter()
            .find(|token| token.kind() == TokenKind::Eof)
            .is_none_or(|end| end.leading_trivia().is_empty())
        && tokens.iter().all(|token| {
            token
                .leading_trivia()
                .iter()
                .all(|trivia| trivia.text().chars().all(|c| matches!(c, ' ' | '\n')))
        })
}

/// One corner of a reference: a row, a column, or both, each with whether it is relative.
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub(super) row: Option<(u32, bool)>,
    pub(super) column: Option<(u32, bool)>,
}

const MAX_ROW: u32 = 1_048_575;
const MAX_COLUMN: u32 = 16_383;

/// `A1`, `$A$1`, `A`, `$A`, `1` or `$1` as a corner.
pub(super) fn corner(text: &str) -> Option<Corner> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let column_absolute = bytes.first() == Some(&b'$');
    if column_absolute {
        at += 1;
    }
    let letters_start = at;
    while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
        at += 1;
    }
    let letters = &text[letters_start..at];
    let mut row_absolute = false;
    if at < bytes.len() && bytes[at] == b'$' {
        row_absolute = true;
        at += 1;
    }
    let digits = &text[at..];
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let column = if letters.is_empty() {
        if column_absolute && !digits.is_empty() && !row_absolute {
            // `$1`: an absolute row.
            row_absolute = true;
        } else if column_absolute {
            return None;
        }
        None
    } else {
        if letters.len() > 3 {
            return None;
        }
        let mut column: u32 = 0;
        for letter in letters.bytes() {
            column = column * 26 + u32::from(letter.to_ascii_uppercase() - b'A' + 1);
        }
        let column = column - 1;
        (column <= MAX_COLUMN).then_some((column, !column_absolute))?;
        Some((column, !column_absolute))
    };
    let row = if digits.is_empty() {
        if row_absolute {
            return None;
        }
        None
    } else {
        if digits.starts_with('0') || digits.len() > 7 {
            return None;
        }
        let row: u32 = digits.parse().ok()?;
        (1..=MAX_ROW + 1).contains(&row).then_some(())?;
        Some((row - 1, !row_absolute))
    };
    if column.is_none() && row.is_none() {
        return None;
    }
    Some(Corner { row, column })
}

/// The two-byte column of a reference (ColRelShort, MS-XLSB 2.5.98.20): the column and the
/// column- and row-relative flags.
fn column_bytes(column: u32, column_relative: bool, row_relative: bool) -> [u8; 2] {
    let value = column as u16 | (u16::from(column_relative) << 14) | (u16::from(row_relative) << 15);
    value.to_le_bytes()
}

fn token_of(node: &SyntaxNode, kind: TokenKind) -> Option<&Token> {
    node.children().iter().find_map(|child| match child {
        SyntaxChild::Token(token) if token.kind() == kind => Some(token),
        _ => None,
    })
}

fn first_token(node: &SyntaxNode) -> Option<&Token> {
    node.children().iter().find_map(|child| match child {
        SyntaxChild::Token(token) => Some(token),
        _ => None,
    })
}

fn sheet_name(qualifier: &Token) -> Option<String> {
    match qualifier.kind() {
        TokenKind::Identifier => Some(qualifier.text().to_owned()),
        TokenKind::QuotedIdentifier => {
            let inner = qualifier.text().strip_prefix('\'')?.strip_suffix('\'')?;
            Some(inner.replace("''", "'"))
        }
        _ => None,
    }
}

impl Encoder<'_> {
    /// The spaces and line breaks written before `token` (its leading whitespace), as the PtgAttrSpace tokens Excel
    /// writes ahead of the token of an operand, operator or call (types 0 and 1, MS-XLSB 2.5.98.32; runs of up to
    /// 255): Excel's `IF('3b DTC_SC'!AF55 = "","-",...)` is AF55, a space, `""`, a space, the `=`.
    fn spaces(&mut self, token: &Token) -> Vec<u8> {
        self.blanks(token, 0)
    }

    /// As [`Encoder::spaces`], with the type of a space there; a line break has the next one.
    fn blanks(&mut self, token: &Token, kind: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let text: String = token.leading_trivia().iter().map(|trivia| trivia.text()).collect();
        // Those of an omitted last argument are written with it.
        if text.is_empty() || self.spaced.contains(&token.span().start) {
            return out;
        }
        self.spaced.push(token.span().start);
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            let mut count: u8 = 1;
            while count < u8::MAX && characters.peek() == Some(&character) {
                characters.next();
                count += 1;
            }
            out.extend_from_slice(&[0x19, 0x40, kind + u8::from(character == '\n'), count]);
        }
        out
    }

    /// The spaces before the parenthesis that ends `node` (types 4 and 5).
    fn close_spaces(&mut self, node: &SyntaxNode) -> Option<Vec<u8>> {
        let close = node.children().iter().rev().find_map(|child| match child {
            SyntaxChild::Token(token) => Some(token),
            SyntaxChild::Node(_) => None,
        })?;
        Some(self.blanks(close, 4))
    }

    /// An omitted argument (PtgMissArg), with the spaces between the commas or parentheses around it.
    fn omitted(&mut self, list: &SyntaxNode, argument: &SyntaxNode) -> Vec<u8> {
        let after = list.children().iter().skip_while(|child| !matches!(child, SyntaxChild::Node(node) if std::ptr::eq(node, argument)));
        let next = after.skip(1).find_map(|child| match child {
            SyntaxChild::Token(token) => Some(token),
            SyntaxChild::Node(_) => None,
        });
        let mut out = next.map(|token| self.spaces(token)).unwrap_or_default();
        out.push(0x16);
        out
    }

    /// Whether every token's leading whitespace was written: whitespace before a comma, a
    /// parenthesis or a qualified reference's parts has no place the encoder knows.
    fn spaces_written(&self, parsed: &calc_fml::syntax::SyntaxTree) -> bool {
        parsed
            .tokens()
            .iter()
            .filter(|token| !token.leading_trivia().is_empty())
            .all(|token| self.spaced.contains(&token.span().start))
    }

    /// The XTI of one sheet of this workbook, or of the sheets from `first` to `last` (by tab index).
    fn own_xti(&self, first: u32, last: u32) -> Option<u16> {
        let tabs = (i32::try_from(first).ok()?, i32::try_from(last).ok()?);
        self.context
            .xti
            .iter()
            .position(|xti| {
                matches!(self.context.supbooks.get(xti.supbook as usize), Some(SupBook::This))
                    && (xti.first, xti.last) == tabs
            })
            .or_else(|| {
                self.missing.replace(Some(Missing::Sheets(first, last)));
                None
            })
            .and_then(|at| u16::try_from(at).ok())
    }

    /// The XTI a sheet qualifier names: a sheet of this workbook, or `[n]Sheet` of an external
    /// link.
    fn qualifier_xti(&self, qualifier: &Token) -> Option<u16> {
        let name = match qualifier.kind() {
            TokenKind::BracketedQualifier => qualifier.text().to_owned(),
            _ => sheet_name(qualifier)?,
        };
        if name.starts_with('[') {
            let rest = name.strip_prefix('[')?;
            let (number, sheet) = rest.split_once(']')?;
            let number: u32 = number.parse().ok()?;
            let (book, position) =
                self.context
                    .supbooks
                    .iter()
                    .enumerate()
                    .find_map(|(at, book)| match book {
                        SupBook::External { number: n, sheets, .. } if *n == number => sheets
                            .iter()
                            .position(|name| name.eq_ignore_ascii_case(sheet))
                            .map(|position| (at, position)),
                        _ => None,
                    })?;
            let position = i32::try_from(position).ok()?;
            return self
                .context
                .xti
                .iter()
                .position(|xti| {
                    xti.supbook as usize == book && xti.first == position && xti.last == position
                })
                .and_then(|at| u16::try_from(at).ok());
        }
        match name.split_once(':') {
            Some((first, last)) => self.own_xti(self.tab(first)?, self.tab(last)?),
            None => self.tab(&name).and_then(|tab| self.own_xti(tab, tab)),
        }
    }

    fn tab(&self, name: &str) -> Option<u32> {
        let at = self.context.sheets.iter().position(|sheet| sheet.eq_ignore_ascii_case(name))?;
        u32::try_from(at).ok()
    }

    /// The XTI of the sheets that a qualified reference names, and the token it starts with.
    fn reference_xti<'n>(&self, node: &'n SyntaxNode) -> Option<(u16, &'n Token)> {
        let start = first_token(node)?;
        if node.kind() == SyntaxKind::QualifiedReferenceExpr {
            return Some((self.qualifier_xti(start)?, start));
        }
        let mut sheets = node.children().iter().filter_map(|child| match child {
            SyntaxChild::Token(token) => sheet_name(token),
            SyntaxChild::Node(_) => None,
        });
        let (first, last) = (sheets.next()?, sheets.next()?);
        Some((self.own_xti(self.tab(&first)?, self.tab(&last)?)?, start))
    }

    /// A defined name as the formula's sheet sees it: its own sheet's, else the workbook's.
    fn name_index(&self, name: &str) -> Option<u32> {
        let names = self.context.names;
        let local = self.context.sheet.and_then(|sheet| {
            names
                .iter()
                .position(|n| n.sheet == Some(sheet) && n.name.eq_ignore_ascii_case(name))
        });
        let at = local.or_else(|| {
            names
                .iter()
                .position(|n| n.sheet.is_none() && n.name.eq_ignore_ascii_case(name))
        });
        if at.is_none() {
            self.missing.replace(Some(Missing::Name(name.to_owned())));
        }
        let at = at?;
        u32::try_from(at + 1).ok()
    }

    /// The class an operator's operand is written in: a value, or an array where arrays are taken.
    fn operand_class(&self, want: Class) -> Class {
        if want == Class::Array || self.arrays { Class::Array } else { Class::Value }
    }

    /// The class an argument of a parameter `kind` ([`super::parameters`]) is written in, and whether the values in it
    /// are arrays. `arrays` says so of the function's own values.
    fn place(&self, kind: u8, arrays: bool) -> (Class, bool) {
        match kind {
            b'x' => (Class::Reference, arrays || self.form != Form::Cell),
            b'y' => (Class::Reference, true),
            b'r' | b'q' => (Class::Reference, arrays),
            b'a' => (Class::Array, true),
            b'w' | b't' if self.form != Form::Cell => (Class::Array, true),
            b's' | b'w' => (Class::Value, false),
            _ if arrays => (Class::Array, true),
            _ => (Class::Value, false),
        }
    }

    /// The tokens of an argument in `class`, where the values in it are arrays or not (`arrays`), and those of its
    /// function are (`around`).
    fn argument(&mut self, node: &SyntaxNode, class: Class, arrays: bool, around: bool) -> Option<Vec<u8>> {
        let outer = (std::mem::replace(&mut self.arrays, arrays), std::mem::replace(&mut self.around, around));
        let out = self.lower(node, class);
        (self.arrays, self.around) = outer;
        out
    }

    fn lower(&mut self, node: &SyntaxNode, want: Class) -> Option<Vec<u8>> {
        match node.kind() {
            SyntaxKind::NumberLiteralExpr => {
                let token = first_token(node)?;
                let mut out = self.spaces(token);
                out.extend(number(token.text().parse().ok()?)?);
                Some(out)
            }
            SyntaxKind::StringLiteralExpr => {
                let token = first_token(node)?;
                let inner = token.text().strip_prefix('"')?.strip_suffix('"')?.replace("\"\"", "\"");
                let units: Vec<u16> = inner.encode_utf16().collect();
                let count = u16::try_from(units.len()).ok().filter(|n| *n <= 255)?;
                let mut out = self.spaces(token);
                out.push(0x17);
                out.extend_from_slice(&count.to_le_bytes());
                for unit in units {
                    out.extend_from_slice(&unit.to_le_bytes());
                }
                Some(out)
            }
            SyntaxKind::ErrorLiteralExpr => {
                let token = first_token(node)?;
                let code = super::write::error_code(token.text())?;
                let mut out = self.spaces(token);
                // Deleted cells: PtgRefErr, whose address is not used.
                if token.text() == "#REF!" && self.form != Form::Name {
                    self.classed += 1;
                    out.push(want.bits() | 0x0A);
                    out.extend_from_slice(&[0; 6]);
                    return Some(out);
                }
                out.extend_from_slice(&[0x1C, code]);
                Some(out)
            }
            SyntaxKind::IdentifierExpr => {
                let token = first_token(node)?;
                let text = token.text();
                if text.eq_ignore_ascii_case("TRUE") || text.eq_ignore_ascii_case("FALSE") {
                    let mut out = self.spaces(token);
                    out.extend_from_slice(&[0x1D, u8::from(text.eq_ignore_ascii_case("TRUE"))]);
                    return Some(out);
                }
                if let Some(Corner {
                    row: Some((row, row_relative)),
                    column: Some((column, column_relative)),
                }) = corner(text)
                {
                    self.classed += 1;
                    let mut out = self.spaces(token);
                    out.push(want.bits() | 0x04);
                    out.extend_from_slice(&row.to_le_bytes());
                    out.extend_from_slice(&column_bytes(column, column_relative, row_relative));
                    return Some(out);
                }
                if text.contains('[') {
                    let list = self.list(text, want)?;
                    self.classed += 1;
                    let mut out = self.spaces(token);
                    out.extend(list);
                    return Some(out);
                }
                if text.contains([']', '\\']) {
                    return None;
                }
                let index = self.name_index(text)?;
                self.classed += 1;
                let mut out = self.spaces(token);
                out.push(want.bits() | 0x03);
                out.extend_from_slice(&index.to_le_bytes());
                Some(out)
            }
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => {
                let inner = node.child_nodes().next()?;
                // Deleted cells of a sheet, `Data!#REF!`: PtgRefErr3d, whose address is not used.
                if inner.kind() == SyntaxKind::ErrorLiteralExpr && first_token(inner)?.text() == "#REF!" {
                    let (xti, qualifier) = self.reference_xti(node)?;
                    self.classed += 1;
                    let mut out = self.spaces(qualifier);
                    out.push(want.bits() | 0x1C);
                    out.extend_from_slice(&xti.to_le_bytes());
                    out.extend_from_slice(&[0; 6]);
                    return Some(out);
                }
                if inner.kind() != SyntaxKind::IdentifierExpr {
                    return None;
                }
                let Corner {
                    row: Some((row, row_relative)),
                    column: Some((column, column_relative)),
                } = corner(first_token(inner)?.text())?
                else {
                    return None;
                };
                let (xti, qualifier) = self.reference_xti(node)?;
                self.classed += 1;
                let mut out = self.spaces(qualifier);
                out.push(want.bits() | 0x1A);
                out.extend_from_slice(&xti.to_le_bytes());
                out.extend_from_slice(&row.to_le_bytes());
                out.extend_from_slice(&column_bytes(column, column_relative, row_relative));
                Some(out)
            }
            SyntaxKind::RangeExpr => match self.area(node, want) {
                None if self.missing.borrow().is_none() => self.joined(node, want),
                area => area,
            },
            SyntaxKind::UnionExpr => self.joined(node, want),
            SyntaxKind::ArrayLiteralExpr => self.constant(node),
            SyntaxKind::InvokeExpr => {
                // What a LAMBDA gives is called as a name's function is.
                let mut parts = node.child_nodes();
                let (function, list) = (parts.next()?, parts.next()?);
                let arguments: Vec<&SyntaxNode> = list.child_nodes().collect();
                let mut out = self.lower(function, Class::Value)?;
                for argument in &arguments {
                    if argument.kind() == SyntaxKind::OmittedArgExpr {
                        out.extend(self.omitted(list, argument));
                    } else {
                        out.extend(self.argument(argument, Class::Reference, self.form != Form::Cell, false)?);
                    }
                }
                out.extend(self.close_spaces(list)?);
                out.extend_from_slice(&[want.bits() | 0x02, u8::try_from(arguments.len() + 1).ok()?, 0xFF, 0x00]);
                Some(out)
            }
            SyntaxKind::GroupingExpr => {
                let mut out = self.lower(node.child_nodes().next()?, want)?;
                out.extend(self.blanks(first_token(node)?, 2));
                out.extend(self.close_spaces(node)?);
                out.push(0x15);
                Some(out)
            }
            SyntaxKind::PrefixExpr => {
                let operator = first_token(node)?;
                let operand = node.child_nodes().next()?;
                if operator.kind() == TokenKind::Minus
                    && operand.kind() == SyntaxKind::NumberLiteralExpr
                {
                    // Excel stores a negated number as the negative number (PtgNum).
                    let value: f64 = first_token(operand)?.text().parse().ok()?;
                    let mut out = self.spaces(operator);
                    out.push(0x1F);
                    out.extend_from_slice(&(-value).to_le_bytes());
                    return Some(out);
                }
                let code = match operator.kind() {
                    TokenKind::Plus => 0x12,
                    TokenKind::Minus => 0x13,
                    _ => return None,
                };
                let mut out = self.lower(operand, self.operand_class(want))?;
                out.extend(self.spaces(operator));
                out.push(code);
                Some(out)
            }
            SyntaxKind::PostfixExpr => {
                let percent = token_of(node, TokenKind::Percent)?;
                let mut out = self.lower(node.child_nodes().next()?, self.operand_class(want))?;
                out.extend(self.spaces(percent));
                out.push(0x14);
                Some(out)
            }
            SyntaxKind::BinaryExpr => {
                let mut operands = node.child_nodes();
                let (left, right) = (operands.next()?, operands.next()?);
                let (operator, code) = node.children().iter().find_map(|child| match child {
                    SyntaxChild::Token(token) => Some((token, binary_code(token.kind())?)),
                    _ => None,
                })?;
                let mut out = self.lower(left, self.operand_class(want))?;
                out.extend(self.lower(right, self.operand_class(want))?);
                out.extend(self.spaces(operator));
                out.push(code);
                Some(out)
            }
            SyntaxKind::CallExpr => self.call(node, want),
            _ => None,
        }
    }

    /// Joined cells, `Sheet!$A:$B,Sheet!$1:$2` or `Sheet!$A$1:INDEX(...)`: PtgMemFunc with the size of the operands and
    /// their PtgUnion or PtgRange tokens. Of areas on the formula's own sheet, PtgMemArea, with the areas as extra data.
    fn joined(&mut self, node: &SyntaxNode, want: Class) -> Option<Vec<u8>> {
        let inner = self.join(node)?;
        let size = u16::try_from(inner.len()).ok()?;
        let mut areas = Vec::new();
        let mut out = Vec::new();
        if self.form != Form::Name && node.kind() == SyntaxKind::UnionExpr && own_areas(node, &mut areas) {
            out.extend_from_slice(&[want.bits() | 0x06, 0, 0, 0, 0]);
            self.extra.extend_from_slice(&u32::try_from(areas.len()).ok()?.to_le_bytes());
            for corner in areas.into_iter().flatten() {
                self.extra.extend_from_slice(&corner.to_le_bytes());
            }
        } else {
            out.push(want.bits() | 0x09);
        }
        out.extend_from_slice(&size.to_le_bytes());
        out.extend(inner);
        Some(out)
    }

    /// An array constant: PtgArray, and as extra data its size and its values.
    fn constant(&mut self, node: &SyntaxNode) -> Option<Vec<u8>> {
        let (mut rows, mut count, mut values) = (1_u32, 0_u32, Vec::new());
        for child in node.children() {
            let value = match child {
                SyntaxChild::Token(token) => {
                    rows += u32::from(token.kind() == TokenKind::Semicolon);
                    continue;
                }
                SyntaxChild::Node(value) => value,
            };
            count += 1;
            match value.kind() {
                SyntaxKind::StringLiteralExpr => {
                    let text = first_token(value)?.text().strip_prefix('"')?.strip_suffix('"')?.replace("\"\"", "\"");
                    let units: Vec<u16> = text.encode_utf16().collect();
                    values.push(0x01);
                    values.extend_from_slice(&u16::try_from(units.len()).ok().filter(|n| *n <= 255)?.to_le_bytes());
                    values.extend(units.into_iter().flat_map(u16::to_le_bytes));
                }
                SyntaxKind::ErrorLiteralExpr => {
                    values.extend_from_slice(&[0x04, super::write::error_code(first_token(value)?.text())?, 0, 0, 0]);
                }
                SyntaxKind::IdentifierExpr => {
                    let truth = first_token(value)?.text().to_ascii_uppercase();
                    values.extend_from_slice(&[0x02, ["FALSE", "TRUE"].iter().position(|name| **name == *truth)? as u8]);
                }
                _ => {
                    let (sign, number) = match value.kind() {
                        SyntaxKind::PrefixExpr => match first_token(value)?.kind() {
                            TokenKind::Minus => (-1.0, value.child_nodes().next()?),
                            _ => return None,
                        },
                        _ => (1.0, value),
                    };
                    if number.kind() != SyntaxKind::NumberLiteralExpr {
                        return None;
                    }
                    let number: f64 = first_token(number)?.text().parse().ok()?;
                    values.push(0x00);
                    values.extend_from_slice(&(sign * number).to_le_bytes());
                }
            }
        }
        if count == 0 || count % rows != 0 {
            return None;
        }
        self.extra.extend_from_slice(&rows.to_le_bytes());
        self.extra.extend_from_slice(&(count / rows).to_le_bytes());
        self.extra.extend(values);
        let mut out = self.spaces(first_token(node)?);
        out.push(Class::Array.bits());
        out.extend_from_slice(&[0; ARRAY_TOKEN - 1]);
        Some(out)
    }

    fn join(&mut self, node: &SyntaxNode) -> Option<Vec<u8>> {
        let (join, code) = match node.kind() {
            SyntaxKind::UnionExpr => (TokenKind::Comma, 0x10),
            SyntaxKind::RangeExpr => {
                if let Some(area) = self.area(node, Class::Reference) {
                    return Some(area);
                }
                (TokenKind::Colon, 0x11)
            }
            _ => return self.lower(node, Class::Reference),
        };
        let mut operands = node.child_nodes();
        let (left, right) = (operands.next()?, operands.next()?);
        if operands.next().is_some() {
            return None;
        }
        let sign = node.children().iter().find_map(|child| match child {
            SyntaxChild::Token(token) if token.kind() == join => Some(token),
            _ => None,
        })?;
        let mut out = self.join(left)?;
        out.extend(self.join(right)?);
        out.extend(self.spaces(sign));
        out.push(code);
        Some(out)
    }

    /// `A1:B2`, `A:A`, `1:1` and their sheet-qualified forms (the qualifier on the first corner).
    fn area(&mut self, node: &SyntaxNode, want: Class) -> Option<Vec<u8>> {
        let mut sides = node.child_nodes();
        let (first, last) = (sides.next()?, sides.next()?);
        let leading = first_token(first)?;
        let (xti, first) = match first.kind() {
            SyntaxKind::QualifiedReferenceExpr | SyntaxKind::SheetSpan3DReferenceExpr => {
                (Some(self.reference_xti(first)?.0), first.child_nodes().next()?)
            }
            _ => (None, first),
        };
        let text = |node: &SyntaxNode| -> Option<String> {
            match node.kind() {
                SyntaxKind::IdentifierExpr | SyntaxKind::NumberLiteralExpr => {
                    Some(first_token(node)?.text().to_owned())
                }
                _ => None,
            }
        };
        let (a, b) = (corner(&text(first)?)?, corner(&text(last)?)?);
        let (rows, columns) = match (a.row, a.column, b.row, b.column) {
            (Some(r1), Some(c1), Some(r2), Some(c2)) => ((r1, r2), (c1, c2)),
            // A whole column: rows absolute (Excel's bytes: `A:A` is 0x4000 0x4000).
            (None, Some(c1), None, Some(c2)) => (((0, false), (MAX_ROW, false)), (c1, c2)),
            (Some(r1), None, Some(r2), None) => ((r1, r2), ((0, false), (MAX_COLUMN, false))),
            _ => return None,
        };
        self.classed += 1;
        let mut out = self.spaces(leading);
        out.push(want.bits() | if xti.is_some() { 0x1B } else { 0x05 });
        if let Some(xti) = xti {
            out.extend_from_slice(&xti.to_le_bytes());
        }
        out.extend_from_slice(&rows.0.0.to_le_bytes());
        out.extend_from_slice(&rows.1.0.to_le_bytes());
        out.extend_from_slice(&column_bytes(columns.0.0, columns.0.1, rows.0.1));
        out.extend_from_slice(&column_bytes(columns.1.0, columns.1.1, rows.1.1));
        Some(out)
    }

    /// A structured reference (`Sales[Units]`, `Sales[[#This Row],[Units]]`) as Excel writes one (PtgList, features.xlsb):
    /// a value of the formula's own row, a reference to any other cells.
    fn list(&self, text: &str, want: Class) -> Option<Vec<u8>> {
        const THIS_ROW: u16 = 0x10;
        const ROWS: [(u16, &str); 8] = [
            (0x00, ""),
            (0x01, "[#All]"),
            (0x02, "[#Headers]"),
            (0x04, "[#Data]"),
            (0x06, "[#Headers],[#Data]"),
            (0x08, "[#Totals]"),
            (0x0C, "[#Data],[#Totals]"),
            (THIS_ROW, "[#This Row]"),
        ];
        let (name, inner) = text.split_once('[')?;
        let (id, table) = self.context.tables.iter().find(|(_, table)| table.name.eq_ignore_ascii_case(name))?;
        let inner = inner.strip_suffix(']')?;
        // One item alone is in the table's own brackets.
        let single = !inner.starts_with('[') && !inner.is_empty();
        let bracket_space = inner.starts_with(' ') && inner.ends_with(' ') && inner.trim_matches(' ').starts_with('[');
        let whole = if single && !bracket_space { format!("[{inner}]") } else { inner.trim_matches(' ').to_owned() };
        let comma_space = whole.contains("], [");
        let columns: Vec<String> =
            table.columns.iter().map(|column| format!("[{}]", super::formula::column_escaped(column))).collect();
        // The first and the last column that `text` names.
        let named = |text: &str| -> Option<(u16, u16)> {
            for (first, column) in columns.iter().enumerate() {
                let Some(rest) = text.strip_prefix(column.as_str()) else { continue };
                if rest.is_empty() {
                    return Some((first as u16, first as u16));
                }
                let last = rest.strip_prefix(':').and_then(|rest| columns.iter().position(|column| column == rest));
                if let Some(last) = last {
                    return Some((first as u16, last as u16));
                }
            }
            None
        };
        let (rows, kind, (first, last)) = ROWS.iter().find_map(|(rows, spelled)| {
            let spelled = if comma_space { spelled.replace(',', ", ") } else { (*spelled).to_owned() };
            if whole == spelled {
                return Some((*rows, 0, (0, 0)));
            }
            let rest = match spelled.is_empty() {
                true => whole.as_str(),
                false => whole.strip_prefix(&spelled)?.strip_prefix(if comma_space { ", " } else { "," })?,
            };
            let columns = named(rest)?;
            Some((*rows, if columns.0 == columns.1 { 1 } else { 2 }, columns))
        })?;
        // As with an area, only what is one cell is a value.
        let class = match want {
            Class::Value if rows == THIS_ROW && kind == 1 => 0x0600,
            Class::Reference if rows == THIS_ROW => 0x0200,
            Class::Reference => 0,
            Class::Value => 0x0400,
            Class::Array if rows == THIS_ROW && kind == 1 => 0x0600,
            Class::Array if rows == THIS_ROW => return None,
            Class::Array => 0x0800,
        };
        let xti = self.own_xti(table.tab?, table.tab?)?;
        let flags = class | kind | rows << 2 | u16::from(bracket_space) << 7 | u16::from(comma_space) << 8;
        let mut out = vec![0x18, 0x19];
        for word in [xti, flags] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&first.to_le_bytes());
        out.extend_from_slice(&last.to_le_bytes());
        Some(out)
    }

    /// A call of a future function (`_xlfn.IFNA(...)`), as Excel writes one: PtgName (reference
    /// class) to the workbook's name record of the function, the arguments in the classes their
    /// parameter kinds ask for ([`super::parameters::FUTURE_PARAMETERS`]), PtgFuncVar (value
    /// class) of the arguments and the name, function number 255 (features.xlsb F1
    /// `_xlfn.XLOOKUP(2.5,A1:A5,A1:A5)`, local.xlsb B13 `_xlfn.ACOT(2)`). Written only for a
    /// function in [`VERIFIED_FUTURE`], in a value place, in a workbook that already names it.
    fn future_call(
        &mut self,
        node: &SyntaxNode,
        name: &Token,
        spelling: Option<&str>,
        arguments: &[&SyntaxNode],
        want: Class,
    ) -> Option<Vec<u8>> {
        let spelling = spelling.unwrap_or(name.text());
        let (_, fixed, repeat) = super::parameters::FUTURE_PARAMETERS
            .iter()
            .chain(OPERATORS)
            .find(|(name, ..)| name.eq_ignore_ascii_case(spelling))
            .copied()?;
        let reference = among(FUTURE_REFERENCE_RESULTS, spelling);
        self.volatile |= among(FUTURE_VOLATILE, spelling);
        let verified = VERIFIED_FUTURE
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(spelling))
            .map(|(_, kinds)| kinds.as_bytes());
        if !shown(verified.is_some(), || spelling.to_owned())
        {
            return None;
        }
        let verified = verified.unwrap_or_default();
        let index = self.name_index(spelling)?;
        self.classed += 1;
        let mut out = self.spaces(name);
        out.push(0x23);
        out.extend_from_slice(&index.to_le_bytes());
        let (fixed, repeat) = (fixed.as_bytes(), repeat.as_bytes());
        for (at, argument) in arguments.iter().enumerate() {
            let kind = fixed.get(at).copied().or_else(|| {
                (!repeat.is_empty()).then(|| repeat[(at - fixed.len()) % repeat.len()])
            })?;
            let around = self.arrays;
            let (place, arrays) = self.place(kind, around);
            let classed = self.classed;
            if argument.kind() == SyntaxKind::OmittedArgExpr {
                out.extend(self.omitted(node.child_nodes().next()?, argument));
            } else {
                out.extend(self.argument(argument, place, arrays, around)?);
            }
            if self.classed != classed && !shown(verified.contains(&kind), || format!("{spelling} {}", kind as char)) {
                return None;
            }
        }
        let class = match want {
            // A function is no array, and what `@` gives in the place of a reference no file showed.
            _ if spelling.eq_ignore_ascii_case("_xlfn.LAMBDA") => Class::Value,
            Class::Reference if spelling.eq_ignore_ascii_case("_xlfn.SINGLE") => return None,
            Class::Reference if reference => want,
            Class::Reference if self.arrays || among(FUTURE_ARRAY_RESULTS, spelling) => Class::Array,
            Class::Reference => Class::Value,
            _ => want,
        };
        out.extend(self.close_spaces(node.child_nodes().next()?)?);
        out.extend_from_slice(&[class.bits() | 0x02, u8::try_from(arguments.len() + 1).ok()?, 0xFF, 0x00]);
        Some(out)
    }

    /// A call of a function that the workbook has a name for (a macro, a LAMBDA or an add-in's), as
    /// [`Encoder::future_call`]; its arguments are references where they can be.
    fn user_call(
        &mut self,
        node: &SyntaxNode,
        name: &Token,
        arguments: &[&SyntaxNode],
        want: Class,
    ) -> Option<Vec<u8>> {
        if !shown(want != Class::Array, || format!("@user call {want:?}")) {
            return None;
        }
        let Some(index) = self.name_index(name.text()) else {
            self.missing.replace(Some(Missing::Function(name.text().to_owned())));
            return None;
        };
        self.classed += 1;
        let mut out = self.spaces(name);
        out.push(0x23);
        out.extend_from_slice(&index.to_le_bytes());
        for argument in arguments {
            if argument.kind() == SyntaxKind::OmittedArgExpr {
                out.extend(self.omitted(node.child_nodes().next()?, argument));
            } else {
                out.extend(self.argument(argument, Class::Reference, self.form != Form::Cell, false)?);
            }
        }
        out.extend(self.close_spaces(node.child_nodes().next()?)?);
        out.extend_from_slice(&[want.bits() | 0x02, u8::try_from(arguments.len() + 1).ok()?, 0xFF, 0x00]);
        Some(out)
    }

    fn call(&mut self, node: &SyntaxNode, want: Class) -> Option<Vec<u8>> {
        let name = first_token(node)?;
        if name.kind() != TokenKind::Identifier {
            return None;
        }
        let list = node.child_nodes().next()?;
        let arguments: Vec<&SyntaxNode> = list.child_nodes().collect();
        if calc_catalogue::strip_ascii_prefix(name.text(), "_xlfn.").is_some() {
            return self.future_call(node, name, None, &arguments, want);
        }
        // Shown without the prefix that their names have in the file.
        if let Some(full) = FUTURE_UNMARKED.iter().find(|full| full["_xlfn.".len()..].eq_ignore_ascii_case(name.text())) {
            return self.future_call(node, name, Some(full), &arguments, want);
        }
        let Some((index, _, arity)) = calc_catalogue::EXCEL_FUNCTION_IDS
            .iter()
            .find(|(_, spelling, _)| spelling.eq_ignore_ascii_case(name.text()))
            .copied()
        else {
            return self.user_call(node, name, &arguments, want);
        };
        let verified = VERIFIED
            .iter()
            .find(|(number, _)| *number == index)
            .map(|(_, kinds)| kinds.as_bytes());
        if !shown(verified.is_some(), || name.text().to_owned()) {
            return None;
        }
        let verified = verified.unwrap_or_default();
        let (_, _, fixed, repeat) = super::parameters::PARAMETERS
            .iter()
            .find(|(number, ..)| *number == index)
            .copied()?;
        let class = match want {
            Class::Reference if REFERENCE_RESULTS.contains(&index) => Class::Reference,
            Class::Reference if self.arrays || ARRAY_RESULTS.contains(&index) => Class::Array,
            Class::Reference => Class::Value,
            Class::Array => Class::Array,
            Class::Value => Class::Value,
        };
        let kinds: Vec<u8> = {
            let fixed = fixed.as_bytes();
            let repeat = repeat.as_bytes();
            (0..arguments.len())
                .map(|at| {
                    fixed.get(at).copied().or_else(|| {
                        (!repeat.is_empty()).then(|| repeat[(at - fixed.len()) % repeat.len()])
                    })
                })
                .collect::<Option<_>>()?
        };
        if VOLATILE.contains(&index) {
            self.volatile = true;
        }
        self.classed += 1;
        let mut parts = Vec::with_capacity(arguments.len());
        let around = match index {
            // What OFFSET and INDIRECT take is one value again where no array is wanted of them or of what they are in.
            _ if REFERENCE_RESULTS.contains(&index) => class == Class::Array || self.around,
            _ => self.arrays || class == Class::Array,
        };
        for (argument, kind) in arguments.iter().zip(&kinds) {
            let (place, arrays) = match self.place(*kind, around) {
                // These take as an array what a function gives as one, or a future function by reference.
                (Class::Value, arrays) if matches!(index, IF | CHOOSE | IFERROR) && gives_more(argument) => (Class::Array, arrays),
                place => place,
            };
            let classed = self.classed;
            parts.push(if argument.kind() == SyntaxKind::OmittedArgExpr {
                self.omitted(list, argument)
            } else {
                self.argument(argument, place, arrays, around)?
            });
            if self.classed != classed
                && !shown(verified.contains(kind), || format!("{} {}", name.text(), *kind as char))
            {
                return None;
            }
        }
        // The spaces before the closing parenthesis, then those before the call, follow the last argument, and a jump
        // over that argument passes them too.
        let mut spaces = self.close_spaces(list)?;
        spaces.extend(self.spaces(name));
        match parts.last_mut() {
            Some(last) => last.extend(spaces),
            None => parts.extend((!spaces.is_empty()).then_some(spaces)),
        }
        let argc = u8::try_from(arguments.len()).ok()?;
        let function = |out: &mut Vec<u8>| {
            if arity >= 0 {
                if i8::try_from(argc).ok() != Some(arity) {
                    return None;
                }
                out.push(class.bits() | 0x01);
                out.extend_from_slice(&index.to_le_bytes());
            } else {
                out.push(class.bits() | 0x02);
                out.push(argc);
                out.extend_from_slice(&index.to_le_bytes());
            }
            Some(())
        };
        let mut out = Vec::new();
        match (index, parts.len()) {
            (SUM, 1) => {
                out.extend(parts.pop()?);
    
                out.extend_from_slice(&[0x19, 0x10, 0, 0]);
            }
            (IF, 2 | 3) => {
                let mut parts = parts.into_iter();
                out.extend(parts.next()?);
                let branches: Vec<Vec<u8>> = parts.collect();
                // PtgAttrIf skips to the second branch: the first and its PtgAttrGoto.
                let first = branches[0].len() + 4;
                out.extend_from_slice(&[0x19, 0x02]);
                out.extend_from_slice(&u16::try_from(first).ok()?.to_le_bytes());
                for (at, branch) in branches.iter().enumerate() {
                    out.extend_from_slice(branch);
                    // A PtgAttrGoto skips what follows it, less one: the later branches with
                    // their PtgAttrGoto, and the PtgFuncVar.
                    let after: usize = branches[at + 1..].iter().map(|b| b.len() + 4).sum::<usize>() + 4;
                    out.extend_from_slice(&[0x19, 0x08]);
                    out.extend_from_slice(&u16::try_from(after - 1).ok()?.to_le_bytes());
                }
                function(&mut out)?;
            }
            (CHOOSE, n) if n >= 2 => {
                let mut parts = parts.into_iter();
                out.extend(parts.next()?);
                let choices: Vec<Vec<u8>> = parts.collect();
                let count = u16::try_from(choices.len()).ok()?;
                let header = 4 + 2 * (choices.len() + 1);
                // Excel's offsets count from the end of the token's first four bytes.
                let mut offsets = vec![header - 4];
                let mut running = header - 4;
                for choice in &choices {
                    running += choice.len() + 4;
                    offsets.push(running);
                }
                out.extend_from_slice(&[0x19, 0x04]);
                out.extend_from_slice(&count.to_le_bytes());
                for offset in &offsets {
                    out.extend_from_slice(&u16::try_from(*offset).ok()?.to_le_bytes());
                }
                for (at, choice) in choices.iter().enumerate() {
                    out.extend_from_slice(choice);
                    let after: usize = choices[at + 1..].iter().map(|c| c.len() + 4).sum::<usize>() + 4;
                    out.extend_from_slice(&[0x19, 0x08]);
                    out.extend_from_slice(&u16::try_from(after - 1).ok()?.to_le_bytes());
                }
                function(&mut out)?;
            }
            (IFERROR, 2) => {
                let mut parts = parts.into_iter();
                out.extend(parts.next()?);
                let fallback = parts.next()?;
                // Excel's offset is the fallback's size (Excel 16.0, features.xlsb G2).
                out.extend_from_slice(&[0x19, 0x80]);
                out.extend_from_slice(&u16::try_from(fallback.len()).ok()?.to_le_bytes());
                out.extend(fallback);
                out.extend_from_slice(&[0x19, 0x08, 0x02, 0x00]);
                function(&mut out)?;
            }
            _ => {
                for part in parts {
                    out.extend(part);
                }
                function(&mut out)?;
            }
        }
        Some(out)
    }
}

/// Whether formulas of Excel's own files showed a part of a formula (`verified`). A test that compares the encoder with
/// more of Excel's files writes the others too, and notes them.
fn shown(verified: bool, _part: impl FnOnce() -> String) -> bool {
    #[cfg(test)]
    if tests::noted(_part) {
        return true;
    }
    verified
}

/// Whether `node` calls a function that gives an array, or a future function whose result may be a reference.
fn gives_more(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::CallExpr
        && first_token(node).is_some_and(|name| {
            let name = name.text();
            among(FUTURE_REFERENCE_RESULTS, name)
                || among(FUTURE_ARRAY_RESULTS, name)
                || calc_catalogue::EXCEL_FUNCTION_IDS
                    .iter()
                    .any(|(index, spelling, _)| ARRAY_RESULTS.contains(index) && spelling.eq_ignore_ascii_case(name))
        })
}

/// The rows and columns of the cells and areas that `node` joins, when none is on a named sheet.
fn own_areas(node: &SyntaxNode, areas: &mut Vec<[u32; 4]>) -> bool {
    let text = |node: &SyntaxNode| -> Option<String> {
        (node.kind() == SyntaxKind::IdentifierExpr).then_some(first_token(node)?.text().to_owned())
    };
    let corners = |node: &SyntaxNode| -> Option<[u32; 4]> {
        let ends: Vec<String> = match node.kind() {
            SyntaxKind::RangeExpr => node.child_nodes().map(text).collect::<Option<_>>()?,
            _ => vec![text(node)?],
        };
        let (first, last) = (corner(ends.first()?)?, corner(ends.last()?)?);
        let rows = (first.row?.0, last.row?.0);
        let columns = (first.column?.0, last.column?.0);
        Some([rows.0.min(rows.1), rows.0.max(rows.1), columns.0.min(columns.1), columns.0.max(columns.1)])
    };
    if matches!(node.kind(), SyntaxKind::UnionExpr) {
        return node.child_nodes().all(|node| own_areas(node, areas));
    }
    corners(node).map(|corners| areas.push(corners)).is_some()
}

fn binary_code(kind: TokenKind) -> Option<u8> {
    Some(match kind {
        TokenKind::Plus => 0x03,
        TokenKind::Minus => 0x04,
        TokenKind::Star => 0x05,
        TokenKind::Slash => 0x06,
        TokenKind::Caret => 0x07,
        TokenKind::Ampersand => 0x08,
        TokenKind::Less => 0x09,
        TokenKind::LessEqual => 0x0A,
        TokenKind::Equals => 0x0B,
        TokenKind::GreaterEqual => 0x0C,
        TokenKind::Greater => 0x0D,
        TokenKind::NotEqual => 0x0E,
        _ => return None,
    })
}

/// A number: PtgInt for a whole number from 0 to 65535, PtgNum otherwise.
fn number(value: f64) -> Option<Vec<u8>> {
    if !value.is_finite() {
        return None;
    }
    if value.fract() == 0.0 && (0.0..=65535.0).contains(&value) && !(value == 0.0 && value.is_sign_negative()) {
        let mut out = vec![0x1E];
        out.extend_from_slice(&(value as u16).to_le_bytes());
        return Some(out);
    }
    let mut out = vec![0x1F];
    out.extend_from_slice(&value.to_le_bytes());
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::FormulaWriter;
    use std::sync::Arc;

    type Observed = (String, Vec<u8>, bool, Option<Vec<u8>>);
    thread_local! {
        /// The cell formulas the reader decodes while a test collects them: the text, Excel's
        /// tokens, whether they had no extra data, and the encoder's tokens for the text.
        static OBSERVED: std::cell::RefCell<Option<Vec<Observed>>> = const { std::cell::RefCell::new(None) };
    }

    /// What a test that writes every formula, verified or not, needs of one file.
    #[derive(Default)]
    struct Trial {
        /// The parts of the formula being written (see [`super::shown`]).
        parts: std::collections::BTreeSet<String>,
        /// How often each shape of formula came up.
        shapes: std::collections::HashMap<String, usize>,
        lines: Vec<String>,
    }

    thread_local! {
        static TRIAL: std::cell::RefCell<Option<Trial>> = const { std::cell::RefCell::new(None) };
    }

    pub(super) fn noted(part: impl FnOnce() -> String) -> bool {
        TRIAL.with(|held| held.borrow_mut().as_mut().is_some_and(|trial| trial.parts.insert(part()) || true))
    }

    /// Called by the reader for each cell formula it decodes (test builds only).
    pub(crate) fn observe(form: super::Form, text: &str, rgce: &[u8], rgcb: &[u8], context: &super::Context<'_>) {
        OBSERVED.with(|held| {
            if form == super::Form::Cell
                && let Some(held) = held.borrow_mut().as_mut() {
                held.push((text.to_owned(), rgce.to_vec(), rgcb.is_empty(), super::encode(text, context, super::Form::Cell)));
            }
        });
        let new = TRIAL.with(|held| {
            held.borrow_mut().as_mut().is_some_and(|trial| {
                trial.parts.clear();
                let shape: String = text.chars().filter(|c| !c.is_ascii_digit()).collect();
                let count = trial.shapes.entry(format!("{form:?} {shape}")).or_default();
                *count += 1;
                *count <= 2
            })
        });
        if !new {
            return;
        }
        let whole = super::encode_whole(text, context, form);
        let same_extra = whole.as_ref().is_none_or(|(_, extra)| extra == rgcb);
        let mine = whole.map(|(tokens, _)| tokens);
        // A rule's relative references are offsets: only their classes are compared.
        let bare = |tokens: &[u8]| -> Vec<u8> {
            let mut out = tokens.to_vec();
            let mut marks = Vec::new();
            let _ = super::super::formula::print_marked(tokens, rgcb, context, super::super::formula::Origin::default(), Some(&mut marks));
            for at in marks {
                let (size, three) = match out[at] & 0x1F {
                    0x04 | 0x0C => (6, 0),
                    0x05 | 0x0D => (12, 0),
                    0x1A => (6, 2),
                    0x1B => (12, 2),
                    _ => continue,
                };
                if out[at] & 0x1F < 0x10 {
                    out[at] &= !0x08;
                }
                out[at + 1 + three..at + 1 + three + size].fill(0);
            }
            out
        };
        let relative = !matches!(form, super::Form::Cell | super::Form::Array);
        let (excel, mine) = match relative {
            true => (bare(rgce), mine.map(|mine| bare(&mine))),
            false => (rgce.to_vec(), mine),
        };
        let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        TRIAL.with(|held| {
            if let Some(trial) = held.borrow_mut().as_mut() {
                let mut parts = trial.parts.iter().map(String::as_str).collect::<Vec<_>>().join("|");
                if form != super::Form::Cell {
                    parts = format!("@{form:?} form|{parts}");
                }
                let mine = mine.map_or_else(|| "NONE".to_owned(), |mine| hex(&mine));
                let text = text.replace(['\n', '\r', '\t'], "~");
                trial.lines.push(format!("{parts}\t{text}\t{}\t{mine}\t{}", hex(&excel), if same_extra { 0 } else { rgcb.len() }));
            }
        });
    }

    /// Every cell formula of the Excel-written binary fixtures that the encoder writes, it writes
    /// as Excel wrote it (the round trip of dc-snz.14's oracle, over the files in the repository).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_fixture_formula_the_encoder_writes_is_written_as_excel_wrote_it() {
        let fixtures: [&[u8]; 10] = [
            include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"),
            include_bytes!("../../tests/fixtures/dc_xuw/macro-sheet.xlsb"),
            include_bytes!("../../tests/fixtures/vba_udf_names/collision.xlsb"),
            include_bytes!("../../tests/fixtures/vba_udf_names/consumer.xlsb"),
            include_bytes!("../../tests/fixtures/vba_udf_names/loaded-xml.xlsb"),
            include_bytes!("../../tests/fixtures/vba_udf_names/local.xlsb"),
            include_bytes!("../../tests/fixtures/vba_udf_names/metadata-after.xlsb"),
            include_bytes!("../../tests/fixtures/vba_udf_names/metadata-custom-vba.xlsb"),
            include_bytes!("../../tests/fixtures/vba_udf_names/metadata-unqualified.xlsb"),
            include_bytes!("../../../calc-host/tests/fixtures/dc_ylr/oracle.xlsb"),
        ];
        OBSERVED.with(|held| *held.borrow_mut() = Some(Vec::new()));
        for bytes in fixtures {
            crate::open(Arc::new(crate::MemorySource::new(bytes.to_vec())), &crate::OpenPolicy::default())
                .unwrap();
        }
        let observed = OBSERVED.with(|held| held.borrow_mut().take()).unwrap();
        let written: Vec<_> = observed.iter().filter(|(.., mine)| mine.is_some()).collect();
        for (text, excel, plain, mine) in &written {
            // The last two bytes of a leading PtgAttrSemi are unused: Excel leaves what was there.
            let mut excel = excel.clone();
            if excel.starts_with(&[0x19, 0x01]) {
                excel[2..4].fill(0);
            }
            assert!(*plain && mine.as_ref() == Some(&excel), "{text}");
        }
        // Measured 2026-12-26: 98 cell formulas decoded, 97 written.
        assert_eq!((observed.len(), written.len()), (98, 97));
    }

    /// The encoder tried on the .xlsb files in the folder `XLSB_FILES` (a share of them: `XLSB_SHARD=0/4`), written or
    /// not in a save. A line for each formula, twice at most for each shape of formula in a file: the file, the
    /// functions and kinds it needs, its text, Excel's tokens, the encoder's (`NONE` if it has none) and the size of
    /// the extra data. What a save writes ([`super::VERIFIED`]) follows from these lines.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn formulas_of_other_files_compared_with_excels() {
        let Ok(folder) = std::env::var("XLSB_FILES") else { return };
        let shard = std::env::var("XLSB_SHARD").unwrap_or_else(|_| "0/1".to_owned());
        let (shard, of) = shard.split_once('/').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).unwrap();
        let mut paths: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
        paths.sort();
        for path in paths.iter().skip(shard).step_by(of) {
            let bytes = std::fs::read(path).unwrap();
            TRIAL.with(|held| *held.borrow_mut() = Some(Trial::default()));
            let opened = std::panic::catch_unwind(|| {
                crate::open(Arc::new(crate::MemorySource::new(bytes)), &crate::OpenPolicy::default()).map(|_| ()).map_err(|error| error.to_string())
            });
            let trial = TRIAL.with(|held| held.borrow_mut().take()).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            if let Ok(Err(error)) = &opened {
                println!("FAIL\t{name}\t{error}");
            }
            for line in &trial.lines {
                println!("F\t{name}\t{line}");
            }
        }
    }

    fn writer(bytes: &[u8]) -> FormulaWriter {
        let package = crate::opc::Package::open(
            Arc::new(crate::MemorySource::new(bytes.to_vec())),
            &crate::OpenPolicy::default(),
        )
        .unwrap();
        FormulaWriter::new(&package).unwrap()
    }

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// The classes of the tokens of array formulas, names and rules, as Excel wrote the same formulas over other cells
    /// in other workbooks: arrays in what takes references, one value in what INDEX, OFFSET and INDIRECT take.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn arrays_names_and_rules_have_the_classes_excel_wrote() {
        use super::Form::{Array, Condition, List, Name};
        let features = writer(include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"));
        for (form, text, excel) in [
            (Array, "C2:F2*B3:B5", "45010000000100000002c005c045020000000400000001c001c005"),
            (
                Array,
                "SUM(IF(A1:A5=\"B\",B1:B5))",
                "65000000000400000000c000c017010042000b190211002500000000040000\
                 0001c001c0190803002202010019100000",
            ),
            (Array, "SUM(ABS(Rate))", "630800000061180019100000"),
            (Condition, "'Other Sheet'!#REF!=1", "5c01000000000000001e01000b"),
            (Array, "TRANSPOSE(A1:B1)", "65000000000000000000c001c0415300"),
            (Name, "OFFSET('Other Sheet'!$A$1,0,0,COUNTA('Other Sheet'!$A:$A),1)",
                "190100003a01000000000000001e00001e00003b010000000000ffff0f00000000004201a9001e010022054e00"),
            (Name, "'Other Sheet'!$A:$A,'Other Sheet'!$1:$1",
                "291f003b010000000000ffff0f00000000003b010000000000000000000000ff3f10"),
            (Condition, "LEFT($H$8,3)=\"IRB\"", "440700000007001e0300420273001703004900520042000b"),
            (Condition, "AND(LEFT($H$8,2)=\"04\",$H$8=1)",
                "640700000007001e020062027300170200300034000b640700000007001e01000b42022400"),
            (List, "INDIRECT(\"l2\"&$C$13)", "190100001702006c003200440c00000002000822019400"),
        ] {
            let context = features.shared.context(features.shared.sheet_names.iter().position(|n| n == "Data").map(|n| n as u32));
            let mine = super::encode(text, &context, form);
            let mine = mine.map(|mine| mine.iter().map(|byte| format!("{byte:02x}")).collect::<String>());
            assert_eq!(mine.as_deref(), Some(excel), "{text}");
        }
    }

    /// One value or an array: what a function takes and gives decides it, as Excel 16.0 stored these for a cell and as
    /// array formulas (`tests/fixtures/dc_5sr/excel-kinds.tsv`).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn functions_that_take_or_give_arrays_have_the_classes_excel_wrote() {
        use super::Form::{Array, Cell};
        let features = writer(include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"));
        let context = features.shared.context(Some(0));
        for (form, text, excel) in [
            (Cell, "CORREL(A1:A5,A1:A5)", "65000000000400000000c000c065000000000400000000c000c0413301"),
            (Cell, "INDEX(ABS(A1:A5),1)", "65000000000400000000c000c06118001e010042021d00"),
            (Cell, "SUM(LINEST(A1:A5,A1:A5,A1:A5,A1:A5))", "25000000000400000000c000c025000000000400000000c000c025000000000400000000c000c025000000000400000000c000c06204310019100000"),
            (Cell, "IF(TRANSPOSE(A1:A5),1,2)", "45000000000400000000c000c0615300190207001e010019080a001e02001908030042030100"),
            (Cell, "SUMPRODUCT(IF(A1:A5,A1:A5,A1:A5))", "45000000000400000000c000c01902110025000000000400000000c000c01908140025000000000400000000c000c019080300620301004201e400"),
            (Cell, "SUMPRODUCT(TYPE(A1:A5))", "65000000000400000000c000c06156004201e400"),
            (Cell, "SUMPRODUCT(VLOOKUP(A1:A5,A1:A5,A1:A5,A1:A5))", "45000000000400000000c000c025000000000400000000c000c025000000000400000000c000c045000000000400000000c000c0620466004201e400"),
            (Cell, "SUMPRODUCT(OFFSET(A1:A5,A1:A5,A1:A5,A1:A5,A1:A5))", "1901000025000000000400000000c000c065000000000400000000c000c065000000000400000000c000c065000000000400000000c000c065000000000400000000c000c062054e004201e400"),
            (Cell, "#REF!+1", "4a0000000000001e010003"),
            (Cell, "MDETERM(A1:A5)", "65000000000400000000c000c041a300"),
            (Array, "RANDBETWEEN(A1:A5*1,A1:A5*1)", "1901000045000000000400000000c000c01e01000545000000000400000000c000c01e01000541d001"),
            (Array, "SUM(VLOOKUP(A1:A5,A1:A5,A1:A5,A1:A5))", "45000000000400000000c000c025000000000400000000c000c025000000000400000000c000c045000000000400000000c000c06204660019100000"),
            (Array, "IF(OFFSET(A1:A5,A1:A5,A1:A5,A1:A5,A1:A5),1,2)", "1901000025000000000400000000c000c065000000000400000000c000c065000000000400000000c000c065000000000400000000c000c065000000000400000000c000c062054e00190207001e010019080a001e02001908030042030100"),
            (Array, "SUM(OFFSET(A1:A5,A1:A5,A1:A5,A1:A5,A1:A5))", "1901000025000000000400000000c000c045000000000400000000c000c045000000000400000000c000c045000000000400000000c000c045000000000400000000c000c022054e0019100000"),
            (Array, "TYPE(A1:A5)", "65000000000400000000c000c0415600"),
        ] {
            let mine = super::encode(text, &context, form);
            let mine = mine.map(|mine| mine.iter().map(|byte| format!("{byte:02x}")).collect::<String>());
            assert_eq!(mine.as_deref(), Some(excel), "{text}");
        }
    }

    /// Array constants and joined cells, as Excel 16.0 stored them but for their unused bytes.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn array_constants_and_joined_cells_are_written_as_excel_wrote_them() {
        let features = writer(include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"));
        let context = features.shared.context(Some(0));
        let shown = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        for (text, excel) in [
            ("{1,2,3}", "400000000000000000000000000000"),
            ("SUM({1,2;3,4})", "60000000000000000000000000000019100000"),
            (r#"VLOOKUP(A1,{1,"a";2,"b"},2,FALSE)"#, "440000000000c06000000000000000000000000000001e02001d0042046600"),
            (r#"MATCH("b",{"a","b",TRUE,#N/A},0)"#, "17010062006000000000000000000000000000001e000042034000"),
            ("SUM((A1:A2,B1:B2))", "26000000001b0025000000000100000000c000c025000000000100000001c001c0101519100000"),
            ("SUM(A1:INDEX(A1:A5,3))", "291c00240000000000c025000000000400000000c000c01e030022021d001119100000"),
            ("SUM(A1:OFFSET(A1,1,0))", "19010000291900240000000000c0240000000000c01e01001e000022034e001119100000"),
        ] {
            let (tokens, _) = super::encode_whole(text, &context, super::Form::Cell).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(shown(&tokens), excel, "{text}");
        }
        let extra = |text: &str| shown(&super::encode_whole(text, &context, super::Form::Cell).unwrap().1);
        assert_eq!(extra("SUM((A1:A2,B1:B2))"), "0200000000000000010000000000000000000000000000000100000001000000\
             01000000");
        assert_eq!(extra("{1,\"ab\";FALSE,#N/A}"), "020000000200000000000000000000f03f01020061006200020004\
             2a000000");
    }

    /// Where Excel writes spaces and line breaks (PtgAttrSpace), as the formulas of other workbooks show it.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn spaces_are_written_where_excel_writes_them() {
        let features = writer(include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"));
        for (text, excel) in [
            (
                "IF(M24=\"\",\"\",M24 )",
                "44170000000cc01700000b190207001700001908120024170000000cc0194004011908030042030100",
            ),
            (
                "IF(B17=\"kWh\",E17*1.0485, )",
                "441000000001c01703006b00570068000b19021500441000000004c01f2db29defa7c6f03f0519080c0019400001161908030042030100",
            ),
            (
                "SUMIF(F:F, -F917,J:J )",
                "2500000000ffff0f0005400540449403000005c019400001132500000000ffff0f00094009401940040142035901",
            ),
        ] {
            assert_eq!(features.tokens(text, "Data"), Some(hex(excel)), "{text}");
        }
    }

    /// Each formula's tokens as Excel wrote them in features.xlsb (sheet Data) and in the
    /// external-link oracle.xlsb (sheet Main): the encoder writes the same bytes from the text.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulas_are_written_with_the_tokens_excel_wrote() {
        let features = writer(include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"));
        for (text, excel) in [
            ("SUM(A1:A5)", "25000000000400000000c000c019100000"),
            ("ROUND(PI(),2)", "4113001e0200411b00"),
            ("A2*2", "440100000000c01e020005"),
            ("Rate*2", "43080000001e020005"),
            ("IFERROR(1/0,-1)", "1e01001e000006198009001f000000000000f0bf1908020041e001"),
            ("'Other Sheet'!A1+1", "5a01000000000000c01e010003"),
            ("Tbl!D2", "5a02000100000003c0"),
            ("1/0", "1e01001e000006"),
            (
                "IF(A1>0,\"pos\",\"neg\")",
                "440000000000c01e00000d19020d0017030070006f007300190810001703006e00650067001908030042030100",
            ),
            ("\"a\"&\"b\"&B1", "1701006100170100620008440000000001c008"),
            ("0.000000000015+Local", "1f700b1be91f7eb03d430700000003"),
        ] {
            assert_eq!(features.tokens(text, "Data"), Some(hex(excel)), "{text}");
        }
        let oracle = writer(include_bytes!("../../../calc-host/tests/fixtures/dc_ylr/oracle.xlsb"));
        for (text, excel) in [
            ("[1]Sheet1!A1", "5a00000000000000c0"),
            ("'[1]My Sheet'!A1", "5a01000000000000c0"),
            ("[1]Sheet1!$A$1", "5a0000000000000000"),
            ("SUM([1]Sheet1!A1:A3)", "3b0000000000000200000000c000c019100000"),
            ("ISREF(INDEX([1]Sheet1!A1:A3,2))", "3b0000000000000200000000c000c01e020022021d00416900"),
            ("SUMPRODUCT([1]Sheet1!A1:A3)", "7b0000000000000200000000c000c04201e400"),
            (
                "CHOOSE(2,[1]Sheet1!A1,[1]Sheet1!A2)",
                "1e0200190402000600130020003a00000000000000c0190810003a00000100000000c01908030042036400",
            ),
            ("OFFSET([1]Sheet1!A1,1,0)", "190100003a00000000000000c01e01001e000042034e00"),
            ("SUM(IF(TRUE,[1]Sheet1!A1:A3))", "1d01190213003b0000000000000200000000c000c0190803002202010019100000"),
            ("ISREF(IF(TRUE,[1]Sheet1!A1))", "1d0119020d003a00000000000000c01908030022020100416900"),
            ("SUM([1]Sheet1!A:A)", "3b000000000000ffff0f000040004019100000"),
            ("VLOOKUP(2,[1]Sheet1!A1:B3,2,0)", "1e02003b0000000000000200000000c001c01e02001e000042046600"),
            ("SUMIFS([1]Sheet1!A1:A3,[1]Sheet1!A1:A3,\">1\")", "3b0000000000000200000000c000c03b0000000000000200000000c000c01702003e0031004203e201"),
            ("SUM([1]Sheet1!A1:A3,'[1]My Sheet'!A1)", "3b0000000000000200000000c000c03a01000000000000c042020400"),
            ("ISNA([1]Sheet1!B3)", "5a00000200000001c0410200"),
            ("ROWS([1]Sheet1!A:A)", "3b000000000000ffff0f0000400040414c00"),
        ] {
            assert_eq!(oracle.tokens(text, "Main"), Some(hex(excel)), "{text}");
        }
    }

    /// What the encoder does not write: a range between a name and a reference (Excel wraps it
    /// in PtgMemFunc), spaces where no Excel file showed them (after a function's name, at the end), a union, an array parameter's class no Excel file showed (MDETERM's), a sheet with no XTI, an unknown name.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn formulas_whose_tokens_no_excel_file_showed_are_refused() {
        let features = writer(include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"));
        for text in [
            "SUM (A1)",
            "A1+1 ",
            "NoSuchName*2",
        ] {
            assert_eq!(features.tokens(text, "Data"), None, "{text}");
        }
        assert_eq!(features.tokens("A1", "No Such Sheet"), None);
    }

    /// A VBA call as Excel wrote it in its single-cell array formulas (local.xlsb, sheet Cases;
    /// loaded-xml.xlsb B36 a name holding a LAMBDA): PtgName to the function's name record, the
    /// arguments, PtgFuncVar 255. Anything but one call with constant arguments of a function the
    /// workbook names is refused.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn user_calls_are_written_with_the_tokens_excel_wrote() {
        let local = writer(include_bytes!("../../tests/fixtures/vba_udf_names/local.xlsb"));
        for (text, excel) in [
            ("MyFunc(2)", "23180000001e02004202ff00"),
            ("Module1.MyFunc(2)", "23120000001e02004202ff00"),
            ("cAsEfUnC(2)", "230c0000001e02004202ff00"),
            ("SecretFunc(2)", "231c0000001e02004202ff00"),
        ] {
            assert_eq!(local.user_call(text, "Cases"), Some(hex(excel)), "{text}");
        }
        let loaded = writer(include_bytes!("../../tests/fixtures/vba_udf_names/loaded-xml.xlsb"));
        assert_eq!(
            loaded.user_call("NamedLambda(2)", "Cases"),
            Some(hex("23160000001e02004202ff00"))
        );
        for text in [
            "MyFunc(A1)",
            "MyFunc(SUM(2))",
            "MyFunc(2)+1",
            "SUM(2)",
            "NoSuchFunction(2)",
            "_xludf.MyFunc(2)",
            "[0]!MyFunc(2)",
            "MyFunc (2)",
        ] {
            assert_eq!(local.user_call(text, "Cases"), None, "{text}");
        }
        // A plain formula has the same tokens (8,717 formulas of other workbooks), also with references: as they are.
        assert_eq!(local.tokens("MyFunc(2)", "Cases"), Some(hex("23180000001e02004202ff00")));
        assert_eq!(local.tokens("MyFunc(A1)", "Cases"), Some(hex("2318000000240000000000c04202ff00")));
    }

    /// Future functions as Excel wrote them: PtgName to the workbook's `_xlfn.` name record, the
    /// arguments, PtgFuncVar 255 (features.xlsb F1, local.xlsb B13, oracle.xlsb A29 and A46).
    /// One the oracle did not verify (FORMULATEXT) and one the workbook has no name record of are refused.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn future_functions_are_written_with_the_tokens_excel_wrote() {
        let features = writer(include_bytes!("../../tests/fixtures/dc_5sr/features.xlsb"));
        assert_eq!(
            features.tokens("_xlfn.XLOOKUP(2.5,A1:A5,A1:A5)", "Data"),
            Some(hex("23040000001f000000000000044025000000000400000000c000c025000000000400000000c000c04204ff00"))
        );
        assert_eq!(features.tokens("_xlfn.IFNA(1,1)", "Data"), None);
        let local = writer(include_bytes!("../../tests/fixtures/vba_udf_names/local.xlsb"));
        assert_eq!(local.tokens("_xlfn.ACOT(2)", "Cases"), Some(hex("23020000001e02004202ff00")));
        let oracle = writer(include_bytes!("../../../calc-host/tests/fixtures/dc_ylr/oracle.xlsb"));
        for (text, excel) in [
            ("_xlfn.ISFORMULA([1]Sheet1!D1)", "23050000003a00000000000003c04202ff00"),
            (
                "_xlfn.AGGREGATE(9,6,[1]Sheet1!A1:B3)",
                "23010000001e09001e06003b0000000000000200000000c001c04204ff00",
            ),
        ] {
            assert_eq!(oracle.tokens(text, "Main"), Some(hex(excel)), "{text}");
        }
        assert_eq!(
            oracle.tokens("_xlfn.FORMULATEXT([1]Sheet1!D1)", "Main"),
            Some(hex("1901000023040000003a00000000000003c04202ff00"))
        );
        // In the place of a reference it gives its value, as any other function does.
        assert_eq!(
            oracle.tokens("ISREF(_xlfn.ISFORMULA([1]Sheet1!D1))", "Main"),
            Some(hex("23050000003a00000000000003c04202ff00416900"))
        );
    }

    /// Spaces as Excel wrote them (PtgAttrSpace type 0 before an operand or a binary operator) in
    /// the corpus's Default-tariff-cap-level-v1.31.xlsb (R2 dnacalc-corpus windows/corpus/
    /// dc5sr-ofgem), against a workbook whose XTIs 10, 13 and 17 name its sheets
    /// `3b DTC_SC`, `ElecSingle_Other_Benchmark` and `Gas_Other_Benchmark`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn spaces_are_written_where_excel_wrote_them() {
        use super::super::formula::{Context, Layout, SupBook, Xti};
        let mut sheets: Vec<String> = (0..18).map(|n| format!("S{n}")).collect();
        sheets[10] = "3b DTC_SC".into();
        sheets[13] = "ElecSingle_Other_Benchmark".into();
        sheets[17] = "Gas_Other_Benchmark".into();
        let xti: Vec<Xti> = (0..18)
            .map(|n| Xti {
                supbook: 0,
                first: n,
                last: n,
            })
            .collect();
        let tables = std::collections::BTreeMap::new();
        let context = Context {
            layout: Layout::Xlsb,
            code_page: 0,
            sheets: &sheets,
            unavailable_sheets: &[],
            xti: &xti,
            supbooks: &[SupBook::This],
            names: &[],
            tables: &tables,
            sheet: Some(0),
        };
        for (text, excel) in [
            (
                "SUM(ElecSingle_Other_Benchmark!AC225:AC234, Gas_Other_Benchmark!AC225:AC234)",
                "3b0d00e0000000e90000001cc01cc0194000013b1100e0000000e90000001cc01cc042020400",
            ),
            (
                "IF('3b DTC_SC'!AF55 = \"\",\"-\",'3b DTC_SC'!AF55)",
                "5a0a00360000001fc019400001170000194000010b190209001701002d00190810003a0a00360000001fc01908030042030100",
            ),
        ] {
            assert_eq!(super::encode(text, &context, super::Form::Cell), Some(hex(excel)), "{text}");
        }
    }

    /// The parameter table's names agree with the function numbers the reader uses.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn parameter_kinds_name_the_functions_the_reader_knows() {
        for (number, name, fixed, repeat) in super::super::parameters::PARAMETERS {
            assert!(
                fixed.bytes().chain(repeat.bytes()).all(|k| b"vrxqyawts".contains(&k)),
                "{name}"
            );
            if let Some((spelling, _)) = calc_catalogue::binary_function(*number) {
                assert!(spelling.eq_ignore_ascii_case(name), "{number}: {spelling} {name}");
            }
        }
        for (number, kinds) in super::VERIFIED {
            assert!(super::super::parameters::PARAMETERS.iter().any(|(n, ..)| n == number), "{number}");
            assert!(kinds.bytes().all(|k| b"vrxqyawts".contains(&k)), "{number}");
        }
    }
}
