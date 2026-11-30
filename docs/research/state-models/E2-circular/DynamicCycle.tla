----------------------------- MODULE DynamicCycle -----------------------------
(* A circular reference only the evaluations find (INDIRECTs naming each other), *)
(* with iterative calculation on: crates/calc-engine/src/recalc.rs `defer`       *)
(* (4956-4987: a wait that would close a chain of waits), `resume_cycle`         *)
(* (5104-5133: the chain's formulas join the cycle and are queued again),        *)
(* `next_node` (4408-4428: every remaining formula waits, so they join the       *)
(* cycle), `add_cyclic` (1163), `next_pass` (4655) and `remaining` (1125).       *)
(* An evaluation ends, or waits for a formula still to be evaluated that is not  *)
(* on the cycle (one on the cycle is read at its iterate, without a wait).       *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
  Nodes,       \* the admitted formulas, numbered in schedule order
  MaxIter,     \* sweeps
  MaxWaits,    \* waits in the whole recalculation (the evaluations' choices are open)
  Requeue,     \* TRUE: the code, resume_cycle queues the chain's unevaluated formulas (5129-5133)
  ClearWaitOnWake, \* TRUE: the code, a released waiter leaves `waits_on` (recalc.rs:5313)
  StopAtMax    \* TRUE: the code, the sweeps stop at MaxIterations (recalc.rs:4683)

None == 0
VARIABLES
  next,       \* how many of the order were taken in this sweep
  ready, waitsOn, evaluated, cyclic,
  current, passes, complete, done,
  evals,      \* ghost: formula -> results staged for it in this sweep
  waitsLeft

vars == <<next, ready, waitsOn, evaluated, cyclic, current, passes, complete, done, evals, waitsLeft>>
N == Cardinality(Nodes)
SeqSet(s) == {s[i] : i \in 1..Len(s)}
RECURSIVE SortSeq(_)
SortSeq(S) == IF S = {} THEN <<>>
              ELSE LET m == CHOOSE x \in S : \A y \in S : x <= y IN <<m>> \o SortSeq(S \ {m})
Waiters == {n \in Nodes : waitsOn[n] # None}

Init ==
  /\ next = 0 /\ ready = <<>> /\ waitsOn = [n \in Nodes |-> None] /\ evaluated = {} /\ cyclic = {}
  /\ current = None /\ passes = 0 /\ complete = FALSE /\ done = FALSE
  /\ evals = [n \in Nodes |-> 0] /\ waitsLeft = MaxWaits

TakeReady ==
  /\ current = None /\ ~done /\ ready # <<>>
  /\ current' = Head(ready) /\ ready' = Tail(ready)
  /\ UNCHANGED <<next, waitsOn, evaluated, cyclic, passes, complete, done, evals, waitsLeft>>

TakeOrder ==
  /\ current = None /\ ~done /\ ready = <<>> /\ next < N
  /\ next' = next + 1
  /\ current' = IF (next + 1) \in evaluated \/ waitsOn[next + 1] # None THEN None ELSE next + 1
  /\ UNCHANGED <<ready, waitsOn, evaluated, cyclic, passes, complete, done, evals, waitsLeft>>

\* Attempt::Done -> stage: the result is staged and the formulas that waited for it are queued
Done ==
  /\ current # None
  /\ evaluated' = evaluated \cup {current}
  /\ evals' = [evals EXCEPT ![current] = IF @ < 3 THEN @ + 1 ELSE @]
  /\ ready' = ready \o SortSeq({m \in Nodes : waitsOn[m] = current})
  /\ waitsOn' = [m \in Nodes |-> IF ClearWaitOnWake /\ waitsOn[m] = current THEN None ELSE waitsOn[m]]
  /\ current' = None
  /\ UNCHANGED <<next, cyclic, passes, complete, done, waitsLeft>>

RECURSIVE Chain(_, _)
Chain(n, at) == IF at = n \/ at = None THEN {} ELSE {at} \cup Chain(n, waitsOn[at])
RECURSIVE Reaches(_, _, _)
Reaches(n, at, fuel) == IF at = n THEN TRUE ELSE IF at = None \/ fuel = 0 THEN FALSE
                        ELSE Reaches(n, waitsOn[at], fuel - 1)

\* Attempt::Waits -> defer.  A wait that closes a chain of waits is a cycle: resume_cycle
Waits(on) ==
  /\ current # None /\ waitsLeft > 0 /\ waitsLeft' = waitsLeft - 1
  /\ on # current /\ on \notin evaluated /\ on \notin cyclic
  /\ IF Reaches(current, on, N)
       THEN LET members == {current} \cup Chain(current, on) IN
            /\ cyclic' = cyclic \cup members
            /\ waitsOn' = [m \in Nodes |-> IF m \in members THEN None ELSE waitsOn[m]]
            /\ ready' = IF Requeue
                          THEN ready \o SortSeq({m \in members : m \notin evaluated /\ m \notin SeqSet(ready)})
                          ELSE ready
       ELSE /\ waitsOn' = [waitsOn EXCEPT ![current] = on]
            /\ UNCHANGED <<ready, cyclic>>
  /\ current' = None
  /\ UNCHANGED <<next, evaluated, passes, complete, done, evals>>

\* next_node: the order is spent and every remaining formula waits on one that waits: they
\* join the cycle and are queued (recalc.rs:4418-4422)
AllStuck ==
  /\ current = None /\ ~done /\ ready = <<>> /\ next = N /\ Waiters # {}
  /\ cyclic' = cyclic \cup Waiters /\ ready' = SortSeq(Waiters)
  /\ waitsOn' = [n \in Nodes |-> None]
  /\ UNCHANGED <<next, evaluated, current, passes, complete, done, evals, waitsLeft>>

\* next_pass: the sweep is over; with a cycle, sweep again until MaxIter (the values are not
\* modelled, so no sweep converges early)
EndSweep ==
  /\ current = None /\ ~done /\ ready = <<>> /\ next = N /\ Waiters = {} /\ cyclic # {} /\ ~complete
  \* (without the stop the count halts one past MaxIter, to keep the mutated model finite)
  /\ passes' = IF ~StopAtMax /\ passes > MaxIter THEN passes ELSE passes + 1
  /\ IF StopAtMax /\ passes + 1 >= MaxIter
       THEN complete' = TRUE /\ UNCHANGED <<next, evaluated, evals>>
       ELSE next' = 0 /\ evaluated' = {} /\ evals' = [n \in Nodes |-> 0] /\ UNCHANGED complete
  /\ UNCHANGED <<ready, waitsOn, cyclic, current, done, waitsLeft>>

Finish ==
  /\ current = None /\ ~done /\ ready = <<>> /\ next = N /\ Waiters = {} /\ (cyclic = {} \/ complete)
  /\ done' = TRUE
  /\ UNCHANGED <<next, ready, waitsOn, evaluated, cyclic, current, passes, complete, evals, waitsLeft>>

Next == TakeReady \/ TakeOrder \/ Done \/ AllStuck \/ EndSweep \/ Finish \/ \E on \in Nodes : Waits(on)
Spec == Init /\ [][Next]_vars /\ WF_vars(TakeReady) /\ WF_vars(TakeOrder) /\ WF_vars(Done)
        /\ WF_vars(AllStuck) /\ WF_vars(EndSweep) /\ WF_vars(Finish)

--------------------------------------------------------------------------
\* P1: when the recalculation has nothing left to run, every formula has a result.
NothingLost == done => evaluated = Nodes
\* P2: one result per formula per sweep.
OncePerSweep == \A n \in Nodes : evals[n] <= 1
\* P3: nothing is queued twice, nor queued while it waits or after its result.
ReadyIsClean == /\ Len(ready) = Cardinality(SeqSet(ready))
                /\ \A n \in SeqSet(ready) : n \notin evaluated /\ waitsOn[n] = None
\* P4: sweeps are bounded by MaxIter.
SweepsBounded == passes <= MaxIter
\* P5 (liveness): the recalculation ends.
Ends == <>done
==========================================================================
