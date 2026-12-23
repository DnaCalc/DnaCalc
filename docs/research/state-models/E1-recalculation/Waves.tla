------------------------------- MODULE Waves -------------------------------
(* One recalculation's scheduler, iteration off: crates/calc-engine/src/        *)
(* recalc.rs `next_node` (4331-4439), `apply` (2239-2367), `stage` (5145-5317),  *)
(* `defer` (4927-4987), `resume_cycle` (5094-5140), `keep` (4850), `next_wave`   *)
(* (4763-4837) and `RecalcWork::remaining` (1125).  What an evaluation gives is  *)
(* left open: it ends, waits for any formula this recalculation has still to     *)
(* evaluate, or yields at its budget; a spill anchor that ends may change its    *)
(* filled area and so put readers into the next wave.                            *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
  Nodes,        \* formula nodes, numbered in schedule order
  Dirty,        \* the nodes this recalculation admits (the first wave's order)
  Anchors,      \* nodes whose result may spill
  MaxWaves,     \* MAX_WAVES (32 in the code)
  MaxYields,    \* budget yields in the middle of a cell
  WakeWaiters,  \* TRUE: the code, stage() releases the nodes that waited (recalc.rs:5311)
  ClearWaitOnWake, \* TRUE: the code, a released waiter leaves `waits_on` (recalc.rs:5313)
  RequeueOnYield,  \* TRUE: the code, a suspended node goes to the front of `ready` (recalc.rs:2248)
  CapWaves,        \* TRUE: the code, past MAX_WAVES the roots are refused (recalc.rs:4781, 4820-4835)
  UnwaitMembers    \* TRUE: the code, resume_cycle takes the chain's formulas out of both wait tables
                   \* (recalc.rs:5104-5110); FALSE: keep -> stage then releases them as waiters

None == 0
VARIABLES
  order, next,   \* the wave's nodes and how many were taken
  ready,         \* nodes whose awaited node is evaluated, or that yielded
  waitsOn,       \* node -> the node it waits for
  waiting,       \* node -> the nodes waiting for it, in arrival order
  scheduled, evaluated, kept,
  rewave, waves,
  current,       \* the node next_node handed to process(), None between
  done,          \* next_node returned None: the step has nothing to run
  refused,       \* nodes refused because the waves did not settle
  evals,         \* ghost: node -> results staged for it in this wave
  wrongKeep,     \* ghost: a formula was kept as circular without being on or behind a cycle
  yields

vars == <<order, next, ready, waitsOn, waiting, scheduled, evaluated, kept, rewave, waves,
          current, done, refused, evals, wrongKeep, yields>>

SeqSet(s) == {s[i] : i \in 1..Len(s)}
RECURSIVE SortSeq(_)
SortSeq(S) == IF S = {} THEN <<>>
              ELSE LET m == CHOOSE x \in S : \A y \in S : x <= y IN <<m>> \o SortSeq(S \ {m})
Without(s, n) == SelectSeq(s, LAMBDA x : x # n)

Init ==
  /\ order = SortSeq(Dirty) /\ next = 0 /\ ready = <<>>
  /\ waitsOn = [n \in Nodes |-> None] /\ waiting = [n \in Nodes |-> <<>>]
  /\ scheduled = Dirty /\ evaluated = {} /\ kept = {}
  /\ rewave = {} /\ waves = 0 /\ current = None /\ done = FALSE /\ refused = {}
  /\ evals = [n \in Nodes |-> 0] /\ wrongKeep = FALSE /\ yields = MaxYields

Waiters == {n \in Nodes : waitsOn[n] # None}

\* stage(): the result is staged, the waiters are released to the back of `ready`
\* (given the state after any removal the caller made)
StageInto(n, w, q) ==
  /\ evaluated' = evaluated \cup {n}
  /\ evals' = [evals EXCEPT ![n] = IF @ < 3 THEN @ + 1 ELSE @]
  /\ IF WakeWaiters
       THEN /\ ready' = q \o w[n]
            /\ waiting' = [w EXCEPT ![n] = <<>>]
            /\ waitsOn' = [m \in Nodes |-> IF ClearWaitOnWake /\ m \in SeqSet(w[n]) THEN None ELSE waitsOn[m]]
       ELSE ready' = q /\ waiting' = w /\ UNCHANGED waitsOn

\* next_node, from the ready queue (recalc.rs:4391-4396)
TakeReady ==
  /\ current = None /\ ~done /\ ready # <<>>
  /\ current' = Head(ready) /\ ready' = Tail(ready)
  /\ UNCHANGED <<order, next, waitsOn, waiting, scheduled, evaluated, kept, rewave, waves, done,
                 refused, evals, wrongKeep, yields>>

\* next_node, from the order (recalc.rs:4397-4407)
TakeOrder ==
  /\ current = None /\ ~done /\ ready = <<>> /\ next < Len(order)
  /\ next' = next + 1
  /\ LET n == order[next + 1] IN
     current' = IF n \in evaluated \/ waitsOn[n] # None THEN None ELSE n
  /\ UNCHANGED <<order, ready, waitsOn, waiting, scheduled, evaluated, kept, rewave, waves, done,
                 refused, evals, wrongKeep, yields>>

\* an evaluation ended: Attempt::Done -> stage; an anchor may change its filled area, and then
\* its readers that are evaluated, or not calculated by this recalculation, go to the next wave
Done(R) ==
  /\ current # None
  /\ R \subseteq (IF current \in Anchors
                    THEN ((evaluated \cup {current}) \cup (Nodes \ scheduled)) \ {current} ELSE {})
  /\ rewave' = rewave \cup R
  /\ StageInto(current, waiting, ready)
  /\ current' = None
  /\ UNCHANGED <<order, next, scheduled, kept, waves, done, refused, wrongKeep, yields>>

\* the chain a new wait would close: node, on, the node `on` waits for, ... back to node
RECURSIVE Chain(_, _)
Chain(n, at) == IF at = n \/ at = None THEN {} ELSE {at} \cup Chain(n, waitsOn[at])
RECURSIVE Reaches(_, _, _)
Reaches(n, at, fuel) == IF at = n THEN TRUE ELSE IF at = None \/ fuel = 0 THEN FALSE
                        ELSE Reaches(n, waitsOn[at], fuel - 1)

\* an evaluation read a cell whose formula is still to be evaluated: Attempt::Waits -> defer
\* (R: a formula kept as circular may lose the area it filled, and then the readers of that area
\* go to the next wave, as after Done; found by a recorded run, dc-v3ikr.19)
Waits(on, R) ==
  /\ current # None /\ on # current /\ on \in scheduled /\ on \notin evaluated
  /\ IF Reaches(current, on, Cardinality(Nodes))
       THEN \* a cycle only the evaluations found: resume_cycle keeps every member (iteration off)
            LET members == {current} \cup Chain(current, on)
                w1 == [m \in Nodes |-> SelectSeq(waiting[m], LAMBDA x : x \notin members)] IN
            /\ R \subseteq (IF members \cap Anchors # {}
                              THEN (evaluated \cup members) \cup (Nodes \ scheduled) ELSE {})
            /\ rewave' = rewave \cup R
            /\ kept' = kept \cup members
            /\ evaluated' = evaluated \cup members
            /\ evals' = [m \in Nodes |-> IF m \in members /\ evals[m] < 3 THEN evals[m] + 1 ELSE evals[m]]
            \* keep -> stage for each member releases the nodes that waited for it
            /\ LET woken == {m \in Nodes \ members : waitsOn[m] \in members} IN
               IF WakeWaiters
                 THEN /\ ready' = ready \o SortSeq(woken \cup (IF UnwaitMembers THEN {} ELSE Chain(current, on)))
                      /\ waitsOn' = [m \in Nodes |-> IF m \in members \cup woken THEN None ELSE waitsOn[m]]
                      /\ waiting' = [m \in Nodes |-> IF m \in members THEN <<>> ELSE w1[m]]
                 ELSE /\ ready' = ready
                      /\ waitsOn' = [m \in Nodes |-> IF m \in members THEN None ELSE waitsOn[m]]
                      /\ waiting' = w1
       ELSE /\ R = {} /\ UNCHANGED rewave
            /\ waitsOn' = [waitsOn EXCEPT ![current] = on]
            /\ waiting' = [waiting EXCEPT ![on] = Append(@, current)]
            /\ UNCHANGED <<ready, evaluated, kept, evals>>
  /\ current' = None
  /\ UNCHANGED <<order, next, scheduled, waves, done, refused, wrongKeep, yields>>

\* the budget ended inside the cell: Attempt::Suspended, the node goes to the front of `ready`
Yield ==
  /\ current # None /\ yields > 0 /\ yields' = yields - 1
  /\ ready' = IF RequeueOnYield THEN <<current>> \o ready ELSE ready
  /\ current' = None
  /\ UNCHANGED <<order, next, waitsOn, waiting, scheduled, evaluated, kept, rewave, waves, done,
                 refused, evals, wrongKeep>>

\* next_node: nothing ready, the order is spent, yet some wait: each waits on one that waits
\* too, so they are kept as formulas on a circular reference (recalc.rs:4408-4428)
KeepStuck ==
  /\ current = None /\ ~done /\ ready = <<>> /\ next = Len(order) /\ Waiters # {}
  /\ wrongKeep' = (wrongKeep \/ \E n \in Waiters : waitsOn[n] \in evaluated)
  /\ kept' = kept \cup Waiters /\ evaluated' = evaluated \cup Waiters
  /\ evals' = [m \in Nodes |-> IF m \in Waiters /\ evals[m] < 3 THEN evals[m] + 1 ELSE evals[m]]
  /\ waitsOn' = [n \in Nodes |-> None] /\ waiting' = [n \in Nodes |-> <<>>]
  /\ UNCHANGED <<order, next, ready, scheduled, rewave, waves, current, done, refused, yields>>

\* next_wave (recalc.rs:4763-4837): the readers and their dirty closure are scheduled again,
\* or, past MAX_WAVES, refused
NextWave(extra) ==
  /\ current = None /\ ~done /\ ready = <<>> /\ next = Len(order) /\ Waiters = {} /\ rewave # {}
  /\ extra \subseteq Nodes                         \* the dirty closure of the roots
  \* (without the cap the count stops two past MAX_WAVES, to keep the mutated model finite)
  /\ waves' = IF ~CapWaves /\ waves > MaxWaves + 1 THEN waves ELSE waves + 1
  /\ IF CapWaves /\ waves + 1 > MaxWaves
       THEN /\ refused' = refused \cup rewave /\ evaluated' = evaluated \cup rewave
            /\ scheduled' = scheduled \cup rewave
            /\ evals' = [m \in Nodes |-> IF m \in rewave THEN 1 ELSE 0]
            /\ order' = <<>> /\ next' = 0
       ELSE LET wave == rewave \cup extra IN
            /\ order' = SortSeq(wave) /\ next' = 0
            /\ scheduled' = scheduled \cup wave /\ evaluated' = evaluated \ wave
            /\ evals' = [m \in Nodes |-> 0]
            /\ UNCHANGED refused
  /\ rewave' = {}
  /\ UNCHANGED <<ready, waitsOn, waiting, kept, current, done, wrongKeep, yields>>

\* next_node returns None: step() reports what remaining() says
Finish ==
  /\ current = None /\ ~done /\ ready = <<>> /\ next = Len(order) /\ Waiters = {} /\ rewave = {}
  /\ done' = TRUE
  /\ UNCHANGED <<order, next, ready, waitsOn, waiting, scheduled, evaluated, kept, rewave, waves,
                 current, refused, evals, wrongKeep, yields>>

Next == \/ TakeReady \/ TakeOrder \/ Yield \/ KeepStuck \/ Finish
        \/ \E R \in SUBSET Nodes : Done(R) \/ NextWave(R)
        \/ \E on \in Nodes, R \in SUBSET Nodes : Waits(on, R)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

--------------------------------------------------------------------------
\* P1: the two wait tables say the same thing, and no node both waits and is ready or evaluated.
WaitTablesAgree ==
  /\ \A n \in Nodes : waitsOn[n] # None <=> \E m \in Nodes : n \in SeqSet(waiting[m])
  /\ \A n, m \in Nodes : n \in SeqSet(waiting[m]) => waitsOn[n] = m
  /\ \A n \in Nodes : waitsOn[n] # None => (n \notin SeqSet(ready) /\ n \notin evaluated /\ n # current)
\* P2: a formula is evaluated to a result once in a wave.
OncePerWave == \A n \in Nodes : evals[n] <= 1
\* P3: nothing queued is already evaluated, and nothing is queued twice.
ReadyIsClean == /\ \A n \in SeqSet(ready) : n \in scheduled /\ n \notin evaluated
                /\ Len(ready) = Cardinality(SeqSet(ready))
\* P4: when the step has nothing left to run, every admitted formula has a result.
NothingLost == done => (scheduled \subseteq evaluated /\ Waiters = {} /\ ready = <<>> /\ rewave = {})
\* P5: a formula is kept as circular only when it is on, or waits behind, a cycle of waits.
KeptOnlyBehindACycle == ~wrongKeep
\* P6: the waves are bounded.
WavesBounded == waves <= MaxWaves + 1
\* P7 (liveness): the recalculation runs out of work.
Completes == <>done
==========================================================================
