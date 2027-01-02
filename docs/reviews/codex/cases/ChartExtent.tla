---------------------------- MODULE ChartExtent ----------------------------
(* A1 = SEQUENCE(B1,1,B1). The chart always reads A1:A3. The count n
   uniquely identifies the points n through 2*n-1 and the trailing blanks.
   An action is a different count or 0 for save and reopen. Do not save
   twice without an edit. A new chart has no previous extent or cache. *)
EXTENDS Naturals, Sequences
CONSTANT UseCurrentExtent
VARIABLES actions, n, extent, cache
vars == <<actions, n, extent, cache>>
Init == /\ actions = <<>> /\ n = 3 /\ extent = 0 /\ cache = 0

Change(k) == /\ k # n /\ n' = k /\ actions' = Append(actions, k)
             /\ UNCHANGED <<extent, cache>>

(* When B1 is back to its opening value, nothing in the file needs a
   rewrite. Otherwise, with the original definition, a blank inside the
   old spill makes the whole series unknown. Both keep the old points. *)
Open == /\ IF actions = <<>> THEN TRUE ELSE actions[Len(actions)] # 0
        /\ cache' = IF n = extent \/ (~UseCurrentExtent /\ n < extent) THEN cache ELSE n
        /\ extent' = n /\ UNCHANGED n /\ actions' = Append(actions, 0)

Next == Len(actions) < 7 /\ (Open \/ (\E k \in 1..3 : Change(k)))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Agrees == cache = extent
Ends == <>(Len(actions) = 7)
=============================================================================
