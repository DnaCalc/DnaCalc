# Numbers at the edges: subnormals, negative zero, overflow

Topic of [the semantics atlas](README.md). Started 2026-12-06 from the evidence already in the
repository; the open questions are owned by the beads named in the last section.

Binary64 has values below the smallest normal number `2^-1022` (2.2250738585072014E-308): the
subnormals, down to `2^-1074`. It also has `-0`, infinities and NaN. Excel documents 15 digits
and `±2.2251E-308` as the smallest magnitudes, which says nothing about what happens to a
subnormal that arises inside a calculation. Our functions must match Excel as the only function
in a cell, inside compound formulas, and when an add-in or VBA calls them, so every boundary a
number crosses matters.

## Claims

| Id | Claim | Status | Evidence |
|---|---|---|---|
| `NUM.SUBNORMAL.LITERAL` | A typed literal whose 15-digit value is below `2^-1022` and whose scale Excel reads is rewritten to `=0`; `=1E-310` is refused at entry. `=2.2250738585072100E-308` is the first literal kept. | measured | 16.0.20527, AMD Ryzen 7 4800H, dc-zuwqx.4 ([numeric cutoff](../research/numeric-cutoff-and-exactness-2026-04-27.md) section 2) |
| `NUM.SUBNORMAL.DIV` | A quotient that lands in the subnormal range is 0: `=2.22507385850721E-308/2` reads `0x0000000000000000`. | measured | same |
| `NUM.SUBNORMAL.POWER` | `=POWER(2,-1023)` is 0; `=POWER(2,-1022)` is the least normal. | measured | same |
| `NUM.SUBNORMAL.SUB` | A difference of two normals that lands in the subnormal range is kept: `=POWER(2,-1022)*(1+POWER(2,-52))-POWER(2,-1022)` reads `0x0000000000000001` through `Value2`. | measured | same; dc-1943 (e042619e3) |
| `NUM.SUBNORMAL.CELL-READ` | Formula cells holding the least and largest subnormals of either sign return the original bits through Value2. | measured | dc-1943, na1 boundary |
| `NUM.SUBNORMAL.CELL-WRITE` | A Value2 rectangle write of five subnormal magnitudes with either sign read back as +0 in all ten cells. The least normal and its successor kept their bits for both signs. | measured | na1 write, echoed inputs |
| `NUM.SUBNORMAL.DEPENDENT` | A dependent cell reading a subnormal computed by subtraction preserves its bits, and another dependent can scale that value into the normal range. | measured | na1 boundary, Formula2 and FormulaLocal |
| `NUM.LITERAL.STORED-FORMULA` | FORMULATEXT reads `=0` for `=-0` and the last tested below-cutoff literal, and `=2.22507385850721E-308` for the first admitted literal. Refused entry `=1E-310` leaves a fresh cell blank. | measured | na1 entrychecks |
| `NUM.SUBNORMAL.FLUSH-ORDER` | In `=(2.22507385850721E-308/2)*1E307` the quotient is flushed before the multiplication: the result is 0, not 1.1E-1. | measured | same |
| `NUM.SUBNORMAL.KERNEL-STORE` | Inside some functions a stored subnormal intermediate becomes +0 for either sign (PV's `(factor - 1) / rate`, FVSCHEDULE's running value, PRODUCT's, HYPGEOM, gamma, beta). | measured per function | [last-bit guide](../research/last-bit-guide.md) entry 34 |
| `NUM.SUBNORMAL.WRAPPER` | A wrapper can read an inner function's subnormal before that function flushes it: BETAINV publishes 0 where F.INV uses the subnormal root. | measured | last-bit guide entries 51, 53 |
| `NUM.SUBNORMAL.SCALED-READ` | A subnormal hidden by a final flush can be read by scaling it out with a free argument (BETA.INV with `upper = 2^100`). | measured | last-bit guide entry 51 |
| `NUM.SUBNORMAL.ARGUMENT` | A computed subnormal reaches worksheet function arguments. For the least positive subnormal, `SQRT`, `^0.5` and `POWER(x,0.5)` all return `1e60000000000000`. The negative input gives `#NUM!`. | measured | na1, roles |
| `NUM.SUBNORMAL.FUNCTION-ROUTE` | For 26 sampled functions, the least subnormal of either sign gave the same output when passed as inline subtraction or read from a calculated cell. | measured | na4, pilot |
| `NUM.SUBNORMAL.FUNCTION-OUTPUT` | SIN, TAN, ATAN and ATANH return the least subnormal of either sign and pass it to a multiplication that produces a normal number. | measured | na4, pilot |
| `NUM.SUBNORMAL.FUNCTION-CATALOGUE-ROUTE` | Nested SIN producers and calculated-cell arguments can differ where the outer function observes reference identity. The sampled route differences were AGGREGATE, ISREF, SHEET and SHEETS. | measured | na4, catalogue sweep |
| `NUM.SUBNORMAL.AVERAGE` | AVERAGE can use a subnormal input in a normal result. Given two copies of `2^-1021`, adding the largest positive subnormal as a third input changes the average from `0015555555555555` to `001aaaaaaaaaaaab`. | measured | na4, distinguish |
| `NUM.SUBNORMAL.RADIANS` | RADIANS of the least normal publishes +0. DEGREES of the largest subnormal publishes a normal result for either sign. | measured | na4, distinguish |
| `NUM.SUBNORMAL.ADD-SUM` | Adding opposite normals, subtracting like-signed normals, and summing opposite normals can produce a signed subnormal that survives multiplication by `2^100`. | measured | pilot, edge, consume |
| `NUM.SUBNORMAL.PRODUCT-ORDER` | For either sign, multiplication, division by a normal, percent and PRODUCT flushed the tested subnormal results to +0 before a later rescale. Normal results survived. | measured | pilot, edge, paths |
| `NUM.SUBNORMAL.DIVISOR` | With a computed subnormal as denominator, even the largest subnormal, `2^-1022/x` gives `#DIV/0!`. A subnormal numerator divided by a normal can give a normal result. | measured | magnitude, transition, roles |
| `NUM.SUBNORMAL.POWER-ALWAYS-FLUSH` | The earlier summary generalized the integer POWER result to all powers. | contradicted | replaced by `NUM.SUBNORMAL.POWER-PATH`. The original `NUM.SUBNORMAL.POWER` integer examples still hold. |
| `NUM.SUBNORMAL.POWER-PATH` | Both caret and POWER return +0 for `2^(-1022.5)` and the positive subnormal `000b504f333f9e95` for `0.5^1022.5`. | measured | paths, direct and scaled |
| `NUM.SUBNORMAL.NEGATE` | Unary minus preserves the positive word `0000ffffffffffff` and changes the next word `0001000000000000` to `8001000000000000`. It changes both corresponding negative inputs to positive. | measured | transition, roles |
| `NUM.SUBNORMAL.SIGN` | SIGN gives 0 and +1 respectively at that same adjacent positive pair, and −1 for both corresponding negative inputs. | measured | transition, roles |
| `NUM.SUBNORMAL.LOGICAL` | A number is FALSE as a logical when its top 16 bits are zero: +0 and the positive subnormals up to `0000ffffffffffff` are FALSE; `0001000000000000` (2^-1026), every larger positive number and every negative subnormal are TRUE. Measured for IF, AND, OR, XOR, NOT, IFS and FILTER's include, the transition of `NUM.SUBNORMAL.NEGATE` and `NUM.SUBNORMAL.SIGN`. | measured | na5, logical1 and logical2 |
| `NUM.SUBNORMAL.ARGUMENT-SIGN` | A function's numeric argument receives the computed subnormal with its sign: a positive one passes "greater than zero" checks and truncates to 0, a negative one fails "at least zero" checks. | measured | na5, sweep1 (2,444 calls over 297 functions) |
| `NUM.SUBNORMAL.ROUNDING` | On a computed subnormal x, TRUNC, ROUNDUP and ROUNDDOWN return x at every tested num_digits (0, 2, -1, 310, -308); ROUND returns x when its top 16 bits are zero and +0 otherwise; INT gives 0 for a positive x and for a negative one below 2^-1026, and -1 from there; EVEN and ODD give ±2 and ±1 by sign. | measured | na5, rounding1 and rounding2 |
| `NUM.SUBNORMAL.MOD` | MOD of a subnormal number is #NUM! when it has the divisor's sign (its own subnormal remainder); of the other sign it moves to the divisor, added below 2^-1026 and taken from 2^-1026 up, and is 0 when the result rounds to the divisor (`MOD(-0x80000000ffffffff word, 2^-1000)` is `0170000000000400`). A subnormal divisor is #DIV/0! below 2^-1026 and #NUM! from there, except `MOD(0,x)` which is 0 there. | measured | na5, rounding1-3 |
| `NUM.SUBNORMAL.MULTIPLE` | A subnormal divisor, multiple or significance: QUOTIENT and MROUND #NUM! for every tested number including 0; CEILING #DIV/0! (0 for a zero number, #NUM! for a positive number with a negative significance); FLOOR #DIV/0! even for a zero number (#NUM! for a positive number with a negative significance); CEILING.MATH, CEILING.PRECISE, FLOOR.MATH, FLOOR.PRECISE and ISO.CEILING #DIV/0! for 1.5. | measured | na5, rounding1-3 |
| `NUM.SUBNORMAL.COMPARE` | The least subnormals of either sign compare unequal to zero and order on their respective sides of zero, including the positive input for which SIGN returns 0. | measured | consume, roles |
| `NUM.SUBNORMAL.ATAN2` | `ATAN2(x,0)` gives `#DIV/0!` for the tested signed subnormal first coordinates. At the positive normal boundary it gives +0. | measured | magnitude, transition, roles |
| `NUM.NEGZERO.CELL` | A typed −0 written by Value2 reads back as +0. Entering `=-0` by Formula2 or FormulaLocal gives +0 in the source and its dependent. | measured for Value2 reads, displayed Text open | na1 write, boundary and entrychecks. Direct Text belongs to dc-vs2xl.1. |
| `NUM.NEGZERO.INTERMEDIATE` | The tested literal, negation, multiplication, ROUND and underflow zero producers read as +0 and behave like +0 in the tested consumers. `-EXP(-745)` gives the **positive least subnormal**. | measured for these formulas | pilot, zero, paths |
| `NUM.OVERFLOW` | An overflowing operator result is `#NUM!`; `1/0` is `#DIV/0!`. Infinity and NaN are never worksheet values. | measured for operators (quirks A007); per-function overflow kept as metadata by some entries | quirks A007; catalogue trait `retain_overflow_number` |
| `NUM.NEGZERO.PRODUCERS` | No tested worksheet route creates −0. 68 candidate producers (truncation and rounding of small negatives, `VALUE("-0")`, `--"-0"`, `{-0}`, `0/-1`, `MOD(-1,1)`, flushed negative underflows, `IMREAL("-0+i")` and others) read `0000000000000000` directly, through a referencing cell and through `SQRT`, give `ATAN2(-1,x)` = π and convert to the text `0`. | measured | na5, negzero1 |
| `NUM.NEGZERO.SIGN-CONTROL` | `ATAN2(-1,x)` sees the sign of a tiny negative value: the least negative subnormal gives −π inline and through a cell, so the +0 readings above are not a blind consumer. | measured | na5, negzero1 |
| `NUM.SUBNORMAL.TEXT` | A negative subnormal converts to the text `-0` (`x&""`, VALUETOTEXT); text-reading functions then refuse it (BIN2DEC, BIN2HEX, BIN2OCT, OCT2BIN, OCT2DEC, OCT2HEX give `#NUM!`). A positive one converts to `0`. | measured | na5, negzero1 and sweep1 |
| `NUM.CAPI.UDF-NONFINITE` | A UDF returning NaN as `B` or as an xltypeNum `Q`, or +∞ through an `E` pointer, gives `#NUM!`, also when called through `CALL`. | measured | Excel 16.0.20527, X1 fixture (`crates/calc-xll-reference/fixture/x1-cases.json`, `MyNonfinite*`) |
| `NUM.CAPI.UDF-ARGUMENT` | A `Q` argument built by `-1E-300*1E-300` arrives as the xltypeNum `0000000000000000`. | measured | Excel 16.0.20527, x15 (`x15-foundation-cases.json`) |
| `NUM.CAPI.XLSET` | `xlSet` of −0 or any of the ten tested signed subnormals stores +0; normals keep their bits. | measured | wh1 Windows run of na1's packet (dc-vs2xl.1 comment, 2026-12-06) |
| `NUM.CAPI` | What `Excel12(xlfF, ...)` does with −0, subnormal, NaN and infinity arguments, and what a UDF returning −0 or a subnormal (`B`, `E`, `Q`, xltypeMulti, FP12) leaves in its cell and shows its dependants and nested callers. | open | dc-vs2xl.4; probes `MyEdge*` in calc-xll-fixture, cases `x20-edge-*-cases.json` |
| `NUM.VBA` | What `WorksheetFunction`, late-bound `Application` calls and `Evaluate` do with VBA Doubles holding subnormals and −0, and what a VBA UDF returning them leaves in its cell. | open | dc-vs2xl.4; Touchstone template draft in `dna-koderbot:~/codex-runs/na5/vba-edge-numbers/` |

## Operator readings

Touchstone on 2026-12-06 ran Excel **16.0.20625.20142** on an **AMD Ryzen 7 4800H**.
Each case used a fresh worksheet layout, Formula2 entry, calculation and a binary64 Value2 read.
All operands were built inside the formula. The first 29 probes paired direct and scaled results,
then tested proposed zero producers. Later batches varied sign, exactness, distance from the
normal boundary, operand position and the consumer. Batch names in the claims refer to
`dna-koderbot:~/codex-runs/na1/<batch>-{request,reply,paired}.json`. The reply records the
build, CPU, request ID and environment. The paired file also gives the engine result.
The [formula canaries](numbers-at-the-edges.canaries.json) contain the literal formulas and typed answers.

Let `N = POWER(2,-1022)`, `A = N*(1+2^-52)`, `u = A-N`, and `H = 2^100`.
Here `u` is one binary64 subnormal unit. The following cases distinguish the operations.

| Formula shape | Excel Value2 or worksheet result | What the pair distinguishes |
|---|---|---|
| `A-N`, `A+(-N)`, `SUM(A,-N)` | `0000000000000001`, or `0310000000000000` after multiplying by H | The difference of two normals can be used as a subnormal in another operation. |
| `2*N-A`, `2*N-N`, `N*(2+2*2^-52)-A` | `000fffffffffffff`, `0010000000000000`, `0010000000000001` | Consecutive words straddle the normal boundary. Reversing the subtraction preserved their negative counterparts. |
| `N*0.5`, `N/2`, `N/3`, `N%` | +0, still +0 after scaling | Exact and inexact subnormal results both flushed. The signed controls also produced +0. |
| `PRODUCT(N,0.5,H)`, `PRODUCT(N,H,0.5)` | +0, `0640000000000000` | The order of multiplication determines whether a stored product crosses the boundary. The operator chain gave the same pair. |
| `u*H`, `u/(2^-100)`, `PRODUCT(u,H)`, `PRODUCT(H,u)` | `0310000000000000` in all four | A subnormal operand can contribute to a normal product or quotient. |
| `N/u`, `N/(2*N-A)`, `N/N` | `#DIV/0!`, `#DIV/0!`, 1 | Division treats these subnormal divisors as zero even when the mathematical quotient is finite. |
| `POWER(2,-1022.5)`, `POWER(0.5,1022.5)` | +0, `000b504f333f9e95` | Equivalent powers take observably different paths. The positive fractional power survives a later rescale. |

At the unary-minus and SIGN transition, the first positive input with the new behaviour is
`2^-1026`, one sixteenth of N. The adjacent input below it was constructed by subtracting
normals and independently read back. For the sampled smaller positive words unary minus returned
the original bits and SIGN returned zero. At both signs the comparisons still distinguished the
least subnormal from zero. These observations describe worksheet results, without assuming
anything about Excel's internal representation.

The six expressions `-0`, `-0*1`, `0*-1`, `-(0)`, `ROUND(-1E-300,0)` and
`-1E-200*1E-200` all read `0000000000000000`. Embedded as x, each gave true for
`0=x`, false for both inequalities, zero for SIGN, and `#DIV/0!` for `1/x`.
`ATAN2(x,-1)` gave `bff921fb54442d18`, `ATAN2(-1,x)` gave `400921fb54442d18`,
and `ATAN2(x,0)` gave `#DIV/0!`. `TEXT(x,"0;[Red](0);0.0")` selected the zero section
and returned the string `0.0`. The same consumers of `-EXP(-745)` saw a value greater
than zero in comparison, zero in SIGN, and a zero divisor in `1/x`. The reads establish
the observable signs at these boundaries. Other function internals belong to dc-vs2xl.3.

## Function readings

The first catalogue batch obtained 208 Formula2/Value2 readings from Excel
16.0.20625.20142 on AMD Ryzen 7 4800H (environment `00851215b6f4`, request
`d5e360e1757a444ea0649e14cf7a15ac`). Each function received the least
subnormal of both signs, built by subtraction and either passed inline or
read from a calculated cell. The batch also compared `0` and `0*-1`, and
scaled both inline results by `2^100`. The raw batch is in
`dna-firehorse:~/codex-runs/na4/pilot-{request,reply}.json`.

| Functions | Output for positive and negative least subnormal |
|---|---|
| SIN, TAN, ATAN, ATANH, N, SUM, PRODUCT, MIN, MAX, MEDIAN, TRUNC, ROUNDUP, ROUNDDOWN | Original bits for both signs. Scaling gave `0310000000000000` and `8310000000000000`. The directed rounding calls used zero digits. |
| ABS | Positive least subnormal for both signs. |
| ROUND, zero digits | Positive least subnormal for positive input, +0 for negative input. |
| SQRT, LN, LOG10 | A finite normal result for positive input, `#NUM!` for negative input. LN and LOG10 gave `#NUM!` on the zero control. |
| SIGN | +0 for positive input, −1 for negative input. |
| ASIN, ASINH, SINH, TANH, AVERAGE, INT | +0 for both signs. These observations alone leave input flushing, kernel rounding and output flushing indistinguishable. |
| EXP | 1 for both signs and both zero controls. |

For all 26 functions, the two input routes agreed for both signs and the
`0*-1` control agreed with `0`. The latter used a worksheet expression
whose Value2 readback is +0. Passing an actual binary64 negative-zero value
through a callable boundary belongs to dc-vs2xl.4.

The usage-ordered [catalogue sweep](numbers-at-the-edges.functions.tsv) ran
11,778 formulas across 504 of the 532 entries in the checked-in usage table.
Excel returned 11,631 typed answers. The table counts readbacks at each anchor,
including worksheet errors and spill anchors. It records the request IDs,
positions used, and pairs that distinguish the tested boundaries. It includes
the initial templates and the three corrected array-formula templates.
Excel refused 133 formula entries. The other 14 reads were unavailable
through the requested layout.

The sweep built both signs of the least and largest subnormal by subtracting
normal numbers. It embedded the expression, embedded `SIN(expression)` as a
function-produced value, or referred to a cell that calculated the original
expression. It also paired the inline arguments `0` and `0*-1`. Fixed arguments
came from existing bank calls or from small authored layouts. Bounds, optional
arguments, and array elements outside these layouts have no general rule from
this experiment.

- 1,004 of 3,312 inline comparisons against the zero control differed, across
  291 functions. A difference can establish that some aspect of the input
  remains observable. Equal results can also come from rounding or a domain
  rule shared by zero and subnormal inputs.
- 16 of 3,312 function-produced versus calculated-cell pairs differed, all
  in AGGREGATE, ISREF, SHEET and SHEETS. These functions distinguish reference
  arguments from calculated values. The comparisons include the spill
  payload when Excel returned one.
- 663 anchors held a subnormal across 58 functions. Some are direct kernel
  results and some are selected values or referenced cells.
- All 828 signed-zero-expression pairs agreed. These controls establish what
  the sheet exposes for `0*-1`. The actual negative-zero payload requires the
  API experiment in dc-vs2xl.4.

The Excel service answered on build 16.0.20625.20142 with environment
`00851215b6f4` on an AMD Ryzen 7 4800H. Raw inputs and outputs are in
`dna-firehorse:~/codex-runs/na4/{survey,survey-tail,extension,targeted,repaired}-*`.
The run includes 7 catalogue entries with no arguments in the coverage
table. The 21 entries needing provider, add-in, file or model setup are
owned by dc-c0jtt. That bead also owns the 14 unread COMBINA probes.

For the discriminating controls below let `N = 2^-1022` and let `x` be the
largest positive subnormal. Excel reads the controls through Formula2 and
Value2. Request `51b4ea2ddc014ac4ba88a51e59d1b319` contains the arguments
with each sign, the least subnormal and normal and zero controls.

| Formula | Excel bits or result | What the result establishes |
|---|---|---|
| `AVERAGE(2*N,2*N,x)` and `AVERAGE(2*N,2*N,0)` | `001aaaaaaaaaaaab` and `0015555555555555` | AVERAGE can use the subnormal argument. AVERAGE on the least subnormal alone publishes zero. |
| `DEGREES(x)`, `DEGREES(-x)` | `006ca5dc1a63c1f6`, `806ca5dc1a63c1f6` | The argument survives to a normal result for either sign. The least subnormal gives +0. |
| `RADIANS(N)` | +0 | Even a normal input can lose its mathematically subnormal result. |
| `INT(-x)`, `INT(-2^-1074)` | −1, +0 | Different subnormal magnitudes can select different outcomes at the same sign. Both negative inputs were constructed by subtraction. |
| `TRUNC(x,0)`, `TRUNC(-x,0)` | `000fffffffffffff`, `800fffffffffffff` | TRUNC preserves both subnormal results at zero digits. |
| `QUOTIENT(2*N,x)`, `QUOTIENT(2*N,0)` | `#NUM!`, `#DIV/0!` | The function distinguishes the subnormal from zero even though either argument fails. |

With `p = 2*N`, Excel publishes +0 for `BETAINV(p,1,5)`. Multiplying the
result by `2^100` gives +0 whether the call is embedded or read from a
calculated cell. The built-in bound in `BETA.INV(p,1,5,0,2^100)`
yields `063999999999978c` and `F.INV(p,2,10)` yields
`001ffffffffffd71`. This reproduces the wrapper distinction on the
same build as the catalogue sweep. At `p = 32*N` the standalone root is
normal and the three scaled reads agree. Request
`8a690ecedbd74f34b27cbd84f4241bc7` has 25 reads across five probabilities.

For SIN, TAN and ATAN, the three 72-read layouts from the visibility batch
were exact in 90 of 216 comparisons before the change and 216 of 216 after
it, with zero losses. The original workbook comparison used `dnacalc get`
and the second replay used the public CalcFml evaluator with the calculated
source cells. Excel was asked again after the change and returned the same
216 values in request `ce999e65849b49db951f6a85da56f79c`.

The public CalcEngine route recalculated the catalogue layouts and the
visibility, wrapper and boundary controls. The replay used the recorded
calendar, worksheet form and separators and compared anchors and full
spills through CalcVerdict. **5,234 of 13,902 probes matched (37.65%)**.
There were 8,007 engine refusals, 514 differing values, 133 Excel entry
refusals and 14 unavailable COMBINA reads. Seven extra readings from a
misspelled HARMEAN control are excluded from this comparison. The main
sweep includes the correctly spelled function.

The 8,521 engine differences are in
`dna-firehorse:~/codex-runs/na4/bank-rows/catalogue-replay-*.json`, with
additional differing pre-change scalar cases retained in
`survey-before-*.json`. The summary and paired records are in
`catalogue-score.json` and `catalogue-engine-paired.json` in that run
directory. The general worksheet alignment and remaining catalogue
traits belong to dc-vs2xl.5.

## Cell readings

On the same Excel build and CPU, Touchstone wrote the following words through a bulk Value2
rectangle and echoed the actual input cells. Hex words in the first column give magnitudes.
Both the positive word and the word with its sign bit set were submitted.

| Input magnitude | Positive input readback | Negative input readback |
|---|---|---|
| `0000000000000000` | +0 | +0 |
| `0000000000000001`, `0000ffffffffffff`, `0001000000000000`, `0008000000000000`, `000fffffffffffff` | +0 for each | +0 for each |
| `0010000000000000`, `0010000000000001` | original positive word | original negative word |

The request used ABS and input echo. All 16 input echoes are available. Touchstone withheld
the function answer on the 11 changed inputs. Five unchanged controls also returned a qualified
ABS answer. The evidence is in `na1/write-request.json` and `na1/write-reply.json` under the
run directory named above.

The sheet cases wrote 12 source formulas by **Formula2** and **FormulaLocal** and read Value2
from the sources and their dependents. For the least subnormal the pair `=source` and
`=source*2^100` read `0000000000000001` and `0310000000000000`. The largest gave
`000fffffffffffff` and `064ffffffffffffe`. Negative sources gave the same magnitudes
with the sign bit set in both dependents. A direct numeric write and a calculated cell
therefore expose different sets of values to the worksheet.

In both entry modes, entering `=1E-310` into an empty cell raised `0x800A03EC`.
A dependent ISBLANK returned true, ISFORMULA returned false and FORMULATEXT gave `#N/A`.
For `=-0` and `=2.2250738585072099E-308`, FORMULATEXT returned the string `=0`.
For `=2.2250738585072100E-308` it returned `=2.22507385850721E-308` and Value2
read `0010000000000011`. The raw requests, replies and paired values are under
`na1/boundary-*.json` and `na1/entrychecks-*.json`. Direct Range.Value, Range.Text,
the classic Formula property, paste and persistence are separate Windows observations
owned by dc-vs2xl.1.

## Negative zero and the API boundaries

Touchstone on 2026-12-06 (Excel 16.0.20625.20142, AMD Ryzen 7 4800H, environment
`00851215b6f4`, request `12dcfe89316d466e9efc556fdb8961ce`) entered 68 candidate −0 producers and two
controls, each read five ways: the cell's Value2, `ATAN2(-1,x)` inline, `x&""`, `ATAN2(-1,cell)` from
a dependent and `ATAN2(-1,SQRT(x))`. All 340 producer readings were +0, π or the text `0`. The least
negative subnormal control gave `8000000000000001`, −π (`c00921fb54442d18`) inline and through the
cell, the text `-0` and `#NUM!` from SQRT, so the consumers distinguish a negative operand. Inside
the worksheet a −0 can therefore come only from outside: the C API, VBA, COM or a file. Cell writes
(Value2, Value, Formula, `xlSet`) and file values already turn it into +0 (`NUM.NEGZERO.CELL`,
`NUM.CAPI.XLSET`, dc-vs2xl.1). The cases and readings are
`dna-koderbot:~/codex-runs/na5/runs/negzero1-{cases,request,reply,paired}.json`; 39 of them are
canaries in [the fixture](numbers-at-the-edges.canaries.json). DNA Calc's worksheet entry route
(`dnacalc set`) matched 344 of 345; the miss is `NUM.SUBNORMAL.TEXT`.

The remaining API crossings need a Windows Excel with an add-in or a VBA project loaded, which the
Touchstone service does not offer from Linux (its add-in workers open only `EUROTOOL.XLAM`, and VBA
cases run only approved templates). The instruments are in the repository:

- The X1 fixture's opt-in edge-number probes (`crates/calc-xll-fixture/src/fixture/edges.rs`,
  marker `edge-numbers.enable`): `MyEdgeNum`, `MyEdgePtr` and `MyEdgeOper` return a double given
  as 16 hex digits through `B`, `E` and `Q`; `MyEdgeMulti` and `MyEdgeFp` return it in an
  xltypeMulti and an FP12; `MyEdgeXlf(fn, ...)` calls `Excel12` with `#w:<16 hex digits>` arguments
  turned into exact xltypeNum operands and reports numbers by their bits; `MyEdgeArg` reports the
  bits a `B` argument arrives with.
