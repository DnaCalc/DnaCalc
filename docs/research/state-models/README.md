# State models of DNA Calc's implicit state machines (bead dc-c9xia)

An experiment (owner, 2026-11-30): write a small TLA+ model of each state machine the code implies and let everystate
0.4.3 visit every reachable state for an order of steps that breaks a promise the code makes. One lane (tm1), one
morning, source only: nothing was built or run but the checker. File:line references are to commit aecb8559e.

| Target | Models | Promises | Configs | Largest code-as-is run | Findings |
|---|---|---|---|---|---|
| T1 fuzz sweep loop | 1 | 10 | 7 | 5,157,803 states | dc-106x5, dc-f3iqw |
| T2 Touchstone broker | 1 | 6 | 6 | 2,080,934 | dc-7gy10, dc-jxl3s |
| T3 slot runner | 1 | 6 | 10, and 2 recorded traces | 3,928 | dc-3kpw9, dc-17naw |
| E4 plan cache, LET, LAMBDA | 4 | 14 | 25 | 3,792,451 | none |
| E1 recalculation | 5 | 18 | 36 | 1,610,152 | dc-wlu0u (fixed, a8e7a4eba) |
| E3 suspension | 6 | 18 | 43 | 7,401,301 | dc-nlmd2 (fixed, c18e80b8d), dc-rs6q5, dc-cou15 |
| E2 circular references | 4 | 17 | 31 | 155,959 | none |

**What it found.** Ten beads. Tooling, six (the sweep's and the runner's also read against recorded logs): the sweep's
wrapper logs "exit 0" for every pass (3,051 STALLED ones included), and a missing broker socket counts towards giving a function up
(1,298 of 1,309 recorded give-ups); the broker can run isolated calls on two workers at once, and still sends a failed
piece's queued calls to Excel; the slot runner starts the next lane while one it cannot see still runs (20 of 20
recorded agy lanes), and skips or mistimes reviews. Engine, four: a stale #SPILL! after a sizing anchor shrinks, and a
WEEKNUM pass state lost on resume; another lane reproduced both with a test that failed, and fixed them the same
morning (with each fix as a switch the models exit 0: `SpillsAfterFix.cfg`, `ContinuationAfterFix.cfg`). Open, not reproduced by a run: a rejected async return leaves a formula parked (dc-rs6q5; what can deliver
such a return is not established) and a random stream left behind after an in-place refusal (dc-cou15, P4).
E4 and E2: no counterexample at their bounds. The engine's code-as-is configs also exit 0 at larger bounds (`*Large.cfg`, `*XL.cfg`; the largest, `ContinuationAfterFixXL.cfg`, 7,401,301 states in 40 s).

**False alarms and corrections.** One false counterexample: the RTD ledger alone admits an older incarnation once the
newer is retired, but its owners never present that order (`RtdFreeOrder.cfg`, kept). One dependence that is no fault:
the engine drops no template on `SetTables`; the host's rebuild covers it. One overclaim, corrected in the bead:
dc-rs6q5 first said an XLL can send the rejected value. Model slips, caught by mutations that passed when they should
fail: everystate reads `a \/ b /\ c` left to right without a warning (two specs), a string compared with a number, two
mutations of checks that no step of the model exercises. The weak point of the first pass: each model had a mutation
seen to fail, but not each promise. A table of which mutation breaks which promise, each checked alone (`promise-table.py`), showed 33 of
the 67 engine promises with none shown; four could not fail as written (a comparison with a ghost, liveness that repeated the
fairness assumption) and were restated. All 67 now have one. The tooling models have one or more mutations each, as
asked, not one per promise (shown broken within 10 s a run: T1 7 of 10, T2 3 of 6, T3 4 of 6).

**Cost.** One unattended run of about two and a half hours (from 06:57 SAST): 22 models, 2,892 lines of TLA+, 158 configs.
Checker time is small: 257 s (T1), 195 s (T2), 124 s (PlanCache), up to 45 s at the larger bounds, the rest seconds; the tables
added about 700 runs of at most 10 s. Nearly all the time went into reading code. No cargo build.

**Worth using again?** Yes, where the state is small and the order of steps is the question: scheduler queues and
wait tables, state parked in one place and taken back in another, files used as state by shell loops, admission
ledgers. Both confirmed engine faults were of that kind, and the tooling findings were the cheapest. Two findings
(dc-106x5, dc-nlmd2) were plain on reading the code for the model; the checker's own part was the interleavings
(dc-7gy10, dc-wlu0u, dc-rs6q5) and showing that a repair holds. It says nothing about values, about sizes past the
bounds, or about whether a model matches the code: only T3 was compared with recorded runs (`everystate conform`).
Next: the async rework (dc-26wtr) once it lands, early publication with viewport interest, spills inside an iteration,
and a trace hook in an engine test so recorded runs can be checked against `Waves`. Keep: a mutation
per promise, tabulated; parentheses around every mixed and/or; a bead only after reading the counterexample against the code.
