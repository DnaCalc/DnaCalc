# E4: CalcFml's plan cache, with LET, LAMBDA and defined names

Four models of `crates/calc-fml/src/eval` and its use by calc-engine, at commit aecb8559e (2026-11-30). No counterexample
against the code at these bounds; every promise has a mutation that was seen to break it (`TypeOK` aside).

| Model | Covers (code) | Promise | Bounds | Exit, states |
|---|---|---|---|---|
| `PlanCache` | the interner: `share`, `sweep_expired`, `evict_expired`, `Clone` (mod.rs:867-950); instances and closures as owners (closure.rs; run.rs:1259, 2522) | a formula gets its own normal form also when hashes collide; one allocation per form per cache; `sweep` holds each key of `plans` once; a closure runs only in an evaluation of its own plan; no owner's plan is collected | 3 forms (2 colliding), 2 cells, 5 allocations, a clone | 0; 1,300,582 (1 bucket per sweep, `PlanCache.cfg`), 1,235,094 (4, `PlanCacheSweep4.cfg`) |
| `Frames` | slots at compile (compile.rs: `scope`, `floor`, `depth` 609, `let_call` 1621, `lambda` 1671, `name_block` 1959) against `locals` at run (run.rs: Local 1248, Store 1253, Lambda 1259, `prepare_closure` 2541, `child_slice` 2427-2457) | a LET name or parameter never reads a binding of another scope; no slot past the locals; nothing left pending | every formula of up to 6 nodes over LET, LAMBDA, call, name use, operand pair; 2 spellings | 0; 3,722,032 |
| `Templates` | template reuse (calc-engine state.rs:411, recalc.rs:1307, 3363), proofs (read.rs:342), `name_bindings_valid` (contract.rs:1362), rebind of a key's users (edit.rs:629), name ids and versions (name_table.rs), host rebuild after `SetTables` (calc-host command.rs:1287) | a bound formula's plan means what compiling it now would: the sheet's or workbook's name N, its formula, or the table | 2 sheets, 1 cell each, 2 definitions, 5 edits (set, remove, table) | 0; 697,001 |
| `Recursion` | `MAX_CALL_DEPTH`, `RECURSION_BUDGET`, `check_depth`, counters across a yield (run.rs:164-173, 2348, 2416-2461, 2530-2541) | nesting and budget stay within limits; counters match the frames after a suspension; recursion with no base case ends or is refused | depth 4 or 6, budget 100 or 10, 2 calls per body, 2 waits | 0; 604 and 187,006 |

Seen to fail (exit 12): `PlanCacheBrokenEq` (no `==` after the hash), `PlanCacheBrokenLookup` (always allocates),
`PlanCacheBrokenSweep`, `PlanCacheBrokenPtrEq`, `PlanCacheBrokenUpgrade` (hands out a dead `Weak`); `FramesBrokenStore`
(Store without truncate), `FramesBrokenFloor`, `FramesBrokenCapture`, `FramesBrokenUnbind` (LET leaves its name in
scope); `TemplatesBrokenProbes`, `TemplatesBrokenRebind`, `TemplatesBrokenSheet`; `RecursionBrokenDepth`,
`RecursionBrokenYield`, `RecursionBrokenFault`; exit 13: `RecursionBrokenDepthLiveness` (a name that uses itself).
`TemplatesNoHostRebuild` (exit 12) is not a mutation of calc-host but calc-engine alone: `SetTables` drops no
template in the engine (edit.rs:408), so the promise rests on the host rebuilding it. Not a bead: the host does.

**Left out:** anchors and R1C1 notation inside a plan (plans are anchor-free; the model keys templates by sheet
only), callable-binding proofs, duplicate imported names, undo of names, lazy arguments that do not run, optional
parameters, helper kernels (MAP, REDUCE), suspension inside a frame (E3). `Frames` writes a LAMBDA's body when it is
called, so a body called twice may differ between the calls.

Run: `everystate -workers auto -config <Name>.cfg <Model>.tla` (`PlanCache.cfg` 119 s, `PlanCacheSweep4.cfg` 124 s,
`Frames.cfg` 21 s; larger bounds: `TemplatesLarge.cfg`, 6 edits, 0 with 3,792,451 states in 24 s; `RecursionLarge.cfg`, depth 6, 0 with 7,649). **Models corrected** after tabulating which mutation breaks which promise: five promises had none.
"No owner's plan is collected" was restated over a ghost set of freed plans (its first form could not fail); the others
got a mutation; `Recursion` stops counting the levels of an endless descent so that its liveness check can end.