- Case lists for the existing runner (`crates/calc-xll-reference/run.ps1`, through
  `traces/2026-11-10-x13-boundary/run-batch.ps1 -Cases`): `fixture/x20-edge-number-cases.json`
  (288 cases over nine finite words: ±0, ±least and ±largest subnormal, ±least normal and 1) and
  `fixture/x20-edge-nonfinite-cases.json` (160 cases over ±∞, two quiet NaNs and a signalling NaN),
  each case recording the cell, a dependent `MyOperBytes` reading and nested consumers. They hold
  no Excel answers yet (`"value": null`); the runner records a dependent without checking it when a
  case has no `dependent_value`.
- A Touchstone VBA template draft (`Echo`, `Negated`, nine `WorksheetFunction` calls, late-bound
  `Application.Atan2` and `Product`, two `Evaluate` strings, a cell round trip and a UDF returning
  −0 and ±2^-1074) awaiting review in `dna-koderbot:~/codex-runs/na5/vba-edge-numbers/`.

Our host today: an XLL result that is not finite becomes `#NUM!` and −0 and subnormal results pass
unchanged (`crates/calc-xll-host/src/invoke.rs`, `normalize_return` and the operand conversion);
a non-finite FP12 result is refused; an argument that is not finite is refused on the way out
(`crates/calc-xll-abi/src/value.rs`). Where Excel turns these into +0 is what the Windows run will
show.

