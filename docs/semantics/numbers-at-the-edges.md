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
| `NUM.SUBNORMAL.CELL-READ` | A cell can hold a computed subnormal, and `Value2` reads it with its bits. | measured | `NUM.SUBNORMAL.SUB` |
| `NUM.SUBNORMAL.CELL-WRITE` | A subnormal written to a cell through `Value2` is stored as 0. | measured (capture documentation; to re-confirm with bits) | dc-1943 comments on ABS, SIGN and the rounding controls |
| `NUM.SUBNORMAL.FLUSH-ORDER` | In `=(2.22507385850721E-308/2)*1E307` the quotient is flushed before the multiplication: the result is 0, not 1.1E-1. | measured | same |
| `NUM.SUBNORMAL.KERNEL-STORE` | Inside some functions a stored subnormal intermediate becomes +0 for either sign (PV's `(factor - 1) / rate`, FVSCHEDULE's running value, PRODUCT's, HYPGEOM, gamma, beta). | measured per function | [last-bit guide](../research/last-bit-guide.md) entry 34 |
| `NUM.SUBNORMAL.WRAPPER` | A wrapper can read an inner function's subnormal before that function flushes it: BETAINV publishes 0 where F.INV uses the subnormal root. | measured | last-bit guide entries 51, 53 |
| `NUM.SUBNORMAL.SCALED-READ` | A subnormal hidden by a final flush can be read by scaling it out with a free argument (BETA.INV with `upper = 2^100`). | measured | last-bit guide entry 51 |
| `NUM.SUBNORMAL.ARGUMENT` | A computed subnormal reaches worksheet function arguments. For the least positive subnormal, `SQRT`, `^0.5` and `POWER(x,0.5)` all return `1e60000000000000`. The negative input gives `#NUM!`. | measured | na1, roles |
| `NUM.SUBNORMAL.ADD-SUM` | Adding opposite normals, subtracting like-signed normals, and summing opposite normals can produce a signed subnormal that survives multiplication by `2^100`. | measured | pilot, edge, consume |
| `NUM.SUBNORMAL.PRODUCT-ORDER` | For either sign, multiplication, division by a normal, percent and PRODUCT flushed the tested subnormal results to +0 before a later rescale. Normal results survived. | measured | pilot, edge, paths |
| `NUM.SUBNORMAL.DIVISOR` | With a computed subnormal as denominator, even the largest subnormal, `2^-1022/x` gives `#DIV/0!`. A subnormal numerator divided by a normal can give a normal result. | measured | magnitude, transition, roles |
| `NUM.SUBNORMAL.POWER-ALWAYS-FLUSH` | The earlier summary generalized the integer POWER result to all powers. | contradicted | replaced by `NUM.SUBNORMAL.POWER-PATH`. The original `NUM.SUBNORMAL.POWER` integer examples still hold. |
| `NUM.SUBNORMAL.POWER-PATH` | Both caret and POWER return +0 for `2^(-1022.5)` and the positive subnormal `000b504f333f9e95` for `0.5^1022.5`. | measured | paths, direct and scaled |
| `NUM.SUBNORMAL.NEGATE` | Unary minus preserves the positive word `0000ffffffffffff` and changes the next word `0001000000000000` to `8001000000000000`. It changes both corresponding negative inputs to positive. | measured | transition, roles |
| `NUM.SUBNORMAL.SIGN` | SIGN gives 0 and +1 respectively at that same adjacent positive pair, and −1 for both corresponding negative inputs. | measured | transition, roles |
| `NUM.SUBNORMAL.COMPARE` | The least subnormals of either sign compare unequal to zero and order on their respective sides of zero, including the positive input for which SIGN returns 0. | measured | consume, roles |
| `NUM.SUBNORMAL.ATAN2` | `ATAN2(x,0)` gives `#DIV/0!` for the tested signed subnormal first coordinates. At the positive normal boundary it gives +0. | measured | magnitude, transition, roles |
| `NUM.NEGZERO.CELL` | A cell shows and holds 0 for `-0`. | inferred (our host holds `-0` as `+0`); bits to measure | dc-rdyv3 |
| `NUM.NEGZERO.INTERMEDIATE` | The tested literal, negation, multiplication, ROUND and underflow zero producers read as +0 and behave like +0 in the tested consumers. `-EXP(-745)` gives the **positive least subnormal**. | measured for these formulas | pilot, zero, paths |
| `NUM.OVERFLOW` | An overflowing operator result is `#NUM!`; `1/0` is `#DIV/0!`. Infinity and NaN are never worksheet values. | measured for operators (quirks A007); per-function overflow kept as metadata by some entries | quirks A007; catalogue trait `retain_overflow_number` |
| `NUM.CAPI` | What an add-in sees and returns through the C API (`XLOPER12` doubles): subnormal, `-0`, NaN and infinity as arguments to `Excel12(xlfF, ...)` and as UDF results. | open | dc-rdyv3 |
| `NUM.VBA` | What `WorksheetFunction` and `Evaluate` do with VBA Doubles holding subnormals and `-0`. | open | dc-rdyv3 |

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
| `A-N`, `A+(-N)`, `SUM(A,-N)` | `0000000000000001`, or `0310000000000000` after multiplying by H | A normal difference can be used as a subnormal in another operation. |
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

## Our implementation

| Point | Status | Where |
|---|---|---|
| Literal admission and the `=1E-310` refusal | matches `NUM.SUBNORMAL.LITERAL` | `crates/calc-fml/src/eval/compile.rs` (number literal) |
| Computed subnormal from subtraction | matches `NUM.SUBNORMAL.SUB` | `crates/calc-fml/src/eval/run.rs`, test `function_faults_pass_through` |
| Unary minus on a computed subnormal (`=-EXP(-745)`) | refuses | same test |
| Host inputs: subnormal refused, `-0` held as `+0` | refuses / differs until `NUM.SUBNORMAL.CELL-WRITE` and `NUM.NEGZERO.CELL` are measured | `crates/calc-formula-host/src/session.rs` (`InputValue::number`) |
| Per-entry boundary traits | modelled for the rounding family only | `crates/calc-catalogue/src/declarations.rs` (`flush_subnormal_inputs`, `retain_subnormal_output`) |
| Smart-fuzzer generator | refuses subnormal and `-0` arguments, because `Value2` writes cannot carry them | [smart-fuzzer plan](../research/smart-fuzzer-plan.md) section 3.4 |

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

## Open questions and their beads

dc-rdyv3 holds the topic's questions; epic dc-vs2xl carries the parts:

- dc-vs2xl.1: cell and file boundaries (writes by `Value2`, `Value`, `Formula`, `xlSet`; reads;
  copy and paste values; save and reopen as xlsx, xlsb and xls; a hand-made file whose `<v>` holds
  a subnormal or `-0`);
- dc-vs2xl.2 measured the operator and intermediate cases above. The implementation beads in the table own the differences;
- dc-vs2xl.3: function boundaries across the catalogue (flush on entry, flush on exit, nested and
  wrapper visibility), filling the catalogue traits from evidence;
- dc-vs2xl.4: the C API, VBA and Office.js;
- dc-vs2xl.5: aligning the engine and the CalcValue contract with the measured claims;
- dc-vs2xl.6: an in-formula argument form in the recipe language for values no cell can be given.
