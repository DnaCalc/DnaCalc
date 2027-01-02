---------------------------- MODULE CardColumn ----------------------------
(* A Board figure adds the same outside cell to each card's own count.
   Converting it to a column should preserve the result on every card,
   including after another edit. The four spellings of F1 refer to the
   same place before conversion. Compare ordinary fill with a fill that
   first drops dollar signs. Shift puts the input beside the table. *)
EXTENDS Naturals, Sequences
CONSTANT Drift, Shift
VARIABLES fixed, base, order, step, cells, target
vars == <<fixed,base,order,step,cells,target>>
Rows == 1..3
Birds == <<11,29,47>>
Init == /\ fixed \in 0..3 /\ base \in [Rows -> {3,5}]
        /\ order \in [1..2 -> Rows] /\ order[1] # order[2]
        /\ step=0 /\ cells=base /\ target=[i \in Rows |-> 1]
(* Convert, reopen, edit one cell, Undo, Redo, edit another, reopen. *)
Next == /\ step<7 /\ step'=step+1
        /\ target'=IF step#0 \/ Drift="Keep" THEN target
                   ELSE IF Shift THEN [i \in Rows |-> 0]
                   ELSE IF fixed<2 \/ Drift="Retype" THEN [i \in Rows |-> i]
                   ELSE target
        /\ cells'=CASE step \in {2,4} -> [cells EXCEPT ![order[1]]=7]
                      [] step=3 -> base
                      [] step=5 -> [cells EXCEPT ![order[2]]=13]
                      [] OTHER -> cells
        /\ UNCHANGED <<fixed,base,order>>
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Board(i) == Birds[i]+cells[1]
Column(i) == Birds[i]+(IF target[i]=0 THEN 0 ELSE cells[target[i]])
Same == \A i \in Rows : Board(i)=Column(i)
Pinned == fixed # 3 \/ Same
Later == base # <<3,3,3>> \/ Same
Untouched == order[1]=1 \/ step # 3 \/ base # <<3,3,3>> \/ Same
Done == <>(step=7)
=========================================================================
