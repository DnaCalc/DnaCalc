------------------------------ MODULE NameSave ------------------------------
(* A1=11, A2=29, C1=7, Birds refers to A1, and n copies of =Birds have
   saved results of 11. In Automatic the edit gives this group one turn.
   Current results become available together at the end of calculation.
   saved is 0 before saving, 1 for absent results, or the stored count. *)
EXTENDS Naturals
CONSTANT DropMissing
VARIABLES n, edit, turns, stopped, saved
vars == <<n, edit, turns, stopped, saved>>

Init == /\ n \in {63,64,65,127,128,129,192,193}
        /\ edit = "none" /\ turns = 0 /\ stopped = FALSE /\ saved = 0

(* In cell, change A1 to 29. Otherwise redirect Birds to A2. Before that
   name edit either leave C1 alone, change it to 13, or put 7 back too. *)
Change == /\ edit = "none" /\ edit' \in {"cell","name","extra","restore"}
          /\ turns' = 1 /\ UNCHANGED <<n, stopped, saved>>
Ready == 64 * turns >= n
Work == /\ edit # "none" /\ ~Ready /\ ~stopped
        /\ (\/ /\ turns' = turns + 1 /\ stopped' = FALSE
            \/ /\ UNCHANGED turns /\ stopped' = TRUE)
        /\ UNCHANGED <<n, edit, saved>>

(* The name is written to workbook.xml. If no sheet input changed and
   no supplied result differs, the original sheet is copied unchanged.
   DropMissing also rewrites when an opening result must be omitted. *)
Save == /\ edit # "none"
        /\ saved' = IF Ready THEN 29
                    ELSE IF DropMissing \/ edit \in {"cell","extra"} THEN 1
                    ELSE 11
        /\ UNCHANGED <<n, edit, turns, stopped>>

Next == saved = 0 /\ (Change \/ Work \/ Save)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Current == saved \in {0, 1, 29}
Ends == <>(saved # 0)
=============================================================================