## Our implementation

| Point | Status | Where |
|---|---|---|
| Numeric literal evaluation | Matches the two cutoff values; worksheet entry refuses an unreadable literal (dc-g6j42) and stores Excel's canonical text (dc-7xppb). | `crates/calc-fml/src/eval/compile.rs` (number literal) |
| Computed subnormal from subtraction | matches `NUM.SUBNORMAL.SUB` | `crates/calc-fml/src/eval/run.rs`, test `function_faults_pass_through` |
| Operators on computed subnormals (unary minus, division, percent, `^`, comparison, SUM, PRODUCT, SIGN, ATAN2, TEXT) | match: all 1,041 operator probes of na1's eight batches matched on na5's replay (`dnacalc set`, 2026-12-06) | dc-ddpgx, dc-ftgsr, dc-2lipd, dc-qxb8i, dc-60yms, dc-zat2n, dc-87edr, dc-ftmyh, dc-scgtl, dc-tfoh7; `crates/calc-fml/tests/numbers_at_the_edges.rs` |
| Typed host input | 16/16 echo readbacks match: −0 and subnormals are written as +0 (dc-0610x). | `crates/calc-formula-host/src/session.rs`, `InputValue::number` |
| Per-entry boundary traits | Retained outputs for SIN, TAN, ATAN, ATANH, TRUNC, ROUND, ROUNDUP and ROUNDDOWN; the rounding family follows `NUM.SUBNORMAL.ROUNDING`, `NUM.SUBNORMAL.MOD` and `NUM.SUBNORMAL.MULTIPLE` (rounding1 258/258, rounding2 476/476, rounding3 48/68 with 20 refusals; master 130, 306 and 19). No entry flushes subnormal inputs any more. | `crates/calc-catalogue/src/declarations.rs` (`flush_subnormal_inputs`, `retain_subnormal_output`) |
| Subnormal function arguments | A computed subnormal reaches the kernel as it is (`NUM.SUBNORMAL.ARGUMENT`). The remaining unmodelled combinations of function, position and sign return typed refusals. A subnormal result is still refused unless the entry retains it. | `crates/calc-func/src/coerce.rs` (`operand`), `crates/calc-func/src/call.rs` (`SUBNORMAL_ARGUMENTS_NOT_MODELLED`), `crates/calc-func/src/kernel.rs` (`Site::number`) |
| Number as text | matches `NUM.SUBNORMAL.TEXT`: `-0` for a negative subnormal | `crates/calc-func/src/number_text.rs` |
| Number as a logical | matches `NUM.SUBNORMAL.LOGICAL` (logical1 48/48 and logical2 45/45; master 16/48 and 9/45 with 66 refusals) | `crates/calc-func/src/coerce.rs` (`number_is_true`), `catalogue/logical.rs`, FILTER's mask |
| Smart-fuzzer generator | refuses subnormal and `-0` arguments, because `Value2` writes cannot carry them | [smart-fuzzer plan](../research/smart-fuzzer-plan.md) section 3.4 |

