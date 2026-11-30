# E3: evaluation suspension and continuations

Five models of `docs/architecture/EVALUATOR_SUSPENSION.md` and the code it names, master 2026-11-30.

| Model | Covers (code) | Promise | Bounds | Exit, states |
|---|---|---|---|---|
| `Continuation` | the engine's `EvalLocal`, the swap in `process` (recalc.rs:2137-2152), the three park sites (6385, 6414, 6451), what `evaluate_unstamped` takes back (6206-6229), the in-place refusal (2347-2360) | a resumed evaluation goes on with the state it was parked with; none runs on another formula's parked state or random stream | 2 formulas, 2 draws or WEEKNUM calls and 2 waits each, 1 refusal | **12: dc-nlmd2** (first promise), **12: dc-cou15** (second, with a refusal); 0 without one (8,385) |
| `AsyncReturn` | `AsyncToken`, `async_waits`, `accept_async` (recalc.rs:6883), `AsyncReturns` (external.rs:54-127), host `step` and `complete_async` | a return is accepted only by the calculation that asked, at its revision, once; no formula stays parked on a token nobody can answer | 1 async formula, 2 edits, 3 provider calls | 0 with value returns (244); **13 with a rejected return: dc-rs6q5** |
| `InCellWait` | `ResumePoint` and the wait decision (calc-fml run.rs:221, 1321-1348), the engine's fallback and refusal (recalc.rs:6414-6430) | a user function is entered at most once per occurrence; nothing before the waiting instruction runs again; the evaluation ends | every formula of 4 instructions out of 6 kinds, 2 pending reads | 0; 24,096 |
| `Detached` | `NameCalculationWork` (detached_work.rs:83-405) | no user code after an edit, publication, input change or reload; one terminal result; it reaches one | 6 kinds of change, 2 changes, 3 quanta | 0; 1,309 |
| `DataTable` | `WhatIf` and its memo (data_table.rs:52-297) | a substitution stages nothing; each affected formula once per table cell; the cell shows the formula under the substituted input or waits | one table cell, one affected formula read twice | 0; 5 (a walk-through, not a search) |

**Findings.** dc-nlmd2 (`ContinuationFindingWeek.cfg`, exit 12; `ContinuationFixed.cfg` 0): the WEEKNUM pass
state is parked but never taken back, because `local.activation.take()` runs before the test that would
restore it. dc-cou15 (`ContinuationFindingRandom.cfg`, exit 12): a parked formula refused in place leaves its
random stream for the next formula. dc-rs6q5 (`AsyncReturnFindingParked.cfg`, exit 13): a rejected return
revokes the token and leaves the node in `async_waits`.

Seen to fail: `ContinuationBrokenRandom`, `ContinuationBrokenPark`; `AsyncReturnBrokenRevision`,
`AsyncReturnBrokenIdentity` (token and command comparison and revocation both removed; either alone still
passes, `AsyncReturnOnlyRevocation.cfg` exit 0); `InCellWaitBrokenUserCalls`, `InCellWaitBrokenRewind`,
`InCellWaitBrokenRefusal`; `DetachedBrokenResults`, `DetachedBrokenTerminal`; `DataTableBrokenMemo`,
`DataTableBrokenLeak` (all exit 12).

**Left out:** RTD leases and sequences, concurrent async calls and fences (under rework in dc-26wtr), pinned
saves, lazy-argument and LAMBDA child cursors, kernels with callbacks, the read certificates inside
`accept_async`. **Models corrected:** `InCellWait` first had `a \/ b /\ c` on one line, read left to right by
everystate: two mutations passed until it was parenthesised; `DataTable` compared a number with a string (255).

Run: `everystate -workers auto -config <Name>.cfg <Model>.tla` (each under 2 s).
