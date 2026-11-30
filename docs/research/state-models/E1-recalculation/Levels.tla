-------------------------------- MODULE Levels --------------------------------
(* The parallel first wave: crates/calc-engine/src/recalc.rs `mod parallel`      *)
(* (2424-2775).  A level's formulas are evaluated on several threads against     *)
(* what earlier levels staged (`evaluate_level` 2704: `EvalShared`, which no     *)
(* thread writes while the level runs); the owner then stages the finished       *)
(* attempts in the order's order and evaluates every other formula again in its  *)
(* place (`run_level` 2668-2681), then the formulas released from waiting        *)
(* (`drain` 2688).  A read of a formula still to be evaluated does not finish    *)
(* (`Attempt::Waits`).  One level of three formulas; each may read one other     *)
(* formula of the level through a reference no edge of the graph knows.          *)
EXTENDS Naturals, FiniteSets, Sequences

CONSTANTS
  Nodes,         \* the level's formulas, numbered in the order
  PendingRule,   \* TRUE: the code, a worker's read of a formula not yet staged does not finish
  RedoUnfinished, \* TRUE: the code, the owner evaluates an unfinished attempt again in its place
  DrainRuns,      \* TRUE: the code, the formulas released from waiting are evaluated (2688-2699)
  LeaveWaiters    \* TRUE: the code, the level ends with formulas still waiting on each other; they are
                  \* left to next_node (4408-4428).  FALSE: the level goes on until nothing waits

None == 0
Old == 100       \* every formula's published value before this recalculation
VARIABLES
  reads,     \* formula -> the formula of the level it reads dynamically (None: none)
  attempt,   \* formula -> "none" | "done" | "unfinished": what its worker gave
  seen,      \* formula -> the value of its input its worker attempt saw (0: nothing read)
  staged,    \* formula -> its staged value: 0 none, else 1 + the value of what it read, or 1
  val,       \* formula -> the input value its staged result was computed from (0: none read)
  at,        \* the owner's position in the level while staging
  waitsOn, ready, phase

vars == <<reads, attempt, seen, staged, val, at, waitsOn, ready, phase>>
N == Cardinality(Nodes)

Init ==
  /\ reads \in {r \in [Nodes -> Nodes \cup {None}] : \A n \in Nodes : r[n] # n}
  /\ attempt = [n \in Nodes |-> "none"] /\ seen = [n \in Nodes |-> 0]
  /\ staged = [n \in Nodes |-> 0] /\ val = [n \in Nodes |-> 0]
  /\ at = 0 /\ waitsOn = [n \in Nodes |-> None] /\ ready = <<>> /\ phase = "workers"

\* a worker evaluates one formula against the view of the level's start: nothing of the level
\* is staged, so a read of a formula of the level meets a pending producer
Worker(n) ==
  /\ phase = "workers" /\ attempt[n] = "none"
  /\ IF reads[n] = None THEN attempt' = [attempt EXCEPT ![n] = "done"] /\ UNCHANGED seen
     ELSE IF PendingRule THEN attempt' = [attempt EXCEPT ![n] = "unfinished"] /\ UNCHANGED seen
     ELSE attempt' = [attempt EXCEPT ![n] = "done"] /\ seen' = [seen EXCEPT ![n] = Old]
  /\ UNCHANGED <<reads, staged, val, at, waitsOn, ready, phase>>

WorkersDone ==
  /\ phase = "workers" /\ \A n \in Nodes : attempt[n] # "none"
  /\ phase' = "owner" /\ UNCHANGED <<reads, attempt, seen, staged, val, at, waitsOn, ready>>

\* stage(): the value is staged and the formulas that waited for it are queued
Stage(n, input) ==
  /\ staged' = [staged EXCEPT ![n] = 1] /\ val' = [val EXCEPT ![n] = input]
  /\ ready' = ready \o SelectSeq(<<1, 2, 3>>, LAMBDA m : m \in Nodes /\ waitsOn[m] = n)
  /\ waitsOn' = [m \in Nodes |-> IF waitsOn[m] = n THEN None ELSE waitsOn[m]]

\* process() on the owner: evaluate against everything staged so far; wait for a formula of
\* the level that is not staged yet
Process(n) ==
  IF reads[n] = None THEN Stage(n, 0)
  ELSE IF staged[reads[n]] # 0 THEN Stage(n, reads[n] + 200)       \* its new, staged value
  ELSE /\ waitsOn' = [waitsOn EXCEPT ![n] = reads[n]] /\ UNCHANGED <<staged, val, ready>>

\* the owner takes the level's attempts in the order
OwnerNext ==
  /\ phase = "owner" /\ at < N /\ at' = at + 1
  /\ IF attempt[at + 1] = "done" THEN Stage(at + 1, seen[at + 1])
     ELSE IF RedoUnfinished THEN Process(at + 1)
     ELSE Stage(at + 1, Old)
  /\ UNCHANGED <<reads, attempt, seen, phase>>

\* drain(): the formulas released from waiting
Drain ==
  /\ phase = "owner" /\ at = N /\ ready # <<>> /\ DrainRuns
  /\ LET n == Head(ready) IN
     IF reads[n] # None /\ staged[reads[n]] = 0
       THEN /\ waitsOn' = [waitsOn EXCEPT ![n] = reads[n]] /\ ready' = Tail(ready)
            /\ UNCHANGED <<staged, val>>
       ELSE /\ staged' = [staged EXCEPT ![n] = 1]
            /\ val' = [val EXCEPT ![n] = IF reads[n] = None THEN 0 ELSE reads[n] + 200]
            /\ ready' = Tail(ready) \o SelectSeq(<<1, 2, 3>>, LAMBDA m : m \in Nodes /\ waitsOn[m] = n)
            /\ waitsOn' = [m \in Nodes |-> IF waitsOn[m] = n THEN None ELSE waitsOn[m]]
  /\ UNCHANGED <<reads, attempt, seen, at, phase>>

\* what is left waits on formulas that wait: the one-thread route keeps them as circular
Finish ==
  /\ phase = "owner" /\ at = N /\ (ready = <<>> \/ ~DrainRuns) /\ phase' = "done"
  /\ (LeaveWaiters \/ \A n \in Nodes : waitsOn[n] = None)
  /\ UNCHANGED <<reads, attempt, seen, staged, val, at, waitsOn, ready>>

Next == WorkersDone \/ OwnerNext \/ Drain \/ Finish \/ \E n \in Nodes : Worker(n)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

--------------------------------------------------------------------------
\* P1: every staged result was computed from the staged (final) value of what it read, never
\*     from the value published before this recalculation.
ReadsTheNewValue == \A n \in Nodes : (staged[n] # 0 /\ reads[n] # None) => val[n] = reads[n] + 200
\* P2: at the end a formula has a result unless it waits on a cycle of waits.
OnlyCyclesWait == phase = "done" => \A n \in Nodes : staged[n] = 0 => waitsOn[n] # None
\* P3 (liveness): the level ends.
Ends == <>(phase = "done")
==========================================================================
