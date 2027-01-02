--------------------------- MODULE EnterRows ---------------------------
(* Ctrl+Enter uses a relative reference to the count in the same row.
   Some destinations already show what the user types in the active cell.
   All counts in A start equal. Change one after saving and reopening.
   reads[r] is the row of A that C in row r uses. Zero means C is empty.
   The old formulas display =A<start>+@B:B. The new draft matches them
   exactly or has +0 appended. Only the A reference can change here. *)
EXTENDS Naturals
CONSTANT Reuse
VARIABLES picked, start, old, exact, stage, reads, change
vars == <<picked, start, old, exact, stage, reads, change>>
Rows == 1..4
InitialRefs == [r \in Rows |-> IF r \in old THEN start ELSE 0]
Filled == [r \in Rows |-> IF Reuse /\ exact /\ r \in old THEN start
                           ELSE IF r \in picked THEN r ELSE 0]
Init == /\ picked \in (SUBSET Rows) \ {{}}
        /\ start \in picked /\ picked # {start}
        /\ old \in SUBSET (picked \ {start}) /\ exact \in BOOLEAN
        /\ stage=0 /\ reads=InitialRefs /\ change=0
(* 0: enter, 1: Undo, 2: Redo, 3: save and reopen, 4: change a count.
   Reopening is expected to preserve the references. The replay checks it. *)
Next == /\ stage<5 /\ stage'=stage+1
        /\ reads'=CASE stage=1 -> InitialRefs [] stage \in {0,2} -> Filled [] OTHER -> reads
        /\ IF stage=4 THEN change' \in picked ELSE change'=change
        /\ UNCHANGED <<picked,start,old,exact>>
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
EachRow == stage \notin {1,3,4,5} \/ \A r \in picked : reads[r]=r
OnlyOne == stage # 5 \/ {r \in picked : reads[r]=change}={change}
NoMiss == stage # 5 \/ reads[change]=change
Done == <>(stage=5)
=============================================================================
