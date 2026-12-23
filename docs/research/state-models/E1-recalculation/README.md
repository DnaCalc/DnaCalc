# E1: recalculation

Five models of `crates/calc-engine/src/recalc.rs`, `contract.rs`, `edit.rs` and the host's owner step
(`crates/calc-host/src/recalc.rs`), at commit aecb8559e (2026-11-30), iteration off (cycles are E2, suspension E3).

| Model | Covers (code) | Promise | Bounds | Exit, states |
|---|---|---|---|---|
| `Waves` | the scheduler: `next_node` 4331, `apply` 2239, `stage` 5145, `defer` 4927, `resume_cycle` 5094, `keep` 4850, `next_wave` 4763, `remaining` 1125 | the two wait tables agree; one result per formula per wave; nothing queued twice or after its result; nothing lost when the step runs out of work; kept as circular only behind a cycle of waits; waves bounded; the recalculation ends | 4 nodes (3 dirty, 2 anchors), 2 waves, 1 yield | 0; 34,626 |
| `Spills` | `collision` 6790, sizing in `stage` 5203, readers of a changed area 5279, `next_wave`, the SpillReservation proof 6002 and its check (contract.rs:1458-1486), `finish` 3068 | no cell filled twice, no spill over an input; #SPILL! only while something is in the way | 2 anchors wanting one cell, 3 recalculations, 3 waves | 0 without a sizing anchor (598); **12 with one: dc-wlu0u** |
| `Supersede` | host `step` 76-305, `commit_edit` (edit.rs:925), `supersede_recalc_scoped` 1855-2008, `step`'s and `finish`'s revision checks 2047, 3011, `contract.satisfy`, the pending set 3128 | a formula not pending shows the value of the inputs as they are (no edit lost, nothing old shown as current); it leaves pending only satisfied; once edits stop everything is calculated | n1 reads i1, n2 reads n1, n3 reads i2; 3 edits | 0; 520 |
| `Levels` | the parallel first wave: `mod parallel` 2424-2775 (`evaluate_level`, `run_level`, `drain`) | a result staged from a worker's attempt was computed from staged values, never from the value published before; only formulas on a cycle of waits are left | one level of 3 formulas, each reading at most one other through an unknown edge | 0; 365 |
| `Reads` | waits on a formula still to be evaluated (2343), rewave by the index (5279), versions in a read's stamp (`span_versions_at`, contract.rs:1021), `queue_certificate_repairs` 5583 | what is published was computed from final values; with stable results each admitted formula is evaluated exactly once | a producer and a reader, 3 waves | 0; 10 (stable), 55 (unstable) |

**Finding dc-wlu0u** (`SpillsFindingStale.cfg`, exit 12; `SpillsFixed.cfg` exits 0 with reservations checked
against staged footprints): a formula blocked by a sizing anchor's first, larger area is published as #SPILL!
after that anchor settled on a smaller one in the same recalculation. Another lane reproduced it with a test and fixed it in a8e7a4eba (blocked formulas are scheduled again when the footprint in their way changes); with that fix as a switch the model exits 0 (`SpillsAfterFix.cfg`, 3,219; `SpillsAfterFixLarge.cfg`, three anchors, 112,432). `SpillsSizingNoOverlap.cfg`: exit 0.

Seen to fail (exit 12): `WavesBrokenWake` (waiters not released: a formula is kept as circular without a cycle),
`WavesBrokenUnwait`, `WavesBrokenYield` (a yielded formula is lost), `WavesBrokenMembers` (a cycle's formulas queued
after their result), `WavesBrokenCap`; `SpillsBrokenCollision`; `SupersedeBrokenReuse` (carry-over without the
certificate), `SupersedeBrokenFinish`, `SupersedeBrokenPending`; `ReadsBrokenRepair`, `ReadsBrokenWait` (evaluated
twice); `LevelsBrokenPending`, `LevelsBrokenRedo`, `LevelsBrokenDrain`. Exit 13: `WavesBrokenCapLiveness`,
`SupersedeBrokenLiveness`, `LevelsBrokenWaitersLiveness`, `ReadsBrokenCapLiveness`.

**Left out:** whole rounds of waves that would only repeat (`skip_repeats`, dc-v3ikr.34), viewport interest, segments and fences, array formulas in the parallel wave, async waits, early
publication (`publish_ready`), scoped Manual commands, the dependency index itself, values (only versions).
**Models corrected:** a `Waves` mutation of the "skip evaluated nodes" check did not fail (nothing in the model takes
nodes out of order) and was replaced; ten promises first had no mutation and got one. In `Waves` the fallback of
`next_node` (4408-4428) is never reached with the code as it is (checked); only the mutations reach it.
Run: `everystate -workers auto -config <Name>.cfg <Model>.tla` (each under 5 s). `*Large.cfg` and `*XL.cfg`: the code as it is at larger bounds, all exit 0 (`WavesXL.cfg`: 5 formulas, 3 anchors, 3 waves, invariants only, 1,610,152 states in 45 s).

**Recorded runs (2026-12-23, dc-v3ikr.19).** With the feature `schedule-trace` calc-engine records what its scheduler
does. The workbook fuzzer checks every case's steps against the rules of `Waves` (`tools/workbook-cases/src/fuzz/waves.rs`,
the property `modelled`), and `cargo xtask workbook-fuzz traces <case>... --out <dir>` writes the smaller recalculations for
`everystate conform -config <n>.cfg -trace <n>.jsonl Waves.tla` (0.4.14). Of 484 that wait or need a second wave, 482 conformed;
two showed a step the model lacked: a spill kept as circular loses its area, and that area's readers go to the next wave.
`Waits` now has it (hence more states), and all 484 conform (`trace-kept-spill.jsonl` with `TraceKeptSpill.cfg` is one of the two). With
released waiters put at the front of the queue in the engine, the fuzzer's check failed on 9 cases and `conform` on all 3
recordings with two formulas ready. Still outside `Waves`: results carried over, a volatile spill sized again,
certificate repairs, iteration, viewport interest.
