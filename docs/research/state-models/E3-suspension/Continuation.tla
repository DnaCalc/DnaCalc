---------------------------- MODULE Continuation ----------------------------
(* What a suspended formula evaluation keeps, and what it gets back: the engine's *)
(* `EvalLocal` (crates/calc-engine/src/recalc.rs:596), the swap between formulas   *)
(* in `process` (2137-2152), the three places an evaluation is parked (6385-6390,  *)
(* 6414-6419, 6451-6466: activation, random stream, WEEKNUM pass state) and the    *)
(* start of an evaluation (6206-6229: what is taken back out of the EvalLocal).    *)
(* Two formulas are evaluated in turns; each draws random numbers and calls        *)
(* WEEKNUM between waits.                                                          *)
EXTENDS Naturals

CONSTANTS
  Nodes,
  MaxSteps,       \* draws and WEEKNUM calls per formula
  MaxWaits,       \* suspensions per formula
  RestoreWeek,    \* FALSE: the code. `local.activation.take()` (6206) runs before
                  \* `if local.activation.is_some() { local.week.take() }` (6211), so the kept
                  \* state is never read. TRUE: repair in the model
  RestoreRandom,  \* TRUE: the code, `local.random.take()` (6219). FALSE: mutation
  ParkOther,      \* TRUE: the code, process() parks another formula's EvalLocal (2138-2148)
  MaxRefusals,    \* times a parked formula is refused in place (recalc.rs:2347-2360)
  RefusalDropsAll \* FALSE: the code, that refusal takes only the activation out of the EvalLocal
                  \* (`work.local.activation.take()`, 2351); the random stream stays. TRUE: repair

None == 0
Fresh == [act |-> FALSE, rnd |-> 0, wk |-> 0, has_rnd |-> FALSE, has_wk |-> FALSE, owner |-> None]

VARIABLES
  local,      \* work.local: [act, rnd, wk, has_rnd, has_wk, owner]
  suspended,  \* work.suspended: formula -> its parked EvalLocal (Fresh: none)
  running,    \* the formula being evaluated, None between evaluations
  rnd, wk,    \* the running evaluation's random stream position and WEEKNUM state
  truth,      \* ghost: formula -> [rnd, wk] it really had when it was last parked
  status,     \* formula -> "new" | "parked" | "done"
  steps, waits, refusals,
  lost,       \* ghost: an evaluation resumed with a state other than the one it left
  foreign     \* ghost: an evaluation started on another formula's parked state

vars == <<local, suspended, running, rnd, wk, truth, status, steps, waits, refusals, lost, foreign>>

Init ==
  /\ local = Fresh /\ suspended = [n \in Nodes |-> Fresh] /\ running = None
  /\ rnd = 0 /\ wk = 0 /\ truth = [n \in Nodes |-> [rnd |-> 0, wk |-> 0]]
  /\ status = [n \in Nodes |-> "new"] /\ steps = [n \in Nodes |-> 0] /\ waits = [n \in Nodes |-> 0]
  /\ refusals = 0 /\ lost = FALSE /\ foreign = FALSE

\* process(node): park the EvalLocal of another formula, take this one's back, and start or
\* resume the evaluation from what the EvalLocal holds
Process(n) ==
  /\ running = None /\ status[n] # "done"
  /\ LET park == ParkOther /\ local.act /\ local.owner # n
         susp1 == IF park THEN [suspended EXCEPT ![local.owner] = local] ELSE suspended
         l1 == IF park THEN Fresh ELSE local
         l2 == IF susp1[n] # Fresh THEN susp1[n] ELSE l1
         resumed == l2.act
         r == IF RestoreRandom /\ l2.has_rnd THEN l2.rnd ELSE 0
         w == IF RestoreWeek /\ resumed /\ l2.has_wk THEN l2.wk ELSE 0 IN
     /\ suspended' = [susp1 EXCEPT ![n] = Fresh]
     /\ local' = [l2 EXCEPT !.act = FALSE, !.has_rnd = FALSE, !.owner = n,
                            !.has_wk = IF RestoreWeek /\ resumed THEN FALSE ELSE l2.has_wk]
     /\ rnd' = r /\ wk' = w
     \* it runs on another formula's state when it resumes that activation, or starts its own
     \* evaluation on a random stream another formula left in the EvalLocal
     /\ foreign' = (foreign \/ ((resumed \/ (RestoreRandom /\ l2.has_rnd)) /\ l2.owner # n /\ l2.owner # None))
     /\ lost' = (lost \/ (status[n] = "parked" /\ (r # truth[n].rnd \/ w # truth[n].wk)))
  /\ running' = n
  /\ UNCHANGED <<truth, status, steps, waits, refusals>>

\* the evaluation draws a random number, or a WEEKNUM call leaves a week start
Draw ==
  /\ running # None /\ steps[running] < MaxSteps
  /\ rnd' = rnd + 1 /\ steps' = [steps EXCEPT ![running] = @ + 1]
  /\ UNCHANGED <<local, suspended, running, wk, truth, status, waits, refusals, lost, foreign>>
Weeknum ==
  /\ running # None /\ steps[running] < MaxSteps
  /\ wk' = wk + 1 /\ steps' = [steps EXCEPT ![running] = @ + 1]
  /\ UNCHANGED <<local, suspended, running, rnd, truth, status, waits, refusals, lost, foreign>>

\* the evaluation waits (a pending producer, the budget, an async call): its state is parked
Park ==
  /\ running # None /\ waits[running] < MaxWaits
  /\ local' = [act |-> TRUE, rnd |-> rnd, wk |-> wk, has_rnd |-> TRUE, has_wk |-> TRUE, owner |-> running]
  /\ truth' = [truth EXCEPT ![running] = [rnd |-> rnd, wk |-> wk]]
  /\ status' = [status EXCEPT ![running] = "parked"]
  /\ waits' = [waits EXCEPT ![running] = @ + 1]
  /\ running' = None
  /\ UNCHANGED <<suspended, rnd, wk, steps, refusals, lost, foreign>>

\* apply(Attempt::Waits) for a concurrent scalar callback (recalc.rs:2347-2360): the formula
\* that just parked is refused; its activation is taken out of work.local
RefuseParked ==
  /\ running = None /\ local.act /\ refusals < MaxRefusals /\ refusals' = refusals + 1
  /\ status' = [status EXCEPT ![local.owner] = "done"]
  /\ local' = IF RefusalDropsAll THEN Fresh ELSE [local EXCEPT !.act = FALSE]
  /\ UNCHANGED <<suspended, running, rnd, wk, truth, steps, waits, lost, foreign>>

\* the evaluation completes
Complete ==
  /\ running # None
  /\ status' = [status EXCEPT ![running] = "done"] /\ running' = None
  /\ UNCHANGED <<local, suspended, rnd, wk, truth, steps, waits, refusals, lost, foreign>>

Next == Draw \/ Weeknum \/ Park \/ Complete \/ RefuseParked \/ \E n \in Nodes : Process(n)
Spec == Init /\ [][Next]_vars

--------------------------------------------------------------------------
\* P1: a resumed evaluation goes on with the state it was parked with.
ResumesWithWhatItLeft == ~lost
\* P2: an evaluation never runs on another formula's parked state, nor draws from another
\*     formula's random stream (random.rs: a formula's draws do not depend on evaluation order).
NeverOnAnothersState == ~foreign
==========================================================================
