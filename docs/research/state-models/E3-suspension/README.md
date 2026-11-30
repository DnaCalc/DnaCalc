# E3: evaluation suspension and continuations

Six models of `docs/architecture/EVALUATOR_SUSPENSION.md` and the code it names, at commit aecb8559e (2026-11-30). Run: `everystate -workers auto -config <Name>.cfg <Model>.tla` (each under 2 s; `*Large.cfg`, `*XL.cfg`: larger bounds, all exit 0, up to 7,401,301 states in 40 s).

| Model | Covers (code) | Promise | Bounds | Exit, states |
|---|---|---|---|---|
| `Continuation` | the engine's `EvalLocal`, the swap in `process` (recalc.rs:2137-2152), the three park sites (6385, 6414, 6451), what `evaluate_unstamped` takes back (6206-6229), the in-place refusal (2347-2360) | a resumed evaluation goes on with the state it was parked with; none runs on another formula's parked state or random stream | 2 formulas, 2 draws or WEEKNUM calls and 2 waits each, 1 refusal | **12: dc-nlmd2** (first promise), **12: dc-cou15** (second, with a refusal); 0 without one (8,385) |
| `AsyncReturn` | `AsyncToken`, `async_waits`, `accept_async` (recalc.rs:6883), `AsyncReturns` (external.rs:54-127), host `step` and `complete_async` | a return is accepted only by the calculation that asked, at its revision, once; no formula stays parked on a token nobody can answer | 1 async formula, 2 edits, 3 provider calls, 1 answer sent twice | 0 with value returns (726); **13 with a rejected return: dc-rs6q5** |
| `InCellWait` | `ResumePoint` and the wait decision (calc-fml run.rs:221, 1321-1348), the engine's fallback and refusal (recalc.rs:6414-6430) | a user function is entered at most once per occurrence; nothing before the waiting instruction runs again; the evaluation ends | every formula of 4 instructions out of 6 kinds, 2 pending reads | 0; 24,096 |
| `Rtd` | the admission ledger (calc-fml rtd.rs `admit` 106-171), host `update_rtd`, `retire_rtd` | a retired incarnation's update is never admitted; a topic never goes back to an older incarnation; within one the sequence only grows | 3 leases, 2 sequences, 6 events | 0; 209 (owners' order) |
| `Detached` | `NameCalculationWork` (detached_work.rs:83-405) | no user code after an edit, publication, input change or reload; one terminal result; it reaches one | 6 kinds of change, 2 changes, 3 quanta | 0; 1,309 |
| `DataTable` | `WhatIf` and its memo (data_table.rs:52-297) | a substitution stages nothing; each affected formula once per table cell; the cell shows the formula under the substituted input or waits | one table cell, one affected formula read twice | 0; 5 (a walk-through, not a search) |

**Findings.** dc-nlmd2 (`ContinuationFindingWeek.cfg`, exit 12; `ContinuationFixed.cfg` 0): the WEEKNUM pass state is parked
but never taken back (another lane reproduced it with a test and fixed it in c18e80b8d, the model's repair: `ContinuationAfterFix.cfg` 0, 6,049). dc-cou15 (`ContinuationFindingRandom.cfg`, 12): a parked formula refused in place leaves its random
stream for the next formula (also after that fix: `ContinuationFindingRandomAfterFix.cfg`). dc-rs6q5 (`AsyncReturnFindingParked.cfg`, 13): a rejected return leaves the node in `async_waits`.

Seen to fail (exit 12): `ContinuationBrokenRandom`, `ContinuationBrokenPark`; `AsyncReturnBrokenRevision`,
`AsyncReturnBrokenIdentity` (identity check and revocation both removed; either alone still passes, `AsyncReturnOnlyRevocation.cfg` 0),
`AsyncReturnBrokenDuplicate`; `InCellWaitBrokenUserCalls`, `InCellWaitBrokenRewind`, `InCellWaitBrokenRefusal`; `RtdBrokenTombstone`,
`RtdBrokenSequence`; `DetachedBrokenResults`, `DetachedBrokenTerminal`; `DataTableBrokenMemo`, `DataTableBrokenLeak`, `DataTableBrokenSubstitute`.
Exit 13: `InCellWaitBrokenSpinLiveness`, `DetachedBrokenParkLiveness`, `DataTableBrokenRetryLiveness`.

**False alarm:** `RtdFreeOrder.cfg` (exit 12): the ledger alone admits an older incarnation's update once the newer
one is retired; the owners keep one live lease per topic (calc-com-host rtd.rs:217-270), so `Rtd.cfg` assumes that
order (`RtdFixed.cfg`: a ledger that remembers the highest incarnation needs no such assumption). **Left out:**
concurrent async calls and fences (under rework in dc-26wtr), pinned saves, lazy-argument and LAMBDA child cursors,
kernels with callbacks. **Models corrected:** `InCellWait` had `a \/ b /\ c` on one line, read left to right by everystate
(two mutations passed until parenthesised); `DataTable` compared a number with a string (exit 255); `Rtd`'s third promise
compared the entry with a ghost and could not fail (restated); five other promises first had no mutation and got one.
