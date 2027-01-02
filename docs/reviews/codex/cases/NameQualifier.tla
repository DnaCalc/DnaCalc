--------------------------- MODULE NameQualifier ---------------------------
(* Sheet2!B1 contains =Sheet1!Robins. The workbook name refers to Sheet1!A1
   (11). Local definitions refer to Sheet1!A2. Every command settles before
   the next. R toggles only the workbook name's case, L creates a local name,
   E edits A2 and P saves and reopens. Reopening should preserve the formula. *)
EXTENDS Naturals, Sequences, FiniteSets
CONSTANT KeepSheet
VARIABLES history, scope, start, local, qualified, upper, refused
vars == <<history, scope, start, local, qualified, upper, refused>>

Init == /\ history = <<>> /\ scope \in {1, 2} /\ start \in {11, 29}
        /\ local = FALSE /\ qualified = TRUE /\ upper = FALSE /\ refused = 0

Count(a) == Cardinality({i \in DOMAIN history : history[i] = a})
UsesLocal(q) == local /\ scope = (IF q THEN 1 ELSE 2)
Reads(q) == IF UsesLocal(q) THEN (IF Count("E") = 0 THEN start ELSE 47) ELSE 11

Step(a) ==
    LET rewrite == a = "R" /\ ~UsesLocal(qualified)
        proposed == qualified /\ (~rewrite \/ KeepSheet)
        reject == UsesLocal(proposed) # UsesLocal(qualified)
    IN /\ Count(a) < (IF a = "R" THEN 2 ELSE 1)
       /\ history' = Append(history, a)
       /\ UNCHANGED <<scope, start>>
       /\ local' = (local \/ a = "L")
       /\ qualified' = IF reject THEN qualified ELSE proposed
       /\ upper' = IF a = "R" /\ ~reject THEN ~upper ELSE upper
       /\ refused' = IF reject THEN refused + 1 ELSE refused

Next == \E a \in {"R", "L", "E", "P"}: Step(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
SameResult == Reads(qualified) = Reads(TRUE)
Ends == <>(Len(history) = 5)
=============================================================================
