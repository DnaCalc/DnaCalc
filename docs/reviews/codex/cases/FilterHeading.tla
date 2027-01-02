--------------------------- MODULE FilterHeading ---------------------------
(* Visible rows only. 0 = Site and Count. 1 and 2 identify whole records
   with 11 and 29 birds. Their names are Ash, Bay or Vale, Woods. A hidden
   Pond between the records never participates. All queries sort by site.
   A/D: one cell, ascending/descending. B: select just the body, ascending.
   X: select the exact filter rectangle, ascending. W: reopen. P: Reapply. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT Protect
VARIABLES path, earlier, rows, key, before
vars == <<path, earlier, rows, key, before>>
Init == /\ path = <<>> /\ earlier \in BOOLEAN
        /\ rows = <<0,2,1>> /\ before = rows /\ key = ""
Used == {path[i] : i \in DOMAIN path}
(* Site comes before Vale and Woods, but after Ash and Bay. *)
Rank(id) == IF id = 0 /\ ~earlier THEN 3 ELSE id
Sort(first,d) ==
    LET slots == first..Len(rows)
        precedes(x,y) == IF d = "A" THEN Rank(x) < Rank(y) ELSE Rank(x) > Rank(y)
        offset(j) == Cardinality({k \in slots : precedes(rows[k],rows[j])})
    IN [i \in DOMAIN rows |-> IF i < first THEN rows[i]
                              ELSE rows[CHOOSE j \in slots : first + offset(j) = i]]
Step(a) ==
    /\ a \notin Used
    /\ (a = "W" => path # <<>>)
    /\ (a = "P" => Used \cap {"A","D","B","X"} # {})
    /\ (a # "W" => rows[1] = 0 /\ "P" \notin Used)
    /\ UNCHANGED earlier /\ before' = rows /\ path' = Append(path,a)
    /\ LET first == IF a = "X" /\ ~Protect THEN 1 ELSE 2
           mode == CASE a = "W" -> "" [] a = "P" -> key
                        [] a = "D" -> "D" [] OTHER -> "A"
       IN /\ rows' = IF mode = "" THEN rows ELSE Sort(first,mode)
          /\ key' = IF first = 2 /\ a \notin {"W","P"} THEN mode ELSE key
Next == /\ Len(path) < 4 /\ \E a \in {"A","D","B","X","W","P"} : Step(a)
Spec == Init /\ [][Next]_vars
Header == rows[1] = 0
Stable == path = <<>> \/ path[Len(path)] # "P" \/ rows = before
=============================================================================
