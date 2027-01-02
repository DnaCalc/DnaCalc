----------------------------- MODULE BarName -----------------------------
(* Sheet1!B1 reads the workbook's Robins (11). Its Formula Bar text names
   the file. S gives another sheet the file's name; L defines Robins there
   for A2; F appends +0 in the Formula Bar; E edits A2; P saves and reopens.
   Each happens once. The workbook and worksheet are distinct even if
   their names are identical. No calculation is pending between actions. *)
EXTENDS Naturals, Sequences
CONSTANT Preserve
VARIABLES history, start, localRef
vars == <<history, start, localRef>>

Init == /\ history = <<>> /\ start \in {11, 29} /\ localRef = FALSE
Done(a) == \E i \in DOMAIN history: history[i] = a
Value == IF localRef THEN (IF Done("E") THEN 47 ELSE start) ELSE 11

Step(a) ==
    /\ ~Done(a)
    /\ history' = Append(history,a)
    /\ UNCHANGED start
    /\ localRef' = (localRef \/ (~Preserve /\ a = "F" /\ Done("S") /\ Done("L")))

Next == \E a \in {"S","L","F","E","P"}: Step(a)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
StillEleven == Value = 11
Ends == <>(Len(history) = 5)
=============================================================================
