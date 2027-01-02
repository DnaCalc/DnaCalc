--------------------------- MODULE ReleasedRows ---------------------------
(* Open a four-row spill. After it shrinks to two rows and settles, enter
   97 or =97 below it. An edit changes the first count, not the height.
   Each turn permits 64 units. Besides n simple readers, the spill and
   sum together took OtherWork units: 2 for SEQUENCE or 4 for the tested
   FILTER. These are measurements for these sheets, not a general cost. *)
EXTENDS Naturals
CONSTANTS Protect, OtherWork
VARIABLES n, row, formula, stage, previous, turns, saved
vars == <<n,row,formula,stage,previous,turns,saved>>
Init == /\ n \in {62,63,126,127,188,189,190,191} /\ row \in 3..5 /\ formula \in BOOLEAN
        /\ stage="entered" /\ previous="none" /\ turns=0 /\ saved=0
Checkpoint == /\ stage="entered" /\ previous="none" /\ previous'="saved"
              /\ saved'=2 /\ UNCHANGED <<n,row,formula,stage,turns>>
Reopen == /\ stage="entered" /\ previous="saved" /\ previous'="reopened"
          /\ UNCHANGED <<n,row,formula,stage,turns,saved>>
Edit == /\ stage="entered" /\ stage'="changed" /\ turns'=1
        /\ UNCHANGED <<n,row,formula,previous,saved>>
Wait == /\ stage="changed" /\ turns<4 /\ turns'=turns+1
        /\ UNCHANGED <<n,row,formula,stage,previous,saved>>
Ready == turns*64>=n+OtherWork
Base == IF previous="reopened" THEN 2 ELSE 4
Save == /\ stage="changed" /\ stage'="written"
        /\ saved'=IF Ready THEN 2 ELSE IF Protect THEN 1 ELSE Base
        /\ UNCHANGED <<n,row,formula,previous,turns>>
Spec == Init /\ [][Checkpoint \/ Reopen \/ Edit \/ Wait \/ Save]_vars
             /\ WF_vars(Checkpoint \/ Reopen \/ Edit \/ Wait \/ Save)
Done == <>(stage="written")
Overlap == stage="written" /\ row<=saved
Opens == ~(Overlap /\ formula)
KeepsInput == ~(Overlap /\ ~formula)
SafeAgain == previous="saved" => ~Overlap
AfterReopen == previous="reopened" => ~Overlap
AfterCompletion == Ready => ~Overlap
===========================================================================