Touchstone worksheet probes on Excel 16.0.20625.20206 used subtraction of normal numbers
and checked the resulting argument bits in the same sheet (`dna-firehorse:~/codex-runs/ast1/run3`).

- Both BETADIST and BETA.DIST check the input against the bounds before scaling it. A
  subnormal scaled coordinate becomes zero, even on the unit interval. For the largest
  positive subnormal `x`, `BETADIST(x,1,1)` gives zero and `BETADIST(x,1,1,0,0.5)` gives
  `001fffffffffff08`. The inverse search retains its own subnormal coordinates (dc-0l4pr).
- FV, PV, NPER and RATE apply `NUM.SUBNORMAL.LOGICAL` to the numeric payment type.
  PMT, IPMT and PPMT select beginning-of-period payments for every nonzero type tested,
  including the least positive subnormal. For FV, PV and NPER rates and RATE guesses,
  positive subnormals below `2^-1026` take the zero-rate path. At and above that boundary
  and for every negative subnormal tested, the division gives `#DIV/0!` (dc-4zpv9).

The workbook CLI recalculated cache-free copies of all 1,041 operator probes through CalcFml
(`dnacalc get --json`, DNA Calc revision 21406fee7). **599 matched and 442 failed (57.54% pass)**.
Of the failures, 72 returned a different answer and 370 returned a typed refusal. Repeated probes
are included in those counts. The 424 distinct failing formula sources and all their reading
locations are in `~/codex-runs/na1/bank-rows/operators-*.json`. Each row can be replayed as
a Touchstone sheet case. The counts apply to these designed probes only.

