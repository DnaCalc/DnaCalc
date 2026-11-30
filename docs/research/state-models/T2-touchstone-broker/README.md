# T2: the Touchstone Excel broker

`tools/excel-service/touchstone/broker.py` and `batcher.py` at master 2026-11-30 (read only; the broker was
not run and no request was sent). One asyncio loop: an action is the code between two awaits, and since
every handler ends in `kick()`, nothing else happens while `kick` can still dispatch. **Covers:** worker
states (new, idle, busy, down), recycle, heal, restart after a crash, a lost worker and a replaced one
(`generation`), pieces of one or two items, the isolation worker and its substitute, crash bisect to suspect
items, the excel-error retry and quarantine with its expiry, isolation-stall healing, `fail_all`.
**Leaves out:** serial and add-in workers' own queues, sweep priority and the bulk reserve, deadlines and
budgets as numbers, the answer cache and reconnects, VBA cases, resubmission of an id, time.

| Action | Code |
|---|---|
| Submit, Dispatch, FailAll | broker.py:530-645, 648-701 (`isolation_slot` 750), 797; batcher.py:186-300 |
| RunOk, RunCrash, RunLost, RunExcelError | `run_batch` broker.py:804-960; `on_crash` 1071; `quarantine_request` 1002 |
| RestartOk, StartOk, StartFails, Heal, Recycle | broker.py:962-979, 394-407, 419-457, 758-789 |
| StallHeal, PoisonExpires | broker.py:1586-1619, 1419-1424 |

**Bounds:** 3 workers (4 in one config), 3 requests (one with two items, one or two of an isolated
function), 2 crashes, 1 lost worker, 2 excel-errors, 1 failed start, 1 recycle, 1 stall.

| `everystate -workers auto -config X.cfg Spec.tla` | Exit | Distinct states | Says |
|---|---|---|---|
| `Spec.cfg` (code as it is) | 0 | 2,080,934 (depth 23, 190 s) | holds: no answer after a piece's error, a quarantined id is never sent to Excel, one outcome per piece, no request waits forever |
| `FindingIsolation.cfg`, `FindingIsolation4.cfg` | 12 | 2,555 and 892 | **dc-7gy10**: isolated calls run on two workers at once |
| `FindingFailedPieceRuns.cfg` | 12 | 4,326 | **dc-jxl3s**: a failed piece's queued items are still sent to Excel |
| `Fixed.cfg` (both repaired in the model) | 0 | 1,535,760 | every promise holds |
| `Broken.cfg` (`respond` does not skip a failed piece, broker.py:1336) | 12 | 267 | seen to fail |

Model corrected once: everystate read `a \/ b /\ c` left to right (SANY rejects it), which cleared `Piece.fail`.
