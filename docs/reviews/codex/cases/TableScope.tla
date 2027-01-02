--------------------------- MODULE TableScope ---------------------------
(* C2 is 7, C3 is 4 or 22. Add 11 to SUM of the table. Inside LET or
   LAMBDA that 11 may be called Finch. A separate local Birds, if any,
   is not in scope at SUM. The three spellings of the initial reference
   are bare with that declaration, bare without it, and explicit []. *)
EXTENDS Naturals, Sequences
CONSTANT Scoped
VARIABLES history, second, spelling, finch, table, ref
vars == <<history, second, spelling, finch, table, ref>>
Names == [F |-> "Finch", W |-> "Wren", B |-> "Birds"]

Init == /\ history = <<>> /\ second \in {4, 22}
        /\ spelling \in {"declared", "plain", "explicit"}
        /\ finch \in BOOLEAN /\ table = "Birds"
        /\ ref = IF ~Scoped /\ spelling = "declared" THEN "bare" ELSE "table"

Done(a) == \E i \in DOMAIN history : history[i] = a
Total == (IF Done("E") THEN 15 ELSE 7) + second + 11
Result == IF ref = "local" THEN 11 + 11 ELSE Total

(* F, W and B rename the table, E edits C2, P saves and reopens.
   Once a reference means the local 11, a later table rename ignores it. *)
Step(a) ==
    /\ ~Done(a)
    /\ (a = "B" => table # "Birds")
    /\ history' = Append(history, a)
    /\ UNCHANGED <<second, spelling, finch>>
    /\ table' = IF a \in DOMAIN Names THEN Names[a] ELSE table
    /\ ref' = IF ref = "bare" /\ finch /\ table' = "Finch" THEN "local" ELSE ref

Next == \E a \in {"F", "W", "B", "E", "P"} : Step(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
TracksTable == Result = Total
Ends == <>(Len(history) = 5)
=========================================================================
