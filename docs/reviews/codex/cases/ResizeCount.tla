-------------------------- MODULE ResizeCount --------------------------
(* The original field is Count. An existing formula spells it with one
   extra space, accepted by the lookup when there is no exact match.
   H changes the neighboring heading from Other to that exact spelling.
   G grows the table to include it. S shrinks back, keeping Count.
   E and M edit the original and neighboring counts. P saves and reopens. *)
EXTENDS Naturals, Sequences
CONSTANT KeepOnGrow
VARIABLES history, start, token, results
vars == <<history, start, token, results>>
Actions == {"H", "G", "S", "E", "M", "P"}
Done(h, a) == \E i \in DOMAIN h : h[i] = a
Wide(h) == Done(h, "G") /\ ~Done(h, "S")
Exact(h) == Wide(h) /\ Done(h, "H")
Original(h) == IF Done(h, "E") THEN 47 ELSE 11
Neighbor(h) == IF Done(h, "M") THEN 53 ELSE start
Value(h, t) == CASE t = "#REF!" -> 0
                 [] t = "Count " /\ Exact(h) -> Neighbor(h)
                 [] OTHER -> Original(h)

Init == /\ history = <<>> /\ start \in {11, 29}
        /\ token = "Count " /\ results = <<11>>

(* Editing a heading in the table preserves a reference by spelling out
   its original field. Growth only checks names of fields that moved,
   changed name or left. Shrinking drops a reference to a removed name. *)
Step(a) ==
    /\ ~Done(history, a)
    /\ (a = "S" => Exact(history))
    /\ history' = Append(history, a)
    /\ start' = start
    /\ token' = CASE a = "H" /\ Wide(history) -> "Count"
                  [] a = "G" /\ Done(history, "H") /\ KeepOnGrow -> "Count"
                  [] a = "S" /\ token = "Count " -> "#REF!"
                  [] OTHER -> token
    /\ results' = Append(results, Value(history', token'))

Next == \E a \in Actions : Step(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
FollowsCount == results[Len(results)] = Original(history)
Survives == token # "#REF!"
Ends == <>(Len(history) = 6)
========================================================================
