--------------------------- MODULE CardTags ---------------------------
(* Three distinct card labels, one visit per label. Compare equality with
   the criteria the Figures menu supplies to COUNTIFS and SUMIFS.
   Five strings start with Finch. The finite table below is the
   hypothesis, not an implementation of the worksheet functions. *)
EXTENDS Naturals, FiniteSets
CONSTANT Criteria
VARIABLES tags, initial, edit
vars == <<tags,initial,edit>>
Rows == 1..3
Labels == {"FinchA", "FinchB", "Finch?", "Finch~?", "Finch*", "Owl"}
Match(key, value) == IF ~Criteria THEN key = value ELSE
    CASE key = "Finch*" -> value # "Owl"
      [] key = "Finch?" -> value \notin {"Finch~?","Owl"}
      [] key = "Finch~?" -> value = "Finch?"
      [] OTHER -> value = key
Visits(i) == {j \in Rows : Match(tags[i], tags[j])}
Count(i) == Cardinality(Visits(i))
Part(i,j,b) == IF j \in Visits(i) THEN b[j] ELSE 0
Sum(i,b) == Part(i,1,b) + Part(i,2,b) + Part(i,3,b)
birds == [i \in Rows |-> IF i = edit THEN 47 ELSE initial[i]]
Init == /\ tags \in [Rows -> Labels]
        /\ Cardinality({tags[i] : i \in Rows}) = 3
        /\ initial \in [Rows -> {11,29}] /\ edit = 0
Next == /\ edit = 0 /\ edit' \in Rows /\ UNCHANGED <<tags,initial>>
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Assigned == \A i \in Rows : Visits(i) = {i}
Right(b) == \A i \in Rows : Count(i) = 1 /\ Sum(i,b) = b[i]
(* Can every card show the right count and sum until a single edit? *)
Stable == Right(initial) => Right(birds)
(* Can a visit switch owners without changing the total or visit count? *)
Totals == edit # 0 \/ Count(1)+Count(2)+Count(3) # 3
          \/ Sum(1,birds)+Sum(2,birds)+Sum(3,birds) # birds[1]+birds[2]+birds[3] \/ Right(birds)
Done == <>(edit # 0)
=============================================================================
