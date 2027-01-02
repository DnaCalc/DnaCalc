------------------------- MODULE PairHeadings -------------------------
(* Woods in A:B, Marsh in C:D. Each starts with Robin, Finch. Both a cell
   and a defined name add the first count of each table. L and R exchange
   headings in one table. P does both in one paste. O saves and reopens.
   E edits the first count of the table created second. *)
EXTENDS Naturals, Sequences
CONSTANT Compose
VARIABLES history, second, tied, labels, cell, named, counts
vars == <<history, second, tied, labels, cell, named, counts>>
Actions == {"P", "L", "R", "E", "O"}
Init == /\ history = <<>> /\ second \in {1,2} /\ tied \in BOOLEAN
        /\ labels = <<1,1>> /\ cell = labels /\ named = labels
        /\ counts = IF tied THEN <<29,53>> ELSE <<11,47>>

(* labels[i] is the heading on the first field. Each table prepares a
   replacement from the original formula and puts it BEFORE earlier writes.
   follow_in also renames references in pending ordinary cell writes. *)
Touched(a, i) == a = "P" \/ a = <<"L", "R">>[i]
Rename(v, a, i) == IF Touched(a, i) THEN [v EXCEPT ![i] = 3 - @] ELSE v
Writes(v, a, follow) ==
    LET first == Rename(v, a, 3-second)
        pending == IF first = v THEN <<>>
                   ELSE <<IF follow THEN Rename(first, a, second) ELSE first>>
        next == Rename(v, a, second)
    IN (IF next = v THEN <<>> ELSE <<next>>) \o pending
Apply(v, writes) == IF writes = <<>> THEN v ELSE writes[Len(writes)]
Step(a) == /\ \A i \in DOMAIN history : history[i] # a
           /\ history' = Append(history, a)
           /\ labels' = [i \in 1..2 |-> IF Touched(a,i) THEN 3 - labels[i] ELSE labels[i]]
           /\ cell' = Apply(cell, Writes(cell, a, TRUE))
           /\ named' = Apply(named, Writes(named, a, Compose))
           /\ counts' = IF a = "E" THEN [counts EXCEPT ![second] = 73] ELSE counts
           /\ UNCHANGED <<second, tied>>
Next == /\ Len(history) < 4 /\ \E a \in Actions : Step(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Value(ref, i) == IF ref[i] = labels[i] THEN counts[i] ELSE <<29,53>>[i]
Total(ref) == Value(ref, 1) + Value(ref, 2)
SameFields == named = cell /\ cell = labels
Agrees == Total(named) = Total(cell) /\ Total(cell) = counts[1] + counts[2]
AfterTie == tied => Agrees
Ends == <>(Len(history) = 4)
=======================================================================
