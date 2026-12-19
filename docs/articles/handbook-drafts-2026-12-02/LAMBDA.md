# LAMBDA: how deep a recursion goes

**Statement.** A recursive LAMBDA in Excel stops at a fixed budget, not a fixed depth. The depth
reached depends on what the formula leaves waiting at each level: 8,190 levels for a tail call,
5,460 for `1+f(n-1)`, 4,095 for `1+(1+f(n-1))`, 4,094 for a LET-bound LAMBDA that is passed
itself. One level further the answer is `#NUM!`.

**Status.** Depths measured; the budget rule inferred (reproduces all five shapes).

## Repros

| Name and definition | Call | Excel |
|---|---|---|
| `CA = LAMBDA(k, IF(k<=0, 0, CA(k-1)))` | `=CA(8190)` / `=CA(8191)` | 0 / `#NUM!` |
| `CD = LAMBDA(n, IF(n<=0, 0, 1+CD(n-1)))` | `=CD(5460)` / `=CD(5461)` | 5460 / `#NUM!` |
| `CB = LAMBDA(k, IF(k<=0, 0, 1+(1+CB(k-1))))` | `=CB(4095)` / `=CB(4096)` | 8190 / `#NUM!` |
| `CM = LAMBDA(k, IF(k<=0, 0, MAX(CM(k-1), 0)))` | `=CM(8190)` / `=CM(8191)` | 0 / `#NUM!` |
| `=LET(f, LAMBDA(g,k, IF(k<=0, 0, 1+g(g,k-1))), f(f, N))` | N = 4094 / 4095 | 4094 / `#NUM!` |

## What Excel does

The rows fit one budget of 16,382 units. A call in progress costs 2 units, plus 1 for each
evaluated operand waiting in the calling expression (the `1` of `1+f(n-1)`), plus 1 for each
argument that is itself a LAMBDA value. A call that would take the total past the budget returns
`#NUM!`.

- Tail call: 8,191 calls in progress at 2 units = 16,382.
- `1+f(n-1)`: 2 for the outer call, then 3 per level: 2 + 3 x 5,460 = 16,382.
- `1+(1+f(n-1))`: 2 + 4 x 4,095 = 16,382.
- `MAX(CM(k-1), 0)`: the recursive call is the first argument, nothing is waiting yet, so it costs
  2 like a tail call. (`MAX(0, CM(k-1))` was not measured.)
- Self-passing LET form: 2 + 1 waiting + 1 LAMBDA argument = 4 per level.

A single measurement misleads here. 5,460 alone reads as "16,383 units at 3 per call"; only the
tail-call and doubly nested shapes separate the cost of the call from the cost of what waits.

## Excel bug (provisional, 2026-12-19)

In Excel 16.0.20625 for Windows, reaching the budget does more than answer `#NUM!`. The same Excel
process then answers some unrelated formulas wrongly, in new workbooks too, until the process is
replaced. Seen so far: LOOKUP over INDIRECT of an array of addresses answers `#NUM!`, and MEDIAN,
SMALL and AGGREGATE over some inputs are left uncalculated. The state builds up: one recursion at
`f(f,5000)` left nothing visible, five did. One SWITCH or IFS recursion that never stops was enough.

DNA Calc does not copy this; its answers never depend on formulas calculated earlier. When asking
Excel, never send a recursion that may reach the budget to an Excel that answers other questions.
Also measured there: IFERROR, ISERROR and ERROR.TYPE do not catch the budget's `#NUM!`, and SWITCH
and IFS evaluate values they do not choose, so their recursions never stop. Versions, the
reproduction, the evidence and the open questions are in
[excel-lambda-damage-2026-12-19.md](../../research/excel-lambda-damage-2026-12-19.md) (dc-2g7y8).

## Source

Commit eb4c90277 (dc-gvau3, lane fc37); test `a_named_recursion_reaches_excels_depth_on_a_deep_stack`
in `crates/calc-fml/tests/acceptance/l1.rs`; rows in lane fc37's `bank-rows/lambda-recursion-depth.json`.
In DNA Calc the depth needs a thread with a 256 MB stack (`calc_host::use_deep_stack_evaluation`);
on a small stack and in the browser the limit stays 64 with a not-modelled refusal. Open, in
dc-gvau3's close note: a LET value one level deeper than Excel, the cost of a nested `IF(TRUE, ...)`
(owner dc-t5t62).