| Engine comparison | Result on these probes | Implementation and owner |
|---|---|---|
| Subnormal denominator | 72 different, including a finite quotient for `N/u` and `#NUM!` for `1/EXP(-745)` | calc-func catalogue arithmetic, dc-ftgsr |
| Unary minus | 121 refused, including enclosing formulas and additive expressions whose evaluator reaches unary minus | calc-func catalogue arithmetic, dc-ddpgx |
| SIGN and comparisons | 57 SIGN and 41 equality or ordering refusals | calc-func numeric argument handling, dc-ftmyh and dc-60yms |
| Percent and worksheet POWER | 12 and 14 refusals on computed subnormal operands | calc-func catalogue arithmetic and POWER entry, dc-2lipd and dc-qxb8i |
| SUM and PRODUCT | 18 and 32 refusals, respectively | calc-func aggregate inputs and results, dc-zat2n and dc-87edr |
| ATAN2 and TEXT | 74 and 1 refusals, respectively | calc-func function entries, dc-scgtl and dc-tfoh7 |
| Positive fractional powers, product order and additional zero controls | all 62 `paths` observations matched | calc-func catalogue arithmetic and power kernel, `paths-paired.json` |

For the cell tests, `dnacalc set --json` entered each formula into a fresh workbook.
A second run using `dnacalc get --json` on cache-free workbooks gave the same outcomes.
The two Excel entry modes were compared with the same DNA Calc worksheet entry route.
Of **172 returned worksheet values, 138 matched and 34 failed (80.23% pass)**.
There were 10 different values and 24 engine refusals. Four further probes were Excel
entry exceptions. DNA Calc installed the formula in all four cases, then refused calculation.
The input-echo comparison used the formula host's typed input API and a real dependent
`=ABS(A1)`. The five available dependent controls matched.

