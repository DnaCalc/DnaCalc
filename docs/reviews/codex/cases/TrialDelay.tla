---------------------------- MODULE TrialDelay ----------------------------
(* Manual, two linked what-if tables, both calculated before the edits.
   G1 reads D2 in the first table. H1 = A2 + A4 + Birds never reads D2.
   G2:H2 form one trial with the same 11 that A2 already contains.
   Unlike E3/DataTable, the question is whether the trial runs at all.

   1 toggles A3 (only G is reached, via D2), 2 toggles A4, 3 changes
   Birds in Name Manager. Keep the order for replay on the worksheet. *)
EXTENDS Naturals, Sequences
CONSTANT RegisterNames
VARIABLES edits, cell, birds, behind, direct, presses, trial
vars == <<edits, cell, birds, behind, direct, presses, trial>>

Init == /\ edits = <<>> /\ cell = 0 /\ birds = 19 /\ trial = 30
        /\ behind = FALSE /\ direct = FALSE /\ presses = 0

\* state.rs: rebind_names removes H1's input edges, including A4, until
\* calculation binds it again. G1 does not read Birds and stays bound.
Bound == ~ (\E i \in DOMAIN edits : edits[i] = 3)

\* edit.rs: behind_another sees cell edits but not a changed name.
\* table_waits.rs: wait_behind gives a direct path priority in either order.
Edit == /\ presses = 0 /\ Len(edits) < 4
        /\ \E op \in 1..3 :
            /\ edits' = Append(edits, op)
            /\ cell' = IF op = 2 THEN 13 - cell ELSE cell
            /\ birds' = IF op = 3 THEN (IF birds = 19 THEN 47 ELSE 19) ELSE birds
            /\ direct' = (direct \/ (Bound /\ op = 2) \/ (RegisterNames /\ op = 3))
            /\ behind' = ((behind \/ op = 1) /\ ~direct')
        /\ UNCHANGED <<presses, trial>>

Formula == 11 + cell + birds
\* settle: a postponed table is due on the next Calculate.
F9 == /\ edits # <<>> /\ presses < 2 /\ presses' = presses + 1
      /\ trial' = IF behind THEN trial ELSE Formula
      /\ behind' = FALSE /\ direct' = FALSE
      /\ UNCHANGED <<edits, cell, birds>>

Next == Edit \/ F9
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
First == presses = 1 => trial = Formula
Second == presses = 2 => trial = Formula
Ends == <>(presses = 2)
===========================================================================
