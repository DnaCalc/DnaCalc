# T3: the firehorse slot runner

`~/codex-runs/slots/runner.sh` (30 lines, read only), one process per slot, with a lane's `launch.sh`, `start` file,
`lloop.sh` and the review step, on dna-firehorse 2026-11-30. **Covers:** the scan down the list, the wait on a lane's
process, launch, both sleeps, `review`, a launch that fails before `start`, agents ending at any moment, looped lanes,
lanes `pid_of` cannot find, the coordinator writing `launch.sh`. **Leaves out:** what a lane does, two runners on one list, time.

| Action | Code |
|---|---|
| ScanStarted, WaitOver | runner.sh:20-22, `pid_of` runner.sh:8 |
| ScanNoLauncher, Launch, Rescan | runner.sh:24-28; `launch.sh` (`git pull || exit 1`, `date > start`, agent in background) |
| Review | runner.sh:9-14 |
| AgentEnds, LoopRuns | the agent process; `~/codex-runs/lloop.sh`:10-20 |

**Bounds:** 3 lanes, 2 runs of a looped lane, 1 failed launch. Liveness assumes every agent ends.

| `everystate -workers auto -config X.cfg Spec.tla` | Exit | Distinct states | Says |
|---|---|---|---|
| `Spec.cfg` (an unseen lane, a looped lane, launchers in any order) | 0 | 3,928 | holds: a lane starts at most once, a review starts at most once, every lane starts |
| `SeenOnly.cfg` (claude single-run lanes, launchers in list order) | 0 | 326 | also holds: one lane at a time, review after the lane ended |
| `FindingUnseen.cfg` | 12 | 40 | **dc-3kpw9**: next lane starts while an agy lane runs (20 of 20 recorded agy lanes not waited for) |
| `FindingLoopedOverlap.cfg`, `FindingOutOfOrder.cfg` | 12 | 72, 103 | **dc-3kpw9**: same, for a looped lane and for a `launch.sh` written late |
| `FindingLooped.cfg` | 12 | 40 | **dc-17naw**: a looped lane is reviewed after its first run |
| `FindingNoReview.cfg` | 13 | 326 | **dc-17naw**: a lane that ends within the 30 s sleep is never reviewed (recorded: sn1) |
| `Broken.cfg` (no check of the `start` file, runner.sh:20) | 12 | 16 | seen to fail |

Model corrected twice: `OneLaneAtATime` first failed for seen lanes because `launch.sh` could appear in any order (kept
as `FindingOutOfOrder.cfg`); the coordinator then needed strong fairness. **Recorded runs** (`everystate conform -hidden 4
-config C.cfg -trace T.jsonl Spec.tla`): `trace-waited.jsonl` (B.log, ex8 and cr5) conforms to `ConformWaited.cfg` (exit 0);
`trace-overlap.jsonl` (gm1, hd1) does not (exit 20), and with lane 1 unseen (`ConformOverlap.cfg`) it breaks `OneLaneAtATime` (exit 12).