| Cell comparison | Observation | Owner and replay |
|---|---|---|
| Value2 write/read | 10 subnormal typed inputs refused. Six held values matched. | dc-0610x, `typed.tsv` and `cell-value2.json` |
| SIGN and equality on computed source cells | 4 SIGN and 8 equality refusals. | dc-ftmyh and dc-60yms, `boundary-entry-paired.json` |
| Admission of `=1E-310` | 4 source entry differences and 16 dependent failures, including ISFORMULA true on the stored formula. | dc-g6j42, `cell-rejected-entry.json` |
| Readable literal formula text | 6 FORMULATEXT differences across the two entry modes. DNA Calc retains the source spelling. | dc-7xppb, `cell-stored-formula.json` |

## Catalogue sweep with subnormal arguments

na5 took each one-call-per-function line of the catalogue's prefix files
(`crates/calc-func/tests/fixtures/catalogue/prefix-*.txt`, the Data sheet laid out as in the
catalogue oracle) and replaced each numeric literal argument, up to four per call, by the least
and the largest subnormal of either sign, built by subtracting normals: 2,444 calls over 297
functions. Excel 16.0.20625.20142 answered all of them (AMD Ryzen 7 4800H, environment
`00851215b6f4`; `dna-koderbot:~/codex-runs/na5/runs/sweep1-{cases,request,reply}.json`).

