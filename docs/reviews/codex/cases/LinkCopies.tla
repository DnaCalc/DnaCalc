---------------------------- MODULE LinkCopies ----------------------------
(* Three destinations. Each command pastes one cell to an interval.
   0: plain 47. 1: 11 linked to the Lake notes. 2: 29 linked to Grove.
   A record is <<first, last, link>>. Even with separate copies we keep
   the rule that overwriting part of an existing record removes it whole. *)
EXTENDS Naturals, Sequences
CONSTANT Separate
VARIABLES history, records, numbers, wanted, shown
vars == <<history, records, numbers, wanted, shown>>
Sites == 1..3
Inside(a) == a[1]..a[2]
Actions == {a \in Sites \X Sites \X (0..2) : a[1] <= a[2]}
Count(a) == <<47,11,29>>[a[3]+1]
Create(a) == IF a[3] = 0 THEN {}
             ELSE IF Separate THEN {<<i,i,a[3]>> : i \in Inside(a)} ELSE {a}
Apply(rs,a) == {r \in rs : Inside(r) \cap Inside(a) = {}} \cup Create(a)
At(rs,i) == LET hits == {r \in rs : i \in Inside(r)} IN
            IF hits = {} THEN 0 ELSE (CHOOSE r \in hits : TRUE)[3]
Init == /\ history = <<>> /\ records = {} /\ numbers = <<13,17,19>>
        /\ wanted = <<0,0,0>> /\ shown = wanted
Paste(a) == /\ history' = Append(history,a) /\ records' = Apply(records,a)
            /\ numbers' = [i \in Sites |-> IF i \in Inside(a) THEN Count(a) ELSE numbers[i]]
            /\ wanted' = [i \in Sites |-> IF i \in Inside(a) THEN a[3] ELSE wanted[i]]
            /\ shown' = [i \in Sites |-> At(records',i)]
Next == /\ Len(history) < 2 /\ \E a \in Actions : Paste(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Local == shown = wanted
Repeat == Len(history) = 2 /\ history[1][3] = history[2][3]
          /\ Inside(history[2]) \subseteq Inside(history[1]) => Local
Selected == Len(history) = 0 \/ \A i \in Inside(history[Len(history)]) : shown[i] = wanted[i]
Done == <>(Len(history) = 2)
=============================================================================
