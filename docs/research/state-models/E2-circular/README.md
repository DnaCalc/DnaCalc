# E2: circular references and iteration

Four models of the cycle handling in `crates/calc-engine/src/recalc.rs` (module doc 28-70) and `edit.rs`,
with the rule of bead dc-y2o.1, at commit aecb8559e (2026-11-30). No counterexample against the code at these bounds.

| Model | Covers (code) | Promise | Bounds | Exit, states |
|---|---|---|---|---|
| `Iteration` | iteration on: `next_pass` 4655-4731, `change_between` 4739, `remaining` 1125-1132, `step` 2110, `finish`, `stage` 5268 | wherever a step's budget ends, what is published is the whole iteration: sweeps until the largest change (downstream reader included) is strictly below MaxChange or MaxIterations ran; never more sweeps; nothing published before the end | A1 and B1 on a cycle, D1 reading B1; growing by 2 a sweep, or converging from 9; 4 to 6 sweeps | 0; 18, 22 and 18 (one path each: the iteration is deterministic) |
| `Held` | iteration off: `keep` 4850-4894, a reader of a kept formula 6368, the roots 1511-1519, `finish` 3190-3197, `satisfy` (contract.rs:994) | a held formula keeps what its cell showed; one entered since shows 0; a reader of a held formula is held, not calculated from it; with the cycle broken nothing is held and every value is right; what is held is calculated again by every recalculation | A1 and B1 each a constant or a reference to the other, R1 reading A1; 4 edits; with and without stored values (77, 55) | 0; 4,794 each |
| `DynamicCycle` | a cycle only the evaluations find, iteration on: `defer` 4956-4987, `resume_cycle` 5104-5133, `next_node` 4408-4428, `add_cyclic`, `next_pass` | every formula has a result when the recalculation runs out of work; one result per formula per sweep; nothing queued twice; the recalculation ends | 3 formulas, 4 waits, 1 and 2 sweeps | 0; 179 and 288 |
| `Settings` | switching iteration: edit.rs:730-741, 946-951, recalc.rs:1511-1519, host `has_pending_calculation` | when nothing is pending, the cycle's formulas show what the current setting gives; a change is followed by a recalculation that applies it | 3 toggles, an unrelated edit | 0; 44 |

Seen to fail (exit 12): `IterationBrokenYield` (a pending stopping decision is not counted as work: one sweep is
published, the fault dc-hsa5.11 repaired), `IterationBrokenStrict` (`<=` for `<`, at a change equal to MaxChange),
`IterationBrokenEarly`, `IterationBrokenStop`; `HeldBrokenEntry`, `HeldBrokenReader`, `HeldBrokenValue`, `HeldBrokenMembers`,
`HeldBrokenRoots`, `HeldBrokenClosure`; `DynamicCycleBrokenRequeue` (with MaxIterations 1; with 2 the second sweep hides
it), `DynamicCycleBrokenUnwait`, `DynamicCycleBrokenStop`; `SettingsBrokenMark`. Exit 13: `IterationBrokenStopLiveness`,
`HeldBrokenClosureLiveness`, `DynamicCycleBrokenStopLiveness`, `SettingsBrokenMarkLiveness`.

**Left out:** values beyond small integers (no text, error or logical results, so no "no numeric sample" stop),
spill and repair waves during an iteration (they add sweeps past MaxIterations by design), Manual range
commands over a cycle, which cell is reported as the circular reference (`update_circular_reported`; Excel's rule
is not matched, bead dc-y2o.1), cycles through names or data tables, the member order (`sort_members`).

**Models corrected** after tabulating which mutation breaks which promise: twelve promises had none. The liveness promises
of `Held` and `Settings` were first written as `[]<>(pending = {})`, which only repeats the fairness assumption (it passed
under the mutation); they were restated. The others got a mutation. A `DynamicCycle` mutation of the "already queued"
filter (5129-5133) never failed, because a chain's formulas are never queued when it closes; it was dropped. With the code
as it is the fallback of `next_node` (4408-4428) is never reached in `DynamicCycle` (checked); the mutations reach it.
Run: `everystate -workers auto -config <Name>.cfg <Model>.tla` (each under 1 s). `*Large.cfg` and `*XL.cfg`: larger bounds, all exit 0 (`HeldXL.cfg`: 8 edits, 155,959 states; `DynamicCycleXL.cfg`: 5 formulas, 8 waits, 3 sweeps, 127,731).
