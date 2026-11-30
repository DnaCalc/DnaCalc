# T1: the standing fuzz sweep loop

`~/codex-runs/sweep/run.sh` looping over `cargo xtask fuzz sweep --runs N --tracker ...`
(`tools/xtask-harness/src/fuzz/sweep.rs`, `execute`, 966-1135), as of master 2026-11-30.
**Covers:** run directories on disk (recipe, counted failures, done, gave_up and its backoff, filed),
STALLED, filing-failures, PAUSE, the restart scan, `ordered`, the backoff jump, cluster filing in two
steps (beads pushed, then `filed.json`), a kill at any step, tracker and broker outages.
**Leaves out:** the inside of an attempt, seeds, budgets, coverage.tsv, the git and br steps of filing
(one "tracker broken" flag), wall-clock time. `last`, `give_ups`, `backoff_until` and `pending` are
derived from disk, as the restart scan does.

| Action | Code |
|---|---|
| StartPass, Echo | run.sh:6-10; restart scan sweep.rs:997-1015 |
| Head, File, Mark, Limit | sweep.rs:1018-1042; `file_clusters` 862-964; `note_filing_failure` 830 |
| Pick, GiveUp | sweep.rs:1043-1081; `record_give_up` 267-308; `ordered` 163 |
| Attempt* | sweep.rs:1082-1133; `attempt_run` 558-646; `is_transient_infra_error` 232; oracle.rs:524 |

**Bounds:** 2 functions, 4 run directories, `--runs 2`, give up after 2 counted failures (code: 3),
backoff 3 then 6 runs (code: 4 doubling to 512), STALLED after 2 filing failures, at most 1 transient
error, 2 tracker breaks, 1 kill, 1 PAUSE, 1 broker outage. Liveness assumes that bounded trouble.

| `everystate -workers auto -config X.cfg Spec.tla` | Exit | Distinct states | Says |
|---|---|---|---|
| `Spec.cfg` (code as it is) | 0 | 5,157,803 (depth 88, 257 s) | holds: no exit 0 while STALLED, one bead per cluster, round robin, give-up rule, backoff respected, every function visited, every done run filed |
| `FindingEcho.cfg` | 12 | 4,434 | **dc-106x5**: run.sh logs "exit 0" for a STALLED pass |
| `FindingConnect.cfg` | 12 | 6,154 | **dc-f3iqw**: a missing broker socket counts towards a give-up |
| `Fixed.cfg` (both repaired in the model) | 0 | 2,036,693 | every promise holds |
| `Broken.cfg` (no STALLED check, sweep.rs:1018) | 12 | 24,914 | seen to fail |
| `BrokenDedup.cfg` (no `external_ref` check, sweep.rs:789) | 12 | 3,190 | seen to fail |
| `BrokenLiveness.cfg` (nobody deletes STALLED) | 13 | 77,988 | liveness seen to fail |

Model corrected once: with the owner's repair as one step (fix tracker and delete STALLED together)
`Broken.cfg` passed; it is now two steps. No counterexample was a false alarm.
