----------------------------- MODULE ArrayHandoff -----------------------------
(* Extend the question in E1/Levels to a cut at an array formula. A source
   (1) sets the height of a spill (2). A reader (3) and its dependent (4)
   follow. A dynamic edge can point in either direction in schedule order.
   A value here is its input revision, not the number displayed in the cell.
   One level per scalar run. A worker reads the view at the run's start;
   the owner replays unfinished attempts, including those woken by staging. *)
EXTENDS Naturals, FiniteSets, Sequences
CONSTANT Fault
Nodes == 1..4
Array == 2
Orders == {o \in [Nodes -> Nodes] : {o[i] : i \in Nodes} = Nodes}
Empty == [i \in Nodes |-> 0]
VARIABLES order, finite, rev, at, pool, attempts, staged, waiting, ready, status, interrupt
vars == <<order, finite, rev, at, pool, attempts, staged, waiting, ready, status, interrupt>>

Init == /\ order \in Orders /\ rev = 1 /\ at = 1 /\ finite \in BOOLEAN /\ pool = ~finite
        /\ attempts = Empty /\ staged = Empty /\ waiting = {} /\ ready = <<>>
        /\ status = "active" /\ interrupt = "none"

Input(n) == IF n = 1 THEN rev ELSE staged[n - 1]
\* Speculate up to, but never across, the array. 0 = untried, 3 = unfinished.
Run == {i \in at..4 : \A j \in at..i : order[j] # Array}
Untried == {order[i] : i \in Run} \ {n \in Nodes : attempts[n] # 0}
Worker == /\ pool /\ ready = <<>> /\ \E n \in Untried :
             attempts' = [attempts EXCEPT ![n] = IF Input(n) = 0 THEN 3 ELSE Input(n)]
          /\ UNCHANGED <<at, pool, staged, waiting, ready, status>>

Process(n, tail) ==
  LET v == IF attempts[n] \in 1..2 THEN attempts[n] ELSE Input(n) IN
  IF v = 0 THEN /\ waiting' = waiting \cup {n} /\ ready' = tail /\ UNCHANGED staged
  ELSE /\ staged' = [staged EXCEPT ![n] = v]
       /\ ready' = IF n + 1 \in waiting /\ Fault # "lost-wake"
                   THEN Append(tail, n + 1) ELSE tail
       /\ waiting' = waiting \ {n + 1}

Drain == /\ ready # <<>> /\ Process(Head(ready), Tail(ready))
         /\ UNCHANGED <<at, pool, attempts, status>>

Owner == /\ ready = <<>> /\ at \in Nodes /\ (~pool \/ Untried = {})
         /\ LET n == order[at] IN
            LET blocked == pool /\ n = Array /\ Input(n) = 0 IN
            /\ Process(n, ready)
            /\ at' = IF blocked /\ Fault = "skip-next" THEN at + 2 ELSE at + 1
            /\ pool' = (pool /\ ~blocked)
         /\ UNCHANGED <<attempts, status>>

Finish == /\ ready = <<>> /\ at > 4 /\ waiting = {} /\ status' = "done"
          /\ UNCHANGED <<at, pool, attempts, staged, waiting, ready>>

\* User input between finite steps only. The unlimited parallel dispatch
\* cannot be interrupted inside the scope joining the workers.
Interrupt == /\ finite /\ interrupt = "none" /\ at > 1
             /\ interrupt' \in {"cancel", "edit"}
             /\ status' = IF interrupt' = "cancel" THEN "paused" ELSE "active"
             /\ rev' = IF interrupt' = "edit" THEN 2 ELSE rev
             /\ at' = 1 /\ attempts' = Empty /\ ready' = <<>> /\ waiting' = {}
             /\ staged' = IF Fault = "reuse" THEN staged ELSE Empty
             /\ UNCHANGED <<pool, order>>

Resume == /\ status = "paused" /\ Fault # "no-restart" /\ status' = "active"
          /\ UNCHANGED <<order, rev, at, pool, attempts, staged, waiting, ready, interrupt>>
Next == /\ UNCHANGED finite
        /\ Resume \/ (status = "active" /\
             (Interrupt \/ ((Worker \/ Drain \/ Owner \/ Finish) /\ UNCHANGED <<order, rev, interrupt>>)))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Fresh == \A n \in Nodes : staged[n] = 0 \/ staged[n] = rev
Complete == status = "done" => \A n \in Nodes : staged[n] = rev
Ends == <>(status = "done")
=============================================================================