Excel passes the subnormal to the kernel as a tiny signed number. A positive one passes
"greater than zero" checks and truncates to 0 (`BESSELJ(1.9,x)` is `BESSELJ(1.9,0)`); a negative
one fails "at least zero" checks (`#NUM!` from BINOM.DIST, CHISQ.DIST.RT, BASE); continuous
kernels compute with it (`ACOS(x)` is π/2). Where a kernel divides by it Excel answers `#DIV/0!`
(COT, CSC, ACOT, SLN, ISPMT, the significance of CEILING.MATH and FLOOR.MATH, the standard
deviation of NORM.DIST), the same rule as the division operator (`NUM.SUBNORMAL.DIVISOR`); where
it multiplies into the subnormal range the product is +0 (`SQRTPI(least)` is 0), as for the
operator (`NUM.SUBNORMAL.PRODUCT-ORDER`).

| DNA Calc on the 2,444 calls (`dnacalc set`) | matched | refused | different |
|---|---|---|---|
| master before (21:00, 2026-12-06) | 250 | 2,168 | 26 |
| subnormal operands accepted, measured differences refused, `-0` text | 2,230 | 208 | 6 |
| rounding family aligned, subnormal results of SINH, TANH, ACCRINTM, DOLLARDE, DOLLARFR, RECEIVED and TBILLEQ published as +0 | 2,250 | 188 | 6 |
| ACOT, COT, COTH, CSC and CSCH of a subnormal #DIV/0! (dc-hlpbw) | 2,270 | 168 | 6 |

