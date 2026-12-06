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
| `NUM.SUBNORMAL.ARGUMENT` | A computed subnormal reaches a function argument inside a formula. Which functions flush it on entry, keep it, or keep it in their result is per function. | open: inferred from `NUM.SUBNORMAL.SUB`; per-function rules unmeasured except the rounding family | dc-rdyv3 |
| `NUM.NEGZERO.CELL` | A cell shows and holds 0 for `-0`. | inferred (our host holds `-0` as `+0`); bits to measure | dc-rdyv3 |
| `NUM.NEGZERO.INTERMEDIATE` | Whether `-0` exists inside a formula (`=-0*1`, `=0*-1`, `=-(0)`, `=ROUND(-1E-300,0)`, `=-1E-200*1E-200`) and reaches a function argument. | open | dc-rdyv3 |
| `NUM.OVERFLOW` | An overflowing operator result is `#NUM!`; `1/0` is `#DIV/0!`. Infinity and NaN are never worksheet values. | measured for operators (quirks A007); per-function overflow kept as metadata by some entries | quirks A007; catalogue trait `retain_overflow_number` |
| `NUM.CAPI` | What an add-in sees and returns through the C API (`XLOPER12` doubles): subnormal, `-0`, NaN and infinity as arguments to `Excel12(xlfF, ...)` and as UDF results. | open | dc-rdyv3 |
| `NUM.VBA` | What `WorksheetFunction` and `Evaluate` do with VBA Doubles holding subnormals and `-0`. | open | dc-rdyv3 |

## What this means so far

The flush is not one rule at the cell boundary. Typed literals and written cell values lose their
subnormals; division and `POWER` flush their results; subtraction keeps an exact subnormal; some
function kernels flush the intermediates they store, and a caller can see a value its callee
later flushes. So a function can receive inputs no cell can be given, and the question "what does
this function do with a subnormal or `-0`" has to be asked inside formulas, through the C API and
through VBA, not only through a cell.

## Our implementation

| Point | Status | Where |
|---|---|---|
| Literal admission and the `=1E-310` refusal | matches `NUM.SUBNORMAL.LITERAL` | `crates/calc-fml/src/eval/compile.rs` (number literal) |
| Computed subnormal from subtraction | matches `NUM.SUBNORMAL.SUB` | `crates/calc-fml/src/eval/run.rs`, test `function_faults_pass_through` |
| Unary minus on a computed subnormal (`=-EXP(-745)`) | refuses | same test |
| Host inputs: subnormal refused, `-0` held as `+0` | refuses / differs until `NUM.SUBNORMAL.CELL-WRITE` and `NUM.NEGZERO.CELL` are measured | `crates/calc-formula-host/src/session.rs` (`InputValue::number`) |
| Per-entry boundary traits | modelled for the rounding family only | `crates/calc-catalogue/src/declarations.rs` (`flush_subnormal_inputs`, `retain_subnormal_output`) |
| Smart-fuzzer generator | refuses subnormal and `-0` arguments, because `Value2` writes cannot carry them | [smart-fuzzer plan](../research/smart-fuzzer-plan.md) section 3.4 |

## Open questions and their beads

dc-rdyv3 holds the topic's questions; epic dc-vs2xl carries the parts:

- dc-vs2xl.1: cell and file boundaries (writes by `Value2`, `Value`, `Formula`, `xlSet`; reads;
  copy and paste values; save and reopen as xlsx, xlsb and xls; a hand-made file whose `<v>` holds
  a subnormal or `-0`);
- dc-vs2xl.2: operators and intermediates (`+ - * / ^ %`, unary minus, comparisons, `-0`
  creation), and the rule behind "division and `POWER` flush, subtraction keeps";
- dc-vs2xl.3: function boundaries across the catalogue (flush on entry, flush on exit, nested and
  wrapper visibility), filling the catalogue traits from evidence;
- dc-vs2xl.4: the C API, VBA and Office.js;
- dc-vs2xl.5: aligning the engine and the CalcValue contract with the measured claims;
- dc-vs2xl.6: an in-formula argument form in the recipe language for values no cell can be given.
