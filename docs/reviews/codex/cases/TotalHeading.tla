------------------------- MODULE TotalHeading -------------------------
(* A1 is "Count " with one trailing space. A3 holds a custom SUBTOTAL
   over B, initially "Robin". N renames B to "Count". R restores its
   original heading. H and S hide and show totals. E changes B2 to 47.
   P saves and reopens. The table keeps its choice while hidden. *)
EXTENDS Naturals, Sequences
CONSTANT MatchField
VARIABLES history, start, field, readings
vars == <<history, start, field, readings>>
Actions == {"N", "R", "H", "S", "E", "P"}
Done(h, a) == \E i \in DOMAIN h : h[i] = a
Visible(h) == ~Done(h, "H") \/ Done(h, "S")
Count(h) == IF Done(h, "E") THEN 47 ELSE start
Label(h, f) == IF f = "A" THEN "Count "
               ELSE IF Done(h, "N") /\ ~Done(h, "R") THEN "Count" ELSE "Robin"
Plain(s) == IF s = "Count " THEN "Count" ELSE s
OwnTotal(h, f) == IF MatchField THEN f = "A"
                  ELSE Plain(Label(h, f)) = Plain(Label(h, "A"))
Read(h, f) == IF Visible(h) THEN (IF f = "A" THEN 11 ELSE Count(h)) ELSE 0

Init == /\ history = <<>> /\ start \in {11, 29}
        /\ field = "B" /\ readings = <<start>>

(* A change to the referenced heading rewrites the custom formula. Only
   a visible total cell goes through the built-in function matcher. *)
Step(a) ==
    /\ ~Done(history, a)
    /\ (a = "S" => Done(history, "H"))
    /\ (a = "R" => Done(history, "N"))
    /\ history' = Append(history, a)
    /\ start' = start
    /\ field' = IF a \in {"N", "R"} /\ Visible(history) /\ OwnTotal(history', field)
                THEN "A" ELSE field
    /\ readings' = Append(readings, Read(history', field'))

Next == \E a \in Actions : Step(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Agrees == Visible(history) => readings[Len(readings)] = Count(history)
Restored == Done(history, "R") => Agrees
Ends == <>(Len(history) = 6)
=======================================================================