No call that matched before differs after. The six differences are two RANDBETWEEN draws and four
DOLLAR currency symbols (the replay's locale, not the subnormal). The 168 remaining refusals are PRICEDISC's two subnormal results (a kept
subnormal whose intermediate product our kernel does not flush) and the refused argument places
(`call.rs`), owned by dc-hlpbw and dc-0nrwp.

## Open questions and their beads

dc-rdyv3 holds the topic's questions; epic dc-vs2xl carries the parts:

- dc-vs2xl.1 remains open for scalar Value2, Value, classic Formula and xlSet writes, direct Value/Text reads, paste values, xlsx/xlsb/xls save and reopen, and handmade numeric XML. The private-desktop packet and instructions are in `dna-koderbot:~/codex-runs/na1/RUN-ON-WINDOWS.txt`.
- dc-vs2xl.2 measured the operator and intermediate cases above. The implementation beads in the table own the differences;
- dc-c0jtt owns the provider fixtures and one COMBINA deadline from the completed dc-vs2xl.3 worksheet sweep.
- dc-vs2xl.4: the C API and VBA runs of the instruments above (Windows), and Office.js;
- dc-vs2xl.5: aligning the engine and the CalcValue contract with the measured claims;
- dc-vs2xl.6: an in-formula argument form in the recipe language for values no cell can be given.
