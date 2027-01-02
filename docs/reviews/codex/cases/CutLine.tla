---------------------------- MODULE CutLine ----------------------------
(* Each site has a count and may have a chart in the same cell. Move
   any record to the empty slot. Never replace another count. Reopen
   and change one site's data, initially identical for all sites. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT TakeChart
VARIABLES mask, change, counts, lines, path, saved, edited
vars == <<mask,change,counts,lines,path,saved,edited>>
Sites == 1..3
Slots == 1..4
Pair(i) == IF i \in mask THEN i ELSE 0
Hole == CHOOSE j \in Slots : counts[j]=0
Move(v,i) == [v EXCEPT ![Hole]=v[i], ![i]=0]
Init == /\ mask \in SUBSET Sites /\ change \in Sites
        /\ counts = <<1,2,3,0>> /\ lines=[i \in Slots |-> Pair(counts[i])]
        /\ path = <<>> /\ saved=FALSE /\ edited=FALSE
Cut == /\ ~saved /\ Len(path)<4
       /\ \E i \in Slots \ {Hole} :
           /\ counts'=Move(counts,i) /\ path'=Append(path,i)
           /\ lines'=IF TakeChart THEN Move(lines,i) ELSE lines
       /\ UNCHANGED <<saved,edited>>
Reopen == /\ ~saved /\ Len(path)>0 /\ saved'=TRUE
          /\ UNCHANGED <<path,counts,lines,edited>>
Edit == /\ saved /\ ~edited /\ edited'=TRUE
        /\ UNCHANGED <<path,counts,lines,saved>>
Next == /\ UNCHANGED <<mask,change>> /\ (Cut \/ Reopen \/ Edit)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Done == <>edited
Once == /\ {counts[i] : i \in Slots}=0..3
        /\ {lines[i] : i \in Slots}=mask \cup {0}
        /\ Cardinality({i \in Slots : lines[i]#0})=Cardinality(mask)
Together == \A i \in Slots : lines[i]=Pair(counts[i])
Point(i) == IF edited /\ i=change THEN 11 ELSE 47
(* Look for an error even if the extra slot is empty again, all three
   lines are present and the totals of the last points and counts agree. *)
AllMoved == \A i \in Sites : counts[i]#i
Agrees == (mask=Sites /\ Hole=4 /\ AllMoved) =>
          \A i \in Sites : Point(lines[i])=Point(counts[i])
=========================================================================
