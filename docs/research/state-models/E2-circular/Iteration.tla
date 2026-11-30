------------------------------ MODULE Iteration ------------------------------
(* Iterative calculation of a circular reference: crates/calc-engine/src/        *)
(* recalc.rs `next_pass` (4655-4731: the sweep count, the largest change, the    *)
(* strict comparison with MaxChange, the next pass), `change_between` (4739),    *)
(* `next_node` (4430-4432), `RecalcWork::remaining` (1125-1132: a pending        *)
(* stopping decision is work), `step` (2110-2120), `finish` (2996), `stage`      *)
(* (5268-5276: iterates and pass_start).  Module doc lines 51-70; bead dc-y2o.   *)
(* A1 and B1 read each other; D1 reads B1 (a downstream reader counts for the    *)
(* stopping rule).  Evaluation order A1, B1, D1.                                 *)
EXTENDS Naturals

CONSTANTS
  Grow,          \* TRUE: A1 = B1 + 1, B1 = A1 + 1.  FALSE: A1 = (B1 + 1) \div 2, B1 = A1
  Seed,          \* the value B1 holds before the recalculation (A1 and D1 hold 0)
  MaxIter,       \* IterationSettings::max_iterations
  MaxChange,     \* IterationSettings::max_change
  Strict,        \* TRUE: the code, stop when the largest change is strictly below MaxChange
  DecisionIsWork, \* TRUE: the code, remaining() counts a stopping decision not yet taken
  NoEarlyPublish, \* TRUE: the code, publish_ready installs nothing while a cycle stands (2793-2794)
  StopAtMax       \* TRUE: the code, the sweeps stop at MaxIterations (recalc.rs:4683)

Order == <<"A", "B", "D">>
VARIABLES
  val,        \* what the recalculation holds for each formula (iterates and staged results)
  start,      \* pass_start: the values when the current sweep began
  next,       \* how many of the order are evaluated in this sweep
  passes, complete,
  published,  \* the engine state's values
  finished

vars == <<val, start, next, passes, complete, published, finished>>
Seeds == [n \in {"A", "B", "D"} |-> IF n = "B" THEN Seed ELSE 0]

Init == /\ val = Seeds /\ start = Seeds /\ next = 0 /\ passes = 0 /\ complete = FALSE
        /\ published = Seeds /\ finished = FALSE

F(n, v) == IF n = "A" THEN (IF Grow THEN v["B"] + 1 ELSE (v["B"] + 1) \div 2)
           ELSE IF n = "B" THEN (IF Grow THEN v["A"] + 1 ELSE v["A"])
           ELSE v["B"]
Abs(x, y) == IF x >= y THEN x - y ELSE y - x
Max3(x, y, z) == IF x >= y /\ x >= z THEN x ELSE IF y >= z THEN y ELSE z
Change(a, b) == Max3(Abs(a["A"], b["A"]), Abs(a["B"], b["B"]), Abs(a["D"], b["D"]))
Stop(k, change) == (StopAtMax /\ k >= MaxIter) \/ (IF Strict THEN change < MaxChange ELSE change <= MaxChange)

\* one formula of the sweep is evaluated: a formula on the cycle reads what the others hold now
Eval ==
  /\ ~finished /\ next < 3
  /\ val' = [val EXCEPT ![Order[next + 1]] = F(Order[next + 1], val)]
  /\ next' = next + 1
  /\ UNCHANGED <<start, passes, complete, published, finished>>

\* next_pass: the sweep is over; stop, or begin the next one
EndSweep ==
  /\ ~finished /\ next = 3 /\ ~complete
  \* (without the stop the count halts one past MaxIter, to keep the mutated model finite)
  /\ passes' = IF ~StopAtMax /\ passes > MaxIter THEN passes ELSE passes + 1
  /\ IF Stop(passes + 1, Change(start, val))
       THEN complete' = TRUE /\ UNCHANGED <<start, next>>
       ELSE start' = val /\ next' = 0 /\ UNCHANGED complete
  /\ UNCHANGED <<val, published, finished>>

\* the step's budget ends here: step() reports Complete when remaining() is 0, and the host
\* then calls finish(), which publishes what is staged
Remaining == (3 - next) + (IF DecisionIsWork /\ ~complete THEN 1 ELSE 0)
YieldAndMaybeFinish ==
  /\ ~finished /\ Remaining = 0
  /\ published' = val /\ finished' = TRUE
  /\ UNCHANGED <<val, start, next, passes, complete>>

\* publish_ready between two steps
EarlyPublish ==
  /\ ~NoEarlyPublish /\ ~finished /\ next = 3 /\ published # val
  /\ published' = val
  /\ UNCHANGED <<val, start, next, passes, complete, finished>>

Next == Eval \/ EndSweep \/ YieldAndMaybeFinish \/ EarlyPublish
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

--------------------------------------------------------------------------
\* what the rule gives when nothing interrupts it
RECURSIVE RunStrict(_, _)
RunStrict(v, k) ==
  LET a == [v EXCEPT !["A"] = F("A", v)]
      b == [a EXCEPT !["B"] = F("B", a)]
      d == [b EXCEPT !["D"] = F("D", b)] IN
  IF k + 1 >= MaxIter \/ Change(v, d) < MaxChange THEN d ELSE RunStrict(d, k + 1)

\* P1: wherever the steps' budgets end, what is published is the result of the whole iteration:
\*     sweeps until the largest change is strictly below MaxChange or MaxIter sweeps ran.
PublishedIsTheWholeIteration == finished => published = RunStrict(Seeds, 0)
\* P2: no more sweeps than MaxIter.
SweepsBounded == passes <= MaxIter
\* P3: the iterating values stay private until the recalculation finishes.
PrivateUntilFinished == ~finished => published = Seeds
\* P4 (liveness): the iteration ends.
Finishes == <>finished
==========================================================================
