-------------------------- MODULE BlockedSave --------------------------
(* An array has already filled n cells. Its file originally had fewer,
   the same or more, or there is no earlier file. Put an entry in row n
   or just below it. What does the next Save say the array owns?
   Model the interval before publication, not the time it lasts. *)
EXTENDS Naturals
CONSTANT Protect
VARIABLES n, original, row, formula, phase, extent, written
vars == <<n,original,row,formula,phase,extent,written>>
Init == /\ n \in {3,4,8,16,32,64,128} /\ original \in {0,2,n,n+1}
        /\ row \in {n,n+1} /\ formula \in BOOLEAN
        /\ phase="pending" /\ extent=n /\ written=0
Publish == /\ phase="pending" /\ phase'="done"
           /\ extent'=(IF row<=n THEN 1 ELSE n) /\ UNCHANGED written
Stop == /\ phase="pending" /\ phase'="cancelled" /\ UNCHANGED <<extent,written>>
Save == /\ UNCHANGED <<phase,extent>>
        /\ written'=IF Protect /\ row<=extent THEN 1 ELSE extent
Next == /\ written=0 /\ UNCHANGED <<n,original,row,formula>>
        /\ (Publish \/ Stop \/ Save)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Opens == formula => written<row
Retains == ~formula => written<row
AfterPublish == phase="done" => written<row
Outside == row>n => written<row
NeverCovered == original=2 /\ phase="cancelled" /\ ~formula => written<row
Done == <>(written>0)
========================================================================
